/// Physical-pixel fit scale for the default view.
///
/// Images larger than the window are downscaled to fit, but images that
/// already fit are shown at their native pixel size: never upscaled.
pub(crate) fn fit_scale(
    image_width: u32,
    image_height: u32,
    viewport_width: u32,
    viewport_height: u32,
) -> f64 {
    if image_width == 0 || image_height == 0 || viewport_width == 0 || viewport_height == 0 {
        return 1.0;
    }

    (viewport_width as f64 / image_width as f64)
        .min(viewport_height as f64 / image_height as f64)
        .min(1.0)
}

#[cfg(test)]
mod tests {
    use super::fit_scale;

    #[test]
    fn never_upscales_small_images() {
        assert_eq!(fit_scale(800, 600, 2400, 1600), 1.0);
    }

    #[test]
    fn downscales_large_images() {
        let scale = fit_scale(4000, 3000, 2400, 1600);
        assert!((scale - 0.533_333_333_333_333_4).abs() < 1e-9);
    }

    #[test]
    fn zero_dimensions_fall_back_to_native() {
        assert_eq!(fit_scale(0, 600, 2400, 1600), 1.0);
        assert_eq!(fit_scale(800, 600, 0, 1600), 1.0);
    }
}
