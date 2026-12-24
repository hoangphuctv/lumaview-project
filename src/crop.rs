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

pub(crate) const ARROW_COLOR: [u8; 3] = [255, 64, 64];
pub(crate) const RECT_COLOR: [u8; 3] = ARROW_COLOR;
const ARROW_HEAD_ANGLE: f64 = std::f64::consts::FRAC_PI_6;
const RECT_MIN_SIZE: f64 = 1.0;

fn default_annotation_scale(image_width: u32, image_height: u32) -> f64 {
    let min_dim = image_width.min(image_height).max(1) as f64;
    (min_dim * 0.035).clamp(10.0, 72.0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArrowHandle {
    Start,
    End,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Arrow {
    pub start: (f64, f64),
    pub end: (f64, f64),
    pub head_length: f64,
    pub head_angle: f64,
}

impl Arrow {
    pub(crate) fn new(
        start: (f64, f64),
        end: (f64, f64),
        image_width: u32,
        image_height: u32,
    ) -> Self {
        let head_length = default_annotation_scale(image_width, image_height);
        Self {
            start,
            end,
            head_length,
            head_angle: ARROW_HEAD_ANGLE,
        }
    }

    pub(crate) fn length(&self) -> f64 {
        let dx = self.end.0 - self.start.0;
        let dy = self.end.1 - self.start.1;
        (dx * dx + dy * dy).sqrt()
    }
}

pub(crate) fn arrow_thickness(arrow: &Arrow) -> f64 {
    (arrow.head_length * 0.18).clamp(1.5, 12.0)
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub thickness: f64,
}

impl Rect {
    pub(crate) fn new(
        start: (f64, f64),
        end: (f64, f64),
        image_width: u32,
        image_height: u32,
    ) -> Self {
        let thickness =
            (default_annotation_scale(image_width, image_height) * 0.18).clamp(1.5, 12.0);
        Self {
            x: start.0.min(end.0),
            y: start.1.min(end.1),
            width: (start.0 - end.0).abs(),
            height: (start.1 - end.1).abs(),
            thickness,
        }
    }

    pub(crate) fn right(&self) -> f64 {
        self.x + self.width
    }

    pub(crate) fn bottom(&self) -> f64 {
        self.y + self.height
    }
}

pub(crate) fn rect_thickness(rect: &Rect) -> f64 {
    rect.thickness
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RectHandle {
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
pub(crate) enum RectHit {
    None,
    Move,
    Resize(RectHandle),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RectDragMode {
    New,
    Move,
    Resize(RectHandle),
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct RectDrag {
    pub mode: RectDragMode,
    pub index: usize,
    pub start_image: (f64, f64),
    pub start_rect: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArrowHit {
    None,
    Start,
    End,
    Drag,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArrowDragMode {
    New,
    Move,
    Resize(ArrowHandle),
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ArrowDrag {
    pub mode: ArrowDragMode,
    pub index: usize,
    pub start_image: (f64, f64),
    pub start_arrow: Arrow,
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

/// Computes arrow head points given start and end points.
pub(crate) fn arrow_head_points(
    start: (f64, f64),
    end: (f64, f64),
    head_length: f64,
    head_angle: f64,
) -> [(f64, f64); 2] {
    let dx = end.0 - start.0;
    let dy = end.1 - start.1;
    let length = (dx * dx + dy * dy).sqrt();
    if length == 0.0 {
        return [end, end];
    }
    let ux = dx / length;
    let uy = dy / length;
    let cos_a = head_angle.cos();
    let sin_a = head_angle.sin();

    // Left wing point
    let lx = end.0 - head_length * (ux * cos_a - uy * sin_a);
    let ly = end.1 - head_length * (uy * cos_a + ux * sin_a);
    // Right wing point
    let rx = end.0 - head_length * (ux * cos_a + uy * sin_a);
    let ry = end.1 - head_length * (uy * cos_a - ux * sin_a);

    [(lx, ly), (rx, ry)]
}

/// Hit-tests an arrow against a point in image coordinates.
pub(crate) fn arrow_hit(arrow: &Arrow, point: (f64, f64), tolerance: f64) -> ArrowHit {
    let (ax, ay) = arrow.start;
    let (bx, by) = arrow.end;
    let (px, py) = point;

    // Distance from point to line segment
    let abx = bx - ax;
    let aby = by - ay;
    let apx = px - ax;
    let apy = py - ay;
    let ab_len_sq = abx * abx + aby * aby;

    if ab_len_sq == 0.0 {
        let dist = ((px - ax).powi(2) + (py - ay).powi(2)).sqrt();
        if dist <= tolerance {
            return ArrowHit::Drag;
        }
        return ArrowHit::None;
    }

    let t = (apx * abx + apy * aby) / ab_len_sq;
    let t = t.clamp(0.0, 1.0);
    let closest_x = ax + t * abx;
    let closest_y = ay + t * aby;
    let dist = ((px - closest_x).powi(2) + (py - closest_y).powi(2)).sqrt();

    if dist <= tolerance {
        // Check if close to start or end
        let dist_start = ((px - ax).powi(2) + (py - ay).powi(2)).sqrt();
        let dist_end = ((px - bx).powi(2) + (py - by).powi(2)).sqrt();
        if dist_start <= tolerance {
            return ArrowHit::Start;
        }
        if dist_end <= tolerance {
            return ArrowHit::End;
        }
        return ArrowHit::Drag;
    }

    ArrowHit::None
}

/// Clamps an arrow's endpoints to image bounds.
pub(crate) fn clamp_arrow(arrow: &Arrow, bounds_w: u32, bounds_h: u32) -> Arrow {
    let max_x = bounds_w.saturating_sub(1) as f64;
    let max_y = bounds_h.saturating_sub(1) as f64;
    Arrow {
        start: (
            arrow.start.0.clamp(0.0, max_x),
            arrow.start.1.clamp(0.0, max_y),
        ),
        end: (arrow.end.0.clamp(0.0, max_x), arrow.end.1.clamp(0.0, max_y)),
        ..*arrow
    }
}

/// Moves an arrow by a delta in image coordinates.
pub(crate) fn moved_arrow(arrow: &Arrow, dx: f64, dy: f64) -> Arrow {
    Arrow {
        start: (arrow.start.0 + dx, arrow.start.1 + dy),
        end: (arrow.end.0 + dx, arrow.end.1 + dy),
        ..*arrow
    }
}

/// Clamps a move delta so the whole arrow stays inside the image without
/// shortening it at the borders.
pub(crate) fn constrain_arrow_move(
    arrow: &Arrow,
    dx: f64,
    dy: f64,
    bounds_w: u32,
    bounds_h: u32,
) -> (f64, f64) {
    let max_x = bounds_w.saturating_sub(1) as f64;
    let max_y = bounds_h.saturating_sub(1) as f64;
    let min_x = arrow.start.0.min(arrow.end.0);
    let max_end_x = arrow.start.0.max(arrow.end.0);
    let min_y = arrow.start.1.min(arrow.end.1);
    let max_end_y = arrow.start.1.max(arrow.end.1);

    let low_dx = -min_x;
    let high_dx = (max_x - max_end_x).max(low_dx);
    let low_dy = -min_y;
    let high_dy = (max_y - max_end_y).max(low_dy);
    (dx.clamp(low_dx, high_dx), dy.clamp(low_dy, high_dy))
}

/// Resizes an arrow by moving one endpoint.
pub(crate) fn resized_arrow(arrow: &Arrow, handle: ArrowHandle, new_point: (f64, f64)) -> Arrow {
    match handle {
        ArrowHandle::Start => Arrow {
            start: new_point,
            ..*arrow
        },
        ArrowHandle::End => Arrow {
            end: new_point,
            ..*arrow
        },
    }
}

/// Finds the topmost arrow under a point in image coordinates.
pub(crate) fn arrow_hit_at(
    arrows: &[Arrow],
    point: (f64, f64),
    tolerance: f64,
) -> Option<(usize, ArrowHit)> {
    arrows.iter().enumerate().rev().find_map(|(index, arrow)| {
        let hit = arrow_hit(arrow, point, tolerance + arrow_thickness(arrow) / 2.0);
        (hit != ArrowHit::None).then_some((index, hit))
    })
}

/// Hit-tests a rectangle against a point in image coordinates.
pub(crate) fn rect_hit(rect: &Rect, point: (f64, f64), tolerance: f64) -> RectHit {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return RectHit::None;
    }
    let left = rect.x;
    let top = rect.y;
    let right = rect.right();
    let bottom = rect.bottom();
    let (px, py) = point;

    if px < left - tolerance
        || px > right + tolerance
        || py < top - tolerance
        || py > bottom + tolerance
    {
        return RectHit::None;
    }

    let near_left = (px - left).abs() <= tolerance;
    let near_right = (px - right).abs() <= tolerance;
    let near_top = (py - top).abs() <= tolerance;
    let near_bottom = (py - bottom).abs() <= tolerance;

    match (near_left, near_right, near_top, near_bottom) {
        (true, _, true, _) => RectHit::Resize(RectHandle::TopLeft),
        (_, true, true, _) => RectHit::Resize(RectHandle::TopRight),
        (true, _, _, true) => RectHit::Resize(RectHandle::BottomLeft),
        (_, true, _, true) => RectHit::Resize(RectHandle::BottomRight),
        (true, _, _, _) => RectHit::Resize(RectHandle::Left),
        (_, true, _, _) => RectHit::Resize(RectHandle::Right),
        (_, _, true, _) => RectHit::Resize(RectHandle::Top),
        (_, _, _, true) => RectHit::Resize(RectHandle::Bottom),
        _ if px >= left && px <= right && py >= top && py <= bottom => RectHit::Move,
        _ => RectHit::None,
    }
}

/// Finds the topmost rectangle under a point in image coordinates.
pub(crate) fn rect_hit_at(
    rects: &[Rect],
    point: (f64, f64),
    tolerance: f64,
) -> Option<(usize, RectHit)> {
    rects.iter().enumerate().rev().find_map(|(index, rect)| {
        let hit = rect_hit(rect, point, tolerance + rect_thickness(rect) / 2.0);
        (hit != RectHit::None).then_some((index, hit))
    })
}

/// Clamps a rectangle so its whole outline stays inside image bounds.
pub(crate) fn clamp_rect(rect: &Rect, bounds_w: u32, bounds_h: u32) -> Rect {
    let max_w = bounds_w as f64;
    let max_h = bounds_h as f64;
    let width = rect.width.clamp(0.0, max_w);
    let height = rect.height.clamp(0.0, max_h);
    Rect {
        x: rect.x.clamp(0.0, (max_w - width).max(0.0)),
        y: rect.y.clamp(0.0, (max_h - height).max(0.0)),
        width,
        height,
        thickness: rect.thickness,
    }
}

/// Moves a rectangle by a delta in image coordinates.
pub(crate) fn moved_rect(rect: &Rect, dx: f64, dy: f64) -> Rect {
    Rect {
        x: rect.x + dx,
        y: rect.y + dy,
        ..*rect
    }
}

/// Clamps a move delta so the whole rectangle stays inside the image.
pub(crate) fn constrain_rect_move(
    rect: &Rect,
    dx: f64,
    dy: f64,
    bounds_w: u32,
    bounds_h: u32,
) -> (f64, f64) {
    let max_x = (bounds_w as f64 - rect.width).max(0.0);
    let max_y = (bounds_h as f64 - rect.height).max(0.0);
    let low_dx = -rect.x;
    let high_dx = (max_x - rect.x).max(low_dx);
    let low_dy = -rect.y;
    let high_dy = (max_y - rect.y).max(low_dy);
    (dx.clamp(low_dx, high_dx), dy.clamp(low_dy, high_dy))
}

/// Resizes a rectangle by moving one edge or corner handle.
pub(crate) fn resized_rect(
    rect: &Rect,
    handle: RectHandle,
    pointer: (f64, f64),
    bounds_w: u32,
    bounds_h: u32,
) -> Rect {
    if bounds_w == 0 || bounds_h == 0 {
        return *rect;
    }
    let mut left = rect.x;
    let mut top = rect.y;
    let mut right = rect.right();
    let mut bottom = rect.bottom();
    let min_w = RECT_MIN_SIZE.min(bounds_w as f64).max(1.0);
    let min_h = RECT_MIN_SIZE.min(bounds_h as f64).max(1.0);
    let px = pointer.0.clamp(0.0, bounds_w as f64);
    let py = pointer.1.clamp(0.0, bounds_h as f64);

    if touches_rect_left(handle) {
        left = px.min(right - min_w).max(0.0);
    }
    if touches_rect_right(handle) {
        right = px.max(left + min_w).min(bounds_w as f64);
    }
    if touches_rect_top(handle) {
        top = py.min(bottom - min_h).max(0.0);
    }
    if touches_rect_bottom(handle) {
        bottom = py.max(top + min_h).min(bounds_h as f64);
    }

    Rect {
        x: left,
        y: top,
        width: (right - left).max(0.0),
        height: (bottom - top).max(0.0),
        thickness: rect.thickness,
    }
}

fn touches_rect_left(handle: RectHandle) -> bool {
    matches!(
        handle,
        RectHandle::Left | RectHandle::TopLeft | RectHandle::BottomLeft
    )
}

fn touches_rect_right(handle: RectHandle) -> bool {
    matches!(
        handle,
        RectHandle::Right | RectHandle::TopRight | RectHandle::BottomRight
    )
}

fn touches_rect_top(handle: RectHandle) -> bool {
    matches!(
        handle,
        RectHandle::Top | RectHandle::TopLeft | RectHandle::TopRight
    )
}

fn touches_rect_bottom(handle: RectHandle) -> bool {
    matches!(
        handle,
        RectHandle::Bottom | RectHandle::BottomLeft | RectHandle::BottomRight
    )
}

const ARROW_AA_SUBSAMPLES: usize = 8;

/// Fills a polygon with anti-aliasing. Each row is sampled at multiple sub-row
/// positions and horizontal pixel coverage is computed analytically, so edges
/// blend smoothly with the destination instead of looking stair-stepped.
fn rasterize_polygon_aa<F: FnMut(i64, i64, f32)>(
    points: &[(f64, f64)],
    bounds_w: u32,
    bounds_h: u32,
    mut put: F,
) {
    if points.len() < 3
        || bounds_w == 0
        || bounds_h == 0
        || points
            .iter()
            .any(|&(x, y)| !x.is_finite() || !y.is_finite())
    {
        return;
    }

    let min_y = points
        .iter()
        .map(|point| point.1)
        .fold(f64::INFINITY, f64::min);
    let max_y = points
        .iter()
        .map(|point| point.1)
        .fold(f64::NEG_INFINITY, f64::max);
    let first_y = min_y.floor().max(0.0) as i64;
    let last_y = max_y.ceil().min(bounds_h as f64) as i64;
    if first_y >= last_y {
        return;
    }

    let min_x = points
        .iter()
        .map(|point| point.0)
        .fold(f64::INFINITY, f64::min);
    let max_x = points
        .iter()
        .map(|point| point.0)
        .fold(f64::NEG_INFINITY, f64::max);
    let clip_left = min_x.floor().max(0.0) as i64;
    let clip_right = max_x.ceil().min(bounds_w as f64) as i64;
    if clip_left >= clip_right {
        return;
    }

    let mut coverage = vec![0.0_f32; (clip_right - clip_left) as usize];
    let mut intersections = [0.0_f64; 8];
    let inv_samples = 1.0 / ARROW_AA_SUBSAMPLES as f32;

    for py in first_y..last_y {
        let mut used_left = usize::MAX;
        let mut used_right = 0usize;
        for sample in 0..ARROW_AA_SUBSAMPLES {
            let sample_y = py as f64 + (sample as f64 + 0.5) / ARROW_AA_SUBSAMPLES as f64;
            let mut count = 0usize;
            for index in 0..points.len() {
                let (x1, y1) = points[index];
                let (x2, y2) = points[(index + 1) % points.len()];
                let crosses =
                    (y1 <= sample_y && y2 > sample_y) || (y2 <= sample_y && y1 > sample_y);
                if !crosses {
                    continue;
                }
                let x = x1 + (sample_y - y1) * (x2 - x1) / (y2 - y1);
                if count < intersections.len() {
                    intersections[count] = x;
                    count += 1;
                }
            }
            if count < 2 {
                continue;
            }
            intersections[..count]
                .sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            for pair in intersections[..count].chunks_exact(2) {
                let span_start = pair[0].max(clip_left as f64);
                let span_end = pair[1].min(clip_right as f64);
                if span_end <= span_start {
                    continue;
                }
                let start_px = span_start.floor() as i64;
                let end_px = span_end.ceil() as i64;
                for px in start_px..end_px {
                    let pixel_left = px as f64;
                    let overlap =
                        (span_end.min(pixel_left + 1.0) - span_start.max(pixel_left)).max(0.0);
                    if overlap <= 0.0 {
                        continue;
                    }
                    let index = (px - clip_left) as usize;
                    coverage[index] += overlap as f32 * inv_samples;
                    used_left = used_left.min(index);
                    used_right = used_right.max(index);
                }
            }
        }

        if used_left != usize::MAX {
            for index in used_left..=used_right {
                let cov = coverage[index].clamp(0.0, 1.0);
                coverage[index] = 0.0;
                if cov > 0.0 {
                    put(clip_left + index as i64, py, cov);
                }
            }
        }
    }
}

/// Rasterizes an arrow as an anti-aliased outline. Coordinates are in the same
/// space as `arrow`; `put` receives clipped pixel coordinates with coverage.
pub(crate) fn rasterize_arrow<F: FnMut(i64, i64, f32)>(
    arrow: &Arrow,
    thickness: f64,
    bounds_w: u32,
    bounds_h: u32,
    put: F,
) {
    if !thickness.is_finite() || thickness <= 0.0 {
        return;
    }
    let length = arrow.length();
    if !length.is_finite() || length <= f64::EPSILON {
        return;
    }

    let ux = (arrow.end.0 - arrow.start.0) / length;
    let uy = (arrow.end.1 - arrow.start.1) / length;
    let half = thickness * 0.5;
    let nx = -uy;
    let ny = ux;
    let base_distance = (arrow.head_length * arrow.head_angle.cos()).max(0.0);

    if base_distance < length {
        let base_x = arrow.end.0 - ux * base_distance;
        let base_y = arrow.end.1 - uy * base_distance;
        let wing_offset = arrow.head_length.max(0.0) * arrow.head_angle.sin().abs();
        let outline = [
            (arrow.start.0 + nx * half, arrow.start.1 + ny * half),
            (base_x + nx * half, base_y + ny * half),
            (base_x + nx * wing_offset, base_y + ny * wing_offset),
            arrow.end,
            (base_x - nx * wing_offset, base_y - ny * wing_offset),
            (base_x - nx * half, base_y - ny * half),
            (arrow.start.0 - nx * half, arrow.start.1 - ny * half),
        ];
        rasterize_polygon_aa(&outline, bounds_w, bounds_h, put);
    } else {
        let [left, right] = arrow_head_points(
            arrow.start,
            arrow.end,
            arrow.head_length.max(0.0),
            arrow.head_angle,
        );
        rasterize_polygon_aa(&[arrow.end, left, right], bounds_w, bounds_h, put);
    }
}

/// Rasterizes a rectangle outline as an anti-aliased stroke. Coordinates are
/// in the same space as `rect`; `put` receives clipped pixel coordinates with
/// coverage.
pub(crate) fn rasterize_rect<F: FnMut(i64, i64, f32)>(
    rect: &Rect,
    thickness: f64,
    bounds_w: u32,
    bounds_h: u32,
    mut put: F,
) {
    if !thickness.is_finite() || thickness <= 0.0 {
        return;
    }
    if !rect.x.is_finite()
        || !rect.y.is_finite()
        || !rect.width.is_finite()
        || !rect.height.is_finite()
        || rect.width <= 0.0
        || rect.height <= 0.0
    {
        return;
    }

    let x0 = rect.x;
    let y0 = rect.y;
    let x1 = rect.right();
    let y1 = rect.bottom();
    let half = thickness * 0.5;

    let top = [
        (x0 - half, y0 - half),
        (x1 + half, y0 - half),
        (x1 + half, y0 + half),
        (x0 - half, y0 + half),
    ];
    rasterize_polygon_aa(&top, bounds_w, bounds_h, &mut put);

    let bottom = [
        (x0 - half, y1 - half),
        (x1 + half, y1 - half),
        (x1 + half, y1 + half),
        (x0 - half, y1 + half),
    ];
    rasterize_polygon_aa(&bottom, bounds_w, bounds_h, &mut put);

    if y1 - half > y0 + half {
        let left = [
            (x0 - half, y0 + half),
            (x0 + half, y0 + half),
            (x0 + half, y1 - half),
            (x0 - half, y1 - half),
        ];
        rasterize_polygon_aa(&left, bounds_w, bounds_h, &mut put);

        let right = [
            (x1 - half, y0 + half),
            (x1 + half, y0 + half),
            (x1 + half, y1 - half),
            (x1 - half, y1 - half),
        ];
        rasterize_polygon_aa(&right, bounds_w, bounds_h, &mut put);
    }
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

    #[test]
    fn arrow_head_points_sit_behind_the_tip() {
        let [left, right] =
            arrow_head_points((0.0, 0.0), (100.0, 0.0), 20.0, std::f64::consts::FRAC_PI_6);
        assert!((left.0 - (100.0 - 20.0 * 3.0_f64.sqrt() / 2.0)).abs() < 0.001);
        assert!((right.0 - left.0).abs() < 0.001);
        assert!((left.1 + 10.0).abs() < 0.001);
        assert!((right.1 - 10.0).abs() < 0.001);
    }

    #[test]
    fn arrow_hit_detects_handles_and_body() {
        let arrow = Arrow::new((10.0, 10.0), (110.0, 10.0), 400, 400);
        assert_eq!(arrow_hit(&arrow, (10.0, 10.0), 8.0), ArrowHit::Start);
        assert_eq!(arrow_hit(&arrow, (110.0, 10.0), 8.0), ArrowHit::End);
        assert_eq!(arrow_hit(&arrow, (60.0, 12.0), 8.0), ArrowHit::Drag);
        assert_eq!(arrow_hit(&arrow, (60.0, 60.0), 8.0), ArrowHit::None);
        assert_eq!(
            arrow_hit_at(&[arrow], (60.0, 12.0), 8.0),
            Some((0, ArrowHit::Drag))
        );
    }

    #[test]
    fn arrow_editing_respects_image_bounds() {
        let arrow = Arrow::new((10.0, 20.0), (60.0, 20.0), 100, 100);
        let clamped = clamp_arrow(
            &Arrow {
                start: (-5.0, 120.0),
                end: (200.0, -3.0),
                ..arrow
            },
            100,
            100,
        );
        assert_eq!(clamped.start, (0.0, 99.0));
        assert_eq!(clamped.end, (99.0, 0.0));

        let (dx, dy) = constrain_arrow_move(&arrow, 1000.0, 1000.0, 100, 100);
        assert_eq!((dx, dy), (39.0, 79.0));
        let moved = moved_arrow(&arrow, dx, dy);
        assert_eq!(moved.end, (99.0, 99.0));

        let resized = resized_arrow(&arrow, ArrowHandle::Start, (5.0, 5.0));
        assert_eq!(resized.start, (5.0, 5.0));
        assert_eq!(resized.end, arrow.end);
    }

    #[test]
    fn rasterize_arrow_covers_shaft_and_head() {
        let arrow = Arrow::new((10.0, 50.3), (90.0, 50.3), 100, 100);
        let mut coverage = vec![0.0_f32; 100 * 100];
        rasterize_arrow(&arrow, 4.0, 100, 100, |x, y, cov| {
            coverage[y as usize * 100 + x as usize] = cov;
        });
        assert!(coverage[50 * 100 + 20] > 0.99, "shaft pixel");
        assert!(coverage[50 * 100 + 88] > 0.0, "arrowhead pixel");
        assert_eq!(coverage[50 * 100 + 98], 0.0, "nothing past the tip");
        assert_eq!(coverage[10 * 100 + 20], 0.0, "outside arrow");
        let edge = coverage[48 * 100 + 20];
        assert!(edge > 0.0 && edge < 1.0, "edge is anti-aliased: {edge}");
    }

    #[test]
    fn rect_creation_normalizes_corners_and_keeps_thickness() {
        let rect = Rect::new((80.0, 60.0), (20.0, 10.0), 200, 100);
        assert_eq!(
            (rect.x, rect.y, rect.width, rect.height),
            (20.0, 10.0, 60.0, 50.0)
        );
        assert!((rect.thickness - 1.8).abs() < 0.001);
        assert_eq!(rect.right(), 80.0);
        assert_eq!(rect.bottom(), 60.0);
    }

    #[test]
    fn rect_hit_detects_handles_body_and_outside() {
        let rect = Rect {
            x: 10.0,
            y: 20.0,
            width: 100.0,
            height: 80.0,
            thickness: 4.0,
        };
        assert_eq!(
            rect_hit(&rect, (10.0, 20.0), 8.0),
            RectHit::Resize(RectHandle::TopLeft)
        );
        assert_eq!(
            rect_hit(&rect, (110.0, 100.0), 8.0),
            RectHit::Resize(RectHandle::BottomRight)
        );
        assert_eq!(
            rect_hit(&rect, (60.0, 20.0), 8.0),
            RectHit::Resize(RectHandle::Top)
        );
        assert_eq!(rect_hit(&rect, (60.0, 60.0), 8.0), RectHit::Move);
        assert_eq!(rect_hit(&rect, (5.0, 5.0), 8.0), RectHit::None);
        assert_eq!(
            rect_hit_at(&[rect], (60.0, 60.0), 8.0),
            Some((0, RectHit::Move))
        );
    }

    #[test]
    fn rect_editing_respects_image_bounds() {
        let rect = Rect {
            x: 10.0,
            y: 20.0,
            width: 50.0,
            height: 30.0,
            thickness: 4.0,
        };
        let (dx, dy) = constrain_rect_move(&rect, 1000.0, 1000.0, 100, 100);
        assert_eq!((dx, dy), (40.0, 50.0));
        let moved = moved_rect(&rect, dx, dy);
        assert_eq!((moved.x, moved.y), (50.0, 70.0));
        assert_eq!((moved.width, moved.height), (50.0, 30.0));

        let resized = resized_rect(&rect, RectHandle::BottomRight, (90.0, 80.0), 100, 100);
        assert_eq!((resized.x, resized.y), (10.0, 20.0));
        assert_eq!((resized.width, resized.height), (80.0, 60.0));
        let resized = resized_rect(&rect, RectHandle::Left, (-20.0, 35.0), 100, 100);
        assert_eq!((resized.x, resized.width), (0.0, 60.0));

        let clamped = clamp_rect(
            &Rect {
                x: -5.0,
                y: 120.0,
                width: 50.0,
                height: 30.0,
                thickness: 4.0,
            },
            100,
            100,
        );
        assert_eq!((clamped.x, clamped.y), (0.0, 70.0));
    }

    #[test]
    fn rasterize_rect_covers_edges_and_keeps_interior_empty() {
        let rect = Rect {
            x: 10.0,
            y: 20.0,
            width: 60.0,
            height: 40.0,
            thickness: 4.0,
        };
        let mut coverage = vec![0.0_f32; 100 * 100];
        rasterize_rect(&rect, rect.thickness, 100, 100, |x, y, cov| {
            coverage[y as usize * 100 + x as usize] = cov;
        });
        // Top strip: y 18..22, left strip: x 8..12, bottom strip: y 58..62,
        // right strip: x 68..72. The interior must remain untouched.
        assert_eq!(coverage[20 * 100 + 40], 1.0, "top edge");
        assert_eq!(coverage[40 * 100 + 10], 1.0, "left edge");
        assert_eq!(coverage[60 * 100 + 40], 1.0, "bottom edge");
        assert_eq!(coverage[40 * 100 + 70], 1.0, "right edge");
        assert_eq!(coverage[40 * 100 + 40], 0.0, "interior stays empty");
        assert_eq!(coverage[5 * 100 + 5], 0.0, "outside rectangle");
    }
}
