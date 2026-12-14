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

/// Bounds of the visible region, in compositor logical coordinates. Clip to
/// the layer surface and round like upstream's background-effect geometry.
pub(super) fn region_bounds(
    region: &crate::utils::region::TransformedRegion,
    geometry: smithay::utils::Rectangle<f64, smithay::utils::Logical>,
    scale: f64,
) -> Option<smithay::utils::Rectangle<f64, smithay::utils::Logical>> {
    use smithay::utils::{Point, Rectangle};
    let mut iter = region.iter();
    let (mut lo, mut hi) = iter.next()?;
    for (a, b) in iter {
        lo = Point::new(lo.x.min(a.x), lo.y.min(a.y));
        hi = Point::new(hi.x.max(b.x), hi.y.max(b.y));
    }
    let bounds = Rectangle::from_extremities(lo, hi).intersection(geometry)?;
    let bounds = bounds.to_physical_precise_round(scale).to_logical(scale);
    (!bounds.is_empty()).then_some(bounds)
}

#[cfg(test)]
mod region_tests {
    use super::*;
    use smithay::utils::{Point, Rectangle, Scale};
    use std::sync::Arc;
    #[test]
    fn padded_layer_uses_only_material_bounds() {
        let geometry = Rectangle::new((100., 50.).into(), (300., 156.).into());
        let mut region = crate::utils::region::TransformedRegion {
            rects: Arc::new(vec![Rectangle::new((30, 30).into(), (240, 96).into())]),
            scale: Scale::from(1.0),
            offset: Point::new(100., 50.),
        };
        assert_eq!(region_bounds(&region, geometry, 1.0),
            Some(Rectangle::new((130., 80.).into(), (240., 96.).into())));
        region.rects = Arc::new(vec![]);
        assert!(region_bounds(&region, geometry, 1.0).is_none());
    }
}
