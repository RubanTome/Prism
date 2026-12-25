//! Gigabyte AORUS Liquid Cooler 240, 280 and 360 (1044:7A46).
//!
//! The commands are those Gigabyte's own software uses for live colours,
//! cross-checked with the frames shared in liquidctl issue 167. The whole
//! cooler shows one colour. Pump and fan commands are never sent.
//!
//! Its screen is in `aorus_cooler_lcd`.

use super::{
    aorus_cooler_lcd::Lcd,
    hid::{self, Hid, Target},
    Detection,
};
use crate::{Device, DeviceError, DeviceInfo, DeviceKind, Provider, Rgb, Zone};
use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread::sleep,
    time::Duration,
};

const TARGET: Target = Target {
    vendor: 0x1044,
    products: &[0x7A46],
    interface: Some(1),
    usage_page: Some(0xFF00),
};

/// Lighting zones of the controller.
const ZONES: [u8; 2] = [0, 1];
const MODE: u8 = 0xC9;
const COLOR: u8 = 0xCD;
pub(super) const APPLY: u8 = 0xB6;
const STATIC: u8 = 1;
const FULL_BRIGHTNESS: u8 = 0x64;
const NORMAL_SPEED: u8 = 0x0A;

pub struct AorusCooler;

impl Provider for AorusCooler {
    fn name(&self) -> &'static str {
        "Gigabyte cooler"
    }

    fn detect(&self) -> Result<Detection, DeviceError> {
        let mut found = Detection::default();
        for (product, opened) in hid::open(TARGET)? {
            match opened {
                Ok(hid) => {
                    found.notes.push(format!("{product:04X} ready"));
                    let link = Link::new(hid);
                    let cooler = Cooler::new(link.clone());
                    let screen = Lcd::new(link, &cooler.info.id);
                    found.screens.push(Box::new(screen));
                    found.devices.push(Box::new(cooler));
                }
                Err(e) => found.notes.push(format!("{product:04X}: {e}")),
            }
        }
        Ok(found)
    }
}

/// The cooler, shared by its lights and its screen.
#[derive(Clone)]
pub(super) struct Link(Arc<Mutex<Box<dyn Hid>>>);

impl Link {
    pub fn new(hid: Box<dyn Hid>) -> Self {
        Self(Arc::new(Mutex::new(hid)))
    }

    /// Held for commands that must follow each other.
    pub fn open(&self) -> Session<'_> {
        Session(self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

pub(super) struct Session<'a>(MutexGuard<'a, Box<dyn Hid>>);

impl Session<'_> {
    /// Sends a command of up to eight bytes.
    pub fn send(&self, bytes: &[u8]) -> Result<(), DeviceError> {
        // Report id 0, then eight bytes.
        let mut report = [0; 9];
        report[1..=bytes.len()].copy_from_slice(bytes);
        self.0.feature(&report)
    }

    /// Sends 64 bytes of a picture.
    pub fn data(&self, bytes: &[u8]) -> Result<(), DeviceError> {
        let mut report = [0; 65];
        report[1..=bytes.len()].copy_from_slice(bytes);
        self.0.write(&report)
    }
}

struct Cooler {
    info: DeviceInfo,
    link: Link,
    /// Whether the cooler is known to listen to live colours.
    ready: bool,
}

impl Cooler {
    fn new(link: Link) -> Self {
        Self {
            info: DeviceInfo {
                id: "aorus-cooler-7a46".into(),
                name: "AORUS Liquid Cooler".into(),
                kind: DeviceKind::Cooler,
                zones: vec![Zone {
                    name: "Cooler".into(),
                    leds: 1,
                }],
                max_leds: None,
                simulated: false,
            },
            link,
            ready: false,
        }
    }

    /// Switches every zone to a steady colour, with the pauses the vendor uses.
    fn prepare(&self, color: Rgb) -> Result<(), DeviceError> {
        let cooler = self.link.open();
        for zone in ZONES {
            cooler.send(&[MODE, STATIC, FULL_BRIGHTNESS, NORMAL_SPEED, 0, zone])?;
            sleep(Duration::from_millis(10));
            cooler.send(&live(color))?;
            sleep(Duration::from_millis(5));
            cooler.send(&[APPLY])?;
            sleep(Duration::from_millis(60));
        }
        Ok(())
    }
}

fn live(c: Rgb) -> [u8; 4] {
    [COLOR, c.r, c.g, c.b]
}

impl Device for Cooler {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn min_interval(&self) -> Duration {
        Duration::from_millis(50)
    }

    fn apply(&mut self, colors: &[Rgb]) -> Result<(), DeviceError> {
        let color = colors.first().copied().unwrap_or_default();
        // Forgotten until the write succeeds: after an error, start over.
        if std::mem::take(&mut self.ready) {
            self.link.open().send(&live(color))?;
        } else {
            self.prepare(color)?;
        }
        self.ready = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drivers::hid::fake::FakeHid;

    #[test]
    fn both_zones_are_prepared_once_then_only_the_color_is_sent() {
        let hid = FakeHid::new(|_| None);
        let mut cooler = Cooler::new(Link::new(Box::new(hid.clone())));
        cooler.apply(&[Rgb::new(1, 2, 3)]).unwrap();
        assert_eq!(
            hid.take(),
            [
                [0, 0xC9, 1, 0x64, 0x0A, 0, 0, 0, 0],
                [0, 0xCD, 1, 2, 3, 0, 0, 0, 0],
                [0, 0xB6, 0, 0, 0, 0, 0, 0, 0],
                [0, 0xC9, 1, 0x64, 0x0A, 0, 1, 0, 0],
                [0, 0xCD, 1, 2, 3, 0, 0, 0, 0],
                [0, 0xB6, 0, 0, 0, 0, 0, 0, 0],
            ]
        );
        cooler.apply(&[Rgb::new(4, 5, 6)]).unwrap();
        assert_eq!(hid.take(), [[0, 0xCD, 4, 5, 6, 0, 0, 0, 0]]);
    }
}
