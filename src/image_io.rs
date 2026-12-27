use image::AnimationDecoder;
use std::{
    borrow::Cow,
    fs::File,
    io::BufReader,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use crate::{App, debug_log};

const SUPPORTED_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "bmp", "gif", "webp", "tga", "tif", "tiff", "svg", "svgz", "avif",
    "heic", "heif",
];

/// Rasterized SVGs are capped so huge vector files cannot exhaust memory.
const SVG_MAX_DIMENSION: u32 = 2048;

/// Checks a file extension against every format LumaView can decode.
pub(crate) fn is_supported_image_path(path: &Path) -> bool {
    has_extension(path, SUPPORTED_EXTENSIONS)
}

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            extensions
                .iter()
                .any(|candidate| ext.eq_ignore_ascii_case(candidate))
        })
}

/// Decodes an image with EXIF orientation applied, regardless of where it is used.
pub(crate) fn decode_image_file(path: &Path) -> Result<image::DynamicImage, String> {
    decode_image_file_with_svg_limit(path, SVG_MAX_DIMENSION)
}

/// Like [`decode_image_file`], but renders SVGs at most `svg_max_dimension` pixels on a side.
pub(crate) fn decode_image_file_with_svg_limit(
    path: &Path,
    svg_max_dimension: u32,
) -> Result<image::DynamicImage, String> {
    if has_extension(path, &["svg", "svgz"]) {
        return decode_svg(path, svg_max_dimension);
    }
    if has_extension(path, &["avif", "heic", "heif"]) {
        return decode_heif(path);
    }

    let image = image::ImageReader::open(path)
        .map_err(|error| error.to_string())?
        .decode()
        .map_err(|error| error.to_string())?;
    Ok(apply_orientation(image, read_orientation(path)))
}

fn decode_heif(path: &Path) -> Result<image::DynamicImage, String> {
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    // HEIF/AVIF store display transforms in the container and heifer applies them;
    // applying EXIF orientation on top would rotate already-upright pixels.
    let decoded = heifer::decode_srgb_rgba8(&bytes, &heifer::Options::default())
        .map_err(|error| error.to_string())?;
    let buffer = image::RgbaImage::from_raw(decoded.width, decoded.height, decoded.data)
        .ok_or_else(|| "decoded image has invalid dimensions".to_string())?;
    Ok(image::DynamicImage::ImageRgba8(buffer))
}

fn decode_svg(path: &Path, max_dimension: u32) -> Result<image::DynamicImage, String> {
    let data = std::fs::read(path).map_err(|error| error.to_string())?;
    let options = resvg::usvg::Options {
        resources_dir: path.parent().map(Path::to_path_buf),
        ..resvg::usvg::Options::default()
    };
    let font_resolver = resvg::usvg::FontdbResolver::system();
    let resolvers = resvg::usvg::Resolvers {
        font: &font_resolver,
        ..resvg::usvg::Resolvers::default()
    };
    let tree = resvg::usvg::Tree::from_data(&data, &options, &resolvers)
        .map_err(|error| error.to_string())?;

    let size = tree.size();
    let intrinsic_width = size.width();
    let intrinsic_height = size.height();
    if !intrinsic_width.is_finite()
        || !intrinsic_height.is_finite()
        || intrinsic_width <= 0.0
        || intrinsic_height <= 0.0
    {
        return Err("SVG has invalid dimensions".to_string());
    }

    let limit = max_dimension.max(1) as f32;
    let scale = (limit / intrinsic_width.max(intrinsic_height)).min(1.0);
    let pixel_width = (intrinsic_width * scale).ceil().clamp(1.0, limit) as u32;
    let pixel_height = (intrinsic_height * scale).ceil().clamp(1.0, limit) as u32;

    let mut pixmap = resvg::tiny_skia::Pixmap::new(pixel_width, pixel_height)
        .ok_or_else(|| "SVG dimensions are too large".to_string())?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );

    // tiny-skia outputs premultiplied RGBA; the viewer expects straight alpha.
    let mut pixels = pixmap.take();
    for pixel in pixels.chunks_exact_mut(4) {
        let alpha = pixel[3] as u32;
        if alpha == 0 {
            pixel[..3].fill(0);
        } else if alpha != 255 {
            for channel in &mut pixel[..3] {
                *channel = ((*channel as u32 * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }

    let buffer = image::RgbaImage::from_raw(pixel_width, pixel_height, pixels)
        .ok_or_else(|| "SVG render produced an invalid image".to_string())?;
    Ok(image::DynamicImage::ImageRgba8(buffer))
}

/// Reads the EXIF orientation tag, defaulting to 1 (upright) when absent.
pub(crate) fn read_orientation(path: &Path) -> u32 {
    let Ok(file) = File::open(path) else {
        return 1;
    };
    let mut reader = BufReader::new(file);
    let Ok(exif) = exif::Reader::new().read_from_container(&mut reader) else {
        return 1;
    };

    exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY)
        .and_then(|field| field.value.get_uint(0))
        .unwrap_or(1)
}

/// Applies the EXIF orientation so the stored pixels display upright.
pub(crate) fn apply_orientation(
    image: image::DynamicImage,
    orientation: u32,
) -> image::DynamicImage {
    match orientation {
        2 => image.fliph(),
        3 => image.rotate180(),
        4 => image.flipv(),
        5 => image.rotate90().fliph(),
        6 => image.rotate90(),
        7 => image.rotate270().fliph(),
        8 => image.rotate270(),
        _ => image,
    }
}

fn derived_output_path(source: &Path, suffix: &str) -> PathBuf {
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("image");
    let parent = source.parent().unwrap_or_else(|| Path::new("."));
    let mut output = parent.join(format!("{stem}_{suffix}.png"));
    let mut counter = 2;
    while output.exists() {
        output = parent.join(format!("{stem}_{suffix}-{counter}.png"));
        counter += 1;
    }
    output
}

fn blend_shape_pixel(raw: &mut [u8], width: u32, color: [u8; 3], x: i64, y: i64, cov: f32) {
    let cov = cov.clamp(0.0, 1.0);
    if cov <= 0.0 {
        return;
    }
    let index = ((y as u32 * width + x as u32) * 4) as usize;
    let old_alpha = raw[index + 3] as f32 / 255.0;
    let out_alpha = cov + old_alpha * (1.0 - cov);
    if out_alpha <= 0.0 {
        return;
    }
    let dst_weight = old_alpha * (1.0 - cov);
    for channel in 0..3 {
        let src = color[channel] as f32 * cov;
        let dst = raw[index + channel] as f32 * dst_weight;
        raw[index + channel] = ((src + dst) / out_alpha).round().clamp(0.0, 255.0) as u8;
    }
    raw[index + 3] = (out_alpha * 255.0).round().clamp(0.0, 255.0) as u8;
}

impl App {
    fn open_derived_image(&mut self, output: PathBuf, image: image::DynamicImage, toast: String) {
        // Put the derived image right after the image it came from so going
        // back returns to that image, then open it right away.
        let index = (self.image_index + 1).min(self.images.len());
        self.cache_decoded_image(output.clone(), Arc::new(image));
        self.images.insert(index, output.clone());
        self.image_index = index;
        self.load_image(output.to_string_lossy().as_ref());
        self.reset_view();
        self.show_toast(toast);
        self.update_window_title();
        if let Some(window) = self.window {
            window.set_cursor(winit::window::CursorIcon::Default);
            window.request_redraw();
        }
    }

    pub(crate) fn save_crop(&mut self) {
        let Some(rect) = self.crop_rect else {
            self.show_toast("Crop: chọn vùng trước".to_string());
            return;
        };
        let Some(source) = self.images.get(self.image_index).cloned() else {
            return;
        };
        let Some(image) = self.image.as_ref() else {
            return;
        };
        let image = crate::view::apply_view_transform(image, self.rotation, self.flip_h, self.flip_v);
        let (x, y, w, h) = rect;
        if x >= image.width() || y >= image.height() {
            return;
        }
        let w = w.min(image.width() - x).max(1);
        let h = h.min(image.height() - y).max(1);
        let cropped = image.crop_imm(x, y, w, h);
        let output = derived_output_path(&source, "crop");
        match cropped.save(&output) {
            Ok(()) => {
                let name = output
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("crop.png")
                    .to_string();
                self.crop_active = false;
                self.crop_drag = None;
                self.crop_rect = None;
                self.crop_ratio = crate::crop::CropRatio::Free;
                self.open_derived_image(output, cropped, format!("Crop saved: {name}"));
            }
            Err(error) => self.show_toast(format!("Crop save failed: {error}")),
        }
        self.update_window_title();
        if let Some(window) = self.window {
            window.request_redraw();
        }
    }

    pub(crate) fn save_arrow_image(&mut self) {
        if self.arrows.is_empty() && self.rects.is_empty() {
            self.show_toast("Arrow: vẽ mũi tên hoặc hình chữ nhật trước".to_string());
            self.update_window_title();
            return;
        }
        let Some(source) = self.images.get(self.image_index).cloned() else {
            return;
        };
        let Some(image) = self.image.as_ref() else {
            return;
        };
        let image = crate::view::apply_view_transform(image, self.rotation, self.flip_h, self.flip_v);
        let mut rgba = image.to_rgba8();
        let width = rgba.width();
        let height = rgba.height();
        let raw = rgba.as_mut();
        let arrow_color = crate::crop::ARROW_COLOR;
        for arrow in &self.arrows {
            let arrow = crate::crop::clamp_arrow(arrow, width, height);
            crate::crop::rasterize_arrow(
                &arrow,
                crate::crop::arrow_thickness(&arrow),
                width,
                height,
                |x, y, cov| blend_shape_pixel(raw, width, arrow_color, x, y, cov),
            );
        }
        let rect_color = crate::crop::RECT_COLOR;
        for rect in &self.rects {
            let rect = crate::crop::clamp_rect(rect, width, height);
            crate::crop::rasterize_rect(
                &rect,
                crate::crop::rect_thickness(&rect),
                width,
                height,
                |x, y, cov| blend_shape_pixel(raw, width, rect_color, x, y, cov),
            );
        }
        let annotated = image::DynamicImage::ImageRgba8(rgba);
        let output = derived_output_path(&source, "arrow");
        match annotated.save(&output) {
            Ok(()) => {
                let name = output
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("arrow.png")
                    .to_string();
                self.cancel_arrow_state();
                self.clear_toast();
                self.open_derived_image(output, annotated, format!("Arrow saved: {name}"));
            }
            Err(error) => self.show_toast(format!("Arrow save failed: {error}")),
        }
        self.update_window_title();
        if let Some(window) = self.window {
            window.request_redraw();
        }
    }
    pub(crate) fn copy_image_to_clipboard(&self) {
        let Some(image) = self.image.as_ref() else {
            return;
        };

        let rgba = image.to_rgba8();
        let width = rgba.width() as usize;
        let height = rgba.height() as usize;

        let mut clipboard = match arboard::Clipboard::new() {
            Ok(clipboard) => clipboard,
            Err(error) => {
                if self.verbose {
                    debug_log(format!("[DEBUG] clipboard open failed: {error}"));
                }
                return;
            }
        };

        if let Err(error) = clipboard.set_image(arboard::ImageData {
            width,
            height,
            bytes: Cow::Owned(rgba.into_raw()),
        }) {
            if self.verbose {
                debug_log(format!("[DEBUG] clipboard copy failed: {error}"));
            }
            return;
        }

        if self.verbose {
            debug_log(format!(
                "[DEBUG] copied image to clipboard: {width}x{height}"
            ));
        }
    }

    pub(crate) fn paste_image_from_clipboard(&mut self) {
        let mut clipboard = match arboard::Clipboard::new() {
            Ok(clipboard) => clipboard,
            Err(error) => {
                if self.verbose {
                    debug_log(format!("[DEBUG] clipboard open failed: {error}"));
                }
                return;
            }
        };

        if let Ok(image) = clipboard.get_image() {
            self.save_clipboard_image(image);
            return;
        }

        #[cfg(target_os = "macos")]
        {
            let output = match std::process::Command::new("osascript")
                .args([
                    "-e",
                    r#"try
    POSIX path of (the clipboard as «class furl»)
on error
    ""
end try"#,
                ])
                .output()
            {
                Ok(output) => output,
                Err(error) => {
                    if self.verbose {
                        debug_log(format!("[DEBUG] osascript launch failed: {error}"));
                    }
                    return;
                }
            };

            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();

            if !path.is_empty() {
                let path = PathBuf::from(&path);
                let is_image = is_supported_image_path(&path);

                if is_image && path.is_file() {
                    if self.verbose {
                        debug_log(format!("[DEBUG] clipboard file: {}", path.display()));
                    }

                    let path = path.to_string_lossy().into_owned();
                    self.build_gallery(&path);
                    self.load_image(&path);
                    return;
                }
            }

            if self.verbose {
                debug_log("[DEBUG] clipboard does not contain a supported image".to_string());
            }
        }

        #[cfg(not(target_os = "macos"))]
        {
            if self.verbose {
                debug_log("[DEBUG] clipboard does not contain a supported image".to_string());
            }
        }
    }

    fn save_clipboard_image(&mut self, image: arboard::ImageData<'static>) {
        let directory = self
            .images
            .get(self.image_index)
            .and_then(|path| path.parent().map(Path::to_path_buf))
            .or_else(|| {
                std::env::var_os("USERPROFILE")
                    .or_else(|| std::env::var_os("HOME"))
                    .map(PathBuf::from)
                    .map(|home| home.join("Pictures"))
            });

        let Some(directory) = directory else {
            return;
        };

        if let Err(error) = std::fs::create_dir_all(&directory) {
            if self.verbose {
                debug_log(format!(
                    "[DEBUG] clipboard image directory failed: {}: {error}",
                    directory.display()
                ));
            }
            return;
        }

        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();

        let mut output = directory.join(format!(
            "clipboard_{}_{}.png",
            timestamp.as_secs(),
            timestamp.subsec_nanos()
        ));

        let mut counter = 1;
        while output.exists() {
            output = directory.join(format!(
                "clipboard_{}_{}_{}.png",
                timestamp.as_secs(),
                timestamp.subsec_nanos(),
                counter
            ));
            counter += 1;
        }

        let Some(rgba) = image::RgbaImage::from_raw(
            image.width as u32,
            image.height as u32,
            image.bytes.into_owned(),
        ) else {
            if self.verbose {
                debug_log("[DEBUG] invalid clipboard image data".to_string());
            }
            return;
        };

        if let Err(error) = rgba.save(&output) {
            if self.verbose {
                debug_log(format!(
                    "[DEBUG] clipboard image save failed: {}: {error}",
                    output.display()
                ));
            }
            return;
        }

        let path = output.to_string_lossy().into_owned();
        self.build_gallery(&path);
        self.load_image(&path);

        if let Some(window) = self.window {
            window.request_redraw();
        }

        if self.verbose {
            debug_log(format!(
                "[DEBUG] pasted image from clipboard: {}",
                output.display()
            ));
        }
    }

    pub(crate) fn load_image(&mut self, path: &str) {
        self.load_image_with_transition(path, crate::renderer::TransitionEffect::Fade);
    }

    pub(crate) fn load_image_with_transition(
        &mut self,
        path: &str,
        effect: crate::renderer::TransitionEffect,
    ) {
        self.poll_preloads();
        if self.verbose {
            debug_log(format!("[DEBUG] loading image: {path}"));
        }

        let image_path = PathBuf::from(path);
        self.load_error = None;
        self.clear_toast();
        self.picker_active = false;
        self.picker_color = None;
        let had_arrow_mode = self.arrow_active;
        self.cancel_arrow_state();
        if had_arrow_mode && let Some(window) = self.window {
            window.set_cursor(winit::window::CursorIcon::Default);
        }
        self.recent_images.retain(|recent| recent != &image_path);
        self.recent_images.insert(0, image_path.clone());
        self.recent_images.truncate(20);

        // Capture the previous frame's rendered state before resetting it so
        // the transition can reuse its already-scaled pixels.
        let had_prev_image = self.image.is_some();
        let prev_fit_to_window = self.fit_to_window;
        let prev_zoom = self.zoom;
        let prev_pan_x = self.pan_x;
        let prev_pan_y = self.pan_y;
        let prev_is_gif = self.gif_frames.len() > 1;
        let prev_render = self.render_rgba.take();
        let prev_scaled = self.render_scaled.take();
        let prev_scaled_size = self.render_scaled_size.take();
        let prev_scaled_filter = self.render_scaled_filter.take();
        self.crossfade = None;

        self.gif_frames.clear();
        self.gif_delays.clear();
        self.gif_frame_index = 0;
        self.gif_next_frame = None;
        self.render_rgba = None;
        self.render_rgba_rotation = 0;
        self.render_rgba_flip_h = false;
        self.render_rgba_flip_v = false;
        self.render_scaled = None;
        self.render_scaled_size = None;
        self.render_scaled_filter = None;
        self.rotation = 0;
        self.flip_h = false;
        self.flip_v = false;

        if image_path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("gif"))
            .unwrap_or(false)
        {
            let file = match File::open(&image_path) {
                Ok(file) => file,
                Err(error) => {
                    self.set_load_error(path, format!("Cannot open image: {error}"));
                    return;
                }
            };
            let decoder = match image::codecs::gif::GifDecoder::new(BufReader::new(file)) {
                Ok(decoder) => decoder,
                Err(error) => {
                    self.set_load_error(path, format!("Cannot decode GIF: {error}"));
                    return;
                }
            };

            let frames = match decoder.into_frames().collect_frames() {
                Ok(frames) => frames,
                Err(error) => {
                    self.set_load_error(path, format!("Cannot decode GIF frames: {error}"));
                    return;
                }
            };

            if frames.is_empty() {
                self.set_load_error(path, "GIF contains no frames".to_string());
                return;
            }

            for frame in frames {
                let delay = frame.delay().numer_denom_ms();
                let delay = Duration::from_millis((delay.0 as u64).div_ceil(delay.1 as u64))
                    .max(Duration::from_millis(10));
                self.gif_delays.push(delay);
                self.gif_frames
                    .push(image::DynamicImage::ImageRgba8(frame.into_buffer()));
            }

            self.image = Some(Arc::new(self.gif_frames[0].clone()));
            self.gif_next_frame = Some(Instant::now() + self.gif_delays[0]);

            if self.verbose {
                debug_log(format!(
                    "[DEBUG] decoded gif: {} frames",
                    self.gif_frames.len()
                ));
            }
            self.update_window_title();
            self.queue_preloads();
            return;
        }

        let image = if let Some(cached) = self.decoded_cache.get(&image_path) {
            if self.verbose {
                debug_log(format!("[DEBUG] decoded image cache hit: {path}"));
            }
            let image = Arc::clone(cached);
            self.decoded_cache_order
                .retain(|cached| cached != &image_path);
            self.decoded_cache_order.push_back(image_path.clone());
            image
        } else {
            let image = match decode_image_file(&image_path) {
                Ok(image) => image,
                Err(error) => {
                    self.set_load_error(path, format!("Cannot load image: {error}"));
                    return;
                }
            };
            let image = Arc::new(image);
            self.cache_decoded_image(image_path.clone(), Arc::clone(&image));
            image
        };

        if self.verbose {
            debug_log(format!(
                "[DEBUG] decoded image: {}x{}, color={:?}",
                image.width(),
                image.height(),
                image.color()
            ));
        }

        self.image = Some(image);
        if had_prev_image
            && let Some(prev_rgba) = prev_render
        {
            self.crossfade = Some(crate::renderer::Crossfade::new(
                prev_rgba,
                prev_scaled,
                prev_scaled_size,
                prev_scaled_filter,
                prev_fit_to_window,
                prev_zoom,
                prev_pan_x,
                prev_pan_y,
                prev_is_gif,
                effect,
            ));
            if self.verbose {
                debug_log(format!("[DEBUG] transition: {:?} started", effect));
            }
        }
        self.update_window_title();
        self.queue_preloads();
    }

    fn set_load_error(&mut self, path: &str, reason: String) {
        self.image = None;
        self.load_error = Some(format!("{}: {}", Path::new(path).display(), reason));
        if self.verbose {
            debug_log(format!("[DEBUG] image load failed: {path}: {reason}"));
        }
        self.update_window_title();
        if let Some(window) = self.window {
            window.request_redraw();
        }
    }

    fn cache_decoded_image(&mut self, path: PathBuf, image: Arc<image::DynamicImage>) {
        self.decoded_cache.insert(path.clone(), image);
        self.decoded_cache_order.retain(|cached| cached != &path);
        self.decoded_cache_order.push_back(path);
        while self.decoded_cache_order.len() > 4 {
            if let Some(oldest) = self.decoded_cache_order.pop_front() {
                self.decoded_cache.remove(&oldest);
            }
        }
    }

    pub(crate) fn poll_preloads(&mut self) {
        let results: Vec<_> = self.preload_rx.try_iter().collect();
        for (path, result) in results {
            self.preload_pending.remove(&path);
            // Skip stale jobs for images deleted since they were queued.
            if !self.images.contains(&path) {
                continue;
            }
            if let Ok(image) = result {
                self.cache_decoded_image(path.clone(), Arc::new(image));
                if self.verbose {
                    debug_log(format!("[DEBUG] preloaded image: {}", path.display()));
                }
            }
        }
    }

    fn queue_preloads(&mut self) {
        self.poll_preloads();
        if self.images.is_empty() {
            return;
        }

        let len = self.images.len();
        let next = (self.image_index + 1) % len;
        let previous = if self.image_index == 0 {
            len - 1
        } else {
            self.image_index - 1
        };
        for index in [next, previous] {
            let path = self.images[index].clone();
            if path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("gif"))
                || self.decoded_cache.contains_key(&path)
                || self.preload_pending.contains(&path)
            {
                continue;
            }
            if self.preload_tx.try_send(path.clone()).is_ok() {
                self.preload_pending.insert(path);
            }
        }
    }

    pub(crate) fn save_image(&mut self) {
        let Some(image) = self.image.as_ref() else {
            return;
        };

        let Some(source) = self.images.get(self.image_index) else {
            return;
        };

        let Some(stem) = source.file_stem().and_then(|name| name.to_str()) else {
            return;
        };
        let Some(parent) = source.parent() else {
            return;
        };

        let output = parent.join(format!("{stem}_edited.png"));
        let image =
            crate::view::apply_view_transform(image, self.rotation, self.flip_h, self.flip_v);

        if let Err(error) = image.save(&output) {
            if self.verbose {
                debug_log(format!(
                    "[DEBUG] save failed: {}: {}",
                    output.display(),
                    error
                ));
            }
            return;
        }

        if self.verbose {
            debug_log(format!("[DEBUG] saved image: {}", output.display()));
        }
    }

    pub(crate) fn reload_current_image(&mut self) {
        let Some(current_path) = self.images.get(self.image_index).cloned() else {
            return;
        };

        self.pause_slideshow();
        self.decoded_cache.remove(&current_path);
        self.decoded_cache_order
            .retain(|cached| cached != &current_path);
        self.gallery_thumbnails.remove(&current_path);
        self.render_rgba = None;
        self.render_scaled = None;
        self.render_scaled_size = None;
        self.render_scaled_filter = None;

        let parent = current_path.parent().unwrap_or_else(|| Path::new("."));
        let mut refreshed: Vec<PathBuf> = std::fs::read_dir(parent)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.is_file() && is_supported_image_path(path))
            .collect();

        refreshed.sort_by(|a, b| {
            a.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase()
                .cmp(
                    &b.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase(),
                )
        });

        self.images = refreshed;
        if self.images.is_empty() {
            self.image_index = 0;
            self.image = None;
            self.load_error = None;
            self.show_toast("No images in folder".to_string());
            self.update_window_title();
            if let Some(window) = self.window {
                window.request_redraw();
            }
            return;
        }

        if let Some(pos) = self.images.iter().position(|path| path == &current_path) {
            self.image_index = pos;
        } else {
            self.image_index = self.image_index.min(self.images.len() - 1);
        }

        let target = self.images[self.image_index].clone();
        self.load_image(target.to_string_lossy().as_ref());
        self.show_toast("Reloaded".to_string());

        if self.verbose {
            debug_log(format!("[DEBUG] reloaded image: {}", target.display()));
        }

        if let Some(window) = self.window {
            window.request_redraw();
        }
    }

    pub(crate) fn reveal_current_image(&mut self) {
        let Some(path) = self.images.get(self.image_index).cloned() else {
            return;
        };

        #[cfg(target_os = "macos")]
        let result = std::process::Command::new("open")
            .arg("-R")
            .arg(&path)
            .spawn();

        #[cfg(target_os = "windows")]
        let result = std::process::Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn();

        #[cfg(all(unix, not(target_os = "macos")))]
        let result = {
            let dir = path.parent().unwrap_or_else(|| Path::new("."));
            std::process::Command::new("xdg-open").arg(dir).spawn()
        };

        match result {
            Ok(_) => {
                self.show_toast("Opened file location".to_string());
                if self.verbose {
                    debug_log(format!("[DEBUG] revealed in file manager: {}", path.display()));
                }
            }
            Err(error) => {
                self.show_toast(format!("Reveal failed: {error}"));
                if self.verbose {
                    debug_log(format!(
                        "[DEBUG] reveal in file manager failed: {}: {error}",
                        path.display()
                    ));
                }
            }
        }

        if let Some(window) = self.window {
            window.request_redraw();
        }
    }

    /// Saves a metadata-free copy next to the original without re-encoding.
    pub(crate) fn save_clean_copy(&mut self) {
        let Some(source) = self.images.get(self.image_index).cloned() else {
            return;
        };

        let output = crate::metadata::clean_output_path(&source);
        let orientation = read_orientation(&source);

        match crate::metadata::strip_metadata(&source, &output, orientation) {
            Ok(()) => {
                let saved = output
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("clean copy");
                self.show_toast(format!("Metadata removed - {saved}"));

                if self.verbose {
                    debug_log(format!(
                        "[DEBUG] metadata stripped: {} -> {}",
                        source.display(),
                        output.display()
                    ));
                }
            }
            Err(error) => {
                self.show_toast(format!("Metadata strip failed: {error}"));

                if self.verbose {
                    debug_log(format!(
                        "[DEBUG] metadata strip failed: {}: {error}",
                        source.display()
                    ));
                }
            }
        }

        self.update_window_title();
    }
}

#[cfg(test)]
mod tests {
    use super::{
        apply_orientation, decode_image_file, decode_image_file_with_svg_limit,
        is_supported_image_path, read_orientation,
    };
    use crate::App;
    use image::GenericImageView;
    use std::path::Path;
    use std::sync::Arc;

    fn fixture(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name)
    }

    fn unique_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "lumaview_decode_{}_{}_{}",
            name,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample() -> image::DynamicImage {
        let img = image::RgbaImage::from_fn(2, 3, |x, y| image::Rgba([x as u8, y as u8, 0, 255]));
        image::DynamicImage::ImageRgba8(img)
    }

    #[test]
    fn orientation_dims_preserved_or_swapped() {
        assert_eq!(apply_orientation(sample(), 1).dimensions(), (2, 3));
        assert_eq!(apply_orientation(sample(), 2).dimensions(), (2, 3));
        assert_eq!(apply_orientation(sample(), 3).dimensions(), (2, 3));
        assert_eq!(apply_orientation(sample(), 4).dimensions(), (2, 3));
        assert_eq!(apply_orientation(sample(), 5).dimensions(), (3, 2));
        assert_eq!(apply_orientation(sample(), 6).dimensions(), (3, 2));
        assert_eq!(apply_orientation(sample(), 7).dimensions(), (3, 2));
        assert_eq!(apply_orientation(sample(), 8).dimensions(), (3, 2));
    }

    #[test]
    fn orientation_six_rotates_clockwise() {
        let out = apply_orientation(sample(), 6).to_rgba8();
        // rotate90 clockwise: top-left comes from the bottom-left of the source.
        assert_eq!(out.get_pixel(0, 0).0, [0, 2, 0, 255]);
    }

    #[test]
    fn orientation_zero_is_identity() {
        let out = apply_orientation(sample(), 0).to_rgba8();
        assert_eq!(out.dimensions(), (2, 3));
        assert_eq!(out.get_pixel(0, 0).0, [0, 0, 0, 255]);
        assert_eq!(out.get_pixel(1, 2).0, [1, 2, 0, 255]);
    }

    #[test]
    fn reads_exif_orientation_and_swaps_dimensions() {
        let path = fixture("exif_orientation_6.jpg");
        assert_eq!(read_orientation(&path), 6);

        let image = image::open(&path).expect("decode fixture");
        let oriented = apply_orientation(image, read_orientation(&path));
        assert_eq!(oriented.dimensions(), (4, 8));
    }

    #[test]
    fn decode_image_file_applies_exif_orientation_once() {
        let oriented = decode_image_file(&fixture("exif_orientation_6.jpg")).unwrap();
        assert_eq!(oriented.dimensions(), (4, 8));
    }

    #[test]
    fn supports_new_format_extensions() {
        for name in [
            "photo.tif",
            "photo.TIFF",
            "photo.svg",
            "photo.SVGZ",
            "photo.avif",
            "photo.heic",
            "photo.HEIF",
        ] {
            assert!(is_supported_image_path(Path::new(name)), "{name}");
        }
        assert!(!is_supported_image_path(Path::new("notes.txt")));
    }

    #[test]
    fn tiff_exif_orientation_is_applied() {
        let path = fixture("tiff_orientation_6.tif");
        assert_eq!(read_orientation(&path), 6);
        let image = decode_image_file(&path).expect("decode oriented tiff");
        assert_eq!(image.dimensions(), (2, 4));
    }

    #[test]
    fn decodes_tiff_fixture_with_alpha() {
        let image = decode_image_file(&fixture("sample.tiff")).expect("decode tiff");
        assert_eq!(image.dimensions(), (4, 4));
        let rgba = image.to_rgba8();
        assert_eq!(rgba.get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(rgba.get_pixel(3, 3).0, [0, 0, 255, 255]);
        assert_eq!(rgba.get_pixel(3, 0).0[3], 0);
    }

    #[test]
    fn decodes_svg_fixture_and_respects_limit() {
        let path = fixture("sample.svg");
        let image = decode_image_file(&path).expect("decode svg");
        assert_eq!(image.dimensions(), (4, 4));
        let rgba = image.to_rgba8();
        assert_eq!(rgba.get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(rgba.get_pixel(3, 3).0, [0, 0, 255, 255]);
        assert_eq!(rgba.get_pixel(3, 0).0, [0, 0, 0, 0]);

        let thumbnail = decode_image_file_with_svg_limit(&path, 2).expect("decode svg thumb");
        assert_eq!(thumbnail.dimensions(), (2, 2));
    }

    #[test]
    fn svg_translucent_pixels_use_straight_alpha() {
        let dir = unique_dir("svg_alpha");
        let path = dir.join("alpha.svg");
        std::fs::write(
            &path,
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2" viewBox="0 0 2 2"><rect width="2" height="2" fill="#ff0000" fill-opacity="0.5"/></svg>"##,
        )
        .unwrap();

        let image = decode_image_file(&path).expect("decode translucent svg");
        let pixel = image.to_rgba8().get_pixel(0, 0).0;
        assert!((120..=135).contains(&pixel[3]), "alpha {}", pixel[3]);
        assert!(
            pixel[0] > 240,
            "red channel should be unpremultiplied: {pixel:?}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn decodes_avif_and_heic_fixtures() {
        let avif = decode_image_file(&fixture("sample.avif")).expect("decode avif");
        assert_eq!(avif.dimensions(), (4, 4));
        let avif = avif.to_rgba8();
        let red = avif.get_pixel(0, 0).0;
        let blue = avif.get_pixel(3, 3).0;
        assert!(red[0] > 230 && red[2] < 30, "avif red: {red:?}");
        assert!(blue[2] > 230 && blue[0] < 30, "avif blue: {blue:?}");
        assert_eq!(avif.get_pixel(3, 0).0[3], 0);

        let heic = decode_image_file(&fixture("sample.heic")).expect("decode heic");
        assert_eq!(heic.dimensions(), (4, 4));
        let heic = heic.to_rgba8();
        let red = heic.get_pixel(0, 0).0;
        let blue = heic.get_pixel(3, 3).0;
        assert!(red[0] > 150 && red[2] < 80, "heic red: {red:?}");
        assert!(blue[2] > 100 && blue[0] < 80, "heic blue: {blue:?}");
    }

    #[test]
    fn corrupt_new_formats_return_errors_without_panicking() {
        let dir = unique_dir("corrupt_new_formats");
        for name in ["broken.tiff", "broken.svg", "broken.avif", "broken.heic"] {
            let path = dir.join(name);
            std::fs::write(&path, b"not a real image file").unwrap();
            assert!(decode_image_file(&path).is_err(), "{name} should fail");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn app_loads_new_format_fixtures() {
        let mut app = App::new();
        for name in ["sample.tiff", "sample.svg", "sample.avif", "sample.heic"] {
            let path = fixture(name);
            app.load_image(path.to_str().unwrap());
            assert!(app.load_error.is_none(), "{name}: {:?}", app.load_error);
            assert_eq!(
                app.image.as_ref().map(|image| image.dimensions()),
                Some((4, 4)),
                "{name}"
            );
        }
    }

    #[test]
    fn save_clean_copy_writes_sanitized_sibling() {
        let dir = std::env::temp_dir().join(format!(
            "lumaview_save_clean_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/exif_orientation_6.jpg");
        let source = dir.join("photo.jpg");
        std::fs::copy(&fixture, &source).unwrap();

        let mut app = App::new();
        app.images = vec![source.clone()];
        app.image_index = 0;
        app.save_clean_copy();

        let output = dir.join("photo-clean.jpg");
        assert!(output.exists(), "clean copy should be created");
        assert!(app.status_notice.is_some());
        assert_eq!(read_orientation(&output), 6);

        // Never overwrite an existing clean copy.
        app.save_clean_copy();
        assert!(dir.join("photo-clean-2.jpg").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_crop_writes_unique_png_without_overwriting_source() {
        let dir = std::env::temp_dir().join(format!(
            "lumaview_crop_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("photo.jpg");
        sample().save(&source).unwrap();
        let mut app = App::new();
        app.images = vec![source.clone()];
        app.image_index = 0;
        app.image = Some(Arc::new(sample()));
        app.crop_rect = Some((0, 0, 1, 2));
        app.save_crop();

        let cropped = dir.join("photo_crop.png");
        assert!(source.exists());
        assert_eq!(image::open(&cropped).unwrap().dimensions(), (1, 2));
        // The crop joins the list and becomes the image on screen.
        assert_eq!(app.images, vec![source.clone(), cropped.clone()]);
        assert_eq!(app.image_index, 1);
        assert_eq!(app.image.as_ref().unwrap().dimensions(), (1, 2));
        assert!(!app.crop_active);

        // Cropping the crop makes another unique file and opens it too.
        app.crop_rect = Some((0, 0, 2, 3));
        app.save_crop();
        let second = dir.join("photo_crop_crop.png");
        assert!(second.exists());
        assert_eq!(app.images.len(), 3);
        assert_eq!(app.images[2], second);
        assert_eq!(app.image_index, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_arrow_image_bakes_arrow_png_and_opens_it() {
        let dir = std::env::temp_dir().join(format!(
            "lumaview_arrow_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("photo.png");
        let white = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            32,
            32,
            image::Rgba([255, 255, 255, 255]),
        ));
        white.save(&source).unwrap();

        let mut app = App::new();
        app.images = vec![source.clone()];
        app.image_index = 0;
        app.image = Some(Arc::new(white));
        app.arrow_active = true;
        app.arrows = vec![crate::crop::Arrow::new((4.0, 16.5), (28.0, 16.5), 32, 32)];
        app.save_arrow_image();

        let output = dir.join("photo_arrow.png");
        assert!(output.exists(), "arrow image should be created");
        let baked = image::open(&output).unwrap().to_rgba8();
        assert_eq!(baked.dimensions(), (32, 32));
        assert_eq!(baked.get_pixel(16, 16).0, [255, 64, 64, 255]);
        let original = image::open(&source).unwrap().to_rgba8();
        assert_eq!(original.get_pixel(16, 16).0, [255, 255, 255, 255]);

        assert_eq!(app.images, vec![source.clone(), output]);
        assert_eq!(app.image_index, 1);
        assert!(!app.arrow_active);
        assert!(app.arrows.is_empty());

        // Saving again with an existing output never overwrites it.
        let mut second = App::new();
        second.images = vec![source];
        second.image_index = 0;
        second.image = Some(Arc::new(image::DynamicImage::ImageRgba8(
            image::RgbaImage::from_pixel(32, 32, image::Rgba([255, 255, 255, 255])),
        )));
        second.arrows = vec![crate::crop::Arrow::new((4.0, 16.5), (28.0, 16.5), 32, 32)];
        second.save_arrow_image();
        assert!(dir.join("photo_arrow-2.png").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_arrow_image_bakes_rectangles_too() {
        let dir = std::env::temp_dir().join(format!(
            "lumaview_rect_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("photo.png");
        let white = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            64,
            48,
            image::Rgba([255, 255, 255, 255]),
        ));
        white.save(&source).unwrap();

        let mut app = App::new();
        app.images = vec![source.clone()];
        app.image_index = 0;
        app.image = Some(Arc::new(white));
        app.arrow_active = true;
        app.draw_tool = crate::toolbar::DrawTool::Rectangle;
        app.rects = vec![crate::crop::Rect {
            x: 8.0,
            y: 8.0,
            width: 48.0,
            height: 32.0,
            thickness: 4.0,
        }];
        app.save_arrow_image();

        let output = dir.join("photo_arrow.png");
        assert!(output.exists(), "rectangle image should be created");
        let baked = image::open(&output).unwrap().to_rgba8();
        assert_eq!(baked.get_pixel(32, 8).0, [255, 64, 64, 255], "top edge");
        assert_eq!(baked.get_pixel(32, 40).0, [255, 64, 64, 255], "bottom edge");
        assert_eq!(baked.get_pixel(32, 24).0, [255, 255, 255, 255], "interior");
        assert!(!app.arrow_active);
        assert!(app.rects.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn crop_is_inserted_right_after_its_source() {
        let dir = std::env::temp_dir().join(format!(
            "lumaview_crop_order_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("cover1.jpg");
        sample().save(&source).unwrap();

        let mut app = App::new();
        app.images = vec![
            source.clone(),
            dir.join("cover10.jpg"),
            dir.join("cover2.jpg"),
        ];
        app.image_index = 0;
        app.image = Some(Arc::new(sample()));
        app.crop_rect = Some((0, 0, 1, 2));
        app.save_crop();

        // Even though "cover1_crop.png" sorts after "cover10.jpg", it must
        // stay next to its source so going back returns to it.
        assert_eq!(app.images[1], dir.join("cover1_crop.png"));
        assert_eq!(app.image_index, 1);

        app.prev_image();
        assert_eq!(app.image_index, 0);
        assert_eq!(app.image.as_ref().unwrap().dimensions(), (2, 3));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
