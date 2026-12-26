use ab_glyph::{Font, ScaleFont};

pub(crate) fn text_width<F: ab_glyph::Font>(
    scaled: &impl ab_glyph::ScaleFont<F>,
    text: &str,
) -> f32 {
    text.chars()
        .map(|ch| scaled.h_advance(scaled.glyph_id(ch)))
        .sum()
}

pub(crate) fn fit_text<F: ab_glyph::Font>(
    scaled: &impl ab_glyph::ScaleFont<F>,
    text: &str,
    max_width: f32,
) -> String {
    if text_width(scaled, text) <= max_width {
        return text.to_string();
    }

    let ellipsis_width = scaled.h_advance(scaled.glyph_id('…'));
    let mut width = 0.0;
    let mut fitted = String::new();

    for ch in text.chars() {
        let advance = scaled.h_advance(scaled.glyph_id(ch));
        if width + advance + ellipsis_width > max_width {
            break;
        }
        width += advance;
        fitted.push(ch);
    }

    fitted.push('…');
    fitted
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_text(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    x: i64,
    baseline: i64,
    text: &str,
    font: &ab_glyph::FontRef,
    scale: ab_glyph::PxScale,
) {
    let scaled = font.as_scaled(scale);
    let mut cursor_x = x as f32;

    for ch in text.chars() {
        let glyph_id = scaled.glyph_id(ch);
        let glyph = glyph_id.with_scale_and_position(scale, ab_glyph::point(cursor_x, baseline as f32));

        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|glyph_x, glyph_y, coverage| {
                let px = bounds.min.x as i64 + glyph_x as i64;
                let py = bounds.min.y as i64 + glyph_y as i64;
                if px < 0 || px >= width as i64 || py < 0 || py >= height as i64 {
                    return;
                }

                let index = (py as u32 * width + px as u32) as usize;
                let old = buffer[index];
                let inverse = 1.0 - coverage;
                let r = (((old >> 16) & 0xff) as f32 * inverse + 0xe8 as f32 * coverage) as u32;
                let g = (((old >> 8) & 0xff) as f32 * inverse + 0xe8 as f32 * coverage) as u32;
                let b = ((old & 0xff) as f32 * inverse + 0xe8 as f32 * coverage) as u32;
                buffer[index] = (r.min(255) << 16) | (g.min(255) << 8) | b.min(255);
            });
        }

        cursor_x += scaled.h_advance(glyph_id);
    }
}
