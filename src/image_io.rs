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

impl App {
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
                let is_image = path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .map(|ext| {
                        matches!(
                            ext.to_ascii_lowercase().as_str(),
                            "jpg" | "jpeg" | "png" | "bmp" | "gif" | "webp" | "tga"
                        )
                    })
                    .unwrap_or(false);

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
        self.poll_preloads();
        if self.verbose {
            debug_log(format!("[DEBUG] loading image: {path}"));
        }

        let image_path = PathBuf::from(path);
        self.load_error = None;
        self.recent_images.retain(|recent| recent != &image_path);
        self.recent_images.insert(0, image_path.clone());
        self.recent_images.truncate(20);

        self.gif_frames.clear();
        self.gif_delays.clear();
        self.gif_frame_index = 0;
        self.gif_next_frame = None;
        self.render_rgba = None;
        self.render_rgba_rotation = 0;
        self.render_scaled = None;
        self.render_scaled_size = None;
        self.render_scaled_filter = None;
        self.rotation = 0;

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
            let image = match image::ImageReader::open(&image_path)
                .and_then(|reader| reader.decode().map_err(std::io::Error::other))
            {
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
        let image = match self.rotation {
            90 => image.rotate90(),
            180 => image.rotate180(),
            270 => image.rotate270(),
            _ => (**image).clone(),
        };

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
}
