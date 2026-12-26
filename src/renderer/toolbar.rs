use super::drawing::blend_pixel;

/// One icon is a set of stroked paths and filled dots in a 16x16 design grid
/// with the origin at the top-left corner.
pub(crate) enum IconShape {
    Path(Vec<(f32, f32)>, bool),
    Dot { x: f32, y: f32, r: f32 },
    Triangle([(f32, f32); 3]),
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_toolbar_icon(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    action: crate::toolbar::ToolbarAction,
    paused: bool,
    button_x: i64,
    button_y: i64,
    button_width: u32,
    scale: f64,
    color: u32,
) {
    const ICON_SIZE: f32 = 16.0;

    let scale = scale as f32;
    let origin_x = button_x as f32 + (button_width as f32 - ICON_SIZE * scale) / 2.0;
    let origin_y = button_y as f32 + 2.0 * scale;
    let shapes = toolbar_icon(action, paused);
    draw_icon_shapes(buffer, width, height, &shapes, origin_x, origin_y, scale, color);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_sub_toolbar_icon(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    tool: crate::toolbar::DrawTool,
    button_x: i64,
    button_y: i64,
    button_width: u32,
    scale: f64,
    color: u32,
) {
    const ICON_SIZE: f32 = 16.0;

    let scale = scale as f32;
    let origin_x = button_x as f32 + (button_width as f32 - ICON_SIZE * scale) / 2.0;
    let origin_y = button_y as f32 + 2.0 * scale;
    let shapes = draw_tool_icon(tool);
    draw_icon_shapes(buffer, width, height, &shapes, origin_x, origin_y, scale, color);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_icon_shapes(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    shapes: &[IconShape],
    origin_x: f32,
    origin_y: f32,
    scale: f32,
    color: u32,
) {
    const ICON_SIZE: f32 = 16.0;
    const STROKE_WIDTH: f32 = 1.5;

    let half_stroke = STROKE_WIDTH * 0.5;
    let pixel_size = 1.0 / scale;
    let x_start = (origin_x.floor() as i64 - 1).max(0);
    let y_start = (origin_y.floor() as i64 - 1).max(0);
    let x_end = ((origin_x + ICON_SIZE * scale).ceil() as i64 + 1).min(width as i64);
    let y_end = ((origin_y + ICON_SIZE * scale).ceil() as i64 + 1).min(height as i64);

    for py in y_start..y_end {
        for px in x_start..x_end {
            // Sample at the pixel center and map back into icon space so the
            // same geometry stays crisp at any UI scale.
            let sample_x = (px as f32 + 0.5 - origin_x) / scale;
            let sample_y = (py as f32 + 0.5 - origin_y) / scale;
            let mut coverage = 0.0f32;
            for shape in shapes {
                coverage = coverage.max(icon_coverage(
                    shape,
                    sample_x,
                    sample_y,
                    half_stroke,
                    pixel_size,
                ));
                if coverage >= 1.0 {
                    break;
                }
            }
            if coverage > 0.0 {
                blend_pixel(buffer, (py * width as i64 + px) as usize, color, coverage);
            }
        }
    }
}

pub(crate) fn draw_tool_icon(tool: crate::toolbar::DrawTool) -> Vec<IconShape> {
    use crate::toolbar::DrawTool;

    let mut shapes = Vec::new();
    match tool {
        DrawTool::Arrow => {
            shapes.push(icon_path(&[(2.5, 13.5), (13.0, 3.0)], false));
            shapes.push(icon_path(&[(13.0, 3.0), (8.5, 3.8)], false));
            shapes.push(icon_path(&[(13.0, 3.0), (12.2, 7.5)], false));
        }
        DrawTool::Rectangle => {
            shapes.push(icon_path(
                &[(3.0, 4.0), (13.0, 4.0), (13.0, 12.0), (3.0, 12.0)],
                true,
            ));
        }
    }
    shapes
}

/// Builds the icon geometry for `action` in a 16x16 grid.
pub(crate) fn toolbar_icon(action: crate::toolbar::ToolbarAction, paused: bool) -> Vec<IconShape> {
    use crate::toolbar::ToolbarAction;

    let mut shapes = Vec::new();
    match action {
        ToolbarAction::Slideshow => {
            if paused {
                // Pause: two vertical bars.
                shapes.push(icon_path(&[(5.5, 3.5), (5.5, 12.5)], false));
                shapes.push(icon_path(&[(10.5, 3.5), (10.5, 12.5)], false));
            } else {
                // Play triangle for slideshow.
                shapes.push(icon_path(&[(4.0, 4.0), (4.0, 12.0), (11.0, 8.0)], true));
            }
            return shapes;
        }
        ToolbarAction::Prev => {
            shapes.push(icon_path(&[(11.0, 3.5), (5.0, 8.0), (11.0, 12.5)], false));
        }
        ToolbarAction::Next => {
            shapes.push(icon_path(&[(5.0, 3.5), (11.0, 8.0), (5.0, 12.5)], false));
        }
        ToolbarAction::ZoomOut | ToolbarAction::ZoomIn => {
            push_icon_circle(&mut shapes, 7.0, 7.0, 4.3);
            shapes.push(icon_path(&[(9.9, 9.9), (14.0, 14.0)], false));
            shapes.push(icon_path(&[(4.8, 7.0), (9.2, 7.0)], false));
            if action == ToolbarAction::ZoomIn {
                shapes.push(icon_path(&[(7.0, 4.8), (7.0, 9.2)], false));
            }
        }
        ToolbarAction::Fit => {
            shapes.push(icon_path(&[(6.0, 3.0), (3.0, 3.0), (3.0, 6.0)], false));
            shapes.push(icon_path(&[(10.0, 3.0), (13.0, 3.0), (13.0, 6.0)], false));
            shapes.push(icon_path(&[(3.0, 10.0), (3.0, 13.0), (6.0, 13.0)], false));
            shapes.push(icon_path(
                &[(13.0, 10.0), (13.0, 13.0), (10.0, 13.0)],
                false,
            ));
        }
        ToolbarAction::RotateLeft | ToolbarAction::RotateRight => {
            let start = 0.0;
            let end = 1.5 * std::f32::consts::PI;
            push_icon_arc(&mut shapes, 8.0, 8.0, 5.2, start, end);
            push_icon_arrowhead(&mut shapes, 8.0, 8.0, 5.2, end, 2.2);
            if action == ToolbarAction::RotateLeft {
                mirror_icon(&mut shapes);
            }
        }
        ToolbarAction::Crop => {
            shapes.push(icon_path(&[(5.5, 2.5), (5.5, 10.5), (13.5, 10.5)], false));
            shapes.push(icon_path(&[(2.5, 5.5), (10.5, 5.5), (10.5, 13.5)], false));
        }
        ToolbarAction::Arrow => {
            shapes.push(icon_path(&[(2.5, 13.5), (13.0, 3.0)], false));
            shapes.push(icon_path(&[(13.0, 3.0), (8.5, 3.8)], false));
            shapes.push(icon_path(&[(13.0, 3.0), (12.2, 7.5)], false));
        }
        ToolbarAction::Picker => {
            // Eyedropper: barrel, tip and handle.
            shapes.push(icon_path(
                &[(4.0, 12.0), (10.0, 6.0), (12.0, 8.0), (6.0, 14.0)],
                true,
            ));
            shapes.push(icon_path(&[(4.0, 12.0), (2.5, 14.5)], false));
            shapes.push(icon_path(&[(10.0, 6.0), (12.5, 3.5)], false));
            shapes.push(IconShape::Dot {
                x: 13.2,
                y: 2.8,
                r: 1.1,
            });
        }
        ToolbarAction::Info => {
            push_icon_circle(&mut shapes, 8.0, 8.0, 5.5);
            shapes.push(icon_path(&[(8.0, 7.4), (8.0, 11.6)], false));
            shapes.push(IconShape::Dot {
                x: 8.0,
                y: 4.8,
                r: 0.95,
            });
        }
        ToolbarAction::Gallery => {
            for row in 0..2 {
                for column in 0..2 {
                    let x = 2.5 + column as f32 * 6.0;
                    let y = 2.5 + row as f32 * 6.0;
                    shapes.push(icon_path(
                        &[(x, y), (x + 5.0, y), (x + 5.0, y + 5.0), (x, y + 5.0)],
                        true,
                    ));
                }
            }
        }
        ToolbarAction::Delete => {
            shapes.push(icon_path(&[(2.5, 4.5), (13.5, 4.5)], false));
            shapes.push(icon_path(
                &[(6.0, 4.5), (6.0, 2.5), (10.0, 2.5), (10.0, 4.5)],
                false,
            ));
            shapes.push(icon_path(
                &[(4.5, 4.5), (5.0, 13.5), (11.0, 13.5), (11.5, 4.5)],
                false,
            ));
            shapes.push(icon_path(&[(7.0, 7.0), (7.0, 11.3)], false));
            shapes.push(icon_path(&[(9.0, 7.0), (9.0, 11.3)], false));
        }
    }

    shapes
}

pub(crate) fn icon_path(points: &[(f32, f32)], closed: bool) -> IconShape {
    IconShape::Path(points.to_vec(), closed)
}

pub(crate) fn push_icon_circle(shapes: &mut Vec<IconShape>, x: f32, y: f32, radius: f32) {
    push_icon_arc(shapes, x, y, radius, 0.0, std::f32::consts::TAU);
}

pub(crate) fn push_icon_arc(
    shapes: &mut Vec<IconShape>,
    x: f32,
    y: f32,
    radius: f32,
    start: f32,
    end: f32,
) {
    const STEPS: usize = 48;
    let mut points = Vec::with_capacity(STEPS + 1);
    for step in 0..=STEPS {
        let angle = start + (end - start) * step as f32 / STEPS as f32;
        points.push((x + radius * angle.cos(), y + radius * angle.sin()));
    }
    shapes.push(IconShape::Path(points, false));
}

/// Adds a filled arrowhead at the end of an arc pointing along its tangent.
pub(crate) fn push_icon_arrowhead(
    shapes: &mut Vec<IconShape>,
    x: f32,
    y: f32,
    radius: f32,
    angle: f32,
    size: f32,
) {
    let point = (x + radius * angle.cos(), y + radius * angle.sin());
    let tangent = (-angle.sin(), angle.cos());
    let normal = (-tangent.1, tangent.0);
    let tip = (point.0 + tangent.0 * size, point.1 + tangent.1 * size);
    let base = (
        point.0 - tangent.0 * size * 0.35,
        point.1 - tangent.1 * size * 0.35,
    );
    let half_base = size * 0.7;
    let wing_a = (base.0 + normal.0 * half_base, base.1 + normal.1 * half_base);
    let wing_b = (base.0 - normal.0 * half_base, base.1 - normal.1 * half_base);
    shapes.push(IconShape::Triangle([tip, wing_a, wing_b]));
}

pub(crate) fn mirror_icon(shapes: &mut [IconShape]) {
    for shape in shapes {
        match shape {
            IconShape::Path(points, _) => {
                for point in points {
                    point.0 = 16.0 - point.0;
                }
            }
            IconShape::Dot { x, .. } => *x = 16.0 - *x,
            IconShape::Triangle(points) => {
                for point in points {
                    point.0 = 16.0 - point.0;
                }
            }
        }
    }
}

pub(crate) fn icon_coverage(
    shape: &IconShape,
    x: f32,
    y: f32,
    half_stroke: f32,
    pixel_size: f32,
) -> f32 {
    match shape {
        IconShape::Dot {
            x: center_x,
            y: center_y,
            r,
        } => {
            let distance = ((x - center_x).powi(2) + (y - center_y).powi(2)).sqrt() - r;
            (pixel_size * 0.5 - distance).clamp(0.0, 1.0)
        }
        IconShape::Path(points, closed) => {
            let mut nearest = f32::MAX;
            for pair in points.windows(2) {
                nearest = nearest.min(segment_distance(x, y, pair[0], pair[1]));
            }
            if *closed && points.len() > 2 {
                nearest = nearest.min(segment_distance(x, y, points[points.len() - 1], points[0]));
            }
            (half_stroke + pixel_size * 0.5 - nearest).clamp(0.0, 1.0)
        }
        IconShape::Triangle(points) => {
            // Supersample filled shapes to keep diagonal edges smooth.
            const GRID: usize = 4;
            let step = pixel_size / GRID as f32;
            let offset = pixel_size * 0.5;
            let mut inside = 0usize;
            for row in 0..GRID {
                for column in 0..GRID {
                    let sx = x - offset + (column as f32 + 0.5) * step;
                    let sy = y - offset + (row as f32 + 0.5) * step;
                    if point_in_triangle((sx, sy), points) {
                        inside += 1;
                    }
                }
            }
            inside as f32 / (GRID * GRID) as f32
        }
    }
}

pub(crate) fn point_in_triangle(point: (f32, f32), triangle: &[(f32, f32); 3]) -> bool {
    let sign = |a: (f32, f32), b: (f32, f32)| {
        (point.0 - b.0) * (a.1 - b.1) - (a.0 - b.0) * (point.1 - b.1)
    };
    let d1 = sign(triangle[0], triangle[1]);
    let d2 = sign(triangle[1], triangle[2]);
    let d3 = sign(triangle[2], triangle[0]);
    let has_negative = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_positive = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_negative && has_positive)
}

pub(crate) fn segment_distance(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length_squared = dx * dx + dy * dy;
    let t = if length_squared <= f32::EPSILON {
        0.0
    } else {
        (((x - a.0) * dx + (y - a.1) * dy) / length_squared).clamp(0.0, 1.0)
    };
    ((x - (a.0 + t * dx)).powi(2) + (y - (a.1 + t * dy)).powi(2)).sqrt()
}
