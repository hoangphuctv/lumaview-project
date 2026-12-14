#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CropRatio {
    Square,
    FourThree,
    SixteenNine,
    Free,
}

impl CropRatio {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Square => "1:1",
            Self::FourThree => "4:3",
            Self::SixteenNine => "16:9",
            Self::Free => "Free",
        }
    }
    pub(crate) fn value(self) -> Option<f64> {
        match self {
            Self::Square => Some(1.0),
            Self::FourThree => Some(4.0 / 3.0),
            Self::SixteenNine => Some(16.0 / 9.0),
            Self::Free => None,
        }
    }
}

pub(crate) fn centered_crop(width: u32, height: u32, ratio: CropRatio) -> (u32, u32, u32, u32) {
    if width == 0 || height == 0 {
        return (0, 0, 0, 0);
    }
    let target = ratio.value().unwrap_or(width as f64 / height as f64);
    let (mut w, mut h) = (width as f64, height as f64);
    if w / h > target {
        w = (h * target).round();
    } else {
        h = (w / target).round();
    }
    let w = (w as u32).clamp(1, width);
    let h = (h as u32).clamp(1, height);
    ((width - w) / 2, (height - h) / 2, w, h)
}

pub(crate) fn crop_from_drag(
    start: (f64, f64),
    end: (f64, f64),
    width: u32,
    height: u32,
    ratio: CropRatio,
) -> (u32, u32, u32, u32) {
    if width == 0 || height == 0 {
        return (0, 0, 0, 0);
    }
    let mut x0 = start.0.min(end.0).clamp(0.0, width as f64);
    let mut y0 = start.1.min(end.1).clamp(0.0, height as f64);
    let mut w = (start.0 - end.0).abs().max(1.0).min(width as f64);
    let mut h = (start.1 - end.1).abs().max(1.0).min(height as f64);
    if let Some(target) = ratio.value() {
        if w / h > target {
            w = h * target;
        } else {
            h = w / target;
        }
        if x0 + w > width as f64 {
            x0 = width as f64 - w;
        }
        if y0 + h > height as f64 {
            y0 = height as f64 - h;
        }
    }
    (
        x0.round() as u32,
        y0.round() as u32,
        (w.round() as u32).max(1),
        (h.round() as u32).max(1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn centered_presets_have_expected_ratio() {
        assert_eq!(
            centered_crop(1600, 1000, CropRatio::Square),
            (300, 0, 1000, 1000)
        );
        let (_, _, w, h) = centered_crop(1600, 1000, CropRatio::SixteenNine);
        assert!((w as f64 / h as f64 - 16.0 / 9.0).abs() < 0.01);
    }
    #[test]
    fn drag_is_clamped_and_constrained() {
        assert_eq!(
            crop_from_drag((-10.0, -10.0), (200.0, 100.0), 100, 100, CropRatio::Square),
            (0, 0, 100, 100)
        );
    }
}
