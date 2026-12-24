use serde::{Deserialize, Serialize};

/// A 24-bit colour, serialised as `[r, g, b]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(from = "[u8; 3]", into = "[u8; 3]")]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const BLACK: Self = Self::new(0, 0, 0);

    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Fully saturated colour. `turn` is the hue in turns and wraps around.
    pub fn from_hue(turn: f32) -> Self {
        let h = turn.rem_euclid(1.0) * 6.0;
        let channel = |offset: f32| {
            let k = (h + offset).rem_euclid(6.0);
            to_byte((k - 3.0).abs() - 1.0)
        };
        Self::new(channel(0.0), channel(4.0), channel(2.0))
    }

    /// Multiplies every channel by `factor`, clamped to `0.0..=1.0`.
    pub fn scale(self, factor: f32) -> Self {
        Self::BLACK.mix(self, factor)
    }

    /// Linear blend from `self` (0.0) to `other` (1.0).
    pub fn mix(self, other: Self, amount: f32) -> Self {
        let amount = amount.clamp(0.0, 1.0);
        let blend = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * amount).round() as u8;
        Self::new(
            blend(self.r, other.r),
            blend(self.g, other.g),
            blend(self.b, other.b),
        )
    }
}

fn to_byte(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

impl From<[u8; 3]> for Rgb {
    fn from([r, g, b]: [u8; 3]) -> Self {
        Self::new(r, g, b)
    }
}

impl From<Rgb> for [u8; 3] {
    fn from(c: Rgb) -> Self {
        [c.r, c.g, c.b]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hue_hits_the_primaries_and_wraps() {
        assert_eq!(Rgb::from_hue(0.0), Rgb::new(255, 0, 0));
        assert_eq!(Rgb::from_hue(1.0 / 3.0), Rgb::new(0, 255, 0));
        assert_eq!(Rgb::from_hue(2.0 / 3.0), Rgb::new(0, 0, 255));
        assert_eq!(Rgb::from_hue(1.0), Rgb::from_hue(0.0));
    }

    #[test]
    fn scale_is_clamped() {
        let c = Rgb::new(200, 100, 50);
        assert_eq!(c.scale(0.5), Rgb::new(100, 50, 25));
        assert_eq!(c.scale(4.0), c);
        assert_eq!(c.scale(-1.0), Rgb::BLACK);
    }
}
