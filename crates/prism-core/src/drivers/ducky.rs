//! Ducky keyboards: Shine 7, One 2 RGB and One 2 RGB TKL.
//!
//! Ported from OpenRGB, DuckyKeyboardController, by Adam Honse (CalcProgrammer1).
//! SPDX-License-Identifier: GPL-2.0-or-later

use super::{
    hid::{self, Hid, Target},
    Detection,
};
use crate::{Device, DeviceError, DeviceInfo, DeviceKind, Provider, Rgb, Zone};
use std::time::Duration;

const FULL_SIZE: u16 = 0x0348;
const TKL: u16 = 0x0356;
const TARGET: Target = Target {
    vendor: 0x04D9,
    products: &[FULL_SIZE, TKL],
    interface: Some(1),
    usage_page: None,
};

const REPORT_SIZE: usize = 65;
const COLOR_PACKETS: u8 = 8;
/// The keyboard loses packets that arrive faster.
const PACKET_GAP: Duration = Duration::from_millis(2);

pub struct Ducky;

impl Provider for Ducky {
    fn name(&self) -> &'static str {
        "Ducky"
    }

    fn detect(&self) -> Result<Detection, DeviceError> {
        let mut found = Detection::default();
        for (product, opened) in hid::open(TARGET)? {
            match opened.and_then(|hid| Keyboard::connect(hid, product)) {
                Ok(keyboard) => {
                    found.notes.push(format!("{product:04X} ready"));
                    found.devices.push(Box::new(keyboard));
                }
                Err(e) => found.notes.push(format!("{product:04X}: {e}")),
            }
        }
        Ok(found)
    }
}

struct Keyboard {
    info: DeviceInfo,
    hid: Box<dyn Hid>,
}

impl Keyboard {
    fn connect(hid: Box<dyn Hid>, product: u16) -> Result<Self, DeviceError> {
        // LEDs are numbered by column, so they already run from left to right.
        let (name, leds) = match product {
            TKL => ("Ducky One 2 RGB TKL", 108),
            _ => ("Ducky One 2 RGB", 132),
        };
        let keyboard = Self {
            info: DeviceInfo {
                id: format!("ducky-{product:04x}"),
                name: name.into(),
                kind: DeviceKind::Keyboard,
                zones: vec![Zone {
                    name: "Keys".into(),
                    leds,
                }],
                max_leds: None,
                simulated: false,
            },
            hid,
        };
        // Hands the lights over to the PC.
        keyboard.send(&[(1, &[0x41, 0x01])])?;
        Ok(keyboard)
    }

    /// Sends one report made of `parts`, each placed at its offset.
    fn send(&self, parts: &[(usize, &[u8])]) -> Result<(), DeviceError> {
        let mut report = [0; REPORT_SIZE];
        for (offset, bytes) in parts {
            report[*offset..offset + bytes.len()].copy_from_slice(bytes);
        }
        self.hid.write(&report)?;
        std::thread::sleep(PACKET_GAP);
        Ok(())
    }
}

impl Device for Keyboard {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn apply(&mut self, colors: &[Rgb]) -> Result<(), DeviceError> {
        let data: Vec<u8> = colors.iter().flat_map(|c| [c.r, c.g, c.b]).collect();
        let mut rest = data.as_slice();

        self.send(&[
            (0x01, &[0x56, 0x81]),
            (0x05, &[0x01]),
            (0x09, &[0x08]),
            (0x0D, &[0xAA; 4]),
        ])?;
        for id in 0..COLOR_PACKETS {
            // The first packet has a longer header.
            let start = if id == 0 { 0x19 } else { 0x05 };
            let (now, later) = rest.split_at(rest.len().min(REPORT_SIZE - start));
            rest = later;
            let mut parts: Vec<(usize, &[u8])> = vec![(0x01, &[0x56, 0x83]), (start, now)];
            let id = [id];
            parts.push((0x03, &id));
            if start == 0x19 {
                parts.extend([
                    (0x05, &[0x01][..]),
                    (0x09, &[0x80, 0x01][..]),
                    (0x0C, &[0xC1][..]),
                    (0x11, &[0xFF; 4][..]),
                ]);
            }
            self.send(&parts)?;
        }
        self.send(&[(0x01, &[0x51, 0x28]), (0x05, &[0xFF])])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drivers::hid::fake::FakeHid;

    #[test]
    fn a_frame_is_ten_packets_holding_every_key() {
        let hid = FakeHid::new(|_| None);
        let mut keyboard = Keyboard::connect(Box::new(hid.clone()), TKL).unwrap();
        assert_eq!(hid.take()[0][..3], [0, 0x41, 0x01]);

        let count = keyboard.info().led_count();
        let colors: Vec<Rgb> = (0..count).map(|i| Rgb::new(i as u8, 0xEE, 1)).collect();
        keyboard.apply(&colors).unwrap();
        let sent = hid.take();
        assert_eq!(sent.len(), 10);
        assert!(sent.iter().all(|p| p.len() == REPORT_SIZE && p[0] == 0));
        assert_eq!(
            sent[0][..17],
            [0, 0x56, 0x81, 0, 0, 1, 0, 0, 0, 8, 0, 0, 0, 0xAA, 0xAA, 0xAA, 0xAA]
        );
        assert_eq!(
            sent[1][..28],
            [
                0, 0x56, 0x83, 0, 0, 1, 0, 0, 0, 0x80, 1, 0, 0xC1, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF,
                0xFF, 0, 0, 0, 0, 0, 0xEE, 1
            ]
        );
        for (id, p) in sent[1..9].iter().enumerate() {
            assert_eq!(p[1..4], [0x56, 0x83, id as u8]);
        }
        assert_eq!(sent[9][..6], [0, 0x51, 0x28, 0, 0, 0xFF]);

        let mut data = sent[1][0x19..].to_vec();
        for p in &sent[2..9] {
            data.extend(&p[5..]);
        }
        let expected: Vec<u8> = colors.iter().flat_map(|c| [c.r, c.g, c.b]).collect();
        assert_eq!(data[..expected.len()], expected);
    }
}
