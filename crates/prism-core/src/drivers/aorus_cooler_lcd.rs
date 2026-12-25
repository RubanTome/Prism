//! The round screen of the AORUS Liquid Cooler (1044:7A46).
//!
//! The commands were read in a USB capture of Gigabyte's software shared in
//! liquidctl/collected-device-data. A picture goes to a place of its own in the
//! memory of the cooler. The way to replace the drawings of the maker, which
//! restarts the cooler as a disk, is never used.

use super::aorus_cooler::{Link, APPLY};
use crate::{
    screen::{Content, Pace, Picture, Reading, Screen, ScreenInfo, ScreenState, UploadTimes},
    DeviceError, Rgb,
};
use std::time::{Duration, Instant};

const SIZE: u16 = 320;

const READINGS: u8 = 0xE2;
const MODE: u8 = 0xE4;
const UPLOAD: u8 = 0xE7;
const SECTOR: u8 = 0xD5;
/// Follows `UPLOAD` and, alone, `SECTOR`: the bytes of a sector have all been sent.
const BEGIN: u8 = 1;
const END: u8 = 2;
const DONE: u8 = 1;

/// The looks come first, from 1.
const PICTURE_MODE: u8 = 5;
/// Second colour of the looks, as the maker sets it.
const SECOND: Rgb = Rgb::new(255, 0, 255);

/// Where the picture of the user is. Nothing else is ever written.
const PLACE: u32 = 0x00FC_E000;
const SECTOR_SIZE: usize = 4096;
const PACKET: usize = 64;

/// The memory needs this to clear a sector.
const ERASE: Duration = Duration::from_millis(200);
/// Time between two packets in the software of the maker.
const PACKET_PAUSE: Duration = Duration::from_millis(12);
const PAUSE: Duration = Duration::from_millis(12);
const ATTEMPTS: usize = 3;

/// Order of the readings in the command. The temperature, the clock and the
/// threads of the processor are left out: the cooler does not measure them.
const ORDER: [Option<Reading>; 6] = [
    Some(Reading::Fan),
    None,
    Some(Reading::Pump),
    Some(Reading::Name),
    None,
    None,
];

pub(super) struct Lcd {
    info: ScreenInfo,
    link: Link,
    /// Whether real time must pass. Never false outside of tests.
    real: bool,
}

impl Lcd {
    pub fn new(link: Link, id: &str) -> Self {
        // Only the last look has room for the fans and the pump.
        let mut looks = vec![vec![Reading::Name]; 3];
        looks.push(ORDER.into_iter().flatten().collect());
        Self {
            info: ScreenInfo {
                id: id.into(),
                width: SIZE,
                height: SIZE,
                round: true,
                looks,
                tinted: true,
                contents: vec![Content::Readings, Content::Picture],
                can_turn_off: false,
                max_frames: 1,
                turns: vec![0, 1, 2, 3],
                times: UploadTimes {
                    picture: 52,
                    animation: 52,
                    frame: 0,
                },
            },
            link,
            real: true,
        }
    }

    fn rest(&self, time: Duration) {
        if self.real {
            std::thread::sleep(time);
        }
    }

    /// Clears one sector, then fills it.
    fn send_sector(&self, address: u32, bytes: &[u8], pace: &Pace) -> Result<(), DeviceError> {
        let [a, b, c, d] = address.to_be_bytes();
        self.link.open().send(&[SECTOR, a, b, c, d])?;
        pace.wait(ERASE)?;
        for packet in bytes.chunks(PACKET) {
            // The lights may use the cooler between two packets.
            let start = Instant::now();
            self.link.open().data(packet)?;
            pace.wait(PACKET_PAUSE.saturating_sub(start.elapsed()))?;
        }
        self.link.open().send(&[SECTOR, DONE])?;
        pace.wait(PAUSE)
    }
}

fn packed(c: Rgb) -> [u8; 2] {
    let word = u16::from(c.r >> 3) << 11 | u16::from(c.g >> 2) << 5 | u16::from(c.b >> 3);
    word.to_be_bytes()
}

impl Screen for Lcd {
    fn info(&self) -> &ScreenInfo {
        &self.info
    }

    fn show(&mut self, state: &ScreenState, _: bool) -> Result<(), DeviceError> {
        let looks = state.content != Content::Picture;
        let mode = if looks {
            state.look as u8 + 1
        } else {
            PICTURE_MODE
        };
        let ([a, b], [c, d]) = (packed(state.color), packed(SECOND));
        let cooler = self.link.open();
        cooler.send(&[MODE, mode, 0, 0, a, b, c, d])?;
        self.rest(PAUSE);
        cooler.send(&[APPLY])?;
        self.rest(PAUSE);
        if looks {
            let mut command = [READINGS, 0, 0, 0, 0, 0, 0, state.seconds.clamp(1, 3)];
            let shown: Vec<Reading> = state.shown_readings(&self.info).collect();
            for (flag, reading) in command[1..].iter_mut().zip(ORDER) {
                *flag = u8::from(reading.is_some_and(|r| shown.contains(&r)));
            }
            cooler.send(&command)?;
            self.rest(PAUSE);
            cooler.send(&[APPLY])?;
            self.rest(PAUSE);
        }
        Ok(())
    }

    fn upload(&mut self, picture: &Picture, pace: &Pace) -> Result<(), DeviceError> {
        let Some(frame) = picture.frames.first() else {
            return Ok(());
        };
        self.link.open().send(&[UPLOAD, BEGIN])?;
        let result = (|| {
            pace.wait(PAUSE)?;
            let count = frame.len().div_ceil(SECTOR_SIZE);
            for (i, bytes) in frame.chunks(SECTOR_SIZE).enumerate() {
                let address = PLACE + (i * SECTOR_SIZE) as u32;
                let mut result = Ok(());
                for _ in 0..ATTEMPTS {
                    result = self.send_sector(address, bytes, pace);
                    if matches!(result, Ok(()) | Err(DeviceError::Stopped)) {
                        break;
                    }
                }
                result?;
                (pace.progress)((i + 1) as f32 / count as f32);
            }
            Ok(())
        })();
        // The cooler must always learn that the upload is over.
        let ended = self.link.open().send(&[UPLOAD, END]);
        self.rest(PAUSE);
        result.and(ended)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drivers::hid::fake::FakeHid;

    fn lcd() -> (Lcd, FakeHid) {
        let hid = FakeHid::new(|_| None);
        let mut lcd = Lcd::new(Link::new(Box::new(hid.clone())), "cooler");
        lcd.real = false;
        (lcd, hid)
    }

    #[test]
    fn a_look_gets_its_color_and_readings() {
        let (mut lcd, hid) = lcd();
        let mut state = ScreenState {
            look: 3,
            readings: vec![Reading::Name, Reading::Fan, Reading::Temperature],
            seconds: 2,
            ..Default::default()
        };
        lcd.show(&state, false).unwrap();
        // The same bytes as in the capture.
        assert_eq!(
            hid.take(),
            [
                [0, 0xE4, 4, 0, 0, 0x07, 0xFF, 0xF8, 0x1F],
                [0, 0xB6, 0, 0, 0, 0, 0, 0, 0],
                [0, 0xE2, 1, 0, 0, 1, 0, 0, 2],
                [0, 0xB6, 0, 0, 0, 0, 0, 0, 0],
            ]
        );
        // This look has no room for the fans.
        state.look = 0;
        lcd.show(&state, false).unwrap();
        assert_eq!(hid.take()[2], [0, 0xE2, 0, 0, 0, 1, 0, 0, 2]);
        state.content = Content::Picture;
        lcd.show(&state, false).unwrap();
        assert_eq!(
            hid.take(),
            [
                [0, 0xE4, 5, 0, 0, 0x07, 0xFF, 0xF8, 0x1F],
                [0, 0xB6, 0, 0, 0, 0, 0, 0, 0],
            ]
        );
    }

    const PACE: Pace = Pace {
        stopped: &|| false,
        progress: &|_| {},
        real: false,
    };

    fn picture() -> Picture {
        let bytes = usize::from(SIZE) * usize::from(SIZE) * 2;
        Picture {
            delay: 0,
            frames: vec![(0..bytes).map(|i| (i / 64) as u8).collect()],
        }
    }

    #[test]
    fn a_picture_only_fills_its_own_place() {
        let (mut lcd, hid) = lcd();
        lcd.upload(&picture(), &PACE).unwrap();
        let sent = hid.take();
        assert_eq!(sent.len(), 1 + 50 * 66 + 1);
        assert_eq!(sent[0], [0, 0xE7, 1, 0, 0, 0, 0, 0, 0]);
        for (i, sector) in sent[1..sent.len() - 1].chunks(66).enumerate() {
            let [_, high, middle, low] = (PLACE + i as u32 * 4096).to_be_bytes();
            assert_eq!(sector[0], [0, 0xD5, 0, high, middle, low, 0, 0, 0]);
            assert!(sector[1..65].iter().all(|p| p.len() == 65 && p[0] == 0));
            assert_eq!(sector[1][1], (i * 64) as u8);
            assert_eq!(sector[65], [0, 0xD5, 1, 0, 0, 0, 0, 0, 0]);
        }
        assert_eq!(sent[1 + 49 * 66][..6], [0, 0xD5, 0, 0xFF, 0xF0, 0]);
        assert_eq!(sent[sent.len() - 1], [0, 0xE7, 2, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn a_stopped_upload_is_closed() {
        let (mut lcd, hid) = lcd();
        let left = std::cell::Cell::new(100);
        let stopped = || {
            left.set(left.get() - 1);
            left.get() <= 0
        };
        let pace = Pace {
            stopped: &stopped,
            ..PACE
        };
        let result = lcd.upload(&picture(), &pace);
        assert!(matches!(result, Err(DeviceError::Stopped)));
        assert_eq!(hid.take().pop().unwrap()[..3], [0, 0xE7, 2]);
    }

    #[test]
    fn pump_fan_and_disk_commands_are_never_sent() {
        let (mut lcd, hid) = lcd();
        lcd.show(&ScreenState::default(), false).unwrap();
        lcd.upload(&picture(), &PACE).unwrap();
        for report in hid.take().iter().filter(|r| r.len() == 9) {
            assert!([0xB6, 0xD5, 0xE2, 0xE4, 0xE7].contains(&report[1]));
        }
    }
}
