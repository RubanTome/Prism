use crate::{audio::Levels, Rgb};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

/// How the light moves. Its colours come from `Source`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Effect {
    Static,
    Breathing,
    Strobe,
    /// The whole device goes through the colours.
    Cycle,
    /// The colours travel along the LEDs.
    Spectrum,
    /// A bright crest travels along the LEDs.
    Wave,
    /// A bright head runs along the LEDs and leaves a tail.
    Comet,
    /// LEDs twinkle at random.
    Stars,
    Fire,
    /// Everything pulses together with the bass.
    MusicPulse,
    /// Low notes on one end, high notes on the other.
    MusicSpectrum,
    /// A bar grows with the volume.
    MusicMeter,
}

impl Effect {
    pub fn follows_music(self) -> bool {
        matches!(
            self,
            Self::MusicPulse | Self::MusicSpectrum | Self::MusicMeter
        )
    }
}

/// Where the colours of an effect come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    Single,
    Rainbow,
    Palette,
}

/// Phases restart after this many cycles, a multiple of every palette length
/// and of the hue step, so that the restart cannot be seen.
pub const PHASE_CYCLES: f32 = 840.0;
const MAX_PALETTE: usize = 8;
const EMBERS: [Rgb; 4] = [
    Rgb::new(255, 24, 0),
    Rgb::new(255, 70, 0),
    Rgb::new(255, 130, 10),
    Rgb::new(255, 70, 0),
];

/// What a device should display.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lighting {
    pub effect: Effect,
    pub color: Rgb,
    /// None keeps the usual colours of the effect.
    #[serde(default)]
    pub source: Option<Source>,
    /// Used by `Source::Palette`.
    #[serde(default)]
    pub palette: Vec<Rgb>,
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
            source: None,
            palette: Vec::new(),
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
        self.palette.truncate(MAX_PALETTE);
        self
    }

    pub fn is_animated(&self) -> bool {
        self.effect != Effect::Static && self.brightness > 0.0
    }

    pub fn follows_music(&self) -> bool {
        self.effect.follows_music() && self.brightness > 0.0
    }

    /// Cycles per second.
    pub fn frequency(&self) -> f32 {
        let base = 0.04 + self.speed * 0.6;
        match self.effect {
            // Stays under 3 flashes per second, the limit for photosensitive people.
            Effect::Strobe => base * 4.0,
            Effect::Comet => base * 1.5,
            _ => base,
        }
    }

    /// Colour at `turn`, which wraps around, in the colours of this lighting.
    fn tint(&self, turn: f32) -> Rgb {
        let source = self.source.unwrap_or(match self.effect {
            Effect::Cycle | Effect::Spectrum | Effect::MusicPulse | Effect::MusicSpectrum => {
                Source::Rainbow
            }
            Effect::Fire => return blend(&EMBERS, turn),
            _ => Source::Single,
        });
        match source {
            Source::Rainbow => Rgb::from_hue(turn),
            Source::Palette if !self.palette.is_empty() => blend(&self.palette, turn),
            Source::Single | Source::Palette => self.color,
        }
    }

    /// One plain colour per cycle, for effects that change colour while dark.
    fn tint_of_cycle(&self, cycle: f32) -> Rgb {
        match self.source {
            Some(Source::Palette) if !self.palette.is_empty() => {
                self.palette[cycle as usize % self.palette.len()]
            }
            _ => self.tint(cycle / 7.0),
        }
    }

    /// Colour at `position` (0.0..1.0 along the device) for a `phase` in cycles.
    pub fn sample(&self, phase: f32, position: f32, sound: &Levels) -> Rgb {
        let (cycle, progress) = (phase.floor(), phase.fract());
        let (color, level) = match self.effect {
            Effect::Static => (self.tint(position), 1.0),
            Effect::Breathing => {
                let level = 0.5 - 0.5 * (progress * TAU).cos();
                (self.tint_of_cycle(cycle), 0.06 + 0.94 * level)
            }
            Effect::Strobe => {
                let on = progress < 0.3;
                (self.tint_of_cycle(cycle), if on { 1.0 } else { 0.0 })
            }
            Effect::Cycle => (self.tint(phase), 1.0),
            Effect::Spectrum => (self.tint(position - progress), 1.0),
            Effect::Wave => {
                let crest = 0.5 + 0.5 * ((position - progress) * TAU).cos();
                (self.tint(position), 0.1 + 0.9 * crest * crest)
            }
            Effect::Comet => {
                let tail = (progress - position).rem_euclid(1.0);
                (
                    self.tint_of_cycle((phase - position).max(0.0).floor()),
                    (1.0 - tail).powi(5),
                )
            }
            Effect::Stars => {
                let own = noise(position * 977.0);
                let life = phase * 2.0 + own * 16.0;
                let star = noise(own * 613.0 + life.floor());
                let glow = if star > 0.45 {
                    (life.fract() * PI).sin().powi(3)
                } else {
                    0.0
                };
                (self.tint(star * 5.0), 0.04 + 0.96 * glow)
            }
            Effect::Fire => {
                let flame = ripple(position * 5.0, phase * 6.0) * 0.6
                    + ripple(position * 13.0 + 40.0, phase * 11.0) * 0.4;
                (self.tint(flame * 0.5), 0.15 + 0.85 * flame * flame)
            }
            Effect::MusicPulse => (self.tint(phase), 0.04 + 0.96 * sound.bass * sound.bass),
            Effect::MusicSpectrum => {
                let level = sound.band_at(position);
                (self.tint(position), 0.03 + 0.97 * level * level)
            }
            Effect::MusicMeter => {
                // The edge of the bar fades over a tenth of the device.
                let level = ((sound.volume * 1.4 - position) * 10.0).clamp(0.0, 1.0);
                (self.tint(position), 0.03 + 0.97 * level)
            }
        };
        color.scale(level * self.brightness)
    }
}

/// Goes through `colors` once per turn and joins the last to the first.
fn blend(colors: &[Rgb], turn: f32) -> Rgb {
    let at = turn.rem_euclid(1.0) * colors.len() as f32;
    let i = at as usize % colors.len();
    colors[i].mix(colors[(i + 1) % colors.len()], at.fract())
}

/// Repeatable noise between 0.0 and 1.0.
fn noise(seed: f32) -> f32 {
    ((seed * 12.989).sin() * 43_758.547).rem_euclid(1.0)
}

/// Smooth noise along `position` that changes with `time`.
fn ripple(position: f32, time: f32) -> f32 {
    let smooth = |f: f32| f * f * (3.0 - 2.0 * f);
    let (x, y) = (position.floor(), time.floor());
    let (fx, fy) = (smooth(position.fract()), smooth(time.fract()));
    let corner = |dx: f32, dy: f32| noise(x + dx + (y + dy) * 57.0);
    let low = corner(0.0, 0.0) + (corner(1.0, 0.0) - corner(0.0, 0.0)) * fx;
    let high = corner(0.0, 1.0) + (corner(1.0, 1.0) - corner(0.0, 1.0)) * fx;
    low + (high - low) * fy
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgb = Rgb::new(255, 0, 0);
    const BLUE: Rgb = Rgb::new(0, 0, 255);

    fn lighting(effect: Effect) -> Lighting {
        Lighting {
            effect,
            color: Rgb::new(200, 100, 0),
            brightness: 1.0,
            speed: 0.5,
            ..Default::default()
        }
    }

    fn sample(l: &Lighting, phase: f32, position: f32) -> Rgb {
        l.sample(phase, position, &Levels::default())
    }

    #[test]
    fn static_ignores_time_and_position() {
        let l = lighting(Effect::Static);
        assert_eq!(sample(&l, 0.0, 0.0), sample(&l, 0.7, 0.4));
        assert!(!l.is_animated());
    }

    #[test]
    fn zero_brightness_is_black_and_idle() {
        for effect in [Effect::Static, Effect::Fire, Effect::MusicPulse] {
            let l = Lighting {
                brightness: 0.0,
                ..lighting(effect)
            };
            assert_eq!(sample(&l, 0.3, 0.2), Rgb::BLACK);
            assert!(!l.is_animated() && !l.follows_music());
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
            for source in [None, Some(Source::Rainbow)] {
                let l = Lighting {
                    source,
                    ..lighting(effect)
                };
                let start: [u8; 3] = sample(&l, 0.0, 0.25).into();
                let end: [u8; 3] = sample(&l, PHASE_CYCLES, 0.25).into();
                // One step of tolerance: the cosine is not exactly periodic in f32.
                assert!(
                    start.iter().zip(end).all(|(a, b)| a.abs_diff(b) <= 1),
                    "{effect:?}: {start:?} != {end:?}"
                );
            }
        }
    }

    #[test]
    fn a_palette_recolours_effects() {
        let mut l = Lighting {
            source: Some(Source::Palette),
            palette: vec![RED, BLUE],
            ..lighting(Effect::Static)
        };
        assert_eq!(sample(&l, 0.0, 0.0), RED);
        assert_eq!(sample(&l, 0.0, 0.5), BLUE);
        l.effect = Effect::Breathing;
        assert_eq!(sample(&l, 0.5, 0.0), RED);
        assert_eq!(sample(&l, 1.5, 0.0), BLUE);
        l.palette.clear();
        assert_eq!(sample(&l, 0.5, 0.0), l.color);
    }

    #[test]
    fn music_effects_follow_the_sound() {
        let loud = Levels {
            volume: 1.0,
            bass: 1.0,
            bands: [1.0; crate::audio::BANDS],
        };
        for effect in [
            Effect::MusicPulse,
            Effect::MusicSpectrum,
            Effect::MusicMeter,
        ] {
            let l = Lighting {
                source: Some(Source::Single),
                ..lighting(effect)
            };
            assert_eq!(l.sample(0.2, 0.3, &loud), l.color);
            assert!(sample(&l, 0.2, 0.3).r < 12, "{effect:?}");
        }
    }

    #[test]
    fn strobe_stays_under_three_flashes_per_second() {
        let l = Lighting {
            speed: 1.0,
            ..lighting(Effect::Strobe)
        };
        assert!(l.frequency() < 3.0);
    }

    #[test]
    fn settings_of_version_0_1_still_load() {
        let l: Lighting = serde_json::from_str(
            r#"{"effect":"cycle","color":[1,2,3],"brightness":1,"speed":0.5}"#,
        )
        .unwrap();
        assert_eq!(sample(&l, 0.0, 0.0), RED);
    }

    #[test]
    fn sanitized_repairs_bad_numbers() {
        let l = Lighting {
            brightness: f32::NAN,
            speed: 9.0,
            palette: vec![RED; 50],
            ..Lighting::default()
        }
        .sanitized();
        assert_eq!(l.brightness, Lighting::default().brightness);
        assert_eq!(l.speed, 1.0);
        assert_eq!(l.palette.len(), MAX_PALETTE);
    }
}
