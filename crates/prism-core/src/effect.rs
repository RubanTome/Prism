use crate::Rgb;
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Effect {
    Static,
    Breathing,
    /// The whole device cycles through the spectrum.
    Cycle,
    /// The spectrum travels along the LEDs.
    Spectrum,
    /// A bright crest of the chosen colour travels along the LEDs.
    Wave,
}

/// What a device should display.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Lighting {
    pub effect: Effect,
    pub color: Rgb,
    /// 0.0 to 1.0.
    pub brightness: f32,
    /// 0.0 (slowest) to 1.0 (fastest).
    pub speed: f32,
}

impl Default for Lighting {
    fn default() -> Self {
        Self {
            effect: Effect::Spectrum,
            color: Rgb::new(64, 120, 255),
            brightness: 0.85,
            speed: 0.35,
        }
    }
}

impl Lighting {
    /// Replaces out-of-range or non-finite numbers with usable ones.
    pub fn sanitized(mut self) -> Self {
        let fix = |v: f32, default: f32| {
            if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                default
            }
        };
        let default = Self::default();
        self.brightness = fix(self.brightness, default.brightness);
        self.speed = fix(self.speed, default.speed);
        self
    }

    pub fn is_animated(&self) -> bool {
        self.effect != Effect::Static && self.brightness > 0.0
    }

    /// Cycles per second.
    pub fn frequency(&self) -> f32 {
        0.04 + self.speed * 0.6
    }

    /// Colour at `position` (0.0..1.0 along the device) for a `phase` in cycles.
    pub fn sample(&self, phase: f32, position: f32) -> Rgb {
        let color = match self.effect {
            Effect::Static => self.color,
            Effect::Breathing => {
                let level = 0.5 - 0.5 * (phase * TAU).cos();
                self.color.scale(0.06 + 0.94 * level)
            }
            Effect::Cycle => Rgb::from_hue(phase),
            Effect::Spectrum => Rgb::from_hue(position - phase),
            Effect::Wave => {
                let crest = 0.5 + 0.5 * ((position - phase) * TAU).cos();
                self.color.scale(0.1 + 0.9 * crest * crest)
            }
        };
        color.scale(self.brightness)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lighting(effect: Effect) -> Lighting {
        Lighting {
            effect,
            color: Rgb::new(200, 100, 0),
            brightness: 1.0,
            speed: 0.5,
        }
    }

    #[test]
    fn static_ignores_time_and_position() {
        let l = lighting(Effect::Static);
        assert_eq!(l.sample(0.0, 0.0), l.sample(0.7, 0.4));
        assert!(!l.is_animated());
    }

    #[test]
    fn zero_brightness_is_black_and_idle() {
        for effect in [Effect::Static, Effect::Spectrum, Effect::Wave] {
            let l = Lighting {
                brightness: 0.0,
                ..lighting(effect)
            };
            assert_eq!(l.sample(0.3, 0.2), Rgb::BLACK);
            assert!(!l.is_animated());
        }
    }

    #[test]
    fn effects_loop_seamlessly() {
        for effect in [
            Effect::Breathing,
            Effect::Cycle,
            Effect::Spectrum,
            Effect::Wave,
        ] {
            let l = lighting(effect);
            let start: [u8; 3] = l.sample(0.0, 0.25).into();
            let end: [u8; 3] = l.sample(1.0, 0.25).into();
            // One step of tolerance: the cosine is not exactly periodic in f32.
            assert!(
                start.iter().zip(end).all(|(a, b)| a.abs_diff(b) <= 1),
                "{effect:?}: {start:?} != {end:?}"
            );
        }
    }

    #[test]
    fn sanitized_repairs_bad_numbers() {
        let l = Lighting {
            brightness: f32::NAN,
            speed: 9.0,
            ..Lighting::default()
        }
        .sanitized();
        assert_eq!(l.brightness, Lighting::default().brightness);
        assert_eq!(l.speed, 1.0);
    }
}
