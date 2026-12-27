use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::{App, debug_log, trash};

/// One safe-delete operation kept on the undo stack.
#[derive(Debug, Clone)]
pub(crate) struct TrashedEntry {
    pub(crate) trashed: trash::TrashedFile,
    pub(crate) index: usize,
}

/// Restores a trashed file, refusing to overwrite anything recreated at the
/// original path in the meantime.
pub(crate) fn restore_from_trash(entry: &TrashedEntry) -> std::io::Result<()> {
    if entry.trashed.original.exists() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "original path already exists",
        ));
    }
    trash::restore(&entry.trashed)
}

impl App {
    fn path_key(path: &Path) -> PathBuf {
        path.to_path_buf()
    }

    pub(crate) fn delete_current_image(&mut self) {
        let Some(path) = self.images.get(self.image_index).cloned() else {
            self.show_toast("Delete: no image".to_string());
            self.update_window_title();
            return;
        };
        let index = self.image_index;
        let started = Instant::now();

        let trashed = match trash::move_to_trash(&path) {
            Ok(trashed) => trashed,
            Err(error) => {
                self.show_toast(format!("Delete failed: {error}"));
                self.update_window_title();
                if self.verbose {
                    debug_log(format!(
                        "[DEBUG] triage delete failed: {}: {error}",
                        path.display()
                    ));
                }
                return;
            }
        };

        let key = Self::path_key(&path);
        self.decoded_cache.remove(&key);
        self.decoded_cache_order.retain(|cached| cached != &key);
        self.preload_pending.remove(&key);
        self.gallery_thumbnails.remove(&key);
        self.recent_images.retain(|recent| recent != &key);

        self.images.remove(index);
        self.triage_undo.push(TrashedEntry { trashed, index });

        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("image")
            .to_string();

        if self.images.is_empty() {
            self.image_index = 0;
            self.image = None;
            self.gallery_mode = false;
            self.render_rgba = None;
            self.render_rgba_rotation = 0;
            self.render_rgba_flip_h = false;
            self.render_rgba_flip_v = false;
            self.rotation = 0;
            self.flip_h = false;
            self.flip_v = false;
            self.render_scaled = None;
            self.render_scaled_size = None;
            self.render_scaled_filter = None;
            self.gif_frames.clear();
            self.gif_delays.clear();
            self.gif_frame_index = 0;
            self.gif_next_frame = None;
            self.show_toast(format!("Deleted {name} - Ctrl/Cmd+Z to undo"));
        } else {
            self.image_index = index.min(self.images.len() - 1);
            if self.gallery_mode {
                self.gallery_scroll = 0.0;
                self.scroll_gallery_to_index(self.image_index);
                self.show_toast(format!("Deleted {name} - Ctrl/Cmd+Z to undo"));
            } else {
                let next_path = self.images[self.image_index].clone();
                self.load_image(next_path.to_string_lossy().as_ref());
                self.show_toast(format!("Deleted {name} - Ctrl/Cmd+Z to undo"));
            }
        }

        if self.verbose {
            debug_log(format!(
                "[DEBUG] triage delete: {} in {:.2}ms",
                path.display(),
                started.elapsed().as_secs_f64() * 1000.0
            ));
        }

        self.update_window_title();
        if let Some(window) = self.window {
            window.request_redraw();
        }
    }

    pub(crate) fn undo_triage(&mut self) {
        let Some(entry) = self.triage_undo.pop() else {
            self.show_toast("Undo: nothing to undo".to_string());
            self.update_window_title();
            return;
        };
        let started = Instant::now();

        if let Err(error) = restore_from_trash(&entry) {
            self.show_toast(format!("Undo failed: {error}"));
            self.triage_undo.push(entry);
            self.update_window_title();
            if self.verbose {
                debug_log(format!("[DEBUG] triage undo failed: {error}"));
            }
            return;
        }

        let restored = entry.trashed.original.clone();
        let index = entry.index.min(self.images.len());
        self.images.insert(index, restored.clone());
        self.image_index = index;

        let name = restored
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("image")
            .to_string();

        if self.gallery_mode {
            self.scroll_gallery_to_index(index);
            self.show_toast(format!("Undo: restored {name}"));
        } else {
            self.load_image(restored.to_string_lossy().as_ref());
            self.show_toast(format!("Undo: restored {name}"));
        }

        if self.verbose {
            debug_log(format!(
                "[DEBUG] triage undo: {} in {:.2}ms",
                restored.display(),
                started.elapsed().as_secs_f64() * 1000.0
            ));
        }

        self.update_window_title();
        if let Some(window) = self.window {
            window.request_redraw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn unique_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "lumaview_triage_{}_{}_{}",
            name,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn sample_image() -> image::DynamicImage {
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            2,
            2,
            image::Rgba([10, 20, 30, 255]),
        ))
    }

    #[test]
    fn delete_uses_system_trash_and_selects_next() {
        let dir = unique_dir("delete");
        let first = dir.join("a.png");
        let second = dir.join("b.png");
        sample_image().save(&first).unwrap();
        sample_image().save(&second).unwrap();

        let mut app = App::new();
        app.images = vec![first.clone(), second.clone()];
        app.image_index = 0;
        app.image = Some(Arc::new(sample_image()));

        app.delete_current_image();

        assert!(!first.exists());
        // Delete must not create a private trash folder next to the image.
        assert!(!dir.join(".lumaview-trash").exists());
        assert_eq!(app.images, vec![second.clone()]);
        assert_eq!(app.image_index, 0);
        assert_eq!(app.triage_undo.len(), 1);
        assert!(app.status_notice.as_deref().unwrap().contains("undo"));

        // Undo also clears the system trash entry the test just created.
        app.undo_triage();
        assert!(first.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn undo_restores_file_and_original_position() {
        let dir = unique_dir("undo");
        let a = dir.join("a.png");
        let b = dir.join("b.png");
        let c = dir.join("c.png");
        for path in [&a, &b, &c] {
            sample_image().save(path).unwrap();
        }

        let mut app = App::new();
        app.images = vec![a.clone(), b.clone(), c.clone()];
        app.image_index = 1;
        app.image = Some(Arc::new(sample_image()));

        app.delete_current_image();
        assert_eq!(app.images, vec![a.clone(), c.clone()]);
        assert_eq!(app.image_index, 1);

        app.undo_triage();
        assert!(b.exists());
        assert_eq!(app.images, vec![a, b, c]);
        assert_eq!(app.image_index, 1);
        assert!(app.triage_undo.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deleting_last_image_handles_empty_list_and_undo() {
        let dir = unique_dir("empty");
        let only = dir.join("only.png");
        sample_image().save(&only).unwrap();

        let mut app = App::new();
        app.images = vec![only.clone()];
        app.image_index = 0;
        app.image = Some(Arc::new(sample_image()));

        app.delete_current_image();
        assert!(app.images.is_empty());
        assert!(app.image.is_none());

        app.undo_triage();
        assert!(only.exists());
        assert_eq!(app.images, vec![only]);
        assert_eq!(app.image_index, 0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn undo_refuses_to_overwrite_recreated_file() {
        let dir = unique_dir("conflict");
        let source = dir.join("photo.png");
        sample_image().save(&source).unwrap();

        let mut app = App::new();
        app.images = vec![source.clone()];
        app.image_index = 0;
        app.delete_current_image();

        // Something recreated the original path before undo.
        std::fs::write(&source, b"new file").unwrap();

        app.undo_triage();
        assert_eq!(std::fs::read(&source).unwrap(), b"new file");
        assert_eq!(app.triage_undo.len(), 1);
        assert!(
            app.status_notice
                .as_deref()
                .unwrap()
                .contains("Undo failed")
        );

        // Cleanup: drop the recreated file so undo can restore the original.
        std::fs::remove_file(&source).unwrap();
        app.undo_triage();
        assert!(source.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
