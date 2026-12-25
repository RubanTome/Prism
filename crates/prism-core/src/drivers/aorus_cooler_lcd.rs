//! The round screen of the AORUS Liquid Cooler (1044:7A46).
//!
//! The commands were read in a USB capture of Gigabyte's software shared in
//! liquidctl/collected-device-data. A picture goes to a place of its own in the
//! memory of the cooler. The way to replace the drawings of the maker, which
//! restarts the cooler as a disk, is never used.

use super::{
    aorus_cooler::{Link, APPLY},
    cpu::{Processor, Sensor},
};
use crate::{
    screen::{
        Content, Pace, Picture, Reading, Readings, Screen, ScreenInfo, ScreenState, UploadTimes,
    },
    DeviceError, Rgb,
};
use std::time::{Duration, Instant};

const SIZE: u16 = 320;

const PROCESSOR: u8 = 0xE0;
const NAME: u8 = 0xE1;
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
pub(super) const PLACE: u32 = 0x00FC_E000;
pub(super) const PLACE_END: u32 = 0x0100_0000;
const SECTOR_SIZE: usize = 4096;
const PACKET: usize = 64;

/// The memory needs this to clear a sector.
const ERASE: Duration = Duration::from_millis(200);
/// Time between two packets in the software of the maker.
const PACKET_PAUSE: Duration = Duration::from_millis(12);
const PAUSE: Duration = Duration::from_millis(12);
const ATTEMPTS: usize = 3;

/// How often the cooler gets the temperature of the processor. Its fans follow
/// it too. Both are as with the software of the maker.
const FEED: Duration = Duration::from_secs(5);

/// The cooler has three speeds to go from one reading to the next.
const MAX_SECONDS: u8 = 3;

/// Order of the readings in the command.
const ORDER: [Option<Reading>; 6] = [
    Some(Reading::Fan),
    Some(Reading::Clock),
    Some(Reading::Pump),
    Some(Reading::Name),
    Some(Reading::Temperature),
    Some(Reading::Threads),
];
/// What the cooler cannot measure by itself.
const FROM_PROCESSOR: [Reading; 3] = [Reading::Temperature, Reading::Clock, Reading::Threads];

pub(super) struct Lcd {
    info: ScreenInfo,
    link: Link,
    /// Missing without PawnIO, or without administrator rights.
    sensor: Option<(Processor, Box<dyn Sensor>)>,
    named: bool,
    /// Whether real time must pass. Never false outside of tests.
    real: bool,
}

impl Lcd {
    pub fn new(link: Link, id: &str, sensor: Option<(Processor, Box<dyn Sensor>)>) -> Self {
        // Only the last look has room for the fans and the pump.
        let mut looks = vec![vec![Reading::Temperature, Reading::Clock, Reading::Name]; 3];
        looks.push(ORDER.into_iter().flatten().collect());
        if sensor.is_none() {
            for look in &mut looks {
                look.retain(|reading| !FROM_PROCESSOR.contains(reading));
            }
        }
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
                readings_on_picture: false,
                max_seconds: MAX_SECONDS,
                max_frames: 1,
                turns: vec![0, 1, 2, 3],
                times: UploadTimes {
                    picture: 52,
                    animation: 52,
                    frame: 0,
                },
            },
            link,
            sensor,
            named: false,
            real: true,
        }
    }

    fn rest(&self, time: Duration) {
        if self.real {
            std::thread::sleep(time);
        }
    }

    /// Sends the temperature of the processor. A failed reading sends nothing:
    /// a made-up value would mislead the fans.
    fn report(&self) -> Result<Readings, DeviceError> {
        let Some((processor, sensor)) = &self.sensor else {
            return Ok(Readings::new());
        };
        let now = sensor.read()?;
        self.link.open().send(&[
            PROCESSOR,
            1,
            now.temperature,
            processor.threads,
            now.clock / 10,
            now.clock % 10,
            processor.cores,
            0,
        ])?;
        Ok(Readings::from([
            (Reading::Temperature, now.temperature.into()),
            (Reading::Clock, u32::from(now.clock) * 100),
            (Reading::Threads, processor.threads.into()),
        ]))
    }

    /// Tells the cooler which processor to name, once.
    fn name(&mut self) -> Result<(), DeviceError> {
        let Some((processor, _)) = self.sensor.as_ref().filter(|_| !self.named) else {
            return Ok(());
        };
        for (line, text) in (1..).zip(name_lines(processor)) {
            let mut command = [NAME, line, 0, 0, 0, 0, 0, 0];
            command[2..].copy_from_slice(&text);
            self.link.open().send(&command)?;
            self.rest(PAUSE * 2);
        }
        self.named = true;
        Ok(())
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

/// Three lines of six letters, such as RYZEN, 2700X and 8-CORE.
fn name_lines(processor: &Processor) -> [[u8; 6]; 3] {
    let model = (processor.name.split_whitespace())
        .find(|word| word.starts_with(|c: char| c.is_ascii_digit()) && word.len() > 3)
        .unwrap_or_default();
    let dash = if processor.cores < 10 { "-" } else { "" };
    let cores = format!("{}{dash}CORE", processor.cores);
    ["RYZEN", model, &cores].map(|text| {
        let mut line = [b' '; 6];
        for (place, letter) in line.iter_mut().zip(text.bytes()) {
            *place = letter.to_ascii_uppercase();
        }
        line
    })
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
        self.name()?;
        // Before the look, so that it starts with a real value. A sensor that
        // fails is told by `feed`, and does not keep the look away.
        let _ = self.report();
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
            let mut command = [
                READINGS,
                0,
                0,
                0,
                0,
                0,
                0,
                state.seconds.clamp(1, MAX_SECONDS),
            ];
            let mut shown: Vec<Reading> = state.shown_readings(&self.info).collect();
            // The first looks have one place for both.
            if state.look < 3 && shown.contains(&Reading::Temperature) {
                shown.retain(|r| *r != Reading::Clock);
            }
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

    fn feed_every(&self, _: &ScreenState) -> Option<Duration> {
        self.sensor.is_some().then_some(FEED)
    }

    fn feed(&mut self) -> Result<Readings, DeviceError> {
        self.report()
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
                // The fans still follow the processor meanwhile.
                let _ = self.report();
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
    use crate::drivers::{cpu::State, hid::fake::FakeHid};

    struct FakeSensor(Option<u8>);
    impl Sensor for FakeSensor {
        fn read(&self) -> Result<State, DeviceError> {
            let temperature = (self.0).ok_or_else(|| DeviceError::Io("broken".into()))?;
            Ok(State {
                temperature,
                clock: 22,
            })
        }
    }

    fn with_sensor(temperature: Option<u8>) -> (Lcd, FakeHid) {
        let (mut lcd, hid) = lcd();
        let processor = Processor {
            name: "AMD Ryzen 7 2700X Eight-Core Processor".into(),
            family: 0x17,
            cores: 8,
            threads: 16,
        };
        let sensor = Some((
            processor,
            Box::new(FakeSensor(temperature)) as Box<dyn Sensor>,
        ));
        lcd = Lcd::new(lcd.link, "cooler", sensor);
        lcd.real = false;
        (lcd, hid)
    }

    #[test]
    fn the_logo_shows_the_temperature_and_the_name_of_the_processor() {
        let (mut lcd, hid) = with_sensor(Some(43));
        lcd.show(&ScreenState::default(), false).unwrap();
        // The same bytes as in the capture, for the same processor.
        assert_eq!(
            hid.take(),
            [
                [0, 0xE1, 1, 0x52, 0x59, 0x5A, 0x45, 0x4E, 0x20],
                [0, 0xE1, 2, 0x32, 0x37, 0x30, 0x30, 0x58, 0x20],
                [0, 0xE1, 3, 0x38, 0x2D, 0x43, 0x4F, 0x52, 0x45],
                [0, 0xE0, 1, 0x2B, 0x10, 2, 2, 8, 0],
                [0, 0xE4, 1, 0, 0, 0x07, 0xFF, 0xF8, 0x1F],
                [0, 0xB6, 0, 0, 0, 0, 0, 0, 0],
                [0, 0xE2, 0, 0, 0, 1, 1, 0, 3],
                [0, 0xB6, 0, 0, 0, 0, 0, 0, 0],
            ]
        );
        assert_eq!(lcd.feed().unwrap()[&Reading::Temperature], 43);
        assert_eq!(hid.take(), [[0, 0xE0, 1, 0x2B, 0x10, 2, 2, 8, 0]]);
    }

    #[test]
    fn a_broken_sensor_never_misleads_the_fans() {
        let (mut lcd, hid) = with_sensor(None);
        assert!(lcd.feed().is_err());
        lcd.show(&ScreenState::default(), false).unwrap();
        assert!(hid.take().iter().all(|report| report[1] != 0xE0));
    }

    fn lcd() -> (Lcd, FakeHid) {
        let hid = FakeHid::new(|_| None);
        let mut lcd = Lcd::new(Link::new(Box::new(hid.clone())), "cooler", None);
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
