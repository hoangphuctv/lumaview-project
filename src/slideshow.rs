use std::time::{Duration, Instant};

use crate::{App, debug_log};

/// How long each slide is shown before advancing automatically.
const SLIDESHOW_INTERVAL: Duration = Duration::from_secs(3);

impl App {
    /// Toggles the slideshow on or off. When turned on, the first transition
    /// happens after the normal interval.
    pub(crate) fn toggle_slideshow(&mut self) {
        self.slideshow_active = !self.slideshow_active;

        if self.slideshow_active {
            // Reset the deadline so the first slide shows for the full interval.
            self.slideshow_next = Some(Instant::now() + SLIDESHOW_INTERVAL);
            self.show_toast(format!(
                "Slideshow on — {}s per image",
                SLIDESHOW_INTERVAL.as_secs()
            ));
        } else {
            self.slideshow_next = None;
            self.show_toast("Slideshow off".to_string());
        }

        if let Some(window) = self.window {
            window.request_redraw();
        }
    }

    /// Advances to the next image if the slideshow is active and the interval
    /// has elapsed. Returns true if an advance happened.
    pub(crate) fn update_slideshow(&mut self) -> bool {
        if !self.slideshow_active || self.images.is_empty() {
            return false;
        }

        let Some(deadline) = self.slideshow_next else {
            return false;
        };

        if Instant::now() < deadline {
            return false;
        }

        self.image_index = (self.image_index + 1) % self.images.len();
        let path = self.images[self.image_index].clone();
        self.load_image(path.to_string_lossy().as_ref());
        self.reset_view();

        // Schedule the next transition 3s from now (the moment we actually
        // advanced). Using Instant::now() — not the missed deadline — prevents
        // double-advancing when the event loop was asleep and woke up late.
        self.slideshow_next = Some(Instant::now() + SLIDESHOW_INTERVAL);

        if self.verbose {
            debug_log(format!("[DEBUG] slideshow: advanced to image {}", self.image_index));
        }

        if let Some(window) = self.window {
            window.request_redraw();
        }

        true
    }

    /// Pauses the slideshow when the user interacts with the view (zoom, pan,
    /// rotate, etc.) so it doesn't keep changing images under them.
    pub(crate) fn pause_slideshow(&mut self) {
        let had_crossfade = self.crossfade.take().is_some();
        if self.slideshow_active || had_crossfade {
            if self.slideshow_active {
                self.slideshow_active = false;
                self.slideshow_next = None;
            }
            if let Some(window) = self.window {
                window.request_redraw();
            }
        }
    }
}
