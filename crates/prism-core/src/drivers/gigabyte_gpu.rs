//! Gigabyte AORUS graphics cards with an RGB Fusion 2 controller.
//!
//! Ported from OpenRGB, GigabyteRGBFusion2GPUController.
//! SPDX-License-Identifier: GPL-2.0-or-later

use super::{nvapi, Detection};
use crate::{Device, DeviceError, DeviceInfo, DeviceKind, Provider, Rgb, Zone};
use std::time::Duration;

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
                    found.devices.push(Box::new(Card::new(gpu, model, number)));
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
    gpu: nvapi::Gpu,
    address: u8,
}

impl Card {
    fn new(gpu: nvapi::Gpu, model: &Model, number: usize) -> Self {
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
        }
    }
}

impl Device for Card {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    /// The graphics driver shares this slow bus, so it must stay mostly free.
    fn min_interval(&self) -> Duration {
        Duration::from_millis(100)
    }

    fn apply(&mut self, colors: &[Rgb]) -> Result<(), DeviceError> {
        for packet in packets(colors) {
            self.gpu.write(self.address, &packet)?;
        }
        Ok(())
    }
}

fn packets(colors: &[Rgb]) -> Vec<[u8; 8]> {
    let at = |i: usize| colors.get(i).copied().unwrap_or_default();
    let mut packets = Vec::with_capacity(ZONES * 2);
    for zone in 0..ZONES {
        let id = zone as u8 + 1;
        packets.push([0x88, STATIC, NORMAL_SPEED, FULL_BRIGHTNESS, 0, id, 0, 0]);
        packets.push(match zone {
            // The first two zones share a register.
            0 | 1 => {
                let (a, b) = (at(0), at(1));
                [0xB0, STATIC, a.r, a.g, a.b, b.r, b.g, b.b]
            }
            2 => [0xB1, STATIC, at(2).r, at(2).g, at(2).b, 0, 0, 0],
            _ => [0x40, at(zone).r, at(zone).g, at(zone).b, id, 0, 0, 0],
        });
    }
    packets
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_zone_gets_its_mode_and_colour() {
        let colors: Vec<Rgb> = (1..=5).map(|i| Rgb::new(i, i + 10, i + 20)).collect();
        let sent = packets(&colors);
        assert_eq!(sent.len(), 10);
        assert_eq!(sent[0], [0x88, 1, 2, 0x63, 0, 1, 0, 0]);
        assert_eq!(sent[1], [0xB0, 1, 1, 11, 21, 2, 12, 22]);
        assert_eq!(sent[5], [0xB1, 1, 3, 13, 23, 0, 0, 0]);
        assert_eq!(sent[7], [0x40, 4, 14, 24, 4, 0, 0, 0]);
        assert_eq!(sent[9], [0x40, 5, 15, 25, 5, 0, 0, 0]);
        // 0xAA would write to the permanent memory of the card.
        assert!(sent.iter().all(|p| p[0] != 0xAA));
    }
}
