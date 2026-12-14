//! Independent experimental liquid glass material rules.
use crate::FloatOrInt;

#[derive(knuffel::Decode, Debug, Default, Clone, Copy, PartialEq)]
pub struct LiquidGlassRule {
    #[knuffel(child)]
    pub off: bool,
    #[knuffel(child, unwrap(argument))]
    pub refraction: Option<FloatOrInt<0, 100>>,
    #[knuffel(child, unwrap(argument))]
    pub depth: Option<FloatOrInt<1, 200>>,
    #[knuffel(child, unwrap(argument))]
    pub frost: Option<FloatOrInt<0, 10>>,
    #[knuffel(child, unwrap(argument))]
    pub dispersion: Option<FloatOrInt<0, 100>>,
    #[knuffel(child, unwrap(argument))]
    pub highlight: Option<FloatOrInt<0, 100>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiquidGlass {
    pub refraction: f32,
    pub depth: f32,
    pub frost: f32,
    pub dispersion: f32,
    pub highlight: f32,
}

impl Default for LiquidGlass {
    fn default() -> Self {
        Self { refraction: 1.0, depth: 40.0, frost: 1.8, dispersion: 0.05, highlight: 0.20 }
    }
}

impl LiquidGlass {
    pub fn from_rule(previous: Option<Self>, rule: LiquidGlassRule) -> Option<Self> {
        if rule.off { return None; }
        let mut m = previous.unwrap_or_default();
        if let Some(v) = rule.refraction { m.refraction = v.0 as f32 / 100.0; }
        if let Some(v) = rule.depth { m.depth = v.0 as f32; }
        if let Some(v) = rule.frost { m.frost = v.0 as f32; }
        if let Some(v) = rule.dispersion { m.dispersion = v.0 as f32 / 100.0; }
        if let Some(v) = rule.highlight { m.highlight = v.0 as f32 / 100.0; }
        Some(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_and_partial_override() {
        let m = LiquidGlass::from_rule(None, LiquidGlassRule::default()).unwrap();
        assert_eq!(m.frost, 1.8);
        let n = LiquidGlass::from_rule(Some(m), LiquidGlassRule {
            refraction: Some(FloatOrInt(70.0)), ..Default::default()
        }).unwrap();
        assert_eq!(n.refraction, 0.7);
        assert_eq!(n.depth, m.depth);
        assert!(LiquidGlass::from_rule(Some(n), LiquidGlassRule {
            off: true, ..Default::default()
        }).is_none());
    }
}
