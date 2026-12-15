use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::{App, debug_log};

pub(crate) const TRASH_DIR: &str = ".lumaview-trash";

/// One safe-delete operation kept on the undo stack.
#[derive(Debug, Clone)]
pub(crate) struct TrashedEntry {
    pub(crate) original: PathBuf,
    pub(crate) trash_path: PathBuf,
    pub(crate) index: usize,
}

/// Picks a non-existing destination inside `trash_dir`, appending `-2`, `-3`, ...
/// before the extension when a file with the same name is already there.
pub(crate) fn unique_trash_path(trash_dir: &Path, file_name: &OsStr) -> PathBuf {
    let candidate = trash_dir.join(file_name);
    if !candidate.exists() {
        return candidate;
    }

    let stem = Path::new(file_name)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("image");
    let ext = Path::new(file_name)
        .extension()
        .and_then(|ext| ext.to_str());

    let mut counter = 2;
    loop {
        let name = match ext {
            Some(ext) => format!("{stem}-{counter}.{ext}"),
            None => format!("{stem}-{counter}"),
        };
        let candidate = trash_dir.join(name);
        if !candidate.exists() {
            return candidate;
        }
        counter += 1;
    }
}

/// Moves `path` into a hidden `.lumaview-trash` folder next to it.
/// Same-directory rename is atomic and does not re-encode or copy pixels.
pub(crate) fn move_to_trash(path: &Path) -> std::io::Result<PathBuf> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path.file_name().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "path has no file name")
    })?;

    // The trash folder lives next to the file, so the move stays on the same
    // volume and never blocks on a cross-device copy of a large image.
    let trash_dir = parent.join(TRASH_DIR);
    std::fs::create_dir_all(&trash_dir)?;
    let destination = unique_trash_path(&trash_dir, file_name);
    std::fs::rename(path, &destination)?;
    Ok(destination)
}

/// Restores a trashed file, refusing to overwrite anything recreated at the
/// original path in the meantime.
pub(crate) fn restore_from_trash(entry: &TrashedEntry) -> std::io::Result<()> {
    if entry.original.exists() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "original path already exists",
        ));
    }
    if let Some(parent) = entry.original.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::rename(&entry.trash_path, &entry.original)
}

impl App {
    fn path_key(path: &Path) -> PathBuf {
        path.to_path_buf()
    }

    pub(crate) fn delete_current_image(&mut self) {
        let Some(path) = self.images.get(self.image_index).cloned() else {
            self.status_notice = Some("Delete: no image".to_string());
            self.update_window_title();
            return;
        };
        let index = self.image_index;
        let started = Instant::now();

        let trash_path = match move_to_trash(&path) {
            Ok(trash_path) => trash_path,
            Err(error) => {
                self.status_notice = Some(format!("Delete failed: {error}"));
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
        self.triage_undo.push(TrashedEntry {
            original: path.clone(),
            trash_path,
            index,
        });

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
            self.render_scaled = None;
            self.render_scaled_size = None;
            self.render_scaled_filter = None;
            self.gif_frames.clear();
            self.gif_delays.clear();
            self.gif_frame_index = 0;
            self.gif_next_frame = None;
            self.status_notice = Some(format!("Deleted {name} - Ctrl/Cmd+Z to undo"));
        } else {
            self.image_index = index.min(self.images.len() - 1);
            if self.gallery_mode {
                self.gallery_scroll = 0.0;
                self.scroll_gallery_to_index(self.image_index);
                self.status_notice = Some(format!("Deleted {name} - Ctrl/Cmd+Z to undo"));
            } else {
                let next_path = self.images[self.image_index].clone();
                self.load_image(next_path.to_string_lossy().as_ref());
                self.status_notice = Some(format!("Deleted {name} - Ctrl/Cmd+Z to undo"));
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
            self.status_notice = Some("Undo: nothing to undo".to_string());
            self.update_window_title();
            return;
        };
        let started = Instant::now();

        if let Err(error) = restore_from_trash(&entry) {
            self.status_notice = Some(format!("Undo failed: {error}"));
            self.triage_undo.push(entry);
            self.update_window_title();
            if self.verbose {
                debug_log(format!("[DEBUG] triage undo failed: {error}"));
            }
            return;
        }

        let restored = entry.original.clone();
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
            self.status_notice = Some(format!("Undo: restored {name}"));
        } else {
            self.load_image(restored.to_string_lossy().as_ref());
            self.status_notice = Some(format!("Undo: restored {name}"));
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
    fn unique_trash_path_avoids_collisions() {
        let dir = unique_dir("unique");
        std::fs::write(dir.join("a.jpg"), b"1").unwrap();
        assert_eq!(
            unique_trash_path(&dir, OsStr::new("a.jpg")),
            dir.join("a-2.jpg")
        );
        std::fs::write(dir.join("a-2.jpg"), b"2").unwrap();
        assert_eq!(
            unique_trash_path(&dir, OsStr::new("a.jpg")),
            dir.join("a-3.jpg")
        );
        assert_eq!(
            unique_trash_path(&dir, OsStr::new("b.jpg")),
            dir.join("b.jpg")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_moves_to_trash_and_selects_next() {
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
        assert!(dir.join(TRASH_DIR).join("a.png").exists());
        assert_eq!(app.images, vec![second.clone()]);
        assert_eq!(app.image_index, 0);
        assert_eq!(app.triage_undo.len(), 1);
        assert!(app.status_notice.as_deref().unwrap().contains("undo"));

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

        let _ = std::fs::remove_dir_all(&dir);
    }
}
