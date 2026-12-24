//! SteelSeries QcK Prism cloth mouse mats.
//!
//! Ported from OpenRGB, SteelSeriesQCKMatController, by Edbgon.
//! SPDX-License-Identifier: GPL-2.0-or-later

use super::{
    hid::{self, Hid, Target},
    Detection,
};
use crate::{Device, DeviceError, DeviceInfo, DeviceKind, Provider, Rgb, Zone};

const TARGET: Target = Target {
    vendor: 0x1038,
    products: &[
        0x150A, 0x150D, 0x1514, 0x1516, 0x1518, 0x151A, 0x151C, 0x151E, 0x1520,
    ],
    interface: Some(0),
    usage_page: None,
};

pub struct SteelSeries;

impl Provider for SteelSeries {
    fn name(&self) -> &'static str {
        "SteelSeries"
    }

    fn detect(&self) -> Result<Detection, DeviceError> {
        let mut found = Detection::default();
        for (product, opened) in hid::open(TARGET)? {
            match opened {
                Ok(hid) => {
                    found.notes.push(format!("{product:04X} ready"));
                    found.devices.push(Box::new(Mat::new(hid, product)));
                }
                Err(e) => found.notes.push(format!("{product:04X}: {e}")),
            }
        }
        Ok(found)
    }
}

struct Mat {
    info: DeviceInfo,
    hid: Box<dyn Hid>,
}

impl Mat {
    fn new(hid: Box<dyn Hid>, product: u16) -> Self {
        Self {
            info: DeviceInfo {
                id: format!("steelseries-{product:04x}"),
                name: "SteelSeries QcK Prism".into(),
                kind: DeviceKind::Mousepad,
                zones: vec![Zone {
                    name: "Bottom and top".into(),
                    leds: 2,
                }],
                max_leds: None,
                simulated: false,
            },
            hid,
        }
    }
}

impl Device for Mat {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn apply(&mut self, colors: &[Rgb]) -> Result<(), DeviceError> {
        let mut report = [0; 525];
        report[0x01] = 0x0E;
        report[0x03] = 0x02;
        for (start, color) in [0x05, 0x11].into_iter().zip(colors) {
            report[start..start + 6]
                .copy_from_slice(&[color.r, color.g, color.b, 0xFF, 0x32, 0xC8]);
        }
        report[0x0E] = 0x01;
        report[0x19] = 0x01;
        report[0x1A] = 0x01;
        report[0x1C] = 0x01;
        self.hid.feature(&report)?;

        let mut show = [0; 65];
        show[0x01] = 0x0D;
        self.hid.write(&show)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drivers::hid::fake::FakeHid;

    #[test]
    fn both_zones_are_sent_then_shown() {
        let hid = FakeHid::new(|_| None);
        let mut mat = Mat::new(Box::new(hid.clone()), 0x150D);
        mat.apply(&[Rgb::new(1, 2, 3), Rgb::new(4, 5, 6)]).unwrap();
        let sent = hid.take();
        assert_eq!(sent[0].len(), 525);
        assert_eq!(
            sent[0][..30],
            [
                0, 0x0E, 0, 2, 0, 1, 2, 3, 0xFF, 0x32, 0xC8, 0, 0, 0, 1, 0, 0, 4, 5, 6, 0xFF, 0x32,
                0xC8, 0, 0, 1, 1, 0, 1, 0
            ]
        );
        assert_eq!((sent[1].len(), sent[1][1]), (65, 0x0D));
    }
}
