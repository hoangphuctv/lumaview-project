use std::time::{Duration, Instant};

use crate::renderer::TransitionEffect;
use crate::{App, debug_log};

/// How long each slide is shown before advancing automatically.
const SLIDESHOW_INTERVAL: Duration = Duration::from_secs(3);

fn random_effect() -> TransitionEffect {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::time::{SystemTime, UNIX_EPOCH};

    let mut hasher = RandomState::new().build_hasher();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    hasher.write_u128(nanos);
    match hasher.finish() % 3 {
        0 => TransitionEffect::Fade,
        1 => TransitionEffect::SlideLeft,
        _ => TransitionEffect::SlideRight,
    }
}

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
        let effect = random_effect();
        self.load_image_with_transition(path.to_string_lossy().as_ref(), effect);
        self.reset_view();

        // Schedule the next advance 3s after the transition finishes, so the
        // animation time does not eat into the per-image display interval.
        // Using the transition's own start time keeps the timing independent
        // of how long loading or the event loop took.
        let transition_start = self
            .crossfade
            .as_ref()
            .map_or_else(Instant::now, |crossfade| crossfade.start);
        let duration = self.crossfade.as_ref().map_or_else(
            || Duration::ZERO,
            |crossfade| crossfade.duration(),
        );
        self.slideshow_next = Some(transition_start + duration + SLIDESHOW_INTERVAL);

        if self.verbose {
            debug_log(format!(
                "[DEBUG] slideshow: advanced to image {} with {:?}",
                self.image_index, effect
            ));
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
                self.toolbar_visible = true;
            }
            if let Some(window) = self.window {
                window.request_redraw();
            }
        }
    }
}
