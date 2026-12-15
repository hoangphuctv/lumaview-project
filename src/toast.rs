use std::time::{Duration, Instant};

use crate::App;

/// How long a toast stays on screen before fading out automatically.
pub(crate) const TOAST_DURATION: Duration = Duration::from_millis(2400);

impl App {
    /// Shows a transient on-screen toast and schedules its auto-dismiss.
    pub(crate) fn show_toast(&mut self, message: impl Into<String>) {
        self.status_notice = Some(message.into());
        self.toast_deadline = Some(Instant::now() + TOAST_DURATION);
        if let Some(window) = self.window {
            window.request_redraw();
        }
    }

    /// Hides the current toast immediately.
    pub(crate) fn clear_toast(&mut self) {
        self.status_notice = None;
        self.toast_deadline = None;
    }

    /// Returns the toast text only while it has not expired yet.
    pub(crate) fn active_toast(&self) -> Option<&str> {
        let deadline = self.toast_deadline?;
        if Instant::now() < deadline {
            self.status_notice.as_deref()
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toast_expires_after_duration() {
        let mut app = App::new();
        app.show_toast("Copied #112233");
        assert_eq!(app.active_toast(), Some("Copied #112233"));
        app.toast_deadline = Some(Instant::now() - Duration::from_millis(1));
        assert_eq!(app.active_toast(), None);
    }

    #[test]
    fn clear_toast_removes_notice() {
        let mut app = App::new();
        app.show_toast("hello");
        app.clear_toast();
        assert!(app.status_notice.is_none());
        assert_eq!(app.active_toast(), None);
    }
}
