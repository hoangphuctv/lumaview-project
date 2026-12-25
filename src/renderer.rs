use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use image::RgbaImage;
use once_cell::sync::Lazy;
use softbuffer::Surface;
use std::num::NonZeroU32;
use std::time::{Duration, Instant};
use winit::window::Window;

use crate::scale::fit_scale;
use crate::toolbar::{self, ToolbarAction, ToolbarState};
use crate::{App, debug_log};

static INFO_FONT: Lazy<Option<FontRef<'static>>> = Lazy::new(|| {
    FontRef::try_from_slice(include_bytes!("../assets/fonts/BeVietnamPro-Regular.ttf")).ok()
});

const CROSSFADE_DURATION: Duration = Duration::from_millis(450);

/// State for a crossfade between the previous and current image.
///
/// Both layers are scaled once and cached, so each animation frame only blends
/// two already-rendered layers instead of re-converting or re-scaling images.
pub(crate) struct Crossfade {
    prev_rgba: image::RgbaImage,
    prev_scaled: Option<image::RgbaImage>,
    prev_scaled_size: Option<(u32, u32)>,
    prev_scaled_filter: Option<image::imageops::FilterType>,
    fit_to_window: bool,
    zoom: f64,
    pan_x: f64,
    pan_y: f64,
    is_gif: bool,
    start: Instant,
    next_frame: Instant,
}

impl Crossfade {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        prev_rgba: image::RgbaImage,
        prev_scaled: Option<image::RgbaImage>,
        prev_scaled_size: Option<(u32, u32)>,
        prev_scaled_filter: Option<image::imageops::FilterType>,
        fit_to_window: bool,
        zoom: f64,
        pan_x: f64,
        pan_y: f64,
        is_gif: bool,
    ) -> Self {
        let start = Instant::now();
        Self {
            prev_rgba,
            prev_scaled,
            prev_scaled_size,
            prev_scaled_filter,
            fit_to_window,
            zoom,
            pan_x,
            pan_y,
            is_gif,
            start,
            next_frame: start + Duration::from_millis(16),
        }
    }

    pub(crate) fn is_finished(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) >= CROSSFADE_DURATION
    }

    pub(crate) fn next_frame_deadline(&self) -> Instant {
        self.next_frame
    }

    /// Returns true when the next animation frame is due.
    pub(crate) fn wants_frame(&mut self, now: Instant) -> bool {
        if now >= self.next_frame {
            self.next_frame = now + Duration::from_millis(16);
            true
        } else {
            false
        }
    }

    /// Linear progress eased with smoothstep for gentle fade-in/out.
    fn eased_progress(&self, now: Instant) -> f64 {
        let elapsed = now.saturating_duration_since(self.start);
        let t = (elapsed.as_secs_f64() / CROSSFADE_DURATION.as_secs_f64()).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

impl App {
    pub(crate) fn render(&mut self) {
        if self.verbose {
            debug_log("[DEBUG] render: begin".to_string());
        }

        if self.gallery_mode {
            self.render_gallery();
            return;
        }

        self.update_gif();

        let Some(window) = self.window else {
            return;
        };
        let show_info = self.show_info;
        let info_lines = if show_info {
            self.build_info_lines()
        } else {
            Vec::new()
        };
        let toolbar_state = ToolbarState {
            hovered: self.toolbar_hover,
            sub_hovered: self.sub_toolbar_hover,
            crop_active: self.crop_active,
            arrow_active: self.arrow_active,
            draw_tool: self.draw_tool,
            picker_active: self.picker_active,
            info_active: self.show_info,
            slideshow_active: self.slideshow_active,
        };
        let toast_text = self.active_toast().map(str::to_owned);
        let Some(surface) = self.surface.as_mut() else {
            return;
        };
        if self.render_rgba.is_none() || self.render_rgba_rotation != self.rotation {
            let Some(image) = self.image.as_ref() else {
                return;
            };

            let rgba = match self.rotation {
                90 => image.rotate90().to_rgba8(),
                180 => image.rotate180().to_rgba8(),
                270 => image.rotate270().to_rgba8(),
                _ => image.to_rgba8(),
            };

            self.render_rgba = Some(rgba);
            self.render_rgba_rotation = self.rotation;

            if self.verbose {
                debug_log("[DEBUG] render cache: rebuilt".to_string());
            }
        }

        let Some(rgba) = self.render_rgba.as_ref() else {
            return;
        };

        if self
            .crossfade
            .as_ref()
            .is_some_and(|crossfade| crossfade.is_finished(Instant::now()))
        {
            self.crossfade = None;
        }

        render_image(
            window,
            surface,
            rgba,
            self.zoom,
            self.fit_to_window,
            self.pan_x,
            self.pan_y,
            (self.zoom - self.target_zoom).abs() > 0.001,
            self.gif_frames.len() > 1,
            &mut self.surface_size,
            &mut self.render_scaled,
            &mut self.render_scaled_size,
            &mut self.render_scaled_filter,
            self.crossfade.as_mut(),
            show_info,
            info_lines,
            self.crop_active,
            self.crop_rect,
            &self.arrows,
            self.selected_arrow,
            &self.rects,
            self.selected_rect,
            toolbar_state,
            self.update_info.is_some(),
            self.update_hover,
            toast_text.as_deref(),
            self.verbose,
        );

        if self.picker_active {
            self.update_picker_sample();
        }
    }

    fn build_info_lines(&self) -> Vec<String> {
        let Some(path) = self.images.get(self.image_index) else {
            return Vec::new();
        };

        let mut lines = Vec::new();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Unknown");
        let format = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("?")
            .to_uppercase();
        let size = std::fs::metadata(path)
            .map(|metadata| {
                let bytes = metadata.len();
                if bytes < 1024 {
                    format!("{} B", bytes)
                } else if bytes < 1024 * 1024 {
                    format!("{:.1} KB", bytes as f64 / 1024.0)
                } else {
                    format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
                }
            })
            .unwrap_or_else(|_| "?".to_string());

        lines.push(format!("File: {name}"));
        lines.push(format!("Path: {}", path.display()));

        if let Some(image) = self.image.as_ref() {
            lines.push(format!(
                "Dimensions: {} x {}",
                image.width(),
                image.height()
            ));
        }

        lines.push(format!("Format: {format}"));
        lines.push(format!("Size: {size}"));
        lines.push(format!(
            "Position: {} / {}",
            self.image_index + 1,
            self.images.len()
        ));
        lines.push(format!("Zoom: {:.0}%", self.zoom_percent()));
        lines.push(format!("Rotation: {} deg", self.rotation));

        if self.gif_frames.len() > 1 {
            lines.push(format!("GIF frames: {}", self.gif_frames.len()));
            if let Some(delay) = self.gif_delays.get(self.gif_frame_index) {
                lines.push(format!("Frame delay: {} ms", delay.as_millis()));
            }
        }

        lines
    }

    fn render_gallery(&mut self) {
        let Some(window) = self.window else {
            return;
        };

        let size = window.inner_size();
        if size.width == 0 || size.height == 0 || self.images.is_empty() {
            return;
        }

        let scale = window.scale_factor();
        let columns = self.gallery_columns();
        let cell_width = (210.0 * scale) as u32;
        let cell_height = (170.0 * scale) as u32;
        let gap = (12.0 * scale) as u32;
        let margin = (16.0 * scale) as u32;
        let row_height = cell_height + gap;

        let first_row = (self.gallery_scroll / row_height as f64).floor() as usize;
        let last_row =
            ((self.gallery_scroll + size.height as f64) / row_height as f64).ceil() as usize;
        let first = (first_row * columns).min(self.images.len());
        let last = ((last_row + 1) * columns).min(self.images.len());

        let thumbnail_width = cell_width.saturating_sub(20 * scale as u32).max(1);
        let thumbnail_height = (cell_height as f64 * 0.72) as u32;
        let needs_redraw =
            self.ensure_gallery_thumbnails(first, last, thumbnail_width, thumbnail_height.max(1));
        let toast_text = self.active_toast().map(str::to_owned);

        let Some(surface) = self.surface.as_mut() else {
            return;
        };

        let current_size = (size.width, size.height);
        if self.surface_size != Some(current_size) {
            surface
                .resize(
                    NonZeroU32::new(size.width).unwrap(),
                    NonZeroU32::new(size.height).unwrap(),
                )
                .expect("failed to resize surface");
            self.surface_size = Some(current_size);
        }

        let mut buffer = surface.buffer_mut().expect("failed to get framebuffer");
        buffer.fill(0x181818);

        let scroll = self.gallery_scroll;
        for index in first..last {
            let row = index / columns;
            let column = index % columns;
            let x = margin + column as u32 * (cell_width + gap);
            let y = (margin as f64 + row as f64 * row_height as f64 - scroll).round() as i64;

            if y >= size.height as i64 || y + cell_height as i64 <= 0 {
                continue;
            }

            let selected = index == self.image_index;
            let border = if selected { 0x4a90e2 } else { 0x303030 };
            draw_rect(
                &mut buffer,
                size.width,
                size.height,
                x as i64,
                y,
                cell_width,
                cell_height,
                border,
            );

            let inner_x = x as i64 + (6.0 * scale) as i64;
            let inner_y = y + (6.0 * scale) as i64;
            let inner_width = cell_width.saturating_sub((12.0 * scale) as u32);
            let inner_height = (cell_height as f64 * 0.72) as u32;

            draw_rect(
                &mut buffer,
                size.width,
                size.height,
                inner_x,
                inner_y,
                inner_width,
                inner_height,
                0x101010,
            );

            if let Some(image) = self.gallery_thumbnails.get(&self.images[index]) {
                let image_width = image.width();
                let image_height = image.height();
                let image_x = inner_x + ((inner_width.saturating_sub(image_width)) / 2) as i64;
                let image_y = inner_y + ((inner_height.saturating_sub(image_height)) / 2) as i64;

                draw_rgba(
                    &mut buffer,
                    size.width,
                    size.height,
                    image,
                    image_x,
                    image_y,
                );
            }
        }

        if self.update_info.is_some() {
            draw_update_button(
                &mut buffer,
                size.width,
                size.height,
                scale,
                self.update_hover,
            );
        }

        draw_toast(
            &mut buffer,
            size.width,
            size.height,
            scale,
            toast_text.as_deref(),
            false,
            false,
        );

        buffer.present().expect("failed to present framebuffer");

        if needs_redraw {
            window.request_redraw();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_rect(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    x: i64,
    y: i64,
    rect_width: u32,
    rect_height: u32,
    color: u32,
) {
    if rect_width == 0 || rect_height == 0 {
        return;
    }
    let x0 = x.clamp(0, width as i64) as u32;
    let y0 = y.clamp(0, height as i64) as u32;
    let x1 = (x + rect_width as i64).clamp(0, width as i64) as u32;
    let y1 = (y + rect_height as i64).clamp(0, height as i64) as u32;
    if x0 >= x1 || y0 >= y1 {
        return;
    }

    for py in y0..y1 {
        let start = (py * width + x0) as usize;
        let end = (py * width + x1) as usize;
        buffer[start..end].fill(color);
    }
}

/// Background Chrome paints behind a loaded image; transparent pixels show this.
const IMAGE_BACKGROUND: u32 = 0xe6e6e6;

fn blend_over(dest: u32, rgba: &[u8]) -> u32 {
    let alpha = rgba[3] as u32;
    if alpha == 0 {
        return dest;
    }
    let r = rgba[0] as u32;
    let g = rgba[1] as u32;
    let b = rgba[2] as u32;
    if alpha == 255 {
        return (r << 16) | (g << 8) | b;
    }

    let inv = 255 - alpha;
    let old_r = (dest >> 16) & 0xff;
    let old_g = (dest >> 8) & 0xff;
    let old_b = dest & 0xff;
    let out_r = (r * alpha + old_r * inv + 127) / 255;
    let out_g = (g * alpha + old_g * inv + 127) / 255;
    let out_b = (b * alpha + old_b * inv + 127) / 255;
    (out_r << 16) | (out_g << 8) | out_b
}

/// `image::resize` assumes premultiplied alpha, while decoded RGBA is straight.
fn resize_rgba(
    image: &RgbaImage,
    width: u32,
    height: u32,
    filter: image::imageops::FilterType,
) -> RgbaImage {
    if image.width() == width && image.height() == height {
        return image.clone();
    }
    if image.pixels().all(|pixel| pixel.0[3] == 255) {
        return image::imageops::resize(image, width, height, filter);
    }

    let mut premultiplied = image.clone();
    for pixel in premultiplied.pixels_mut() {
        let alpha = pixel.0[3] as u32;
        if alpha == 0 {
            pixel.0[..3].fill(0);
        } else if alpha != 255 {
            for channel in &mut pixel.0[..3] {
                *channel = ((*channel as u32 * alpha + 127) / 255) as u8;
            }
        }
    }

    let mut resized = image::imageops::resize(&premultiplied, width, height, filter);
    for pixel in resized.pixels_mut() {
        let alpha = pixel.0[3] as u32;
        if alpha == 0 {
            pixel.0[..3].fill(0);
        } else if alpha != 255 {
            for channel in &mut pixel.0[..3] {
                *channel = ((*channel as u32 * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }
    resized
}

fn draw_rgba(buffer: &mut [u32], width: u32, height: u32, image: &RgbaImage, x: i64, y: i64) {
    let image_width = image.width();
    let image_height = image.height();
    let raw = image.as_raw();

    for sy in 0..image_height {
        let dy = y + sy as i64;
        if dy < 0 || dy >= height as i64 {
            continue;
        }

        for sx in 0..image_width {
            let dx = x + sx as i64;
            if dx < 0 || dx >= width as i64 {
                continue;
            }

            let src = ((sy * image_width + sx) * 4) as usize;
            let pixel = &raw[src..src + 4];
            if pixel[3] == 0 {
                continue;
            }

            let index = (dy as u32 * width + dx as u32) as usize;
            buffer[index] = blend_over(buffer[index], pixel);
        }
    }
}

fn clipped_rect(
    offset_x: i64,
    offset_y: i64,
    rect_width: u32,
    rect_height: u32,
    width: u32,
    height: u32,
) -> (i64, i64, i64, i64) {
    let x0 = offset_x.clamp(0, width as i64);
    let y0 = offset_y.clamp(0, height as i64);
    let x1 = (offset_x + rect_width as i64).clamp(0, width as i64);
    let y1 = (offset_y + rect_height as i64).clamp(0, height as i64);
    (x0, y0, x1, y1)
}

/// Blends two fully composited frames using a 0..=256 fixed-point weight.
fn blend_frames(from: u32, to: u32, weight: u32) -> u32 {
    if weight == 0 {
        return from;
    }
    if weight >= 256 {
        return to;
    }
    let inverse = 256 - weight;
    let r = ((((from >> 16) & 0xff) * inverse + ((to >> 16) & 0xff) * weight + 128) >> 8) & 0xff;
    let g = ((((from >> 8) & 0xff) * inverse + ((to >> 8) & 0xff) * weight + 128) >> 8) & 0xff;
    let b = (((from & 0xff) * inverse + (to & 0xff) * weight + 128) >> 8) & 0xff;
    (r << 16) | (g << 8) | b
}

/// Draws the previous and current images as two complete frames (each over the
/// dark canvas with its own fit transform) blended by `progress`.
#[allow(clippy::too_many_arguments)]
fn draw_crossfade_frame(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    scale_factor: f64,
    current: &RgbaImage,
    current_dst_w: u32,
    current_dst_h: u32,
    current_offset_x: i64,
    current_offset_y: i64,
    current_filter: image::imageops::FilterType,
    crossfade: &mut Crossfade,
    progress: f64,
    render_scaled: &mut Option<RgbaImage>,
    render_scaled_size: &mut Option<(u32, u32)>,
    render_scaled_filter: &mut Option<image::imageops::FilterType>,
    verbose: bool,
) {
    let resize_start = Instant::now();
    let current_cache_key = (current_dst_w, current_dst_h);
    let current_cache_valid = *render_scaled_size == Some(current_cache_key)
        && *render_scaled_filter == Some(current_filter)
        && render_scaled.is_some();
    if !current_cache_valid {
        *render_scaled = Some(resize_rgba(current, current_dst_w, current_dst_h, current_filter));
        *render_scaled_size = Some(current_cache_key);
        *render_scaled_filter = Some(current_filter);
    }
    let resize_time = resize_start.elapsed();

    let prev_w = crossfade.prev_rgba.width();
    let prev_h = crossfade.prev_rgba.height();
    let prev_scale = if prev_w == 0 || prev_h == 0 {
        0.0
    } else if crossfade.fit_to_window {
        fit_scale(prev_w, prev_h, width, height)
    } else {
        crossfade.zoom
    };
    let prev_dst_w = (prev_w as f64 * prev_scale).round() as u32;
    let prev_dst_h = (prev_h as f64 * prev_scale).round() as u32;
    let prev_filter = if crossfade.is_gif {
        image::imageops::FilterType::Nearest
    } else if prev_scale < 1.0 {
        image::imageops::FilterType::Lanczos3
    } else {
        image::imageops::FilterType::CatmullRom
    };

    if prev_dst_w > 0 && prev_dst_h > 0 {
        let prev_cache_key = (prev_dst_w, prev_dst_h);
        let prev_cache_valid = crossfade.prev_scaled_size == Some(prev_cache_key)
            && crossfade.prev_scaled_filter == Some(prev_filter)
            && crossfade.prev_scaled.is_some();
        if !prev_cache_valid {
            crossfade.prev_scaled = Some(resize_rgba(
                &crossfade.prev_rgba,
                prev_dst_w,
                prev_dst_h,
                prev_filter,
            ));
            crossfade.prev_scaled_size = Some(prev_cache_key);
            crossfade.prev_scaled_filter = Some(prev_filter);
        }
    }

    let prev_offset_x =
        ((width as f64 - prev_dst_w as f64) / 2.0 + crossfade.pan_x * scale_factor).round() as i64;
    let prev_offset_y =
        ((height as f64 - prev_dst_h as f64) / 2.0 + crossfade.pan_y * scale_factor).round() as i64;

    let prev_clip = clipped_rect(
        prev_offset_x,
        prev_offset_y,
        prev_dst_w,
        prev_dst_h,
        width,
        height,
    );
    let current_clip = clipped_rect(
        current_offset_x,
        current_offset_y,
        current_dst_w,
        current_dst_h,
        width,
        height,
    );
    let prev_active = prev_dst_w > 0
        && prev_dst_h > 0
        && prev_clip.0 < prev_clip.2
        && prev_clip.1 < prev_clip.3;
    let current_active = current_clip.0 < current_clip.2 && current_clip.1 < current_clip.3;

    if !prev_active && !current_active {
        return;
    }

    let mut union_x0 = width as i64;
    let mut union_y0 = height as i64;
    let mut union_x1 = 0i64;
    let mut union_y1 = 0i64;
    if prev_active {
        union_x0 = union_x0.min(prev_clip.0);
        union_y0 = union_y0.min(prev_clip.1);
        union_x1 = union_x1.max(prev_clip.2);
        union_y1 = union_y1.max(prev_clip.3);
    }
    if current_active {
        union_x0 = union_x0.min(current_clip.0);
        union_y0 = union_y0.min(current_clip.1);
        union_x1 = union_x1.max(current_clip.2);
        union_y1 = union_y1.max(current_clip.3);
    }
    if union_x0 >= union_x1 || union_y0 >= union_y1 {
        return;
    }

    let new_layer = render_scaled.as_ref().unwrap();
    let new_raw = new_layer.as_raw();
    let new_layer_width = new_layer.width() as usize;
    let prev_layer = crossfade.prev_scaled.as_ref();
    let prev_raw: &[u8] = prev_layer.map_or(&[], |layer| layer.as_raw().as_slice());
    let prev_layer_width = prev_layer.map(RgbaImage::width).unwrap_or(0) as usize;

    let weight = (progress.clamp(0.0, 1.0) * 256.0).round().clamp(0.0, 256.0) as u32;
    let canvas = 0x202020u32;

    for py in union_y0..union_y1 {
        let prev_row = if prev_active && py >= prev_clip.1 && py < prev_clip.3 {
            Some((py - prev_offset_y) as usize * prev_layer_width)
        } else {
            None
        };
        let current_row = if current_active && py >= current_clip.1 && py < current_clip.3 {
            Some((py - current_offset_y) as usize * new_layer_width)
        } else {
            None
        };
        let dest_row = py as usize * width as usize;

        match (prev_row, current_row) {
            (None, None) => {}
            (Some(prev_row), None) => {
                for px in prev_clip.0..prev_clip.2 {
                    let sx = (px - prev_offset_x) as usize;
                    let index = (prev_row + sx) * 4;
                    let from = blend_over(IMAGE_BACKGROUND, &prev_raw[index..index + 4]);
                    buffer[dest_row + px as usize] = blend_frames(from, canvas, weight);
                }
            }
            (None, Some(current_row)) => {
                for px in current_clip.0..current_clip.2 {
                    let sx = (px - current_offset_x) as usize;
                    let index = (current_row + sx) * 4;
                    let to = blend_over(IMAGE_BACKGROUND, &new_raw[index..index + 4]);
                    buffer[dest_row + px as usize] = blend_frames(canvas, to, weight);
                }
            }
            (Some(prev_row), Some(current_row)) => {
                for px in union_x0..union_x1 {
                    let from = if px >= prev_clip.0 && px < prev_clip.2 {
                        let sx = (px - prev_offset_x) as usize;
                        let index = (prev_row + sx) * 4;
                        blend_over(IMAGE_BACKGROUND, &prev_raw[index..index + 4])
                    } else {
                        canvas
                    };
                    let to = if px >= current_clip.0 && px < current_clip.2 {
                        let sx = (px - current_offset_x) as usize;
                        let index = (current_row + sx) * 4;
                        blend_over(IMAGE_BACKGROUND, &new_raw[index..index + 4])
                    } else {
                        canvas
                    };
                    buffer[dest_row + px as usize] = blend_frames(from, to, weight);
                }
            }
        }
    }

    if verbose {
        debug_log(format!(
            "[DEBUG] render: crossfade t={:.2}, prev={}x{}, current_cache={}, resize={}ms",
            progress,
            prev_dst_w,
            prev_dst_h,
            if current_cache_valid {
                "hit"
            } else {
                "rebuilt"
            },
            resize_time.as_millis()
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn render_image(
    window: &Window,
    surface: &mut Surface<&Window, &Window>,
    image: &RgbaImage,
    zoom: f64,
    fit_to_window: bool,
    pan_x: f64,
    pan_y: f64,
    zoom_animating: bool,
    is_gif: bool,
    surface_size: &mut Option<(u32, u32)>,
    render_scaled: &mut Option<RgbaImage>,
    render_scaled_size: &mut Option<(u32, u32)>,
    render_scaled_filter: &mut Option<image::imageops::FilterType>,
    mut crossfade: Option<&mut Crossfade>,
    show_info: bool,
    info_lines: Vec<String>,
    crop_active: bool,
    crop_rect: Option<(u32, u32, u32, u32)>,
    arrows: &[crate::crop::Arrow],
    selected_arrow: Option<usize>,
    rects: &[crate::crop::Rect],
    selected_rect: Option<usize>,
    toolbar_state: ToolbarState,
    update_available: bool,
    update_hovered: bool,
    toast_text: Option<&str>,
    verbose: bool,
) {
    let render_start = Instant::now();
    let size = window.inner_size();
    let scale_factor = window.scale_factor();
    if size.width == 0 || size.height == 0 {
        return;
    }

    let current_size = (size.width, size.height);
    if *surface_size != Some(current_size) {
        surface
            .resize(
                NonZeroU32::new(size.width).unwrap(),
                NonZeroU32::new(size.height).unwrap(),
            )
            .expect("failed to resize surface");
        *surface_size = Some(current_size);

        if verbose {
            debug_log(format!(
                "[DEBUG] surface resized: {}x{}",
                size.width, size.height
            ));
        }
    }

    let mut buffer = surface.buffer_mut().expect("failed to get framebuffer");

    for pixel in buffer.iter_mut() {
        *pixel = 0x202020;
    }

    let rgba = image;
    let src_w = rgba.width();
    let src_h = rgba.height();

    // In fit mode, show images at native size (1 image pixel = 1 screen
    // pixel) when they fit and downscale large images only when necessary:
    // never upscale automatically. Outside fit mode, `zoom` is an explicit
    // scale relative to the image's native resolution.
    let scale = if fit_to_window {
        fit_scale(src_w, src_h, size.width, size.height)
    } else {
        zoom
    };

    let dst_w = (src_w as f64 * scale).round() as u32;
    let dst_h = (src_h as f64 * scale).round() as u32;
    if dst_w == 0 || dst_h == 0 {
        return;
    }

    let filter = if is_gif {
        image::imageops::FilterType::Nearest
    } else if scale < 1.0 {
        image::imageops::FilterType::Lanczos3
    } else {
        image::imageops::FilterType::CatmullRom
    };

    let offset_x = ((size.width as f64 - dst_w as f64) / 2.0 + pan_x * scale_factor).round() as i64;
    let offset_y =
        ((size.height as f64 - dst_h as f64) / 2.0 + pan_y * scale_factor).round() as i64;

    let now = Instant::now();
    let crossfade_progress = crossfade
        .as_deref()
        .filter(|_| !zoom_animating)
        .map(|crossfade| crossfade.eased_progress(now))
        .filter(|progress| *progress < 1.0);

    if verbose {
        debug_log(format!(
            "[DEBUG] render: {}x{} -> {}x{}, dpi={:.2}, zoom={:.2}, filter={:?}, offset=({}, {}), crossfade={}",
            src_w, src_h, dst_w, dst_h, scale_factor, zoom, filter, offset_x, offset_y,
            crossfade_progress.is_some()
        ));
    }

    let resize_start = Instant::now();
    let copy_start = Instant::now();

    if let (Some(progress), Some(crossfade)) = (crossfade_progress, crossfade.as_deref_mut()) {
        draw_crossfade_frame(
            &mut buffer,
            size.width,
            size.height,
            scale_factor,
            image,
            dst_w,
            dst_h,
            offset_x,
            offset_y,
            filter,
            crossfade,
            progress,
            render_scaled,
            render_scaled_size,
            render_scaled_filter,
            verbose,
        );
    } else {
        // Transparent pixels composite over the same light backdrop Chrome uses
        // for a loaded image, instead of leaking hidden RGB values.
        draw_rect(
            &mut buffer,
            size.width,
            size.height,
            offset_x,
            offset_y,
            dst_w,
            dst_h,
            IMAGE_BACKGROUND,
        );

        if zoom_animating {
            // During smooth zoom, avoid allocating/resizing the entire image.
            // Sample only the pixels visible in the framebuffer.
            let raw = image.as_raw();

            let start_x = (-offset_x).max(0) as u32;
            let start_y = (-offset_y).max(0) as u32;
            let end_x = dst_w.min((size.width as i64 - offset_x).max(0) as u32);
            let end_y = dst_h.min((size.height as i64 - offset_y).max(0) as u32);

            for y in start_y..end_y {
                let dest_y = offset_y + y as i64;
                let src_y = ((y as f64) / scale).floor() as u32;
                if src_y >= src_h {
                    continue;
                }

                for x in start_x..end_x {
                    let dest_x = offset_x + x as i64;
                    let src_x = ((x as f64) / scale).floor() as u32;
                    if src_x >= src_w {
                        continue;
                    }

                    let src_index = ((src_y * src_w + src_x) * 4) as usize;
                    let pixel = &raw[src_index..src_index + 4];

                    let index = (dest_y as u32 * size.width + dest_x as u32) as usize;
                    buffer[index] = blend_over(buffer[index], pixel);
                }
            }

            let resize_time = resize_start.elapsed();
            let copy_time = copy_start.elapsed();

            if verbose {
                debug_log(format!(
                    "[DEBUG] render: direct zoom sampling, resize={}ms, copy={}ms",
                    resize_time.as_millis(),
                    copy_time.as_millis()
                ));
            }
        } else {
            let cache_key = (dst_w, dst_h);
            let cache_valid = *render_scaled_size == Some(cache_key)
                && *render_scaled_filter == Some(filter)
                && render_scaled.is_some();

            if !cache_valid {
                *render_scaled = Some(resize_rgba(image, dst_w, dst_h, filter));
                *render_scaled_size = Some(cache_key);
                *render_scaled_filter = Some(filter);
            }

            let resize_time = resize_start.elapsed();
            let resized = render_scaled.as_ref().unwrap();
            let resized_width = resized.width() as usize;
            let resized_raw = resized.as_raw();

            let x_start = (-offset_x).max(0).min(dst_w as i64) as u32;
            let x_end = dst_w.min((size.width as i64 - offset_x).max(0) as u32);

            if x_start < x_end {
                let dest_x_start = offset_x + x_start as i64;
                let copy_width = (x_end - x_start) as usize;

                for y in 0..dst_h {
                    let dest_y = offset_y + y as i64;
                    if dest_y < 0 || dest_y >= size.height as i64 {
                        continue;
                    }

                    let row_start = (y as usize * resized_width + x_start as usize) * 4;
                    let row_end = row_start + copy_width * 4;
                    let dest_start = (dest_y as u32 * size.width + dest_x_start as u32) as usize;
                    let dest_end = dest_start + copy_width;

                    for (pixel, rgba) in buffer[dest_start..dest_end]
                        .iter_mut()
                        .zip(resized_raw[row_start..row_end].as_chunks::<4>().0)
                    {
                        *pixel = blend_over(*pixel, rgba);
                    }
                }
            }

            let copy_time = copy_start.elapsed();

            if verbose {
                debug_log(format!(
                    "[DEBUG] render: resize {} (cached={}), resize={}ms, copy={}ms",
                    if cache_valid {
                        "cache hit"
                    } else {
                        "cache rebuilt"
                    },
                    cache_valid,
                    resize_time.as_millis(),
                    copy_time.as_millis()
                ));
            }
        }
    }

    if !arrows.is_empty() {
        draw_arrows_overlay(
            &mut buffer,
            size.width,
            size.height,
            scale_factor,
            offset_x,
            offset_y,
            scale,
            dst_w,
            dst_h,
            arrows,
            selected_arrow,
        );
    }

    if !rects.is_empty() {
        draw_rects_overlay(
            &mut buffer,
            size.width,
            size.height,
            scale_factor,
            offset_x,
            offset_y,
            scale,
            dst_w,
            dst_h,
            rects,
            selected_rect,
        );
    }

    if crop_active && let Some((x, y, w, h)) = crop_rect {
        let cx = offset_x + (x as f64 * scale).round() as i64;
        let cy = offset_y + (y as f64 * scale).round() as i64;
        let cw = (w as f64 * scale).round() as i64;
        let ch = (h as f64 * scale).round() as i64;
        draw_crop_overlay(
            &mut buffer,
            size.width,
            size.height,
            scale_factor,
            cx,
            cy,
            cw,
            ch,
        );
    }

    if show_info {
        draw_info_overlay(
            &mut buffer,
            size.width,
            size.height,
            scale_factor,
            &info_lines,
        );
    }

    draw_toolbar(
        &mut buffer,
        size.width,
        size.height,
        scale_factor,
        toolbar_state,
    );
    if update_available {
        draw_update_button(
            &mut buffer,
            size.width,
            size.height,
            scale_factor,
            update_hovered,
        );
    }
    draw_toast(
        &mut buffer,
        size.width,
        size.height,
        scale_factor,
        toast_text,
        true,
        toolbar_state.arrow_active,
    );

    let present_start = Instant::now();
    buffer.present().expect("failed to present framebuffer");
    let present_time = present_start.elapsed();

    if verbose {
        debug_log(format!(
            "[DEBUG] render_time: {}ms, present={}ms",
            render_start.elapsed().as_millis(),
            present_time.as_millis()
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_arrows_overlay(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    scale_factor: f64,
    offset_x: i64,
    offset_y: i64,
    scale: f64,
    dst_w: u32,
    dst_h: u32,
    arrows: &[crate::crop::Arrow],
    selected: Option<usize>,
) {
    if width == 0 || height == 0 || !scale.is_finite() || scale <= 0.0 {
        return;
    }
    let clip_x0 = offset_x.max(0);
    let clip_y0 = offset_y.max(0);
    let clip_x1 = (offset_x + dst_w as i64).min(width as i64);
    let clip_y1 = (offset_y + dst_h as i64).min(height as i64);
    let color = crate::crop::ARROW_COLOR;

    for arrow in arrows {
        let screen_arrow = crate::crop::Arrow {
            start: (
                offset_x as f64 + arrow.start.0 * scale,
                offset_y as f64 + arrow.start.1 * scale,
            ),
            end: (
                offset_x as f64 + arrow.end.0 * scale,
                offset_y as f64 + arrow.end.1 * scale,
            ),
            head_length: arrow.head_length * scale,
            head_angle: arrow.head_angle,
        };
        let thickness = (crate::crop::arrow_thickness(arrow) * scale).max(1.0);
        crate::crop::rasterize_arrow(&screen_arrow, thickness, width, height, |x, y, cov| {
            if cov <= 0.0 || x < clip_x0 || x >= clip_x1 || y < clip_y0 || y >= clip_y1 {
                return;
            }
            let index = (y as u32 * width + x as u32) as usize;
            let old = buffer[index];
            let old_r = ((old >> 16) & 0xff) as f32;
            let old_g = ((old >> 8) & 0xff) as f32;
            let old_b = (old & 0xff) as f32;
            let inv = 1.0 - cov;
            let r = (color[0] as f32 * cov + old_r * inv)
                .round()
                .clamp(0.0, 255.0) as u32;
            let g = (color[1] as f32 * cov + old_g * inv)
                .round()
                .clamp(0.0, 255.0) as u32;
            let b = (color[2] as f32 * cov + old_b * inv)
                .round()
                .clamp(0.0, 255.0) as u32;
            buffer[index] = (r << 16) | (g << 8) | b;
        });
    }

    let Some(arrow) = selected.and_then(|index| arrows.get(index)) else {
        return;
    };
    let handle = (8.0 * scale_factor).round().clamp(6.0, 16.0) as i64;
    let half = handle / 2;
    let points = [
        (
            offset_x + (arrow.start.0 * scale).round() as i64,
            offset_y + (arrow.start.1 * scale).round() as i64,
        ),
        (
            offset_x + (arrow.end.0 * scale).round() as i64,
            offset_y + (arrow.end.1 * scale).round() as i64,
        ),
    ];
    for (hx, hy) in points {
        draw_rect(
            buffer,
            width,
            height,
            hx - half,
            hy - half,
            handle as u32,
            handle as u32,
            0x4a90e2,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_rects_overlay(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    scale_factor: f64,
    offset_x: i64,
    offset_y: i64,
    scale: f64,
    dst_w: u32,
    dst_h: u32,
    rects: &[crate::crop::Rect],
    selected: Option<usize>,
) {
    if width == 0 || height == 0 || !scale.is_finite() || scale <= 0.0 {
        return;
    }
    let clip_x0 = offset_x.max(0);
    let clip_y0 = offset_y.max(0);
    let clip_x1 = (offset_x + dst_w as i64).min(width as i64);
    let clip_y1 = (offset_y + dst_h as i64).min(height as i64);
    let color = crate::crop::RECT_COLOR;

    for rect in rects {
        let screen_rect = crate::crop::Rect {
            x: offset_x as f64 + rect.x * scale,
            y: offset_y as f64 + rect.y * scale,
            width: rect.width * scale,
            height: rect.height * scale,
            thickness: rect.thickness * scale,
        };
        let thickness = (crate::crop::rect_thickness(rect) * scale).max(1.0);
        crate::crop::rasterize_rect(&screen_rect, thickness, width, height, |x, y, cov| {
            if cov <= 0.0 || x < clip_x0 || x >= clip_x1 || y < clip_y0 || y >= clip_y1 {
                return;
            }
            let index = (y as u32 * width + x as u32) as usize;
            blend_overlay_shape_pixel(buffer, index, color, cov);
        });
    }

    let Some(rect) = selected.and_then(|index| rects.get(index)) else {
        return;
    };
    let handle = (8.0 * scale_factor).round().clamp(6.0, 16.0) as i64;
    let half = handle / 2;
    let left = offset_x + (rect.x * scale).round() as i64;
    let right = offset_x + ((rect.x + rect.width) * scale).round() as i64;
    let top = offset_y + (rect.y * scale).round() as i64;
    let bottom = offset_y + ((rect.y + rect.height) * scale).round() as i64;
    let center_x = (left + right) / 2;
    let center_y = (top + bottom) / 2;
    let handles = [
        (left, top),
        (right, top),
        (left, bottom),
        (right, bottom),
        (center_x, top),
        (center_x, bottom),
        (left, center_y),
        (right, center_y),
    ];
    for (hx, hy) in handles {
        draw_rect(
            buffer,
            width,
            height,
            hx - half,
            hy - half,
            handle as u32,
            handle as u32,
            0x4a90e2,
        );
    }
}

fn blend_overlay_shape_pixel(buffer: &mut [u32], index: usize, color: [u8; 3], cov: f32) {
    let cov = cov.clamp(0.0, 1.0);
    if cov <= 0.0 {
        return;
    }
    let old = buffer[index];
    let old_r = ((old >> 16) & 0xff) as f32;
    let old_g = ((old >> 8) & 0xff) as f32;
    let old_b = (old & 0xff) as f32;
    let inv = 1.0 - cov;
    let r = (color[0] as f32 * cov + old_r * inv)
        .round()
        .clamp(0.0, 255.0) as u32;
    let g = (color[1] as f32 * cov + old_g * inv)
        .round()
        .clamp(0.0, 255.0) as u32;
    let b = (color[2] as f32 * cov + old_b * inv)
        .round()
        .clamp(0.0, 255.0) as u32;
    buffer[index] = (r << 16) | (g << 8) | b;
}

#[allow(clippy::too_many_arguments)]
fn draw_crop_overlay(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    scale_factor: f64,
    x: i64,
    y: i64,
    w: i64,
    h: i64,
) {
    if w <= 0 || h <= 0 {
        return;
    }

    let x0 = x.max(0).min(width as i64);
    let x1 = (x + w).max(0).min(width as i64);
    let y0 = y.max(0).min(height as i64);
    let y1 = (y + h).max(0).min(height as i64);

    // Keep the crop area untouched, darken everything outside it.
    for py in 0..height as i64 {
        let row_start = (py as u32 * width) as usize;
        let row = &mut buffer[row_start..row_start + width as usize];
        if py >= y0 && py < y1 && x0 < x1 {
            dim_pixels(&mut row[..x0 as usize]);
            dim_pixels(&mut row[x1 as usize..]);
        } else {
            dim_pixels(row);
        }
    }

    let border = (2.0 * scale_factor).round().max(2.0) as i64;
    let border_rects = [
        (x, y, w, border),
        (x, y + h - border, w, border),
        (x, y, border, h),
        (x + w - border, y, border, h),
    ];
    for (rx, ry, rw, rh) in border_rects {
        if rw > 0 && rh > 0 {
            draw_rect(
                buffer, width, height, rx, ry, rw as u32, rh as u32, 0xf0f0f0,
            );
        }
    }

    let handle = (8.0 * scale_factor).round().clamp(6.0, 16.0) as i64;
    let half = handle / 2;
    let handles = [
        (x, y),
        (x + w, y),
        (x, y + h),
        (x + w, y + h),
        (x + w / 2, y),
        (x + w / 2, y + h),
        (x, y + h / 2),
        (x + w, y + h / 2),
    ];
    for (hx, hy) in handles {
        draw_rect(
            buffer,
            width,
            height,
            hx - half,
            hy - half,
            handle as u32,
            handle as u32,
            0x4a90e2,
        );
    }
}

fn dim_pixels(pixels: &mut [u32]) {
    for pixel in pixels {
        let r = (((*pixel >> 16) & 0xff) * 45) / 100;
        let g = (((*pixel >> 8) & 0xff) * 45) / 100;
        let b = ((*pixel & 0xff) * 45) / 100;
        *pixel = (r << 16) | (g << 8) | b;
    }
}

fn draw_info_overlay(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    scale_factor: f64,
    info_lines: &[String],
) {
    if info_lines.is_empty() || width < 100 || height < 100 {
        return;
    }
    let Some(font) = INFO_FONT.as_ref() else {
        return;
    };

    let ui_scale = scale_factor.clamp(1.0, 2.0);
    let font_size = (13.0 * ui_scale) as f32;
    let scale = PxScale::from(font_size);
    let scaled = font.as_scaled(scale);
    let padding = (14.0 * ui_scale).round() as u32;
    let line_height = scaled.height().ceil() as u32 + (3.0 * ui_scale).round() as u32;
    let accent_height = (2.0 * ui_scale).round().max(2.0) as u32;
    let max_text_width = width.saturating_sub(32 + 2 * padding) as f32;

    let lines: Vec<String> = info_lines
        .iter()
        .map(|line| fit_text(&scaled, line, max_text_width))
        .collect();
    let text_width = lines
        .iter()
        .map(|line| text_width(&scaled, line))
        .fold(0.0_f32, f32::max);

    let panel_width = ((text_width.ceil() as u32) + padding * 2).min(width.saturating_sub(32));
    let panel_height =
        ((lines.len() as u32 * line_height) + padding * 2).min(height.saturating_sub(32));

    let panel_x = ((width - panel_width) / 2) as i64;
    let panel_y = ((height - panel_height) / 2) as i64;

    draw_rect(
        buffer,
        width,
        height,
        panel_x,
        panel_y,
        panel_width,
        panel_height,
        0x181818,
    );
    draw_rect(
        buffer,
        width,
        height,
        panel_x,
        panel_y,
        panel_width,
        accent_height,
        0x4a90e2,
    );

    let text_x = panel_x + padding as i64;
    let mut baseline = panel_y + padding as i64 + scaled.ascent().ceil() as i64;

    let panel_bottom = panel_y + panel_height as i64;
    for line in &lines {
        if baseline >= panel_bottom {
            break;
        }
        draw_text(buffer, width, height, text_x, baseline, line, font, scale);
        baseline += line_height as i64;
    }
}

fn draw_toolbar(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    scale_factor: f64,
    state: ToolbarState,
) {
    let Some(layout) = toolbar::layout(width, height, scale_factor) else {
        return;
    };
    let Some(font) = INFO_FONT.as_ref() else {
        return;
    };

    let ui_scale = scale_factor.clamp(1.0, 2.0);
    let scale = PxScale::from((10.0 * ui_scale) as f32);
    let scaled = font.as_scaled(scale);
    let (panel_x, panel_y, panel_width, panel_height) = layout.panel;

    draw_rect(
        buffer,
        width,
        height,
        panel_x,
        panel_y,
        panel_width,
        panel_height,
        0x181818,
    );

    for button in layout.buttons {
        let (x, y, button_width, button_height) = button.rect;
        let active = state.is_active(button.action);
        let hovered = state.hovered == Some(button.action);
        let background = if active {
            0x4a90e2
        } else if hovered {
            0x3c3c3c
        } else {
            0x242424
        };

        draw_rect(
            buffer,
            width,
            height,
            x,
            y,
            button_width,
            button_height,
            background,
        );

        let icon_color = 0xe8e8e8;
        let (label, paused) = if button.action == ToolbarAction::Slideshow {
            if state.slideshow_active {
                ("Stop", true)
            } else {
                ("Show", false)
            }
        } else {
            (button.label, false)
        };

        draw_toolbar_icon(
            buffer,
            width,
            height,
            button.action,
            paused,
            x,
            y,
            button_width,
            ui_scale,
            icon_color,
        );

        let label_width = text_width(&scaled, label);
        let text_x = x as f32 + (button_width as f32 - label_width) / 2.0;
        let baseline = y as f32 + (22.0 * ui_scale) as f32 + scaled.ascent();
        draw_text(
            buffer,
            width,
            height,
            text_x.round() as i64,
            baseline.round() as i64,
            label,
            font,
            scale,
        );
    }

    if state.arrow_active {
        draw_sub_toolbar(buffer, width, height, scale_factor, state);
    }
}

fn draw_sub_toolbar(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    scale_factor: f64,
    state: ToolbarState,
) {
    let Some(layout) = toolbar::sub_layout(width, height, scale_factor) else {
        return;
    };
    let Some(font) = INFO_FONT.as_ref() else {
        return;
    };

    let ui_scale = scale_factor.clamp(1.0, 2.0);
    let scale = PxScale::from((10.0 * ui_scale) as f32);
    let scaled = font.as_scaled(scale);
    let (panel_x, panel_y, panel_width, panel_height) = layout.panel;

    draw_rect(
        buffer,
        width,
        height,
        panel_x,
        panel_y,
        panel_width,
        panel_height,
        0x181818,
    );

    for button in layout.buttons {
        let (x, y, button_width, button_height) = button.rect;
        let active = state.is_draw_tool_active(button.tool);
        let hovered = state.sub_hovered == Some(button.tool);
        let background = if active {
            0x4a90e2
        } else if hovered {
            0x3c3c3c
        } else {
            0x242424
        };
        draw_rect(
            buffer,
            width,
            height,
            x,
            y,
            button_width,
            button_height,
            background,
        );

        draw_sub_toolbar_icon(
            buffer,
            width,
            height,
            button.tool,
            x,
            y,
            button_width,
            ui_scale,
            0xe8e8e8,
        );

        let label_width = text_width(&scaled, button.label);
        let text_x = x as f32 + (button_width as f32 - label_width) / 2.0;
        let baseline = y as f32 + (22.0 * ui_scale) as f32 + scaled.ascent();
        draw_text(
            buffer,
            width,
            height,
            text_x.round() as i64,
            baseline.round() as i64,
            button.label,
            font,
            scale,
        );
    }
}

/// One icon is a set of stroked paths and filled dots in a 16x16 design grid
/// with the origin at the top-left corner.
enum IconShape {
    Path(Vec<(f32, f32)>, bool),
    Dot { x: f32, y: f32, r: f32 },
    Triangle([(f32, f32); 3]),
}

fn draw_toolbar_icon(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    action: crate::toolbar::ToolbarAction,
    paused: bool,
    button_x: i64,
    button_y: i64,
    button_width: u32,
    scale: f64,
    color: u32,
) {
    const ICON_SIZE: f32 = 16.0;

    let scale = scale as f32;
    let origin_x = button_x as f32 + (button_width as f32 - ICON_SIZE * scale) / 2.0;
    let origin_y = button_y as f32 + 2.0 * scale;
    let shapes = toolbar_icon(action, paused);
    draw_icon_shapes(
        buffer, width, height, &shapes, origin_x, origin_y, scale, color,
    );
}

fn draw_sub_toolbar_icon(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    tool: crate::toolbar::DrawTool,
    button_x: i64,
    button_y: i64,
    button_width: u32,
    scale: f64,
    color: u32,
) {
    const ICON_SIZE: f32 = 16.0;

    let scale = scale as f32;
    let origin_x = button_x as f32 + (button_width as f32 - ICON_SIZE * scale) / 2.0;
    let origin_y = button_y as f32 + 2.0 * scale;
    let shapes = draw_tool_icon(tool);
    draw_icon_shapes(
        buffer, width, height, &shapes, origin_x, origin_y, scale, color,
    );
}

fn draw_update_button(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    scale_factor: f64,
    hovered: bool,
) {
    const ICON_SIZE: f32 = 16.0;

    let Some((x, y, button_width, button_height)) =
        crate::updater::update_button_rect(width, height, scale_factor)
    else {
        return;
    };
    let background = if hovered { 0x5aa0f2 } else { 0x4a90e2 };
    draw_rect(
        buffer,
        width,
        height,
        x,
        y,
        button_width,
        button_height,
        background,
    );

    let scale = scale_factor.clamp(1.0, 2.0) as f32;
    let origin_x = x as f32 + (button_width as f32 - ICON_SIZE * scale) / 2.0;
    let origin_y = y as f32 + (button_height as f32 - ICON_SIZE * scale) / 2.0;
    let shapes = [
        icon_path(&[(8.0, 2.5), (8.0, 10.0)], false),
        icon_path(&[(5.0, 7.2), (8.0, 10.2), (11.0, 7.2)], false),
        icon_path(&[(3.0, 11.5), (3.0, 13.5), (13.0, 13.5), (13.0, 11.5)], false),
    ];
    draw_icon_shapes(
        buffer, width, height, &shapes, origin_x, origin_y, scale, 0xffffff,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_icon_shapes(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    shapes: &[IconShape],
    origin_x: f32,
    origin_y: f32,
    scale: f32,
    color: u32,
) {
    const ICON_SIZE: f32 = 16.0;
    const STROKE_WIDTH: f32 = 1.5;

    let half_stroke = STROKE_WIDTH * 0.5;
    let pixel_size = 1.0 / scale;
    let x_start = (origin_x.floor() as i64 - 1).max(0);
    let y_start = (origin_y.floor() as i64 - 1).max(0);
    let x_end = ((origin_x + ICON_SIZE * scale).ceil() as i64 + 1).min(width as i64);
    let y_end = ((origin_y + ICON_SIZE * scale).ceil() as i64 + 1).min(height as i64);

    for py in y_start..y_end {
        for px in x_start..x_end {
            // Sample at the pixel center and map back into icon space so the
            // same geometry stays crisp at any UI scale.
            let sample_x = (px as f32 + 0.5 - origin_x) / scale;
            let sample_y = (py as f32 + 0.5 - origin_y) / scale;
            let mut coverage = 0.0f32;
            for shape in shapes {
                coverage = coverage.max(icon_coverage(
                    shape,
                    sample_x,
                    sample_y,
                    half_stroke,
                    pixel_size,
                ));
                if coverage >= 1.0 {
                    break;
                }
            }
            if coverage > 0.0 {
                blend_pixel(buffer, (py * width as i64 + px) as usize, color, coverage);
            }
        }
    }
}

fn draw_tool_icon(tool: crate::toolbar::DrawTool) -> Vec<IconShape> {
    use crate::toolbar::DrawTool;

    let mut shapes = Vec::new();
    match tool {
        DrawTool::Arrow => {
            shapes.push(icon_path(&[(2.5, 13.5), (13.0, 3.0)], false));
            shapes.push(icon_path(&[(13.0, 3.0), (8.5, 3.8)], false));
            shapes.push(icon_path(&[(13.0, 3.0), (12.2, 7.5)], false));
        }
        DrawTool::Rectangle => {
            shapes.push(icon_path(
                &[(3.0, 4.0), (13.0, 4.0), (13.0, 12.0), (3.0, 12.0)],
                true,
            ));
        }
    }
    shapes
}

/// Builds the icon geometry for `action` in a 16x16 grid.
fn toolbar_icon(action: crate::toolbar::ToolbarAction, paused: bool) -> Vec<IconShape> {
    use crate::toolbar::ToolbarAction;

    let mut shapes = Vec::new();
    match action {
        ToolbarAction::Slideshow => {
            if paused {
                // Pause: two vertical bars.
                shapes.push(icon_path(&[(5.5, 3.5), (5.5, 12.5)], false));
                shapes.push(icon_path(&[(10.5, 3.5), (10.5, 12.5)], false));
            } else {
                // Play triangle for slideshow.
                shapes.push(icon_path(&[(4.0, 4.0), (4.0, 12.0), (11.0, 8.0)], true));
            }
            return shapes;
        }
        ToolbarAction::Prev => {
            shapes.push(icon_path(&[(11.0, 3.5), (5.0, 8.0), (11.0, 12.5)], false));
        }
        ToolbarAction::Next => {
            shapes.push(icon_path(&[(5.0, 3.5), (11.0, 8.0), (5.0, 12.5)], false));
        }
        ToolbarAction::ZoomOut | ToolbarAction::ZoomIn => {
            push_icon_circle(&mut shapes, 7.0, 7.0, 4.3);
            shapes.push(icon_path(&[(9.9, 9.9), (14.0, 14.0)], false));
            shapes.push(icon_path(&[(4.8, 7.0), (9.2, 7.0)], false));
            if action == ToolbarAction::ZoomIn {
                shapes.push(icon_path(&[(7.0, 4.8), (7.0, 9.2)], false));
            }
        }
        ToolbarAction::Fit => {
            shapes.push(icon_path(&[(6.0, 3.0), (3.0, 3.0), (3.0, 6.0)], false));
            shapes.push(icon_path(&[(10.0, 3.0), (13.0, 3.0), (13.0, 6.0)], false));
            shapes.push(icon_path(&[(3.0, 10.0), (3.0, 13.0), (6.0, 13.0)], false));
            shapes.push(icon_path(
                &[(13.0, 10.0), (13.0, 13.0), (10.0, 13.0)],
                false,
            ));
        }
        ToolbarAction::RotateLeft | ToolbarAction::RotateRight => {
            let start = 0.0;
            let end = 1.5 * std::f32::consts::PI;
            push_icon_arc(&mut shapes, 8.0, 8.0, 5.2, start, end);
            push_icon_arrowhead(&mut shapes, 8.0, 8.0, 5.2, end, 2.2);
            if action == ToolbarAction::RotateLeft {
                mirror_icon(&mut shapes);
            }
        }
        ToolbarAction::Crop => {
            shapes.push(icon_path(&[(5.5, 2.5), (5.5, 10.5), (13.5, 10.5)], false));
            shapes.push(icon_path(&[(2.5, 5.5), (10.5, 5.5), (10.5, 13.5)], false));
        }
        ToolbarAction::Arrow => {
            shapes.push(icon_path(&[(2.5, 13.5), (13.0, 3.0)], false));
            shapes.push(icon_path(&[(13.0, 3.0), (8.5, 3.8)], false));
            shapes.push(icon_path(&[(13.0, 3.0), (12.2, 7.5)], false));
        }
        ToolbarAction::Picker => {
            // Eyedropper: barrel, tip and handle.
            shapes.push(icon_path(
                &[(4.0, 12.0), (10.0, 6.0), (12.0, 8.0), (6.0, 14.0)],
                true,
            ));
            shapes.push(icon_path(&[(4.0, 12.0), (2.5, 14.5)], false));
            shapes.push(icon_path(&[(10.0, 6.0), (12.5, 3.5)], false));
            shapes.push(IconShape::Dot {
                x: 13.2,
                y: 2.8,
                r: 1.1,
            });
        }
        ToolbarAction::Info => {
            push_icon_circle(&mut shapes, 8.0, 8.0, 5.5);
            shapes.push(icon_path(&[(8.0, 7.4), (8.0, 11.6)], false));
            shapes.push(IconShape::Dot {
                x: 8.0,
                y: 4.8,
                r: 0.95,
            });
        }
        ToolbarAction::Gallery => {
            for row in 0..2 {
                for column in 0..2 {
                    let x = 2.5 + column as f32 * 6.0;
                    let y = 2.5 + row as f32 * 6.0;
                    shapes.push(icon_path(
                        &[(x, y), (x + 5.0, y), (x + 5.0, y + 5.0), (x, y + 5.0)],
                        true,
                    ));
                }
            }
        }
        ToolbarAction::Delete => {
            shapes.push(icon_path(&[(2.5, 4.5), (13.5, 4.5)], false));
            shapes.push(icon_path(
                &[(6.0, 4.5), (6.0, 2.5), (10.0, 2.5), (10.0, 4.5)],
                false,
            ));
            shapes.push(icon_path(
                &[(4.5, 4.5), (5.0, 13.5), (11.0, 13.5), (11.5, 4.5)],
                false,
            ));
            shapes.push(icon_path(&[(7.0, 7.0), (7.0, 11.3)], false));
            shapes.push(icon_path(&[(9.0, 7.0), (9.0, 11.3)], false));
        }
    }

    shapes
}

fn icon_path(points: &[(f32, f32)], closed: bool) -> IconShape {
    IconShape::Path(points.to_vec(), closed)
}

fn push_icon_circle(shapes: &mut Vec<IconShape>, x: f32, y: f32, radius: f32) {
    push_icon_arc(shapes, x, y, radius, 0.0, std::f32::consts::TAU);
}

fn push_icon_arc(shapes: &mut Vec<IconShape>, x: f32, y: f32, radius: f32, start: f32, end: f32) {
    const STEPS: usize = 48;
    let mut points = Vec::with_capacity(STEPS + 1);
    for step in 0..=STEPS {
        let angle = start + (end - start) * step as f32 / STEPS as f32;
        points.push((x + radius * angle.cos(), y + radius * angle.sin()));
    }
    shapes.push(IconShape::Path(points, false));
}

/// Adds a filled arrowhead at the end of an arc pointing along its tangent.
fn push_icon_arrowhead(
    shapes: &mut Vec<IconShape>,
    x: f32,
    y: f32,
    radius: f32,
    angle: f32,
    size: f32,
) {
    let point = (x + radius * angle.cos(), y + radius * angle.sin());
    let tangent = (-angle.sin(), angle.cos());
    let normal = (-tangent.1, tangent.0);
    let tip = (point.0 + tangent.0 * size, point.1 + tangent.1 * size);
    let base = (
        point.0 - tangent.0 * size * 0.35,
        point.1 - tangent.1 * size * 0.35,
    );
    let half_base = size * 0.7;
    let wing_a = (base.0 + normal.0 * half_base, base.1 + normal.1 * half_base);
    let wing_b = (base.0 - normal.0 * half_base, base.1 - normal.1 * half_base);
    shapes.push(IconShape::Triangle([tip, wing_a, wing_b]));
}

fn mirror_icon(shapes: &mut [IconShape]) {
    for shape in shapes {
        match shape {
            IconShape::Path(points, _) => {
                for point in points {
                    point.0 = 16.0 - point.0;
                }
            }
            IconShape::Dot { x, .. } => *x = 16.0 - *x,
            IconShape::Triangle(points) => {
                for point in points {
                    point.0 = 16.0 - point.0;
                }
            }
        }
    }
}

fn icon_coverage(shape: &IconShape, x: f32, y: f32, half_stroke: f32, pixel_size: f32) -> f32 {
    match shape {
        IconShape::Dot {
            x: center_x,
            y: center_y,
            r,
        } => {
            let distance = ((x - center_x).powi(2) + (y - center_y).powi(2)).sqrt() - r;
            (pixel_size * 0.5 - distance).clamp(0.0, 1.0)
        }
        IconShape::Path(points, closed) => {
            let mut nearest = f32::MAX;
            for pair in points.windows(2) {
                nearest = nearest.min(segment_distance(x, y, pair[0], pair[1]));
            }
            if *closed && points.len() > 2 {
                nearest = nearest.min(segment_distance(x, y, points[points.len() - 1], points[0]));
            }
            (half_stroke + pixel_size * 0.5 - nearest).clamp(0.0, 1.0)
        }
        IconShape::Triangle(points) => {
            // Supersample filled shapes to keep diagonal edges smooth.
            const GRID: usize = 4;
            let step = pixel_size / GRID as f32;
            let offset = pixel_size * 0.5;
            let mut inside = 0usize;
            for row in 0..GRID {
                for column in 0..GRID {
                    let sx = x - offset + (column as f32 + 0.5) * step;
                    let sy = y - offset + (row as f32 + 0.5) * step;
                    if point_in_triangle((sx, sy), points) {
                        inside += 1;
                    }
                }
            }
            inside as f32 / (GRID * GRID) as f32
        }
    }
}

fn point_in_triangle(point: (f32, f32), triangle: &[(f32, f32); 3]) -> bool {
    let sign = |a: (f32, f32), b: (f32, f32)| {
        (point.0 - b.0) * (a.1 - b.1) - (a.0 - b.0) * (point.1 - b.1)
    };
    let d1 = sign(triangle[0], triangle[1]);
    let d2 = sign(triangle[1], triangle[2]);
    let d3 = sign(triangle[2], triangle[0]);
    let has_negative = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_positive = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_negative && has_positive)
}

fn segment_distance(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length_squared = dx * dx + dy * dy;
    let t = if length_squared <= f32::EPSILON {
        0.0
    } else {
        (((x - a.0) * dx + (y - a.1) * dy) / length_squared).clamp(0.0, 1.0)
    };
    ((x - (a.0 + t * dx)).powi(2) + (y - (a.1 + t * dy)).powi(2)).sqrt()
}

fn blend_pixel(buffer: &mut [u32], index: usize, color: u32, coverage: f32) {
    let coverage = coverage.clamp(0.0, 1.0);
    let destination = buffer[index];
    let mix = |shift: u32| {
        let source = ((color >> shift) & 0xff) as f32;
        let dest = ((destination >> shift) & 0xff) as f32;
        (source * coverage + dest * (1.0 - coverage))
            .round()
            .clamp(0.0, 255.0) as u32
    };
    buffer[index] = (mix(16) << 16) | (mix(8) << 8) | mix(0);
}

/// Draws a transient bottom-center toast, positioned above the toolbar when
/// one is visible. Returns the drawn panel rectangle.
fn draw_toast(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    scale_factor: f64,
    text: Option<&str>,
    above_toolbar: bool,
    sub_toolbar_visible: bool,
) -> Option<(i64, i64, u32, u32)> {
    let text = text?;
    if text.is_empty() || width == 0 || height == 0 {
        return None;
    }
    let font = INFO_FONT.as_ref()?;

    let ui_scale = scale_factor.clamp(1.0, 2.0);
    let scale = PxScale::from((13.0 * ui_scale) as f32);
    let scaled = font.as_scaled(scale);
    let padding_x = (16.0 * ui_scale).round() as u32;
    let padding_y = (9.0 * ui_scale).round() as u32;
    let accent_width = (3.0 * ui_scale).round().max(2.0) as u32;
    let margin = (16.0 * ui_scale).round() as i64;
    let gap = (8.0 * ui_scale).round() as i64;
    let max_text_width = width as i64
        - margin * 2
        - (padding_x * 2 + accent_width) as i64
        - (4.0 * ui_scale).round() as i64;

    let line = fit_text(&scaled, text, max_text_width.max(16) as f32);
    let text_px_width = text_width(&scaled, &line).ceil() as u32;
    let panel_width = (text_px_width + padding_x * 2 + accent_width).min(width);
    let panel_height = (scaled.height().ceil() as u32 + padding_y * 2).min(height);
    let panel_x = (width as i64 - panel_width as i64) / 2;
    let mut panel_y = height as i64 - margin - panel_height as i64;

    if above_toolbar && let Some(toolbar_layout) = toolbar::layout(width, height, scale_factor) {
        let (_, toolbar_y, _, _) = toolbar_layout.panel;
        let mut top = toolbar_y;
        if sub_toolbar_visible
            && let Some(sub_layout) = toolbar::sub_layout(width, height, scale_factor)
        {
            top = top.min(sub_layout.panel.1);
        }
        panel_y = panel_y.min(top - gap - panel_height as i64);
    }
    let panel_y = panel_y.max(0);

    draw_rect(
        buffer,
        width,
        height,
        panel_x,
        panel_y,
        panel_width,
        panel_height,
        0x181818,
    );
    draw_rect(
        buffer,
        width,
        height,
        panel_x,
        panel_y,
        accent_width,
        panel_height,
        0x4a90e2,
    );

    let text_x = panel_x + accent_width as i64 + padding_x as i64;
    let baseline = panel_y as f32 + (panel_height as f32 - scaled.height()) / 2.0 + scaled.ascent();
    draw_text(
        buffer,
        width,
        height,
        text_x,
        baseline.round() as i64,
        &line,
        font,
        scale,
    );

    Some((panel_x, panel_y, panel_width, panel_height))
}

fn text_width<F: Font>(scaled: &impl ScaleFont<F>, text: &str) -> f32 {
    text.chars()
        .map(|ch| scaled.h_advance(scaled.glyph_id(ch)))
        .sum()
}

fn fit_text<F: Font>(scaled: &impl ScaleFont<F>, text: &str, max_width: f32) -> String {
    if text_width(scaled, text) <= max_width {
        return text.to_string();
    }

    let ellipsis_width = scaled.h_advance(scaled.glyph_id('…'));
    let mut width = 0.0;
    let mut fitted = String::new();

    for ch in text.chars() {
        let advance = scaled.h_advance(scaled.glyph_id(ch));
        if width + advance + ellipsis_width > max_width {
            break;
        }
        width += advance;
        fitted.push(ch);
    }

    fitted.push('…');
    fitted
}

#[allow(clippy::too_many_arguments)]
fn draw_text(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    x: i64,
    baseline: i64,
    text: &str,
    font: &FontRef,
    scale: PxScale,
) {
    let scaled = font.as_scaled(scale);
    let mut cursor_x = x as f32;

    for ch in text.chars() {
        let glyph_id = scaled.glyph_id(ch);
        let glyph = glyph_id.with_scale_and_position(scale, point(cursor_x, baseline as f32));

        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|glyph_x, glyph_y, coverage| {
                let px = bounds.min.x as i64 + glyph_x as i64;
                let py = bounds.min.y as i64 + glyph_y as i64;
                if px < 0 || px >= width as i64 || py < 0 || py >= height as i64 {
                    return;
                }

                let index = (py as u32 * width + px as u32) as usize;
                let old = buffer[index];
                let inverse = 1.0 - coverage;
                let r = (((old >> 16) & 0xff) as f32 * inverse + 0xe8 as f32 * coverage) as u32;
                let g = (((old >> 8) & 0xff) as f32 * inverse + 0xe8 as f32 * coverage) as u32;
                let b = ((old & 0xff) as f32 * inverse + 0xe8 as f32 * coverage) as u32;
                buffer[index] = (r.min(255) << 16) | (g.min(255) << 8) | b.min(255);
            });
        }

        cursor_x += scaled.h_advance(glyph_id);
    }
}

#[cfg(test)]
mod tests {
    use super::draw_info_overlay;

    #[test]
    fn info_overlay_draws_panel_and_text() {
        let mut buffer = vec![0u32; 400 * 300];
        draw_info_overlay(
            &mut buffer,
            400,
            300,
            1.0,
            &["File: photo.jpg".to_string(), "Zoom: 100%".to_string()],
        );

        assert!(
            buffer.iter().any(|&pixel| pixel >> 16 & 0xff > 0x80
                && pixel >> 8 & 0xff > 0x80
                && pixel & 0xff > 0x80),
            "text pixels"
        );
        assert!(buffer.contains(&0x4a90e2), "accent bar");
        assert!(buffer.contains(&0x181818), "panel");
    }

    #[test]
    fn update_button_draws_accent_square_with_download_icon() {
        use super::draw_update_button;

        let (width, height) = (800u32, 600u32);
        let mut buffer = vec![0x202020u32; (width * height) as usize];
        draw_update_button(&mut buffer, width, height, 1.0, false);

        assert!(buffer.contains(&0x4a90e2), "update button background");
        let (x, y, w, h) = crate::updater::update_button_rect(width, height, 1.0).unwrap();
        let button = &buffer[((y as u32 * width + x as u32) as usize)
            ..(((y + h as i64) as u32 * width + (x + w as i64) as u32) as usize)];
        assert!(
            button
                .iter()
                .any(|&pixel| pixel >> 16 & 0xff > 0xf0 && pixel >> 8 & 0xff > 0xf0),
            "white icon"
        );
        assert_eq!(buffer[0], 0x202020, "outside button untouched");
    }

    #[test]
    fn info_overlay_handles_empty_lines() {
        let mut buffer = vec![0u32; 400 * 300];
        draw_info_overlay(&mut buffer, 400, 300, 1.0, &[]);
        assert!(buffer.iter().all(|&pixel| pixel == 0));
    }

    #[test]
    fn crop_overlay_keeps_inside_and_dims_outside() {
        use super::draw_crop_overlay;

        let (width, height) = (400u32, 300u32);
        let mut buffer = vec![0xffffffu32; (width * height) as usize];
        draw_crop_overlay(&mut buffer, width, height, 1.0, 50, 40, 100, 80);

        let at = |x: u32, y: u32| buffer[(y * width + x) as usize];
        assert_eq!(at(100, 80), 0xffffff, "crop area stays untouched");
        assert_eq!(at(10, 10), 0x727272, "outside is dimmed");
        assert_eq!(at(70, 40), 0xf0f0f0, "border");
        assert_eq!(at(50, 40), 0x4a90e2, "corner handle");
        assert_eq!(at(150, 120), 0x4a90e2, "opposite corner handle");
    }

    #[test]
    fn toolbar_draws_panel_buttons_and_hover_state() {
        use super::draw_toolbar;
        use crate::toolbar::{ToolbarAction, ToolbarState};

        let (width, height) = (800u32, 600u32);
        let mut buffer = vec![0x202020u32; (width * height) as usize];
        draw_toolbar(
            &mut buffer,
            width,
            height,
            1.0,
            ToolbarState {
                hovered: Some(ToolbarAction::Delete),
                sub_hovered: None,
                crop_active: true,
                arrow_active: false,
                draw_tool: crate::toolbar::DrawTool::Arrow,
                picker_active: false,
                info_active: false,
                slideshow_active: false,
            },
        );

        assert!(buffer.contains(&0x181818), "toolbar panel");
        assert!(buffer.contains(&0x4a90e2), "active crop button");
        assert!(buffer.contains(&0x3c3c3c), "hovered button");
        let layout = crate::toolbar::layout(width, height, 1.0).unwrap();
        for button in layout.buttons {
            let (x, y, button_width, _) = button.rect;
            let icon_area = (((y as u32) * width + x as u32) as usize)
                ..(((y as u32 + 20) * width + x as u32 + button_width) as usize);
            assert!(
                icon_area.step_by(1).any(|index| {
                    buffer.get(index).is_some_and(|&pixel| {
                        pixel >> 16 & 0xff > 0x80 && pixel >> 8 & 0xff > 0x80 && pixel & 0xff > 0x80
                    })
                }),
                "icon for {:?}",
                button.action
            );
        }
        assert!(
            buffer.iter().any(|&pixel| pixel >> 16 & 0xff > 0x80
                && pixel >> 8 & 0xff > 0x80
                && pixel & 0xff > 0x80),
            "button labels"
        );
    }

    #[test]
    fn toast_draws_panel_text_above_toolbar() {
        use super::draw_toast;

        let (width, height) = (800u32, 600u32);
        let mut buffer = vec![0x202020u32; (width * height) as usize];
        let panel = draw_toast(
            &mut buffer,
            width,
            height,
            1.0,
            Some("Copied #112233"),
            true,
            false,
        )
        .expect("toast drawn");
        let toolbar = crate::toolbar::layout(width, height, 1.0).unwrap();
        assert!(
            panel.1 + panel.3 as i64 <= toolbar.panel.1,
            "sits above toolbar"
        );
        assert!(buffer.contains(&0x181818), "toast panel");
        assert!(buffer.contains(&0x4a90e2), "toast accent");
        assert!(
            buffer.iter().any(|&pixel| pixel >> 16 & 0xff > 0x80
                && pixel >> 8 & 0xff > 0x80
                && pixel & 0xff > 0x80),
            "toast text"
        );
    }

    #[test]
    fn toast_ignores_empty_text() {
        use super::draw_toast;

        let mut buffer = vec![0x202020u32; 100 * 100];
        assert!(draw_toast(&mut buffer, 100, 100, 1.0, None, false, false).is_none());
        assert!(draw_toast(&mut buffer, 100, 100, 1.0, Some(""), false, false).is_none());
        assert!(buffer.iter().all(|&pixel| pixel == 0x202020));
    }

    #[test]
    fn arrows_overlay_draws_inside_image_and_selected_handles() {
        use super::draw_arrows_overlay;

        let (width, height) = (200u32, 120u32);
        let mut buffer = vec![0u32; (width * height) as usize];
        let arrows = vec![crate::crop::Arrow::new(
            (10.0, 20.5),
            (90.0, 20.5),
            100,
            100,
        )];
        draw_arrows_overlay(
            &mut buffer,
            width,
            height,
            1.0,
            20,
            10,
            1.0,
            100,
            100,
            &arrows,
            Some(0),
        );

        let at = |x: i64, y: i64| buffer[(y as u32 * width + x as u32) as usize];
        assert_eq!(at(60, 30), 0xff4040, "shaft");
        assert_eq!(at(30, 30), 0x4a90e2, "start handle");
        assert_eq!(at(110, 30), 0x4a90e2, "end handle");
        assert_eq!(at(2, 2), 0, "outside image clip");
    }

    #[test]
    fn rects_overlay_draws_outline_and_selected_handles() {
        use super::draw_rects_overlay;

        let (width, height) = (200u32, 120u32);
        let mut buffer = vec![0u32; (width * height) as usize];
        let rects = vec![crate::crop::Rect {
            x: 10.0,
            y: 20.0,
            width: 50.0,
            height: 30.0,
            thickness: 4.0,
        }];
        draw_rects_overlay(
            &mut buffer,
            width,
            height,
            1.0,
            20,
            10,
            1.0,
            100,
            100,
            &rects,
            Some(0),
        );

        let at = |x: i64, y: i64| buffer[(y as u32 * width + x as u32) as usize];
        // Rect spans (30, 30)..(80, 60) on screen with a 4px outline.
        // Sample edges away from the 8px corner and midpoint handles.
        assert_eq!(at(42, 30), 0xff4040, "top edge");
        assert_eq!(at(42, 60), 0xff4040, "bottom edge");
        assert_eq!(at(30, 38), 0xff4040, "left edge");
        assert_eq!(at(80, 38), 0xff4040, "right edge");
        assert_eq!(at(55, 45), 0, "interior stays transparent");
        assert_eq!(at(30, 30), 0x4a90e2, "top-left handle");
        assert_eq!(at(55, 30), 0x4a90e2, "top midpoint handle");
        assert_eq!(at(80, 60), 0x4a90e2, "bottom-right handle");
        assert_eq!(at(2, 2), 0, "outside image clip");
    }

    #[test]
    fn transparent_pixels_show_chrome_background() {
        use super::{IMAGE_BACKGROUND, blend_over};

        assert_eq!(
            blend_over(IMAGE_BACKGROUND, &[255, 0, 0, 0]),
            IMAGE_BACKGROUND,
            "fully transparent pixels must not leak their hidden RGB"
        );
        assert_eq!(
            blend_over(IMAGE_BACKGROUND, &[0, 0, 255, 255]),
            0x0000ff,
            "opaque pixels replace the backdrop"
        );
        assert_eq!(
            blend_over(IMAGE_BACKGROUND, &[255, 255, 255, 128]),
            0xf3f3f3,
            "semi-transparent pixels blend over the backdrop"
        );
    }

    #[test]
    fn resizing_rgba_does_not_bleed_transparent_color() {
        use super::resize_rgba;
        use image::{Rgba, RgbaImage};

        let image = RgbaImage::from_fn(2, 1, |x, _| {
            if x == 0 {
                Rgba([255, 0, 0, 0])
            } else {
                Rgba([0, 0, 255, 255])
            }
        });
        let resized = resize_rgba(&image, 1, 1, image::imageops::FilterType::Triangle);
        let [r, g, b, a] = resized.get_pixel(0, 0).0;

        assert!((1..255).contains(&a), "alpha should be interpolated");
        assert_eq!(r, 0, "hidden red from transparent pixels must not bleed");
        assert_eq!(g, 0);
        assert!(b > 200, "opaque blue should dominate the result");
    }

    #[test]
    fn crop_overlay_ignores_empty_rect() {
        use super::draw_crop_overlay;

        let mut buffer = vec![0xffffffu32; 100 * 100];
        draw_crop_overlay(&mut buffer, 100, 100, 1.0, 10, 10, 0, 0);
        assert!(buffer.iter().all(|&pixel| pixel == 0xffffff));
    }

    #[test]
    fn crossfade_blends_two_composited_frames() {
        use super::{Crossfade, draw_crossfade_frame};
        use image::{Rgba, RgbaImage};

        let prev = RgbaImage::from_pixel(2, 2, Rgba([255, 0, 0, 255]));
        let current = RgbaImage::from_pixel(2, 2, Rgba([0, 0, 255, 255]));
        let mut crossfade = Crossfade::new(prev, None, None, None, true, 1.0, 0.0, 0.0, false);
        let mut buffer = vec![0x202020u32; 16];

        draw_crossfade_frame(
            &mut buffer,
            4,
            4,
            1.0,
            &current,
            2,
            2,
            1,
            1,
            image::imageops::FilterType::Nearest,
            &mut crossfade,
            0.5,
            &mut None,
            &mut None,
            &mut None,
            false,
        );

        assert_eq!(buffer[0], 0x202020, "canvas outside both layers");
        assert_eq!(buffer[5], 0x800080, "center blends red and blue evenly");
    }

    #[test]
    fn crossfade_draws_previous_at_its_own_fit_transform() {
        use super::{Crossfade, draw_crossfade_frame};
        use image::{Rgba, RgbaImage};

        let prev = RgbaImage::from_pixel(4, 2, Rgba([255, 0, 0, 255]));
        let current = RgbaImage::from_pixel(2, 4, Rgba([0, 0, 255, 255]));
        let mut crossfade = Crossfade::new(prev, None, None, None, true, 1.0, 0.0, 0.0, false);
        let mut buffer = vec![0x202020u32; 64];

        draw_crossfade_frame(
            &mut buffer,
            8,
            8,
            1.0,
            &current,
            2,
            4,
            3,
            2,
            image::imageops::FilterType::Nearest,
            &mut crossfade,
            0.25,
            &mut None,
            &mut None,
            &mut None,
            false,
        );

        // Previous 4x2 image is centered at x=2..6, y=3..5; current 2x4 image
        // sits at x=3..5, y=2..6. At 25% the overlap is mostly previous (red)
        // and the old-only pixel at (2, 3) still comes from the previous frame.
        let at = |x: usize, y: usize| buffer[y * 8 + x];
        let r = |pixel: u32| (pixel >> 16) & 0xff;
        let b = |pixel: u32| pixel & 0xff;
        assert!(r(at(2, 3)) > b(at(2, 3)), "previous-only pixel is red");
        assert!(
            r(at(4, 2)) < b(at(4, 2)),
            "current-only pixel is blue"
        );
    }
}
