//! Optical material adapter, reusing Niri's framebuffer capture.
use super::blur::BlurOptions;
use niri_config::LiquidGlass;

pub(super) fn blur_options(material: LiquidGlass) -> Option<BlurOptions> {
    (material.frost > 0.0).then_some(BlurOptions {
        passes: 1,
        offset: f64::from(material.frost) * 0.5,
    })
}

pub(super) fn uniforms(material: LiquidGlass) -> [f32; 4] {
    [material.refraction, material.depth, material.dispersion, material.highlight]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frost_is_independent_and_can_be_zero() {
        let mut m = LiquidGlass::default();
        assert_eq!(blur_options(m).unwrap().passes, 1);
        m.frost = 0.0;
        assert!(blur_options(m).is_none());
        assert_eq!(uniforms(m)[0], 1.0);
    }
}
