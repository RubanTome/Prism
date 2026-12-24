//! Alienware AW2521HF and AW2521HFL monitors.
//!
//! Ported from the OpenRGB patch in Fefedu973/AW3423DWF-SignalRGB-Plugin,
//! derived from AlienwareMonitorController by Adam Honse.
//! SPDX-License-Identifier: GPL-2.0-or-later
//!
//! Other Alienware monitors use other zones, and some ask for authentication,
//! so they are left alone.

use super::{
    hid::{self, Hid, Target},
    Detection,
};
use crate::{Device, DeviceError, DeviceInfo, DeviceKind, Provider, Rgb, Zone};
use std::{thread::sleep, time::Duration};

const TARGET: Target = Target {
    vendor: 0x187C,
    products: &[0x1006, 0x1007],
    interface: Some(0),
    usage_page: Some(0xFF00),
};

/// The monitor misses commands that follow each other faster.
const GAP: Duration = Duration::from_millis(50);
/// Report id, then 64 bytes.
const REPORT: usize = 65;
const ALL_ZONES: u8 = 0x01;
const FULL_BRIGHTNESS: u8 = 0x64;

pub struct Alienware;

impl Provider for Alienware {
    fn name(&self) -> &'static str {
        "Alienware"
    }

    fn detect(&self) -> Result<Detection, DeviceError> {
        let mut found = Detection::default();
        for (product, opened) in hid::open(TARGET)? {
            match opened {
                Ok(hid) => {
                    found.notes.push(format!("{product:04X} ready"));
                    found.devices.push(Box::new(Monitor::new(hid, product)));
                }
                Err(e) => found.notes.push(format!("{product:04X}: {e}")),
            }
        }
        Ok(found)
    }
}

struct Monitor {
    info: DeviceInfo,
    hid: Box<dyn Hid>,
    /// Whether the monitor accepted the opening command.
    ready: bool,
}

impl Monitor {
    fn new(hid: Box<dyn Hid>, product: u16) -> Self {
        let model = if product == 0x1007 {
            "AW2521HFL"
        } else {
            "AW2521HF"
        };
        Self {
            info: DeviceInfo {
                id: format!("alienware-{product:04x}"),
                name: format!("Alienware {model}"),
                kind: DeviceKind::Monitor,
                zones: vec![Zone {
                    name: "Back".into(),
                    leds: 1,
                }],
                max_leds: None,
                simulated: false,
            },
            hid,
            ready: false,
        }
    }
}

impl Device for Monitor {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn min_interval(&self) -> Duration {
        GAP
    }

    fn apply(&mut self, colors: &[Rgb]) -> Result<(), DeviceError> {
        // Forgotten until the write succeeds: after an error, start over.
        if !std::mem::take(&mut self.ready) {
            self.hid.write(&report(&[0xD0, 0xF4], 0x00))?;
            sleep(GAP);
        }
        let c = colors.first().copied().unwrap_or_default();
        self.hid.write(&report(
            &[0xD0, 0x04, ALL_ZONES, c.r, c.g, c.b, FULL_BRIGHTNESS],
            0xFF,
        ))?;
        self.ready = true;
        Ok(())
    }
}

/// Wraps a monitor command (DDC/CI) in a USB report.
fn report(command: &[u8], filler: u8) -> [u8; REPORT] {
    let mut message = vec![0x51, 0x80 | command.len() as u8];
    message.extend(command);
    message.push(message.iter().fold(0x6E, |sum, byte| sum ^ byte));

    let mut report = [filler; REPORT];
    report[..5].copy_from_slice(&[0x00, 0x92, 0x37, message.len() as u8, 0x00]);
    report[5..5 + message.len()].copy_from_slice(&message);
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drivers::hid::fake::FakeHid;

    #[test]
    fn the_monitor_is_opened_once_then_receives_colors() {
        let hid = FakeHid::new(|_| None);
        let mut monitor = Monitor::new(Box::new(hid.clone()), 0x1006);
        monitor.apply(&[Rgb::new(255, 0, 0)]).unwrap();
        monitor.apply(&[Rgb::new(1, 2, 3)]).unwrap();
        let sent = hid.take();
        assert_eq!(sent.len(), 3);
        assert!(sent.iter().all(|r| r.len() == 65));
        assert_eq!(
            sent[0][..10],
            [0, 0x92, 0x37, 0x05, 0, 0x51, 0x82, 0xD0, 0xF4, 0x99]
        );
        assert!(sent[0][10..].iter().all(|b| *b == 0));
        let color = |r: u8, g: u8, b: u8| {
            let sum = 0x6E ^ 0x51 ^ 0x87 ^ 0xD0 ^ 0x04 ^ 0x01 ^ r ^ g ^ b ^ 0x64;
            [
                0, 0x92, 0x37, 0x0A, 0, 0x51, 0x87, 0xD0, 0x04, 0x01, r, g, b, 0x64, sum,
            ]
        };
        assert_eq!(sent[1][..15], color(255, 0, 0));
        assert_eq!(sent[2][..15], color(1, 2, 3));
        assert!(sent[1][15..].iter().all(|b| *b == 0xFF));
    }
}
