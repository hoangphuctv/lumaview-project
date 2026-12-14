const CROP_MIN_SIZE: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CropHandle {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CropHit {
    Move,
    Resize(CropHandle),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CropDragMode {
    New,
    Move,
    Resize(CropHandle),
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct CropDrag {
    pub mode: CropDragMode,
    pub start_image: (f64, f64),
    pub start_rect: (u32, u32, u32, u32),
}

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

pub(crate) fn hit_test(
    rect: (u32, u32, u32, u32),
    point: (f64, f64),
    tolerance: f64,
) -> Option<CropHit> {
    let (x, y, w, h) = rect;
    if w == 0 || h == 0 {
        return None;
    }

    let left = x as f64;
    let top = y as f64;
    let right = (x + w) as f64;
    let bottom = (y + h) as f64;
    let (px, py) = point;

    if px < left - tolerance
        || px > right + tolerance
        || py < top - tolerance
        || py > bottom + tolerance
    {
        return None;
    }

    let near_left = (px - left).abs() <= tolerance;
    let near_right = (px - right).abs() <= tolerance;
    let near_top = (py - top).abs() <= tolerance;
    let near_bottom = (py - bottom).abs() <= tolerance;

    let handle = match (near_left, near_right, near_top, near_bottom) {
        (true, _, true, _) => Some(CropHandle::TopLeft),
        (_, true, true, _) => Some(CropHandle::TopRight),
        (true, _, _, true) => Some(CropHandle::BottomLeft),
        (_, true, _, true) => Some(CropHandle::BottomRight),
        (true, _, _, _) => Some(CropHandle::Left),
        (_, true, _, _) => Some(CropHandle::Right),
        (_, _, true, _) => Some(CropHandle::Top),
        (_, _, _, true) => Some(CropHandle::Bottom),
        _ => None,
    };

    match handle {
        Some(handle) => Some(CropHit::Resize(handle)),
        None if px >= left && px <= right && py >= top && py <= bottom => Some(CropHit::Move),
        None => None,
    }
}

pub(crate) fn moved_crop(
    rect: (u32, u32, u32, u32),
    dx: f64,
    dy: f64,
    bounds: (u32, u32),
) -> (u32, u32, u32, u32) {
    let (x, y, w, h) = rect;
    let max_x = bounds.0.saturating_sub(w) as f64;
    let max_y = bounds.1.saturating_sub(h) as f64;
    let nx = (x as f64 + dx).round().clamp(0.0, max_x) as u32;
    let ny = (y as f64 + dy).round().clamp(0.0, max_y) as u32;
    (nx, ny, w, h)
}

pub(crate) fn resized_crop(
    rect: (u32, u32, u32, u32),
    handle: CropHandle,
    pointer: (f64, f64),
    bounds: (u32, u32),
    ratio: CropRatio,
) -> (u32, u32, u32, u32) {
    match ratio.value() {
        Some(target) => resize_with_ratio(rect, handle, pointer, bounds, target),
        None => resize_free(rect, handle, pointer, bounds),
    }
}

fn resize_free(
    rect: (u32, u32, u32, u32),
    handle: CropHandle,
    pointer: (f64, f64),
    bounds: (u32, u32),
) -> (u32, u32, u32, u32) {
    let (x, y, w, h) = rect;
    let left = x as f64;
    let top = y as f64;
    let right = (x + w) as f64;
    let bottom = (y + h) as f64;
    let min_w = CROP_MIN_SIZE.min(bounds.0).max(1) as f64;
    let min_h = CROP_MIN_SIZE.min(bounds.1).max(1) as f64;
    let px = pointer.0.clamp(0.0, bounds.0 as f64);
    let py = pointer.1.clamp(0.0, bounds.1 as f64);

    let mut new_left = left;
    let mut new_top = top;
    let mut new_right = right;
    let mut new_bottom = bottom;

    if touches_left(handle) {
        new_left = px.min(right - min_w).max(0.0);
    }
    if touches_right(handle) {
        new_right = px.max(left + min_w).min(bounds.0 as f64);
    }
    if touches_top(handle) {
        new_top = py.min(bottom - min_h).max(0.0);
    }
    if touches_bottom(handle) {
        new_bottom = py.max(top + min_h).min(bounds.1 as f64);
    }

    from_edges(new_left, new_top, new_right, new_bottom, bounds)
}

fn resize_with_ratio(
    rect: (u32, u32, u32, u32),
    handle: CropHandle,
    pointer: (f64, f64),
    bounds: (u32, u32),
    ratio: f64,
) -> (u32, u32, u32, u32) {
    let (x, y, w, h) = rect;
    let left = x as f64;
    let top = y as f64;
    let right = (x + w) as f64;
    let bottom = (y + h) as f64;
    let min_w = CROP_MIN_SIZE.min(bounds.0).max(1) as f64;
    let min_h = CROP_MIN_SIZE.min(bounds.1).max(1) as f64;
    let px = pointer.0.clamp(0.0, bounds.0 as f64);
    let py = pointer.1.clamp(0.0, bounds.1 as f64);

    match handle {
        CropHandle::TopLeft
        | CropHandle::TopRight
        | CropHandle::BottomLeft
        | CropHandle::BottomRight => {
            let (anchor_x, anchor_y, sx, sy) = match handle {
                CropHandle::TopLeft => (right, bottom, -1.0, -1.0),
                CropHandle::TopRight => (left, bottom, 1.0, -1.0),
                CropHandle::BottomLeft => (right, top, -1.0, 1.0),
                _ => (left, top, 1.0, 1.0),
            };

            let mut new_w = ((px - anchor_x) * sx).max(min_w);
            let mut new_h = ((py - anchor_y) * sy).max(min_h);
            fit_ratio(&mut new_w, &mut new_h, ratio);
            if new_h < min_h {
                new_h = min_h;
                new_w = new_h * ratio;
            }
            if new_w < min_w {
                new_w = min_w;
                new_h = new_w / ratio;
            }

            let max_w = if sx > 0.0 {
                bounds.0 as f64 - anchor_x
            } else {
                anchor_x
            };
            let max_h = if sy > 0.0 {
                bounds.1 as f64 - anchor_y
            } else {
                anchor_y
            };
            let factor = (max_w / new_w).min(max_h / new_h).min(1.0);
            new_w *= factor;
            new_h *= factor;

            let new_left = if sx > 0.0 { anchor_x } else { anchor_x - new_w };
            let new_top = if sy > 0.0 { anchor_y } else { anchor_y - new_h };

            from_edges(new_left, new_top, new_left + new_w, new_top + new_h, bounds)
        }
        CropHandle::Left | CropHandle::Right => {
            let center_y = top + h as f64 / 2.0;
            let max_w = if handle == CropHandle::Left {
                right
            } else {
                bounds.0 as f64 - left
            };
            let drag_width = if handle == CropHandle::Left {
                right - px
            } else {
                px - left
            };
            let mut new_w = drag_width.max(min_w).min(max_w);
            let mut new_h = new_w / ratio;
            if new_h > bounds.1 as f64 {
                new_h = bounds.1 as f64;
                new_w = new_h * ratio;
            }
            if new_h < min_h {
                new_h = min_h;
                new_w = new_h * ratio;
            }

            let new_left = if handle == CropHandle::Left {
                right - new_w
            } else {
                left
            };
            let new_top = (center_y - new_h / 2.0).clamp(0.0, bounds.1 as f64 - new_h);

            from_edges(new_left, new_top, new_left + new_w, new_top + new_h, bounds)
        }
        CropHandle::Top | CropHandle::Bottom => {
            let center_x = left + w as f64 / 2.0;
            let max_h = if handle == CropHandle::Top {
                bottom
            } else {
                bounds.1 as f64 - top
            };
            let drag_height = if handle == CropHandle::Top {
                bottom - py
            } else {
                py - top
            };
            let mut new_h = drag_height.max(min_h).min(max_h);
            let mut new_w = new_h * ratio;
            if new_w > bounds.0 as f64 {
                new_w = bounds.0 as f64;
                new_h = new_w / ratio;
            }
            if new_w < min_w {
                new_w = min_w;
                new_h = new_w / ratio;
            }

            let new_top = if handle == CropHandle::Top {
                bottom - new_h
            } else {
                top
            };
            let new_left = (center_x - new_w / 2.0).clamp(0.0, bounds.0 as f64 - new_w);

            from_edges(new_left, new_top, new_left + new_w, new_top + new_h, bounds)
        }
    }
}

fn touches_left(handle: CropHandle) -> bool {
    matches!(
        handle,
        CropHandle::Left | CropHandle::TopLeft | CropHandle::BottomLeft
    )
}

fn touches_right(handle: CropHandle) -> bool {
    matches!(
        handle,
        CropHandle::Right | CropHandle::TopRight | CropHandle::BottomRight
    )
}

fn touches_top(handle: CropHandle) -> bool {
    matches!(
        handle,
        CropHandle::Top | CropHandle::TopLeft | CropHandle::TopRight
    )
}

fn touches_bottom(handle: CropHandle) -> bool {
    matches!(
        handle,
        CropHandle::Bottom | CropHandle::BottomLeft | CropHandle::BottomRight
    )
}

fn fit_ratio(width: &mut f64, height: &mut f64, ratio: f64) {
    if *width / *height > ratio {
        *width = *height * ratio;
    } else {
        *height = *width / ratio;
    }
}

fn from_edges(
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
    bounds: (u32, u32),
) -> (u32, u32, u32, u32) {
    if bounds.0 == 0 || bounds.1 == 0 {
        return (0, 0, 0, 0);
    }
    let x = left.round().clamp(0.0, bounds.0.saturating_sub(1) as f64) as u32;
    let y = top.round().clamp(0.0, bounds.1.saturating_sub(1) as f64) as u32;

    // Round the size instead of both edges: rounding edges independently can
    // distort the crop ratio by a pixel or two.
    let max_w = bounds.0 - x;
    let max_h = bounds.1 - y;
    let w = (right - left).round().clamp(1.0, max_w as f64) as u32;
    let h = (bottom - top).round().clamp(1.0, max_h as f64) as u32;

    (x, y, w, h)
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

    #[test]
    fn hit_test_finds_handles_and_inside() {
        let rect = (100, 100, 200, 100);
        assert_eq!(
            hit_test(rect, (100.0, 100.0), 8.0),
            Some(CropHit::Resize(CropHandle::TopLeft))
        );
        assert_eq!(
            hit_test(rect, (300.0, 200.0), 8.0),
            Some(CropHit::Resize(CropHandle::BottomRight))
        );
        assert_eq!(
            hit_test(rect, (200.0, 100.0), 8.0),
            Some(CropHit::Resize(CropHandle::Top))
        );
        assert_eq!(
            hit_test(rect, (300.0, 150.0), 8.0),
            Some(CropHit::Resize(CropHandle::Right))
        );
        assert_eq!(hit_test(rect, (200.0, 150.0), 8.0), Some(CropHit::Move));
        assert_eq!(hit_test(rect, (50.0, 150.0), 8.0), None);
    }

    #[test]
    fn moving_crop_is_clamped_to_bounds() {
        assert_eq!(
            moved_crop((10, 10, 50, 50), 1000.0, -1000.0, (200, 100)),
            (150, 0, 50, 50)
        );
    }

    #[test]
    fn free_resize_updates_dragged_edges() {
        assert_eq!(
            resized_crop(
                (0, 0, 100, 100),
                CropHandle::BottomRight,
                (50.0, 40.0),
                (200, 200),
                CropRatio::Free
            ),
            (0, 0, 50, 40)
        );
        assert_eq!(
            resized_crop(
                (20, 20, 100, 80),
                CropHandle::Left,
                (-50.0, 60.0),
                (200, 200),
                CropRatio::Free
            ),
            (0, 20, 120, 80)
        );
        assert_eq!(
            resized_crop(
                (0, 0, 100, 100),
                CropHandle::BottomRight,
                (0.0, 0.0),
                (200, 200),
                CropRatio::Free
            ),
            (0, 0, CROP_MIN_SIZE, CROP_MIN_SIZE)
        );
    }

    #[test]
    fn ratio_resize_keeps_ratio_and_bounds() {
        assert_eq!(
            resized_crop(
                (0, 0, 100, 100),
                CropHandle::BottomRight,
                (100.0, 50.0),
                (200, 200),
                CropRatio::Square
            ),
            (0, 0, 50, 50)
        );
        assert_eq!(
            resized_crop(
                (0, 0, 100, 100),
                CropHandle::BottomRight,
                (500.0, 500.0),
                (200, 200),
                CropRatio::Square
            ),
            (0, 0, 200, 200)
        );

        let (_, _, w, h) = resized_crop(
            (50, 50, 100, 100),
            CropHandle::Left,
            (100.0, 100.0),
            (300, 300),
            CropRatio::Square,
        );
        assert!((w as f64 / h as f64 - 1.0).abs() < 0.01);

        let (_, _, w, h) = resized_crop(
            (50, 50, 160, 90),
            CropHandle::Top,
            (130.0, 100.0),
            (300, 300),
            CropRatio::SixteenNine,
        );
        assert!((w as f64 / h as f64 - 16.0 / 9.0).abs() < 0.01);
    }
}
