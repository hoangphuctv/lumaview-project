use crate::scale::fit_scale;
use crate::{App, debug_log};

/// Applies the viewer's rotation (clockwise) followed by horizontal/vertical
/// flip to produce a transformed `DynamicImage` (used when saving/cropping).
pub(crate) fn apply_view_transform(
    image: &image::DynamicImage,
    rotation: i32,
    flip_h: bool,
    flip_v: bool,
) -> image::DynamicImage {
    let mut transformed = match rotation.rem_euclid(360) {
        90 => image.rotate90(),
        180 => image.rotate180(),
        270 => image.rotate270(),
        _ => image.clone(),
    };
    if flip_h {
        transformed = transformed.fliph();
    }
    if flip_v {
        transformed = transformed.flipv();
    }
    transformed
}

/// Converts and transforms `image` into an `RgbaImage` for rendering, flipping
/// in place to avoid extra pixel-buffer allocations.
pub(crate) fn apply_view_transform_rgba(
    image: &image::DynamicImage,
    rotation: i32,
    flip_h: bool,
    flip_v: bool,
) -> image::RgbaImage {
    let mut rgba = match rotation.rem_euclid(360) {
        90 => image.rotate90().to_rgba8(),
        180 => image.rotate180().to_rgba8(),
        270 => image.rotate270().to_rgba8(),
        _ => image.to_rgba8(),
    };
    if flip_h {
        image::imageops::flip_horizontal_in_place(&mut rgba);
    }
    if flip_v {
        image::imageops::flip_vertical_in_place(&mut rgba);
    }
    rgba
}

impl App {
    pub(crate) fn reset_view(&mut self) {
        let transform_changed = self.rotation != 0 || self.flip_h || self.flip_v;
        self.zoom = 1.0;
        self.target_zoom = 1.0;
        self.fit_to_window = true;
        self.rotation = 0;
        self.flip_h = false;
        self.flip_v = false;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
        self.zoom_anchor = None;

        if transform_changed {
            self.render_scaled = None;
            self.render_scaled_size = None;
            self.render_scaled_filter = None;
        }

        if self.verbose {
            debug_log("[DEBUG] view reset: zoom=100%, rotation=0, flip=(false, false)".to_string());
        }

        if let Some(window) = self.window {
            window.request_redraw();
        }
    }

    pub(crate) fn toggle_actual_size(&mut self) {
        self.pause_slideshow();
        self.zoom_anchor = None;
        self.pan_x = 0.0;
        self.pan_y = 0.0;

        if self.fit_to_window || (self.zoom - 1.0).abs() > 0.01 {
            self.fit_to_window = false;
            self.zoom = 1.0;
            self.target_zoom = 1.0;
            self.show_toast("Zoom: 100% (Actual size)".to_string());
        } else {
            self.fit_to_window = true;
            self.zoom = 1.0;
            self.target_zoom = 1.0;
            self.show_toast("Zoom: Fit".to_string());
        }

        if self.verbose {
            debug_log(format!(
                "[DEBUG] toggle actual size: fit_to_window={}, zoom={:.2}",
                self.fit_to_window, self.zoom
            ));
        }

        self.update_window_title();
        if let Some(window) = self.window {
            window.request_redraw();
        }
    }

    pub(crate) fn toggle_always_on_top(&mut self) {
        self.always_on_top = !self.always_on_top;
        if let Some(window) = self.window {
            window.set_window_level(if self.always_on_top {
                winit::window::WindowLevel::AlwaysOnTop
            } else {
                winit::window::WindowLevel::Normal
            });
            window.request_redraw();
        }
        self.show_toast(if self.always_on_top {
            "Always on top: ON".to_string()
        } else {
            "Always on top: OFF".to_string()
        });
        self.update_window_title();
        if self.verbose {
            debug_log(format!("[DEBUG] always_on_top: {}", self.always_on_top));
        }
    }

    pub(crate) fn rotate(&mut self, degrees: i32) {
        self.pause_slideshow();
        if degrees.rem_euclid(180) == 90 {
            std::mem::swap(&mut self.flip_h, &mut self.flip_v);
        }
        self.rotation = (self.rotation + degrees).rem_euclid(360);
        self.render_rgba = None;
        self.render_rgba_rotation = self.rotation;
        self.render_rgba_flip_h = self.flip_h;
        self.render_rgba_flip_v = self.flip_v;
        self.render_scaled = None;
        self.render_scaled_size = None;
        self.render_scaled_filter = None;

        if self.verbose {
            debug_log(format!(
                "[DEBUG] rotation: {} degrees, flip=({}, {})",
                self.rotation, self.flip_h, self.flip_v
            ));
        }

        if let Some(window) = self.window {
            window.request_redraw();
        }
    }

    pub(crate) fn flip_horizontal(&mut self) {
        self.pause_slideshow();
        let prev_flip_h = self.flip_h;
        self.flip_h = !self.flip_h;

        // Flip the cached RGBA buffer in place when it already matches the
        // previous transform so flipping is zero-allocation on the hot path.
        if let Some(rgba) = self.render_rgba.as_mut()
            && self.render_rgba_rotation == self.rotation
            && self.render_rgba_flip_h == prev_flip_h
            && self.render_rgba_flip_v == self.flip_v
        {
            image::imageops::flip_horizontal_in_place(rgba);
            self.render_rgba_flip_h = self.flip_h;
        } else {
            self.render_rgba = None;
        }
        self.render_scaled = None;
        self.render_scaled_size = None;
        self.render_scaled_filter = None;

        if self.verbose {
            debug_log(format!(
                "[DEBUG] flip horizontal: ({}, {})",
                self.flip_h, self.flip_v
            ));
        }

        if let Some(window) = self.window {
            window.request_redraw();
        }
    }

    pub(crate) fn flip_vertical(&mut self) {
        self.pause_slideshow();
        let prev_flip_v = self.flip_v;
        self.flip_v = !self.flip_v;

        if let Some(rgba) = self.render_rgba.as_mut()
            && self.render_rgba_rotation == self.rotation
            && self.render_rgba_flip_h == self.flip_h
            && self.render_rgba_flip_v == prev_flip_v
        {
            image::imageops::flip_vertical_in_place(rgba);
            self.render_rgba_flip_v = self.flip_v;
        } else {
            self.render_rgba = None;
        }
        self.render_scaled = None;
        self.render_scaled_size = None;
        self.render_scaled_filter = None;

        if self.verbose {
            debug_log(format!(
                "[DEBUG] flip vertical: ({}, {})",
                self.flip_h, self.flip_v
            ));
        }

        if let Some(window) = self.window {
            window.request_redraw();
        }
    }

    fn physical_scale(&self, zoom: f64) -> Option<f64> {
        let window = self.window?;
        let image = self.image.as_ref()?;
        let size = window.inner_size();

        let (src_w, src_h) = match self.rotation.rem_euclid(360) {
            90 | 270 => (image.height(), image.width()),
            _ => (image.width(), image.height()),
        };

        if src_w == 0 || src_h == 0 {
            return None;
        }

        Some(if self.fit_to_window {
            fit_scale(src_w, src_h, size.width, size.height)
        } else {
            zoom
        })
    }

    /// Scale in logical units, used by pan and crop math.
    pub(crate) fn render_scale(&self, zoom: f64) -> Option<f64> {
        let scale_factor = self.window?.scale_factor();
        self.physical_scale(zoom).map(|scale| scale / scale_factor)
    }

    pub(crate) fn zoom_percent(&self) -> f64 {
        self.physical_scale(self.zoom)
            .map(|scale| scale * 100.0)
            .unwrap_or(self.zoom * 100.0)
    }

    pub(crate) fn update_zoom_anchor(&mut self) {
        let Some((cursor_x, cursor_y, image_x, image_y)) = self.zoom_anchor else {
            return;
        };

        let Some(window) = self.window else {
            return;
        };

        let Some(scale) = self.render_scale(self.zoom) else {
            return;
        };

        let scale_factor = window.scale_factor();
        let size = window.inner_size();

        let center_x = size.width as f64 / scale_factor / 2.0;
        let center_y = size.height as f64 / scale_factor / 2.0;

        self.pan_x = cursor_x - center_x - image_x * scale;
        self.pan_y = cursor_y - center_y - image_y * scale;
    }

    pub(crate) fn zoom_by(&mut self, factor: f64) {
        self.pause_slideshow();
        self.zoom_anchor = None;
        let old_scale = self.physical_scale(self.target_zoom).unwrap_or(1.0);
        let new_zoom = (old_scale * factor).clamp(0.05, 20.0);

        // Leaving fit mode: animate from the scale that is currently shown
        // instead of jumping to zoom == 1.0.
        if self.fit_to_window {
            self.zoom = old_scale;
            self.fit_to_window = false;
        }

        if let Some(window) = self.window
            && old_scale > 0.0
            && new_zoom > 0.0
        {
            let scale_factor = window.scale_factor();
            let size = window.inner_size();
            let logical_width = size.width as f64 / scale_factor;
            let logical_height = size.height as f64 / scale_factor;
            let center_x = logical_width / 2.0;
            let center_y = logical_height / 2.0;

            let cursor_dx = self.cursor_x - center_x;
            let cursor_dy = self.cursor_y - center_y;

            let scale_ratio = new_zoom / old_scale;

            self.pan_x = cursor_dx - (cursor_dx - self.pan_x) * scale_ratio;
            self.pan_y = cursor_dy - (cursor_dy - self.pan_y) * scale_ratio;
        }

        self.target_zoom = new_zoom;

        if self.verbose {
            debug_log(format!(
                "[DEBUG] zoom target: {:.0}%, pan=({:.1}, {:.1})",
                self.target_zoom * 100.0,
                self.pan_x,
                self.pan_y
            ));
        }

        if let Some(window) = self.window {
            window.request_redraw();
        }
    }

    pub(crate) fn zoom_at_cursor(&mut self, factor: f64) {
        self.pause_slideshow();
        let old_scale = match self.render_scale(self.zoom) {
            Some(scale) if scale > 0.0 => scale,
            _ => {
                self.zoom_by(factor);
                return;
            }
        };

        let Some(window) = self.window else {
            self.zoom_by(factor);
            return;
        };

        let scale_factor = window.scale_factor();
        let size = window.inner_size();

        let center_x = size.width as f64 / scale_factor / 2.0;
        let center_y = size.height as f64 / scale_factor / 2.0;

        let image_x = (self.cursor_x - center_x - self.pan_x) / old_scale;
        let image_y = (self.cursor_y - center_y - self.pan_y) / old_scale;

        self.zoom_anchor = Some((self.cursor_x, self.cursor_y, image_x, image_y));

        let base = self
            .physical_scale(self.target_zoom)
            .unwrap_or(self.target_zoom);

        if self.fit_to_window {
            self.zoom = base;
            self.fit_to_window = false;
        }

        self.target_zoom = (base * factor).clamp(0.05, 20.0);

        if self.verbose {
            debug_log(format!(
                "[DEBUG] cursor zoom target: {:.0}%, anchor=({:.1}, {:.1})",
                self.target_zoom * 100.0,
                image_x,
                image_y
            ));
        }

        if let Some(window) = self.window {
            window.request_redraw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, Rgba, RgbaImage};
    use std::sync::Arc;

    fn sample_2x2() -> DynamicImage {
        // [A, B]
        // [C, D]
        let mut img = RgbaImage::new(2, 2);
        img.put_pixel(0, 0, Rgba([10, 0, 0, 255])); // A
        img.put_pixel(1, 0, Rgba([20, 0, 0, 255])); // B
        img.put_pixel(0, 1, Rgba([30, 0, 0, 255])); // C
        img.put_pixel(1, 1, Rgba([40, 0, 0, 255])); // D
        DynamicImage::ImageRgba8(img)
    }

    fn grid_reds(rgba: &RgbaImage) -> [[u8; 2]; 2] {
        [
            [rgba.get_pixel(0, 0)[0], rgba.get_pixel(1, 0)[0]],
            [rgba.get_pixel(0, 1)[0], rgba.get_pixel(1, 1)[0]],
        ]
    }

    #[test]
    fn apply_view_transform_flips_and_matches_rgba_path() {
        let img = sample_2x2();
        for rotation in [0, 90, 180, 270] {
            for flip_h in [false, true] {
                for flip_v in [false, true] {
                    let dyn_rgba = apply_view_transform(&img, rotation, flip_h, flip_v).to_rgba8();
                    let fast_rgba = apply_view_transform_rgba(&img, rotation, flip_h, flip_v);
                    assert_eq!(dyn_rgba, fast_rgba);
                }
            }
        }

        assert_eq!(
            grid_reds(&apply_view_transform_rgba(&img, 0, true, false)),
            [[20, 10], [40, 30]]
        );
        assert_eq!(
            grid_reds(&apply_view_transform_rgba(&img, 0, false, true)),
            [[30, 40], [10, 20]]
        );
    }

    #[test]
    fn rotate_after_flip_rotates_the_displayed_image() {
        let img = sample_2x2();
        let mut app = App::new();
        app.image = Some(Arc::new(img.clone()));

        // Flip horizontal: [[20, 10], [40, 30]]
        app.flip_horizontal();
        let flipped = apply_view_transform_rgba(&img, app.rotation, app.flip_h, app.flip_v);
        assert_eq!(grid_reds(&flipped), [[20, 10], [40, 30]]);

        // Rotate 90 CW of [[20, 10], [40, 30]] -> [[40, 20], [30, 10]]
        app.rotate(90);
        let rotated = apply_view_transform_rgba(&img, app.rotation, app.flip_h, app.flip_v);
        assert_eq!(grid_reds(&rotated), [[40, 20], [30, 10]]);

        // Rotate 90 CCW returns to [[20, 10], [40, 30]]
        app.rotate(-90);
        let back = apply_view_transform_rgba(&img, app.rotation, app.flip_h, app.flip_v);
        assert_eq!(grid_reds(&back), [[20, 10], [40, 30]]);
    }

    #[test]
    fn flip_reuses_render_rgba_cache_in_place() {
        let img = sample_2x2();
        let mut app = App::new();
        app.image = Some(Arc::new(img.clone()));
        app.render_rgba = Some(apply_view_transform_rgba(&img, 0, false, false));
        app.render_rgba_rotation = 0;
        app.render_rgba_flip_h = false;
        app.render_rgba_flip_v = false;
        let ptr_before = app.render_rgba.as_ref().unwrap().as_raw().as_ptr();

        app.flip_horizontal();
        let cached = app.render_rgba.as_ref().expect("cache should be reused");
        assert_eq!(cached.as_raw().as_ptr(), ptr_before);
        assert_eq!(grid_reds(cached), [[20, 10], [40, 30]]);
        assert!(app.render_rgba_flip_h);

        app.flip_vertical();
        let cached = app.render_rgba.as_ref().expect("cache should be reused");
        assert_eq!(cached.as_raw().as_ptr(), ptr_before);
        assert_eq!(grid_reds(cached), [[40, 30], [20, 10]]);
        assert!(app.render_rgba_flip_v);
    }

    #[test]
    fn reset_view_clears_flips_and_invalidates_scaled_cache() {
        let img = sample_2x2();
        let mut app = App::new();
        app.image = Some(Arc::new(img.clone()));
        app.flip_horizontal();
        app.flip_vertical();
        app.render_scaled = Some(RgbaImage::new(2, 2));
        app.render_scaled_size = Some((2, 2));

        app.reset_view();
        assert_eq!(app.rotation, 0);
        assert!(!app.flip_h);
        assert!(!app.flip_v);
        assert!(app.render_scaled.is_none());
        assert!(app.render_scaled_size.is_none());
    }

    #[test]
    fn toggle_actual_size_switches_between_fit_and_100_percent() {
        let mut app = App::new();
        assert!(app.fit_to_window);
        assert_eq!(app.zoom, 1.0);

        // From Fit -> 100% Actual Size, clearing pan and zoom_anchor.
        app.pan_x = 42.0;
        app.pan_y = -18.0;
        app.zoom_anchor = Some((10.0, 20.0, 5.0, 5.0));
        app.toggle_actual_size();
        assert!(!app.fit_to_window);
        assert_eq!(app.zoom, 1.0);
        assert_eq!(app.target_zoom, 1.0);
        assert_eq!(app.pan_x, 0.0);
        assert_eq!(app.pan_y, 0.0);
        assert!(app.zoom_anchor.is_none());
        assert_eq!(
            app.status_notice.as_deref(),
            Some("Zoom: 100% (Actual size)")
        );

        // From 100% Actual Size -> Fit.
        app.toggle_actual_size();
        assert!(app.fit_to_window);
        assert_eq!(app.zoom, 1.0);
        assert_eq!(app.target_zoom, 1.0);
        assert_eq!(app.status_notice.as_deref(), Some("Zoom: Fit"));

        // From zoomed (e.g. 250%) -> 100% Actual Size first, then Fit.
        app.fit_to_window = false;
        app.zoom = 2.5;
        app.target_zoom = 2.5;
        app.toggle_actual_size();
        assert!(!app.fit_to_window);
        assert_eq!(app.zoom, 1.0);
        assert_eq!(app.target_zoom, 1.0);
        assert_eq!(
            app.status_notice.as_deref(),
            Some("Zoom: 100% (Actual size)")
        );

        app.toggle_actual_size();
        assert!(app.fit_to_window);
        assert_eq!(app.status_notice.as_deref(), Some("Zoom: Fit"));
    }
}
