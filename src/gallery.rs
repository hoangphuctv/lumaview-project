use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::{App, debug_log};

impl App {
    pub(crate) fn build_gallery(&mut self, path: &str) {
        let path_obj = Path::new(path);

        // If path is a directory, use it directly
        // If path is a file, get its parent directory
        let dir = if path_obj.is_dir() {
            path_obj.to_path_buf()
        } else {
            path_obj.parent().unwrap_or(path_obj).to_path_buf()
        };

        let extensions = ["jpg", "jpeg", "png", "bmp", "gif", "webp", "tga"];

        let mut images: Vec<PathBuf> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.is_file()
                    && path
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .map(|ext| extensions.contains(&ext.to_ascii_lowercase().as_str()))
                        .unwrap_or(false)
            })
            .collect();

        images.sort_by(|a, b| {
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

        self.images = images;

        // Set image_index: if the original path was a specific file, try to find it
        // Otherwise default to 0 (first image in sorted order)
        if path_obj.is_file() {
            self.image_index = self
                .images
                .iter()
                .position(|image| image == path_obj)
                .unwrap_or(0);
        } else {
            self.image_index = 0;
        }

        self.gallery_scroll = 0.0;
        self.gallery_thumbnails.clear();

        if self.verbose {
            debug_log(format!(
                "[DEBUG] gallery: {} images, index={}",
                self.images.len(),
                self.image_index
            ));
        }
    }

    pub(crate) fn toggle_gallery(&mut self) {
        if self.gallery_mode {
            self.gallery_mode = false;
            self.gallery_scroll = 0.0;
            self.update_window_title();

            if let Some(window) = self.window {
                window.request_redraw();
            }
            return;
        }

        let Some(path) = self.images.get(self.image_index).cloned() else {
            return;
        };

        self.build_gallery(path.to_string_lossy().as_ref());
        self.gallery_mode = true;
        self.scroll_gallery_to_index(self.image_index);
        self.update_window_title();

        if let Some(window) = self.window {
            window.request_redraw();
        }
    }

    pub(crate) fn scroll_gallery(&mut self, delta: f64) {
        if !self.gallery_mode {
            return;
        }

        let Some(window) = self.window else {
            return;
        };

        let scale = window.scale_factor();
        let columns = self.gallery_columns();
        let row_height = 182.0 * scale;
        let margin = 16.0 * scale;
        let gap = 12.0 * scale;
        let rows = self.images.len().div_ceil(columns);
        let content_height = margin * 2.0 + rows as f64 * row_height - gap;
        let viewport_height = window.inner_size().height as f64;
        let max_scroll = (content_height - viewport_height).max(0.0);

        self.gallery_scroll = (self.gallery_scroll + delta * 48.0 * scale).clamp(0.0, max_scroll);

        window.request_redraw();
    }

    pub(crate) fn gallery_columns(&self) -> usize {
        let Some(window) = self.window else {
            return 1;
        };

        let scale = window.scale_factor();
        let width = window.inner_size().width as f64;
        let cell_width = 210.0 * scale;
        let gap = 12.0 * scale;
        let margin = 16.0 * scale;

        (((width - margin * 2.0 + gap) / (cell_width + gap)).floor() as usize).max(1)
    }

    pub(crate) fn gallery_index_at(&self, x: f64, y: f64) -> Option<usize> {
        if !self.gallery_mode || self.images.is_empty() {
            return None;
        }

        let window = self.window?;
        let scale = window.scale_factor();
        let cell_width = 210.0 * scale;
        let cell_height = 170.0 * scale;
        let gap = 12.0 * scale;
        let margin = 16.0 * scale;
        let columns = self.gallery_columns();

        let x = x * scale;
        let y = y * scale + self.gallery_scroll;

        if x < margin || y < margin {
            return None;
        }

        let column = ((x - margin) / (cell_width + gap)).floor() as usize;
        let row = ((y - margin) / (cell_height + gap)).floor() as usize;

        if column >= columns {
            return None;
        }

        let local_x = x - margin - column as f64 * (cell_width + gap);
        let local_y = y - margin - row as f64 * (cell_height + gap);

        if local_x > cell_width || local_y > cell_height {
            return None;
        }

        let index = row * columns + column;
        (index < self.images.len()).then_some(index)
    }

    pub(crate) fn select_gallery_index(&mut self, index: usize) {
        if index >= self.images.len() {
            return;
        }

        self.image_index = index;
        self.scroll_gallery_to_index(index);

        if let Some(window) = self.window {
            window.request_redraw();
        }
    }

    pub(crate) fn open_gallery_index(&mut self, index: usize) {
        if index >= self.images.len() {
            return;
        }

        self.image_index = index;
        let path = self.images[index].clone();

        self.gallery_mode = false;
        self.load_image(path.to_string_lossy().as_ref());
        self.update_window_title();

        if let Some(window) = self.window {
            window.request_redraw();
        }
    }

    pub(crate) fn scroll_gallery_to_index(&mut self, index: usize) {
        let Some(window) = self.window else {
            return;
        };

        let columns = self.gallery_columns();
        let row = index / columns;
        let scale = window.scale_factor();
        let row_height = 182.0 * scale;
        let margin = 16.0 * scale;
        let viewport_height = window.inner_size().height as f64;

        let top = margin + row as f64 * row_height;
        let bottom = top + 170.0 * scale;

        if top < self.gallery_scroll {
            self.gallery_scroll = (top - margin).max(0.0);
        } else if bottom > self.gallery_scroll + viewport_height {
            self.gallery_scroll = (bottom - viewport_height + margin).max(0.0);
        }
    }

    pub(crate) fn ensure_gallery_thumbnails(
        &mut self,
        first: usize,
        last: usize,
        width: u32,
        height: u32,
    ) -> bool {
        let first = first.min(self.images.len());
        let last = last.min(self.images.len());

        if first >= last {
            return false;
        }

        let mut needs_redraw = false;
        let mut decoded = 0usize;

        for index in first..last {
            let path = self.images[index].clone();

            if self.gallery_thumbnails.contains_key(&path) {
                continue;
            }

            if decoded >= 4 {
                needs_redraw = true;
                continue;
            }

            decoded += 1;

            if let Ok(reader) = image::ImageReader::open(&path)
                && let Ok(image) = reader.decode()
            {
                let image = crate::image_io::apply_orientation(
                    image,
                    crate::image_io::read_orientation(&path),
                );
                self.gallery_thumbnails
                    .insert(path, image.thumbnail(width, height).to_rgba8());
                needs_redraw = true;
            }
        }

        let keep_first = first.saturating_sub(8);
        let keep_last = (last + 8).min(self.images.len());
        let keep_paths: HashSet<PathBuf> =
            self.images[keep_first..keep_last].iter().cloned().collect();

        self.gallery_thumbnails
            .retain(|path, _| keep_paths.contains(path));

        needs_redraw
    }

    pub(crate) fn next_image(&mut self) {
        self.pause_slideshow();
        if self.gallery_mode {
            if !self.images.is_empty() {
                self.select_gallery_index((self.image_index + 1) % self.images.len());
            }
            return;
        }

        if self.images.is_empty() {
            return;
        }

        self.image_index = (self.image_index + 1) % self.images.len();
        let path = self.images[self.image_index].clone();
        self.load_image(path.to_string_lossy().as_ref());

        if let Some(window) = self.window {
            window.request_redraw();
        }
    }

    pub(crate) fn prev_image(&mut self) {
        self.pause_slideshow();
        if self.gallery_mode {
            if !self.images.is_empty() {
                let index = if self.image_index == 0 {
                    self.images.len() - 1
                } else {
                    self.image_index - 1
                };
                self.select_gallery_index(index);
            }
            return;
        }

        if self.images.is_empty() {
            return;
        }

        self.image_index = if self.image_index == 0 {
            self.images.len() - 1
        } else {
            self.image_index - 1
        };

        let path = self.images[self.image_index].clone();
        self.load_image(path.to_string_lossy().as_ref());

        if let Some(window) = self.window {
            window.request_redraw();
        }
    }
}
