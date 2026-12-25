//! Gigabyte AORUS graphics cards with an RGB Fusion 2 controller.
//!
//! Ported from OpenRGB, GigabyteRGBFusion2GPUController.
//! SPDX-License-Identifier: GPL-2.0-or-later

use super::{gigabyte_lcd, nvapi, Detection};
use crate::{Device, DeviceError, DeviceInfo, DeviceKind, Provider, Rgb, Zone};
use std::{
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

struct Model {
    device: u16,
    subsystem: u16,
    address: u8,
    name: &'static str,
}

const NVIDIA: u16 = 0x10DE;
const GIGABYTE: u16 = 0x1458;
/// Cards whose address is confirmed. Writing to any other card could reach
/// something that is not a light.
const MODELS: [Model; 1] = [Model {
    device: 0x2482,
    subsystem: 0x408E,
    address: 0x70,
    name: "AORUS RTX 3070 Ti MASTER",
}];

/// How often the mode is sent again, in case another program changed it.
const REFRESH: Duration = Duration::from_secs(5);

const ZONES: usize = 5;
const STATIC: u8 = 0x01;
const NORMAL_SPEED: u8 = 0x02;
const FULL_BRIGHTNESS: u8 = 0x63;

pub struct GigabyteGpu;

impl Provider for GigabyteGpu {
    fn name(&self) -> &'static str {
        "Gigabyte GPU"
    }

    fn detect(&self) -> Result<Detection, DeviceError> {
        let mut found = Detection::default();
        for gpu in nvapi::gpus()? {
            let ids = format!(
                "{:04X}:{:04X} subsystem {:04X}:{:04X}",
                gpu.vendor, gpu.device, gpu.subsystem_vendor, gpu.subsystem_device
            );
            let model = MODELS.iter().find(|m| {
                (gpu.vendor, gpu.subsystem_vendor) == (NVIDIA, GIGABYTE)
                    && (gpu.device, gpu.subsystem_device) == (m.device, m.subsystem)
            });
            let Some(model) = model else {
                found.notes.push(format!("{ids} is not supported"));
                continue;
            };
            match identify(&gpu, model.address) {
                Ok(version) => {
                    found
                        .notes
                        .push(format!("{ids} ready, controller {version:02X?}"));
                    let number = found.devices.len();
                    let gpu = Arc::new(Mutex::new(gpu));
                    let card = Card::new(Arc::clone(&gpu), model, number);
                    match gigabyte_lcd::find(&gpu, &card.info.id) {
                        Ok((screen, firmware)) => {
                            found.notes.push(format!("{ids} screen ready, {firmware}"));
                            found.screens.push(screen);
                        }
                        Err(e) => found.notes.push(format!("{ids} screen: {e}")),
                    }
                    found.devices.push(Box::new(card));
                }
                Err(e) => found.notes.push(format!("{ids}: {e}")),
            }
        }
        Ok(found)
    }
}

/// Checks that a lighting controller answers at this address.
fn identify(gpu: &nvapi::Gpu, address: u8) -> Result<[u8; 4], DeviceError> {
    gpu.write(address, &[0xAB, 0, 0, 0, 0, 0, 0, 0])?;
    let mut reply = [0; 4];
    gpu.read(address, &mut reply)?;
    // A bus that repeats the request is not a controller.
    if reply[0] != 0xAB || reply == [0xAB; 4] {
        return Err(DeviceError::Io(format!("unexpected answer {reply:02X?}")));
    }
    Ok(reply)
}

struct Card {
    info: DeviceInfo,
    /// Shared with the screen of the card, on the same bus.
    gpu: Arc<Mutex<nvapi::Gpu>>,
    address: u8,
    /// Colours the card shows, or None when that is not certain.
    shown: Option<[Rgb; ZONES]>,
    refreshed: Instant,
}

impl Card {
    fn new(gpu: Arc<Mutex<nvapi::Gpu>>, model: &Model, number: usize) -> Self {
        Self {
            info: DeviceInfo {
                id: format!("gigabyte-gpu-{number}"),
                name: model.name.into(),
                kind: DeviceKind::Gpu,
                zones: vec![Zone {
                    name: "Zones".into(),
                    leds: ZONES,
                }],
                max_leds: None,
                simulated: false,
            },
            gpu,
            address: model.address,
            shown: None,
            refreshed: Instant::now(),
        }
    }
}

impl Device for Card {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    /// The graphics driver shares this slow bus, so it must stay mostly free.
    fn min_interval(&self) -> Duration {
        Duration::from_millis(40)
    }

    fn apply(&mut self, colors: &[Rgb]) -> Result<(), DeviceError> {
        let colors: [Rgb; ZONES] =
            std::array::from_fn(|i| colors.get(i).copied().unwrap_or_default());
        // Forgotten until every packet has arrived.
        let mut shown = self.shown.take();
        if self.refreshed.elapsed() >= REFRESH {
            shown = None;
        }
        for packet in packets(&colors, shown.as_ref()) {
            let gpu = self.gpu.lock().unwrap_or_else(PoisonError::into_inner);
            gpu.write(self.address, &packet)?;
        }
        if shown.is_none() {
            self.refreshed = Instant::now();
        }
        self.shown = Some(colors);
        Ok(())
    }
}

/// What takes the card from `shown` to `colors`. The bus is slow, so the modes
/// are only sent when the state of the card is unknown.
fn packets(colors: &[Rgb; ZONES], shown: Option<&[Rgb; ZONES]>) -> Vec<[u8; 8]> {
    let mut packets = Vec::with_capacity(ZONES * 2);
    if shown.is_none() {
        packets.extend(
            (1..=ZONES as u8).map(|id| [0x88, STATIC, NORMAL_SPEED, FULL_BRIGHTNESS, 0, id, 0, 0]),
        );
    }
    let changed = |zone: usize| shown.is_none_or(|s| s[zone] != colors[zone]);
    let [a, b, c, ..] = *colors;
    // The first two zones share a register.
    if changed(0) || changed(1) {
        packets.push([0xB0, STATIC, a.r, a.g, a.b, b.r, b.g, b.b]);
    }
    if changed(2) {
        packets.push([0xB1, STATIC, c.r, c.g, c.b, 0, 0, 0]);
    }
    for zone in (3..ZONES).filter(|zone| changed(*zone)) {
        let c = colors[zone];
        packets.push([0x40, c.r, c.g, c.b, zone as u8 + 1, 0, 0, 0]);
    }
    packets
}

#[cfg(test)]
mod tests {
    use super::*;

    fn colors() -> [Rgb; ZONES] {
        std::array::from_fn(|i| {
            let i = i as u8 + 1;
            Rgb::new(i, i + 10, i + 20)
        })
    }

    #[test]
    fn only_what_changed_is_sent() {
        let old = colors();
        assert!(packets(&old, Some(&old)).is_empty());
        let mut new = old;
        new[1] = Rgb::new(9, 9, 9);
        new[4] = Rgb::new(7, 7, 7);
        assert_eq!(
            packets(&new, Some(&old)),
            [[0xB0, 1, 1, 11, 21, 9, 9, 9], [0x40, 7, 7, 7, 5, 0, 0, 0]]
        );
    }

    #[test]
    fn every_zone_gets_its_mode_and_colour() {
        let sent = packets(&colors(), None);
        for (i, p) in sent[..5].iter().enumerate() {
            assert_eq!(*p, [0x88, 1, 2, 0x63, 0, i as u8 + 1, 0, 0]);
        }
        assert_eq!(
            sent[5..],
            [
                [0xB0, 1, 1, 11, 21, 2, 12, 22],
                [0xB1, 1, 3, 13, 23, 0, 0, 0],
                [0x40, 4, 14, 24, 4, 0, 0, 0],
                [0x40, 5, 15, 25, 5, 0, 0, 0],
            ]
        );
        // 0xAA would write to the permanent memory of the card.
        assert!(sent.iter().all(|p| p[0] != 0xAA));
    }
}
