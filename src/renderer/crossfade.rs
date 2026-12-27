use std::time::{Duration, Instant};

/// Visual effect used for a slideshow transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TransitionEffect {
    Fade,
    SlideLeft,
    SlideRight,
}

impl TransitionEffect {
    pub(crate) fn duration(self) -> Duration {
        match self {
            TransitionEffect::Fade => CROSSFADE_DURATION,
            TransitionEffect::SlideLeft | TransitionEffect::SlideRight => SLIDE_DURATION,
        }
    }
}


/// State for a transition between the previous and current image.
///
/// Both layers are scaled once and cached, so each animation frame only blends
/// or shifts two already-rendered layers instead of re-converting or re-scaling
/// images.
pub(crate) struct Crossfade {
    pub(crate) effect: TransitionEffect,
    pub(crate) prev_rgba: image::RgbaImage,
    pub(crate) prev_scaled: Option<image::RgbaImage>,
    pub(crate) prev_scaled_size: Option<(u32, u32)>,
    pub(crate) prev_scaled_filter: Option<image::imageops::FilterType>,
    pub(crate) fit_to_window: bool,
    pub(crate) zoom: f64,
    pub(crate) pan_x: f64,
    pub(crate) pan_y: f64,
    pub(crate) is_gif: bool,
    pub(crate) start: Instant,
    pub(crate) next_frame: Instant,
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
        effect: TransitionEffect,
    ) -> Self {
        let start = Instant::now();
        Self {
            effect,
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
        now.saturating_duration_since(self.start) >= self.duration()
    }

    pub(crate) fn duration(&self) -> Duration {
        self.effect.duration()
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

    /// Progress in 0..=1 eased with smoothstep for gentle transitions.
    pub(crate) fn eased_progress(&self, now: Instant) -> f64 {
        let elapsed = now.saturating_duration_since(self.start);
        let t = (elapsed.as_secs_f64() / self.duration().as_secs_f64()).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

/// How long each crossfade transition lasts.
pub(crate) const CROSSFADE_DURATION: Duration = Duration::from_millis(450);

/// How long each slide transition lasts.
pub(crate) const SLIDE_DURATION: Duration = Duration::from_millis(750);
