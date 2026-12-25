//! The screen on the edge of AORUS graphics cards of the RTX 30 series.
//!
//! The commands come from whiwoon/aorus-rtx30-lcd and CodeTorchAI/AorusLcd, and
//! the pace of an upload from Otm02/aorus-rtx3070-master-lcd-fix (all MIT):
//! Gigabyte's own software sends faster than the screen can store, which can
//! leave it with a damaged picture. Its firmware is never touched.

use super::{nvapi, nvml::Nvml};
use crate::{
    screen::{
        Content, Pace, Picture, Reading, Readings, Screen, ScreenInfo, ScreenState, UploadTimes,
    },
    DeviceError, Rgb,
};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

const ADDRESS: u8 = 0x61;
const MAGIC: [u8; 4] = [0xCB, 0x55, 0xAC, 0x38];
/// Every transfer to the screen has this size, commands included.
const PAGE: usize = 256;
type Page = [u8; PAGE];

const WIDTH: u16 = 320;
const HEIGHT: u16 = 170;

const FIRMWARE: u8 = 0xD6;
const UPLOAD_STATE: u8 = 0xD7;
const READINGS: u8 = 0xE1;
const VALUES: u8 = 0xE3;
const MODE: u8 = 0xE5;
const POWER: u8 = 0xE7;
const OVERLAY: u8 = 0xEA;
const HEADER: u8 = 0xF1;
const MARK: u8 = 0xF2;
const CYCLE: u8 = 0xF3;
const CANCEL: u8 = 0x66;

/// Where pictures and animations go, then the memory chip. Nothing else is written.
const PICTURE_PLACE: [u8; 5] = [0x01, 0xF2, 0x58, 0x00, 1];
const ANIMATION_PLACE: [u8; 5] = [0, 0, 0, 0, 2];

const ON: u8 = 1;
const OFF: u8 = 2;
const BEGIN: u8 = 1;
const END: u8 = 2;

/// Modes, as the screen numbers them. The looks come first, from 1.
const PICTURE_MODE: u8 = 4;
const ANIMATION_MODE: u8 = 6;
const MASCOT_MODE: u8 = 7;
const CYCLE_MODE: u8 = 10;

/// The only firmware whose uploads are known: 2.3. Other 2.x ones have the same
/// looks, and get nothing else.
const UPLOAD_FIRMWARE: u8 = 0x23;

/// Order of the readings in the commands. Frames per second are never sent.
const ORDER: [Option<Reading>; 8] = [
    Some(Reading::Temperature),
    Some(Reading::Clock),
    Some(Reading::Usage),
    Some(Reading::Fan),
    Some(Reading::MemoryClock),
    Some(Reading::MemoryUsage),
    None,
    Some(Reading::Power),
];

/// The furthest place where the values fit over a picture: their name, then the
/// number below it, take up to 160 by 72 pixels.
const LAST_PLACE: [u8; 2] = [160, 98];

/// The values are read this often. A transfer keeps a processor core busy for
/// 23 ms, so they are only sent when they moved, or got old.
const FEED: Duration = Duration::from_secs(2);
const FEEDS_UNTIL_OLD: u32 = 5;

/// Time a command takes.
const COMMAND: Duration = Duration::from_millis(550);
/// Just enough for the screen to have read a command, before the one that
/// stops it from drawing.
const BRIEF: Duration = Duration::from_millis(30);
/// Time to store a page.
const STORE: Duration = Duration::from_millis(12);
/// The screen forgets half a page after 1.2 seconds. Sending it again earlier
/// would shift the rest of the picture.
const FORGET: Duration = Duration::from_millis(1400);
const ATTEMPTS: usize = 5;
/// After an animation, the screen clears the other half of its memory by itself.
/// Reading the animation meanwhile can make it restart, so it waits on a look.
const CLEANING: Duration = Duration::from_secs(90);
/// Animations stay off until still pictures are confirmed on a real card: they
/// use the memory where a known firmware bug can leave the screen restarting.
/// 60 is the most that is not unreasonably slow to send.
const MAX_FRAMES: usize = 1;

/// The bus of the card, replaceable in tests.
trait Bus: Send {
    fn write(&self, page: &Page) -> Result<(), DeviceError>;
    fn ask(&self, page: &Page) -> Result<[u8; 4], DeviceError>;
}

struct CardBus(Arc<Mutex<nvapi::Gpu>>);

impl Bus for CardBus {
    fn write(&self, page: &Page) -> Result<(), DeviceError> {
        allowed(page)?;
        let gpu = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        gpu.write_slowly(ADDRESS, page)
    }

    fn ask(&self, page: &Page) -> Result<[u8; 4], DeviceError> {
        allowed(page)?;
        // Nothing may come between the question and its answer.
        let gpu = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        gpu.write_slowly(ADDRESS, page)?;
        let mut reply = [0; 4];
        gpu.read_slowly(ADDRESS, &mut reply)?;
        Ok(reply)
    }
}

/// The last barrier before the hardware: whatever bug the rest of Prism has,
/// the commands that change the firmware or its startup never get through.
fn allowed(page: &Page) -> Result<(), DeviceError> {
    const KNOWN: [u8; 11] = [
        FIRMWARE,
        UPLOAD_STATE,
        READINGS,
        VALUES,
        MODE,
        POWER,
        OVERLAY,
        HEADER,
        MARK,
        CYCLE,
        CANCEL,
    ];
    // Pixels never look like a command, see `pages`.
    let is_command = page[1..5] == MAGIC;
    let place_is_known =
        page[0] != HEADER || page[5..10] == PICTURE_PLACE || page[5..10] == ANIMATION_PLACE;
    if is_command && !(KNOWN.contains(&page[0]) && place_is_known) {
        return Err(DeviceError::Io(format!("refused command {:02X}", page[0])));
    }
    Ok(())
}

fn page(bytes: &[u8]) -> Page {
    let mut page = [0; PAGE];
    page[..bytes.len()].copy_from_slice(bytes);
    page
}

fn command(code: u8, arguments: &[u8]) -> Page {
    page(&[&[code][..], &MAGIC, arguments].concat())
}

/// The screen of a card and its firmware, or why it is left alone.
pub fn find(
    gpu: &Arc<Mutex<nvapi::Gpu>>,
    id: &str,
) -> Result<(Box<dyn Screen>, String), DeviceError> {
    let bus = CardBus(Arc::clone(gpu));
    let firmware = identify(&bus).or_else(|_| {
        // The bus may have been busy.
        std::thread::sleep(FORGET);
        identify(&bus)
    })?;
    let mut lcd = Lcd::new(Box::new(bus), Some(Arc::clone(gpu)), id);
    let mut text = format!("firmware {}.{}", firmware >> 4, firmware & 15);
    if firmware != UPLOAD_FIRMWARE {
        lcd.info.contents = vec![Content::Readings, Content::Mascot];
        text += ", no pictures";
    }
    Ok((Box::new(lcd), text))
}

/// Checks that the right controller answers, before anything else is sent.
/// Gives its firmware.
fn identify(bus: &dyn Bus) -> Result<u8, DeviceError> {
    let reply = bus.ask(&command(FIRMWARE, &[]))?;
    if reply[0] != FIRMWARE || reply[1] >> 4 != 2 {
        return Err(DeviceError::Io(format!("unknown answer {reply:02X?}")));
    }
    Ok(reply[1])
}

struct Lcd {
    info: ScreenInfo,
    bus: Box<dyn Bus>,
    gpu: Option<Arc<Mutex<nvapi::Gpu>>>,
    /// Loaded while a value needs it, which only happens with old drivers.
    nvml: Option<Nvml>,
    /// What the card may use, in milliwatts, or 0 when nothing tells it. The
    /// driver of the lights only gives the power as a part of it.
    power_limit: Option<u32>,
    /// The last page sent for each command, so that only changes are sent.
    /// The overlay has one for each kind of picture.
    sent: BTreeMap<(u8, u8), Page>,
    /// The readings on screen, the last ones sent, and how many reads ago.
    live: Vec<Reading>,
    fed: Readings,
    age: u32,
    /// Whether real time must pass. Never false outside of tests.
    real: bool,
}

impl Lcd {
    fn new(bus: Box<dyn Bus>, gpu: Option<Arc<Mutex<nvapi::Gpu>>>, id: &str) -> Self {
        let readings: Vec<Reading> = ORDER.into_iter().flatten().collect();
        Self {
            info: ScreenInfo {
                id: id.into(),
                width: WIDTH,
                height: HEIGHT,
                round: false,
                looks: vec![readings; 3],
                tinted: false,
                contents: vec![
                    Content::Readings,
                    Content::Picture,
                    Content::Mascot,
                    Content::Cycle,
                ],
                can_turn_off: true,
                readings_on_picture: Some(LAST_PLACE),
                max_seconds: 30,
                max_frames: MAX_FRAMES,
                turns: vec![0, 2],
                // A page takes 23 ms on the bus and 12 ms to store.
                times: UploadTimes {
                    picture: 35,
                    animation: 130,
                    frame: 20,
                },
            },
            bus,
            gpu,
            nvml: None,
            power_limit: None,
            sent: BTreeMap::new(),
            live: Vec::new(),
            fed: Readings::new(),
            age: 0,
            real: true,
        }
    }

    fn rest(&self, time: Duration) {
        if self.real {
            std::thread::sleep(time);
        }
    }

    /// Sends a command, unless the screen already follows it.
    fn set(&mut self, code: u8, arguments: &[u8]) -> Result<(), DeviceError> {
        let page = command(code, arguments);
        let kind = if code == OVERLAY { arguments[0] } else { 0 };
        if self.sent.get(&(code, kind)) == Some(&page) {
            return Ok(());
        }
        // Forgotten until it has arrived.
        self.sent.remove(&(code, kind));
        self.bus.write(&page)?;
        self.sent.insert((code, kind), page);
        self.rest(COMMAND);
        Ok(())
    }

    fn mode_of(content: Content, look: usize, animated: bool) -> u8 {
        match content {
            Content::Picture if animated => ANIMATION_MODE,
            Content::Picture => PICTURE_MODE,
            Content::Mascot => MASCOT_MODE,
            Content::Cycle => CYCLE_MODE,
            Content::Readings => look as u8 + 1,
        }
    }

    /// Sends one page of a picture, again if the bus was busy.
    fn send_page(&self, page: &Page, pace: &Pace) -> Result<(), DeviceError> {
        for _ in 1..ATTEMPTS {
            if self.bus.write(page).is_ok() {
                return pace.wait(STORE);
            }
            pace.wait(FORGET)?;
        }
        self.bus.write(page)?;
        pace.wait(STORE)
    }

    fn send_picture(&self, picture: &Picture, pace: &Pace) -> Result<(), DeviceError> {
        let send = |page: Page| {
            self.bus.write(&page)?;
            pace.wait(COMMAND)
        };
        let animated = picture.frames.len() > 1;
        let pages = pages(&if animated {
            animation(&picture.frames)
        } else {
            still(&picture.frames[0])
        });

        // Leaves the pages of an upload that was cut short.
        self.bus.write(&command(CANCEL, &[0xAB, 0xCD, 0xEF]))?;
        pace.wait(COMMAND)?;
        send(command(POWER, &[ON]))?;
        // The end of the upload goes back to the mode of its start. The start
        // stops the drawing: it follows at once, because the old picture may be
        // damaged.
        let mode = if animated {
            ANIMATION_MODE
        } else {
            PICTURE_MODE
        };
        self.bus.write(&command(MODE, &[mode]))?;
        pace.wait(BRIEF)?;
        send(command(MARK, &[BEGIN]))?;
        send(header(picture, pages.len()))?;
        pace.wait(erase_time(pages.len(), animated))?;

        for (i, page) in pages.iter().enumerate() {
            self.send_page(page, pace)?;
            (pace.progress)((i + 1) as f32 / pages.len() as f32);
        }
        pace.wait(COMMAND)?;
        let state = self.bus.ask(&command(UPLOAD_STATE, &[]))?;
        if state[..2] != [UPLOAD_STATE, 0] {
            return Err(DeviceError::Io(format!(
                "the screen still waits: {state:02X?}"
            )));
        }
        pace.wait(COMMAND)?;
        self.bus.write(&command(MARK, &[END]))?;
        pace.wait(if animated { BRIEF } else { COMMAND })?;
        // Asked for the mode it is already in, the screen would not draw again.
        self.bus.write(&command(MODE, &[1]))?;
        pace.wait(if animated { CLEANING } else { COMMAND * 2 })
    }
}

impl Screen for Lcd {
    fn info(&self) -> &ScreenInfo {
        &self.info
    }

    fn show(&mut self, state: &ScreenState, animated: bool) -> Result<(), DeviceError> {
        if !state.is_live() {
            self.nvml = None;
        }
        if !state.on {
            return self.set(POWER, &[OFF]);
        }
        self.set(POWER, &[ON])?;
        self.live.clear();
        if state.is_live() {
            self.live.extend(state.shown_readings(&self.info));
        }
        // The values may have grown old while nothing showed them.
        self.fed.clear();
        if state.shows(Content::Readings) || state.shows(Content::Picture) {
            let mut arguments = ORDER
                .map(|r| u8::from(r.is_some_and(|r| self.live.contains(&r))))
                .to_vec();
            arguments.push(state.seconds);
            self.set(READINGS, &arguments)?;
        }
        if state.shows(Content::Picture) {
            let [x, y] = state.place;
            // Where the picture starts, then the column where it ends: the
            // screen paints everything black from there.
            let [end, rest] = WIDTH.to_be_bytes();
            let Rgb { r, g, b } = state.color;
            let over = u8::from(state.over_picture && !self.live.is_empty());
            // One for still pictures and one for animations
            for kind in [1, 2] {
                let place = [0, 0, end, rest, 0, x, 0, y];
                self.set(OVERLAY, &[&[kind, r, g, b][..], &place, &[over]].concat())?;
            }
        }
        if state.content == Content::Cycle {
            let mut arguments = vec![state.seconds];
            arguments.extend((state.cycle.iter()).map(|c| Self::mode_of(*c, state.look, animated)));
            self.set(CYCLE, &arguments)?;
        }
        self.set(MODE, &[Self::mode_of(state.content, state.look, animated)])
    }

    fn upload(&mut self, picture: &Picture, pace: &Pace) -> Result<(), DeviceError> {
        self.sent.clear();
        let result = self.send_picture(picture, pace);
        if result.is_err() {
            // The picture is damaged: leave it, and go back to a look of the screen.
            self.rest(FORGET);
            let _ = self.bus.write(&command(CANCEL, &[0xAB, 0xCD, 0xEF]));
            self.rest(BRIEF);
            let _ = self.bus.write(&command(MODE, &[1]));
            self.rest(COMMAND);
        }
        result
    }

    fn feed_every(&self, state: &ScreenState) -> Option<Duration> {
        state.is_live().then_some(FEED)
    }

    fn feed(&mut self) -> Result<Readings, DeviceError> {
        let Some(gpu) = &self.gpu else {
            return Ok(Readings::new());
        };
        // What the driver of the lights knows costs nothing more. The other
        // library takes memory, so it only comes for what is left.
        let (device, subsystem, mut readings, power) = {
            let gpu = gpu.lock().unwrap_or_else(PoisonError::into_inner);
            let known = |r: &Reading| Some((*r, gpu.reading(*r)?));
            let readings: Readings = self.live.iter().filter_map(known).collect();
            let wanted = self.live.contains(&Reading::Power);
            let power = wanted.then(|| gpu.power()).flatten();
            (gpu.device_id(), gpu.subsystem_id(), readings, power)
        };
        if let Some(part) = power {
            // Once is enough, and the library leaves the memory right after.
            let limit = *self.power_limit.get_or_insert_with(|| {
                let nvml = Nvml::open(device, subsystem).ok();
                nvml.and_then(|n| n.power_limit()).unwrap_or_default()
            });
            if limit > 0 {
                readings.insert(Reading::Power, watts(part, limit));
            }
        }
        let left: Vec<Reading> = (self.live.iter().copied())
            .filter(|r| *r != Reading::Fan && !readings.contains_key(r))
            .collect();
        if left.is_empty() {
            self.nvml = None;
        } else {
            if self.nvml.is_none() {
                self.nvml = Some(Nvml::open(device, subsystem)?);
            }
            if let Some(nvml) = &self.nvml {
                readings.extend(left.iter().filter_map(|r| Some((*r, nvml.read(*r)?))));
            }
        }
        self.age += 1;
        if self.age >= FEEDS_UNTIL_OLD || moved(&self.fed, &readings) {
            self.bus.write(&command(VALUES, &values(&readings)))?;
            self.fed.clone_from(&readings);
            self.age = 0;
        }
        Ok(readings)
    }
}

/// From thousandths of a percent of a number of milliwatts.
fn watts(part: u32, limit: u32) -> u32 {
    ((u64::from(part) * u64::from(limit) + 50_000_000) / 100_000_000) as u32
}

/// Whether somebody could care about the difference.
fn moved(old: &Readings, new: &Readings) -> bool {
    let step = |r| match r {
        Reading::Clock | Reading::MemoryClock => 15,
        Reading::Fan => 50,
        Reading::Usage => 2,
        Reading::Power => 3,
        _ => 1,
    };
    !old.keys().eq(new.keys()) || new.iter().any(|(r, v)| v.abs_diff(old[r]) >= step(*r))
}

/// The live values, in the order and sizes the screen expects.
fn values(readings: &Readings) -> Vec<u8> {
    let get = |r| readings.get(&r).copied().unwrap_or_default();
    let byte = |r| [get(r).min(255) as u8];
    let word = |r| (get(r).min(65_535) as u16).to_be_bytes();
    [
        &byte(Reading::Temperature)[..],
        &word(Reading::Clock),
        &byte(Reading::Usage),
        &word(Reading::Fan),
        &word(Reading::MemoryClock),
        &byte(Reading::MemoryUsage),
        &[0, 0],
        &word(Reading::Power),
    ]
    .concat()
}

/// Announces an upload: where it goes, its size, and how to clear the memory.
fn header(picture: &Picture, pages: usize) -> Page {
    let animated = picture.frames.len() > 1;
    let mut arguments = Vec::with_capacity(14);
    // Then 1 to clear small blocks or 2 for large ones
    let (place, clear) = if animated {
        (ANIMATION_PLACE, 2)
    } else {
        (PICTURE_PLACE, 1)
    };
    // The first frame of an animation is stored twice.
    let (frames, delay) = if animated {
        (
            picture.frames.len() as u16 + 1,
            picture.delay.clamp(20, 255),
        )
    } else {
        (0, 0)
    };
    arguments.extend(place);
    arguments.extend((pages as u32).to_be_bytes());
    arguments.extend(frames.to_be_bytes());
    arguments.extend([delay as u8, clear, 0]);
    command(HEADER, &arguments)
}

fn erase_time(pages: usize, animated: bool) -> Duration {
    let blocks = |size: usize| (pages * PAGE / size + 1) as f32;
    Duration::from_secs_f32(if animated {
        blocks(65_536) * 1.8 + 1.5
    } else {
        blocks(4096) * 0.35 + 1.0
    })
}

const RAW: u16 = 1;
const PACKED: u16 = 3;

/// A list of frames as the screen stores them: how many, then the last byte,
/// the size and the format of each, then their pixels.
fn container(frames: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut bytes = (frames.len() as u16).to_le_bytes().to_vec();
    let mut end = 2 + 10 * frames.len();
    for (format, frame) in frames {
        end += frame.len();
        bytes.extend((end as u32 - 1).to_le_bytes());
        for value in [WIDTH, HEIGHT, *format] {
            bytes.extend(value.to_le_bytes());
        }
    }
    for (_, frame) in frames {
        bytes.extend(frame);
    }
    bytes
}

fn still(frame: &[u8]) -> Vec<u8> {
    let mut bytes = container(&[(RAW, frame.to_vec())]);
    // Fills whole blocks, or the end of the last one would keep old pixels.
    bytes.resize(432 * PAGE, 0xFF);
    bytes
}

fn animation(frames: &[Vec<u8>]) -> Vec<u8> {
    let mut packed: Vec<(u16, Vec<u8>)> = (frames.iter())
        .map(|frame| {
            let small = pack(frame);
            if small.len() < frame.len() {
                (PACKED, small)
            } else {
                (RAW, frame.clone())
            }
        })
        .collect();
    packed.insert(0, packed[0].clone());
    container(&packed)
}

/// Shortens runs of at least three equal pixels. Each part starts with its
/// number of pixels, whose highest bit tells that one pixel is repeated.
fn pack(frame: &[u8]) -> Vec<u8> {
    const LONGEST: usize = 0x7FFF;
    let pixels = frame.as_chunks::<2>().0;
    let run = |at: usize| {
        let same = pixels[at..].iter().take_while(|p| **p == pixels[at]);
        same.take(LONGEST).count()
    };
    let mut packed = Vec::new();
    let mut i = 0;
    while i < pixels.len() {
        let same = run(i);
        if same >= 3 {
            packed.extend((same as u16 | 0x8000).to_le_bytes());
            packed.extend(pixels[i]);
            i += same;
            continue;
        }
        let start = i;
        while i < pixels.len()
            && i - start < LONGEST
            && !(i + 2 < pixels.len() && pixels[i] == pixels[i + 1] && pixels[i] == pixels[i + 2])
        {
            i += 1;
        }
        packed.extend(((i - start) as u16).to_le_bytes());
        packed.extend(pixels[start..i].iter().flatten());
    }
    packed
}

fn pages(bytes: &[u8]) -> Vec<Page> {
    bytes
        .chunks(PAGE)
        .map(|chunk| {
            let mut page = [0xFF; PAGE];
            page[..chunk.len()].copy_from_slice(chunk);
            // The screen would take this page for a command. One bit of one
            // pixel is enough, and nobody can see it.
            if page[1..5] == MAGIC {
                page[1] ^= 1;
            }
            page
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: usize = WIDTH as usize * HEIGHT as usize * 2;

    #[derive(Clone, Default)]
    struct FakeBus {
        sent: Arc<Mutex<Vec<Page>>>,
        /// Numbers of the writes that fail.
        failing: Vec<usize>,
        writes: Arc<Mutex<usize>>,
    }

    impl FakeBus {
        fn take(&self) -> Vec<Page> {
            std::mem::take(&mut self.sent.lock().unwrap())
        }
    }

    impl Bus for FakeBus {
        fn write(&self, page: &Page) -> Result<(), DeviceError> {
            let mut writes = self.writes.lock().unwrap();
            *writes += 1;
            if self.failing.contains(&writes) {
                return Err(DeviceError::Io("busy".into()));
            }
            self.sent.lock().unwrap().push(*page);
            Ok(())
        }
        fn ask(&self, page: &Page) -> Result<[u8; 4], DeviceError> {
            self.sent.lock().unwrap().push(*page);
            Ok(match page[0] {
                FIRMWARE => [FIRMWARE, 0x23, 0, 0],
                _ => [page[0], 0, 0, 0],
            })
        }
    }

    fn lcd(bus: &FakeBus) -> Lcd {
        let mut lcd = Lcd::new(Box::new(bus.clone()), None, "card");
        lcd.real = false;
        lcd
    }

    const PACE: Pace = Pace {
        stopped: &|| false,
        progress: &|_| {},
        real: false,
    };

    fn starts(pages: &[Page], size: usize) -> Vec<Vec<u8>> {
        pages.iter().map(|p| p[..size].to_vec()).collect()
    }

    const M: [u8; 4] = MAGIC;

    #[test]
    fn a_look_gets_its_readings_and_only_changes_are_sent_again() {
        let bus = FakeBus::default();
        let mut lcd = lcd(&bus);
        let mut state = ScreenState {
            look: 1,
            readings: vec![Reading::Temperature, Reading::Fan, Reading::Power],
            seconds: 4,
            ..Default::default()
        };
        lcd.show(&state, false).unwrap();
        assert_eq!(
            starts(&bus.take(), 15),
            [
                [&[0xE7], &M[..], &[1, 0, 0, 0, 0, 0, 0, 0, 0, 0]].concat(),
                [&[0xE1], &M[..], &[1, 0, 0, 1, 0, 0, 0, 1, 4, 0]].concat(),
                [&[0xE5], &M[..], &[2, 0, 0, 0, 0, 0, 0, 0, 0, 0]].concat(),
            ]
        );
        state.look = 2;
        lcd.show(&state, false).unwrap();
        assert_eq!(starts(&bus.take(), 6), [[0xE5, M[0], M[1], M[2], M[3], 3]]);
        state.on = false;
        lcd.show(&state, false).unwrap();
        assert_eq!(starts(&bus.take(), 6), [[0xE7, M[0], M[1], M[2], M[3], 2]]);
    }

    #[test]
    fn a_cycle_lists_its_modes() {
        let bus = FakeBus::default();
        let state = ScreenState {
            content: Content::Cycle,
            cycle: vec![Content::Readings, Content::Picture, Content::Mascot],
            ..Default::default()
        };
        lcd(&bus).show(&state, true).unwrap();
        let sent = bus.take();
        assert_eq!(sent[4][..9], [0xF3, M[0], M[1], M[2], M[3], 5, 1, 6, 7]);
        assert_eq!(sent[5][..6], [0xE5, M[0], M[1], M[2], M[3], 10]);
    }

    #[test]
    fn a_picture_is_announced_then_sent_in_order() {
        let bus = FakeBus::default();
        let frame: Vec<u8> = (0..FRAME).map(|i| (i / 256) as u8).collect();
        let frames = vec![frame.clone()];
        lcd(&bus)
            .upload(&Picture { delay: 0, frames }, &PACE)
            .unwrap();
        let sent = bus.take();
        assert_eq!(sent.len(), 5 + 432 + 3);
        assert_eq!(
            sent[0][..8],
            [0x66, M[0], M[1], M[2], M[3], 0xAB, 0xCD, 0xEF]
        );
        // The end goes back to this mode.
        assert_eq!(sent[2][..6], [0xE5, M[0], M[1], M[2], M[3], 4]);
        assert_eq!(sent[3][..6], [0xF2, M[0], M[1], M[2], M[3], 1]);
        assert_eq!(
            sent[4][5..20],
            [0x01, 0xF2, 0x58, 0x00, 1, 0, 0, 1, 0xB0, 0, 0, 0, 1, 0, 0]
        );
        assert_eq!(
            sent[5][..12],
            [1, 0, 0x0B, 0xA9, 1, 0, 0x40, 1, 0xAA, 0, 1, 0]
        );
        let pixels = sent[5..5 + 432].concat();
        assert_eq!(pixels[12..12 + FRAME], frame);
        assert!(pixels[12 + FRAME..].iter().all(|b| *b == 0xFF));
        assert_eq!(sent[437][0], 0xD7);
        assert_eq!(sent[438][..6], [0xF2, M[0], M[1], M[2], M[3], 2]);
        // Another mode, so that the picture is really drawn afterwards.
        assert_eq!(sent[439][..6], [0xE5, M[0], M[1], M[2], M[3], 1]);
    }

    #[test]
    fn readings_go_over_the_picture_when_wanted() {
        let bus = FakeBus::default();
        let mut lcd = lcd(&bus);
        let mut state = ScreenState {
            content: Content::Picture,
            readings: vec![Reading::Temperature, Reading::Power],
            color: Rgb::new(9, 8, 7),
            place: [12, 34],
            ..Default::default()
        };
        lcd.show(&state, false).unwrap();
        let sent = bus.take();
        assert_eq!(sent[1][5..14], [1, 0, 0, 0, 0, 0, 0, 1, 5]);
        for (page, kind) in sent[2..4].iter().zip([1, 2]) {
            // The picture ends at column 320. With 0, all of it would be black.
            let expected = [kind, 9, 8, 7, 0, 0, 1, 64, 0, 12, 0, 34, 1];
            assert_eq!((page[0], &page[5..18]), (0xEA, &expected[..]));
        }
        assert_eq!(sent[4][..6], [0xE5, M[0], M[1], M[2], M[3], 4]);
        assert!(lcd.feed_every(&state).is_some());

        state.over_picture = false;
        lcd.show(&state, false).unwrap();
        let sent = bus.take();
        assert_eq!(sent.len(), 3);
        assert_eq!(sent[0][5..13], [0; 8]);
        assert_eq!((sent[1][17], sent[2][17]), (0, 0));
        assert!(lcd.feed_every(&state).is_none());
    }

    #[test]
    fn the_power_is_a_part_of_the_limit() {
        assert_eq!(watts(50_000, 290_000), 145);
        assert_eq!(watts(110_000, 290_000), 319);
        assert_eq!(watts(0, 290_000), 0);
    }

    #[test]
    fn small_moves_are_not_sent() {
        let old = Readings::from([(Reading::Temperature, 50), (Reading::Fan, 1500)]);
        let with = |r, v| {
            let mut new = old.clone();
            new.insert(r, v);
            new
        };
        assert!(!moved(&old, &with(Reading::Fan, 1540)));
        assert!(moved(&old, &with(Reading::Fan, 1440)));
        assert!(moved(&old, &with(Reading::Temperature, 51)));
        assert!(moved(&old, &with(Reading::Power, 100)));
        assert!(moved(&Readings::new(), &old));
    }

    #[test]
    fn a_page_lost_on_the_bus_is_sent_again() {
        let bus = FakeBus {
            failing: vec![20, 21],
            ..Default::default()
        };
        let frames = vec![vec![7; FRAME]];
        lcd(&bus)
            .upload(&Picture { delay: 0, frames }, &PACE)
            .unwrap();
        assert_eq!(bus.take().len(), 5 + 432 + 3);
    }

    #[test]
    fn a_failed_upload_goes_back_to_a_look_of_the_screen() {
        let bus = FakeBus {
            failing: (20..20 + ATTEMPTS).collect(),
            ..Default::default()
        };
        let frames = vec![vec![7; FRAME]];
        let result = lcd(&bus).upload(&Picture { delay: 0, frames }, &PACE);
        assert!(result.is_err());
        let sent = bus.take();
        let end = starts(&sent[sent.len() - 2..], 6);
        assert_eq!(end[0][0], 0x66);
        assert_eq!(end[1], [0xE5, M[0], M[1], M[2], M[3], 1]);
    }

    #[test]
    fn an_animation_goes_to_its_own_memory() {
        let bus = FakeBus::default();
        let frames = vec![vec![1; FRAME], vec![2; FRAME]];
        lcd(&bus)
            .upload(&Picture { delay: 900, frames }, &PACE)
            .unwrap();
        let sent = bus.take();
        assert_eq!(sent[2][5], 6);
        // Two frames of two runs, the first one twice: 32 + 3 * 8 bytes
        assert_eq!(sent[4][5..19], [0, 0, 0, 0, 2, 0, 0, 0, 1, 0, 3, 255, 2, 0]);
        assert_eq!(sent[5][..12], [3, 0, 39, 0, 0, 0, 0x40, 1, 0xAA, 0, 3, 0]);
        // 54400 pixels do not fit in one part.
        assert_eq!(sent[5][32..40], [0xFF, 0xFF, 1, 1, 0x81, 0xD4, 1, 1]);
    }

    /// What the screen does with a packed frame.
    fn unpack(mut packed: &[u8]) -> Vec<u8> {
        let mut pixels = Vec::new();
        while let [low, high, rest @ ..] = packed {
            let head = u16::from_le_bytes([*low, *high]);
            let count = usize::from(head & 0x7FFF);
            let size = if head & 0x8000 != 0 { 2 } else { count * 2 };
            pixels.extend(rest[..size].repeat(count * 2 / size));
            packed = &rest[size..];
        }
        pixels
    }

    #[test]
    fn packing_loses_nothing() {
        let mut frame: Vec<u8> = (0..FRAME).map(|i| (i * i / 977) as u8).collect();
        frame[5000..90_000].fill(9);
        frame[FRAME - 4..].fill(9);
        let packed = pack(&frame);
        assert!(packed.len() < FRAME);
        assert!(unpack(&packed) == frame);
    }

    #[test]
    fn only_known_commands_and_places_reach_the_screen() {
        for code in 0..=255 {
            let known = [0x66, 0xD6, 0xD7, 0xE1, 0xE3, 0xE5, 0xE7, 0xEA, 0xF2, 0xF3];
            assert_eq!(
                allowed(&command(code, &[])).is_ok(),
                known.contains(&code),
                "{code:02X}"
            );
        }
        let bus = FakeBus::default();
        for count in [1, 2] {
            let frames = vec![vec![0xCB; FRAME]; count];
            lcd(&bus)
                .upload(&Picture { delay: 50, frames }, &PACE)
                .unwrap();
        }
        assert!(bus.take().iter().all(|page| allowed(page).is_ok()));
        let mut elsewhere = command(HEADER, &PICTURE_PLACE);
        elsewhere[5] = 0;
        assert!(allowed(&elsewhere).is_err());
    }

    #[test]
    fn a_page_that_looks_like_a_command_is_changed() {
        let mut bytes = vec![0; 300];
        bytes[257..261].copy_from_slice(&MAGIC);
        let pages = pages(&bytes);
        assert_eq!(pages[1][1..5], [0xCA, 0x55, 0xAC, 0x38]);
        assert_eq!(pages[1][44..], [0xFF; 212]);
    }

    #[test]
    fn values_have_the_sizes_the_screen_expects() {
        let readings = Readings::from([
            (Reading::Temperature, 65),
            (Reading::Clock, 1875),
            (Reading::Usage, 98),
            (Reading::Fan, 1500),
            (Reading::MemoryClock, 9501),
            (Reading::MemoryUsage, 400),
            (Reading::Power, 290),
        ]);
        assert_eq!(
            values(&readings),
            [65, 7, 83, 98, 5, 220, 37, 29, 255, 0, 0, 1, 34]
        );
    }

    #[test]
    fn nothing_is_sent_to_an_unknown_controller() {
        struct Echo;
        impl Bus for Echo {
            fn write(&self, _: &Page) -> Result<(), DeviceError> {
                panic!("nothing may be written")
            }
            fn ask(&self, page: &Page) -> Result<[u8; 4], DeviceError> {
                Ok([page[0]; 4])
            }
        }
        assert!(identify(&Echo).is_err());
        assert_eq!(identify(&FakeBus::default()).unwrap(), 0x23);
    }
}
