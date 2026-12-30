//! Corsair Vengeance RGB Pro and Pro SL memory (DDR4), on AMD chipsets.
//!
//! Ported from OpenRGB, CorsairDRAMController, by Adam Honse
//! (CalcProgrammer1) and Erik Gilling (konkers).
//! SPDX-License-Identifier: GPL-2.0-or-later
//!
//! Only the live color registers are written, and the one that wakes up lights
//! that refuse commands after a power cut. Sticks with an older protocol
//! can only be colored by saving to their permanent memory, so they are left
//! alone.

use super::{smbus::Smbus, Detection};
use crate::{Device, DeviceError, DeviceInfo, DeviceKind, Provider, Rgb, Zone};
use std::{
    cell::Cell,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

/// Attempts to read a controller that answers badly, since other programs
/// use the same bus.
const ATTEMPTS: usize = 3;

/// Where the lighting controllers of DDR4 sticks can be. The settings of the
/// memory itself are elsewhere, and are never written to.
const ADDRESSES: std::ops::RangeInclusive<u8> = 0x58..=0x5F;
/// Where the settings of the memory are. One byte is read when no controller
/// answers, to know whether the whole bus is silent or only the lights.
const SETTINGS: std::ops::RangeInclusive<u8> = 0x50..=0x57;
/// The lights of the stick in slot 50 are at 58, and so on.
const SETTINGS_TO_LIGHTS: u8 = 8;
/// How long silent lights are asked again. After a cold start on some ASUS
/// motherboards they only answer now and then, sometimes after thousands of
/// questions (OpenRGB issue 1044). The first search must not delay Prism.
const FIRST_PATIENCE: Duration = Duration::from_millis(100);
const PATIENCE: Duration = Duration::from_secs(4);
/// How long one transfer is tried. After a cold start, a ROG STRIX X570-F let
/// about 1 in 25 through, while identifying a stick takes 37 in a row.
const TRANSFER_PATIENCE: Duration = Duration::from_millis(50);
/// Whether `look` found lights: the search that follows must not miss them.
static FOUND: AtomicBool = AtomicBool::new(false);
/// The kind of memory: 0C for DDR4.
const MEMORY_KIND: u8 = 0x02;
const LEDS: usize = 10;

/// After a power cut, the lights seem to stay in their bootloader: they say what
/// they are, but refuse every command until they are switched to normal mode.
/// iCUE wakes them up too. OpenRGB names this register, without using it.
const SWITCH_MODE: u8 = 0x23;
/// The only value ever written there: the other one starts the bootloader.
const NORMAL_MODE: u8 = 0x01;
/// Refusals in a row that tell stuck lights from a busy bus.
const STUCK_ROUNDS: usize = 2;
/// How often one search wakes the same lights up, and the time they get to start.
const WAKES: usize = 2;
const WAKE_TIME: Duration = Duration::from_millis(300);

const BINARY_START: u8 = 0x21;
const STATUS: u8 = 0x30;
const COLORS: u8 = 0x31;
const BINARY_DATA: u8 = 0x40;
const FAMILY: u8 = 0x43;
const MODEL: u8 = 0x44;
const CHECKSUM: u8 = 0x42;
const DEVICE_INFO: u8 = 0x61;

const CORSAIR: u16 = 0x1B1C;
/// Vengeance RGB Pro, then Pro SL.
const PRODUCTS: [u16; 4] = [0x0100, 0x0101, 0x0300, 0x0301];
/// First protocol with live colors.
const LIVE_PROTOCOL: u8 = 4;

pub struct CorsairRam;

impl Provider for CorsairRam {
    fn name(&self) -> &'static str {
        "Corsair memory"
    }

    #[cfg(windows)]
    fn detect(&self) -> Result<Detection, DeviceError> {
        use super::smbus::{access, open, Access};
        let modules = crate::scan::memory();
        // The bus is only probed when the firmware names a part that is known.
        let expected = modules.iter().filter(|m| is_supported(&m.part)).count();
        if expected == 0 {
            return Ok(Detection::default());
        }
        let note = |text: &str| Detection {
            notes: vec![text.into()],
            ..Default::default()
        };
        match access() {
            Access::DriverMissing => Ok(note("PawnIO is not installed")),
            Access::AdminNeeded => Ok(note("administrator rights are needed")),
            Access::Ready => Ok(connect(open()?, expected)),
        }
    }

    #[cfg(not(windows))]
    fn detect(&self) -> Result<Detection, DeviceError> {
        Ok(Detection::default())
    }
}

/// How many sticks answer now, out of those the firmware names, and what they
/// said. None when there is nothing to wait for.
///
/// Insists for a few seconds, because the lights often sleep when Windows starts.
#[cfg(windows)]
pub fn look() -> Option<Look> {
    use super::smbus::{access, open, Access};
    let modules = crate::scan::memory();
    let expected = modules.iter().filter(|m| is_supported(&m.part)).count();
    if expected == 0 || access() != Access::Ready {
        return None;
    }
    let (answering, notes) = match open() {
        Ok(bus) => {
            let (sticks, notes) = search(&*bus, expected, PATIENCE);
            FOUND.fetch_or(!sticks.is_empty(), Ordering::Relaxed);
            (sticks.len(), notes)
        }
        Err(e) => (0, vec![e.to_string()]),
    };
    Some(Look {
        expected,
        answering,
        notes,
    })
}

pub struct Look {
    pub expected: usize,
    pub answering: usize,
    pub notes: Vec<String>,
}

/// Whether this driver is made for a part number. CMH also names DDR5 sticks,
/// which have other controllers.
pub fn is_supported(part: &str) -> bool {
    let digits = |part: &str| part.starts_with(|c: char| c.is_ascii_digit());
    ["CMW", "CMH"]
        .iter()
        .any(|p| part.strip_prefix(p).is_some_and(digits))
        && part.contains("GX4M")
}

fn connect(bus: Box<dyn Smbus + Send>, expected: usize) -> Detection {
    let patience = if FOUND.load(Ordering::Relaxed) {
        PATIENCE
    } else {
        FIRST_PATIENCE
    };
    let (sticks, notes) = search(&*bus, expected, patience);
    let mut found = Detection {
        notes,
        ..Default::default()
    };
    if !sticks.is_empty() {
        found.devices.push(Box::new(Memory::new(bus, sticks)));
    }
    found
}

/// The addresses of the usable sticks, and what every address said. Silent
/// lights are asked again while fewer sticks than `expected` answer.
fn search(bus: &dyn Smbus, expected: usize, patience: Duration) -> (Vec<u8>, Vec<String>) {
    let mut notes = Vec::new();
    let mut sticks = Vec::new();
    let mut silences = Vec::new();
    let mut known = Vec::new();
    for address in ADDRESSES {
        let mut answer = identify(bus, address);
        for _ in 1..ATTEMPTS {
            if matches!(&answer, Ok(Answer::Silent(_) | Answer::Unknown(..))) {
                break;
            }
            if matches!(&answer, Ok(Answer::Known(info)) if info.intact) {
                break;
            }
            answer = identify(bus, address);
        }
        match answer {
            Ok(Answer::Known(info)) => {
                let usable = info.is_usable();
                if info.intact {
                    known.push(address);
                }
                let verdict = if usable { "ready" } else { "not supported" };
                notes.push(format!("{address:02X} {verdict}, {}", info.describe()));
                if usable {
                    sticks.push(address);
                }
            }
            Ok(Answer::Unknown(family, model)) => {
                notes.push(format!("{address:02X} unknown, {family:02X} {model}"));
            }
            Ok(Answer::Silent(reason) | Answer::Stuck(reason)) => {
                silences.push((address, reason));
            }
            Err(e) => notes.push(format!("{address:02X}: {e}")),
        }
    }
    let silent = notes.is_empty();
    if sticks.len() < expected {
        // Only next to a stick that answers: other addresses are empty.
        let sleepy = SETTINGS
            .filter(|slot| bus.read_byte(*slot, MEMORY_KIND).is_ok())
            .map(|slot| slot + SETTINGS_TO_LIGHTS)
            .filter(|lights| !known.contains(lights))
            .collect();
        insist(bus, sleepy, patience, &mut sticks, &mut notes);
        sticks.sort_unstable();
    }
    if silent && sticks.is_empty() {
        let reasons = describe_silences(&silences);
        notes.push(format!("no lighting controller answered: {reasons}"));
        notes.push(ask_the_memory(bus));
    }
    (sticks, notes)
}

/// Asks the lights at these addresses again until they answer clearly.
fn insist(
    bus: &dyn Smbus,
    sleepy: Vec<u8>,
    patience: Duration,
    sticks: &mut Vec<u8>,
    notes: &mut Vec<String>,
) {
    let start = Instant::now();
    let mut sleepy: Vec<_> = sleepy
        .into_iter()
        .map(|address| Sleeper {
            address,
            bus: Stubborn::new(bus),
            unclear: 0,
            stuck: 0,
            wakes: 0,
        })
        .collect();
    while !sleepy.is_empty() && start.elapsed() < patience {
        sleepy.retain_mut(|sleeper| match identify(&sleeper.bus, sleeper.address) {
            Ok(Answer::Known(info)) if info.is_usable() => {
                notes.push(format!(
                    "{:02X} answered after {}, {}",
                    sleeper.address,
                    sleeper.bus.describe(),
                    info.describe()
                ));
                sticks.push(sleeper.address);
                false
            }
            Ok(Answer::Silent(_)) => true,
            Ok(Answer::Stuck(_)) => {
                sleeper.stuck += 1;
                if sleeper.stuck >= STUCK_ROUNDS && sleeper.wakes < WAKES {
                    notes.push(sleeper.wake());
                }
                true
            }
            _ => {
                sleeper.unclear += 1;
                sleeper.stuck = 0;
                true
            }
        });
    }
    for sleeper in sleepy {
        notes.push(format!(
            "{:02X} asked in vain, {}, commands refused {} times in a row, {} unclear answers",
            sleeper.address,
            sleeper.bus.describe(),
            sleeper.stuck,
            sleeper.unclear
        ));
    }
}

/// Lights that do not answer clearly yet.
struct Sleeper<'a> {
    address: u8,
    bus: Stubborn<'a>,
    unclear: usize,
    /// Times in a row they said what they are, then refused the next command.
    stuck: usize,
    wakes: usize,
}

impl Sleeper<'_> {
    /// Switches the lights to normal mode, and tells what they said.
    fn wake(&mut self) -> String {
        let status = match self.bus.read_byte(self.address, STATUS) {
            Ok(status) => format!("{status:02X}"),
            Err(_) => "refused".into(),
        };
        let switched = self.bus.write_byte(self.address, SWITCH_MODE, NORMAL_MODE);
        self.wakes += 1;
        self.stuck = 0;
        let verdict = match switched {
            Ok(()) => {
                std::thread::sleep(WAKE_TIME);
                "woken up"
            }
            Err(_) => "refused to wake up",
        };
        format!("{:02X} {verdict}, status {status}", self.address)
    }
}

/// A bus that tries each refused transfer again for a short while. Only for
/// addresses where a stick is known to be.
struct Stubborn<'a> {
    bus: &'a dyn Smbus,
    tried: Cell<u32>,
    refused: Cell<u32>,
}

impl<'a> Stubborn<'a> {
    fn new(bus: &'a dyn Smbus) -> Self {
        Self {
            bus,
            tried: Cell::new(0),
            refused: Cell::new(0),
        }
    }

    fn describe(&self) -> String {
        let (refused, tried) = (self.refused.get(), self.tried.get());
        format!("{refused} of {tried} transfers refused")
    }

    fn until_accepted<T>(
        &self,
        transfer: impl Fn() -> Result<T, DeviceError>,
    ) -> Result<T, DeviceError> {
        let start = Instant::now();
        loop {
            self.tried.set(self.tried.get() + 1);
            let result = transfer();
            if result.is_ok() {
                return result;
            }
            self.refused.set(self.refused.get() + 1);
            if start.elapsed() >= TRANSFER_PATIENCE {
                return result;
            }
        }
    }
}

impl Smbus for Stubborn<'_> {
    fn read_byte(&self, address: u8, register: u8) -> Result<u8, DeviceError> {
        self.until_accepted(|| self.bus.read_byte(address, register))
    }

    fn write_byte(&self, address: u8, register: u8, value: u8) -> Result<(), DeviceError> {
        self.until_accepted(|| self.bus.write_byte(address, register, value))
    }

    fn write_block(&self, address: u8, register: u8, bytes: &[u8]) -> Result<(), DeviceError> {
        self.until_accepted(|| self.bus.write_block(address, register, bytes))
    }
}

/// Whether the sticks answer elsewhere than at their lights. Only reads.
fn ask_the_memory(bus: &dyn Smbus) -> String {
    let mut answers = Vec::new();
    let mut silences = Vec::new();
    for address in SETTINGS {
        match bus.read_byte(address, MEMORY_KIND) {
            Ok(kind) => answers.push(format!("{address:02X} {kind:02X}")),
            Err(e) => silences.push((address, e.to_string())),
        }
    }
    if answers.is_empty() {
        let reasons = describe_silences(&silences);
        format!("the memory itself does not answer either: {reasons}")
    } else {
        format!("the memory itself answers: {}", answers.join(", "))
    }
}

/// Each reason once, after the addresses that gave it.
fn describe_silences(silences: &[(u8, String)]) -> String {
    let mut reasons: Vec<(&str, String)> = Vec::new();
    for (address, reason) in silences {
        match reasons.iter_mut().find(|(known, _)| known == reason) {
            Some((_, addresses)) => *addresses += &format!(" {address:02X}"),
            None => reasons.push((reason, format!("{address:02X}"))),
        }
    }
    let texts: Vec<_> = reasons
        .iter()
        .map(|(reason, addresses)| format!("{addresses} {reason}"))
        .collect();
    texts.join(", ")
}

enum Answer {
    /// Usually an empty address, but also a bus that does not work.
    Silent(String),
    Known(Identity),
    /// Lights of a known family and model that refuse the first command.
    Stuck(String),
    /// Something else, with its family and model. Nothing is written to it.
    Unknown(u8, String),
}

/// What a controller says about itself.
struct Identity {
    vendor: u16,
    product: u16,
    protocol: u8,
    intact: bool,
}

impl Identity {
    fn is_usable(&self) -> bool {
        self.intact
            && self.vendor == CORSAIR
            && PRODUCTS.contains(&self.product)
            && self.protocol >= LIVE_PROTOCOL
    }

    fn describe(&self) -> String {
        format!(
            "{:04X}:{:04X} protocol {}{}",
            self.vendor,
            self.product,
            self.protocol,
            if self.intact { "" } else { ", bad checksum" }
        )
    }
}

/// Asks the controller at an address what it is.
fn identify(bus: &dyn Smbus, address: u8) -> Result<Answer, DeviceError> {
    // An empty address is an error on this bus, so this is expected to fail.
    let family = match bus.read_byte(address, FAMILY) {
        Ok(family) => family,
        Err(e) => return Ok(Answer::Silent(e.to_string())),
    };
    let model = bus.read_byte(address, MODEL);
    if !matches!((family, &model), (0x1A..=0x1C, Ok(0x01 | 0x03 | 0x04))) {
        let model = model.map_or_else(|e| e.to_string(), |model| format!("{model:02X}"));
        return Ok(Answer::Unknown(family, model));
    }
    if let Err(e) = bus.write_byte(address, DEVICE_INFO, 0) {
        return Ok(Answer::Stuck(e.to_string()));
    }
    bus.write_byte(address, BINARY_START, 0)?;
    let mut info = [0; 32];
    for byte in &mut info {
        *byte = bus.read_byte(address, BINARY_DATA)?;
    }
    Ok(Answer::Known(Identity {
        vendor: u16::from_le_bytes([info[0], info[1]]),
        product: u16::from_le_bytes([info[2], info[3]]),
        protocol: info[28],
        intact: bus.read_byte(address, CHECKSUM)? == crc8(&info),
    }))
}

/// CRC-8 with polynomial 0x07.
fn crc8(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |crc, byte| {
        (0..8).fold(crc ^ byte, |crc, _| {
            if crc & 0x80 == 0 {
                crc << 1
            } else {
                (crc << 1) ^ 0x07
            }
        })
    })
}

/// Every stick together, so they always change at the same time.
struct Memory {
    info: DeviceInfo,
    bus: Box<dyn Smbus + Send>,
    sticks: Vec<u8>,
}

impl Memory {
    fn new(bus: Box<dyn Smbus + Send>, sticks: Vec<u8>) -> Self {
        Self {
            info: DeviceInfo {
                id: "corsair-ram".into(),
                name: "Corsair Vengeance RGB Pro".into(),
                kind: DeviceKind::Memory,
                zones: (1..=sticks.len())
                    .map(|i| Zone {
                        name: format!("Stick {i}"),
                        leds: LEDS,
                    })
                    .collect(),
                max_leds: None,
                simulated: false,
            },
            bus,
            sticks,
        }
    }
}

impl Device for Memory {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    /// Leaves the bus free for the programs that read temperatures.
    fn min_interval(&self) -> Duration {
        Duration::from_millis(20)
    }

    fn apply(&mut self, colors: &[Rgb]) -> Result<(), DeviceError> {
        let bus = Stubborn::new(&*self.bus);
        for (address, colors) in self.sticks.iter().zip(colors.chunks(LEDS)) {
            bus.write_block(*address, COLORS, &packet(colors))?;
        }
        Ok(())
    }
}

/// The number of LEDs, their colours, then a checksum: exactly one block.
fn packet(colors: &[Rgb]) -> [u8; LEDS * 3 + 2] {
    let mut packet = [0; LEDS * 3 + 2];
    packet[0] = LEDS as u8;
    for (bytes, c) in packet[1..].as_chunks_mut::<3>().0.iter_mut().zip(colors) {
        *bytes = [c.r, c.g, c.b];
    }
    packet[LEDS * 3 + 1] = crc8(&packet[..=LEDS * 3]);
    packet
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    const BRIEFLY: Duration = Duration::from_millis(20);

    type Writes = Arc<Mutex<Vec<(u8, u8, Vec<u8>)>>>;

    /// Two sticks, at 0x58 and 0x5A, that describe themselves.
    struct FakeBus {
        info: [u8; 32],
        checksum: u8,
        family: u8,
        /// Checksums that come out wrong before the first good one.
        disturbed: Mutex<usize>,
        next: Mutex<usize>,
        writes: Writes,
    }

    impl FakeBus {
        fn new(product: u16, protocol: u8) -> Self {
            let mut info = [0; 32];
            info[..2].copy_from_slice(&CORSAIR.to_le_bytes());
            info[2..4].copy_from_slice(&product.to_le_bytes());
            info[28] = protocol;
            Self {
                checksum: crc8(&info),
                info,
                family: 0x1B,
                disturbed: Mutex::default(),
                next: Mutex::default(),
                writes: Arc::default(),
            }
        }
    }

    impl Smbus for FakeBus {
        fn read_byte(&self, address: u8, register: u8) -> Result<u8, DeviceError> {
            if address != 0x58 && address != 0x5A {
                return Err(DeviceError::Io("no answer".into()));
            }
            Ok(match register {
                FAMILY => self.family,
                MODEL => 0x04,
                CHECKSUM => {
                    let mut disturbed = self.disturbed.lock().unwrap();
                    let wrong = *disturbed > 0;
                    *disturbed = disturbed.saturating_sub(1);
                    self.checksum ^ u8::from(wrong)
                }
                BINARY_DATA => {
                    let mut next = self.next.lock().unwrap();
                    *next += 1;
                    self.info[*next - 1]
                }
                _ => panic!("unexpected read of {register:02X}"),
            })
        }

        fn write_byte(&self, address: u8, register: u8, value: u8) -> Result<(), DeviceError> {
            if register == BINARY_START {
                *self.next.lock().unwrap() = 0;
            }
            let write = (address, register, vec![value]);
            self.writes.lock().unwrap().push(write);
            Ok(())
        }

        fn write_block(&self, address: u8, register: u8, bytes: &[u8]) -> Result<(), DeviceError> {
            let write = (address, register, bytes.to_vec());
            self.writes.lock().unwrap().push(write);
            Ok(())
        }
    }

    #[test]
    fn the_checksum_is_the_usual_crc8() {
        assert_eq!(crc8(b"123456789"), 0xF4);
    }

    #[test]
    fn only_known_ddr4_parts_are_accepted() {
        assert!(is_supported("CMW32GX4M2Z3200C16"));
        assert!(is_supported("CMH16GX4M2E3200C16"));
        assert!(!is_supported("CMH32GX5M2B5600C36"));
        assert!(!is_supported("CMK16GX4M2B3200C16"));
        assert!(!is_supported("CMW"));
        assert!(!is_supported(""));
    }

    #[test]
    fn each_stick_receives_its_colors_in_one_block() {
        let bus = FakeBus::new(0x0101, 4);
        let writes = Arc::clone(&bus.writes);
        let mut found = connect(Box::new(bus), 2);
        assert_eq!(found.notes[0], "58 ready, 1B1C:0101 protocol 4");
        assert_eq!(found.devices[0].info().led_count(), 20);
        writes.lock().unwrap().clear();

        let mut colors = vec![Rgb::new(1, 2, 3); 10];
        colors.extend([Rgb::new(4, 5, 6); 10]);
        found.devices[0].apply(&colors).unwrap();
        let writes = writes.lock().unwrap();
        assert_eq!(writes.len(), 2);
        assert_eq!((writes[0].0, writes[1].0), (0x58, 0x5A));
        for (_, register, bytes) in writes.iter() {
            assert_eq!((*register, bytes.len(), bytes[0]), (0x31, 32, 10));
            assert_eq!(bytes[31], crc8(&bytes[..31]));
        }
        assert_eq!(writes[0].2[28..31], [1, 2, 3]);
        assert_eq!(writes[1].2[1..4], [4, 5, 6]);
    }

    #[test]
    fn identifying_writes_nothing_else_than_the_question() {
        let bus = FakeBus::new(0x0100, 4);
        let writes = Arc::clone(&bus.writes);
        connect(Box::new(bus), 2);
        for (address, register, _) in writes.lock().unwrap().iter() {
            assert!([0x58, 0x5A].contains(address));
            assert!([DEVICE_INFO, BINARY_START].contains(register));
        }
    }

    #[test]
    fn a_disturbed_answer_is_asked_for_again() {
        let bus = FakeBus::new(0x0100, 4);
        *bus.disturbed.lock().unwrap() = ATTEMPTS - 1;
        assert_eq!(search(&bus, 2, BRIEFLY).0, [0x58, 0x5A]);
    }

    /// A bus where every read fails, except those of the settings of the memory.
    struct SilentBus {
        error: &'static str,
        settings: bool,
    }

    impl Smbus for SilentBus {
        fn read_byte(&self, address: u8, _: u8) -> Result<u8, DeviceError> {
            if self.settings && address == 0x51 {
                return Ok(0x0C);
            }
            Err(DeviceError::Io(self.error.into()))
        }

        fn write_byte(&self, _: u8, _: u8, _: u8) -> Result<(), DeviceError> {
            panic!("nothing may be written to a silent bus");
        }

        fn write_block(&self, _: u8, _: u8, _: &[u8]) -> Result<(), DeviceError> {
            panic!("nothing may be written to a silent bus");
        }
    }

    #[test]
    fn silence_is_reported_with_its_reason() {
        let blocked = SilentBus {
            error: "busy",
            settings: false,
        };
        let (sticks, notes) = search(&blocked, 2, BRIEFLY);
        assert!(sticks.is_empty());
        assert_eq!(notes.len(), 2);
        assert!(notes[0].starts_with("no lighting controller answered"));
        assert!(notes[0].contains("busy"));
        assert!(notes[1].starts_with("the memory itself does not answer either"));
        assert!(notes[1].contains("busy"));

        let asleep = SilentBus {
            error: "nobody",
            settings: true,
        };
        let notes = search(&asleep, 2, BRIEFLY).1;
        assert_eq!(notes.len(), 3);
        assert!(notes[0].starts_with("59 asked "));
        assert!(notes[1].contains("nobody"));
        assert_eq!(notes[2], "the memory itself answers: 51 0C");
    }

    /// Two sticks in slots 52 and 53, whose lights first stay silent, then give
    /// nonsense, as after a cold start on some ASUS motherboards.
    struct SleepyBus {
        lights: FakeBus,
        silences: Mutex<usize>,
        nonsense: Mutex<usize>,
    }

    fn sleepy(silences: usize, nonsense: usize) -> SleepyBus {
        SleepyBus {
            lights: FakeBus::new(0x0101, 4),
            silences: Mutex::new(silences),
            nonsense: Mutex::new(nonsense),
        }
    }

    impl SleepyBus {
        fn counts_down(count: &Mutex<usize>) -> bool {
            let mut count = count.lock().unwrap();
            let left = *count > 0;
            *count = count.saturating_sub(1);
            left
        }
    }

    impl Smbus for SleepyBus {
        fn read_byte(&self, address: u8, register: u8) -> Result<u8, DeviceError> {
            match address {
                0x52 | 0x53 => Ok(0x0C),
                0x5A | 0x5B if Self::counts_down(&self.silences) => {
                    Err(DeviceError::Io("nobody".into()))
                }
                0x5A | 0x5B if Self::counts_down(&self.nonsense) => Ok(0xFF),
                0x5A | 0x5B => self.lights.read_byte(0x58, register),
                _ => Err(DeviceError::Io("nobody".into())),
            }
        }

        fn write_byte(&self, address: u8, register: u8, value: u8) -> Result<(), DeviceError> {
            assert!([0x5A, 0x5B].contains(&address));
            assert_eq!(*self.nonsense.lock().unwrap(), 0, "not identified yet");
            self.lights.write_byte(address, register, value)
        }

        fn write_block(&self, _: u8, _: u8, _: &[u8]) -> Result<(), DeviceError> {
            panic!("no colour may be sent while searching");
        }
    }

    #[test]
    fn sleepy_lights_are_asked_until_they_answer() {
        let (sticks, notes) = search(&sleepy(20_000, 50), 2, Duration::from_secs(20));
        assert_eq!(sticks, [0x5A, 0x5B]);
        assert!(notes.iter().any(|n| n.starts_with("5A answered after ")));
        assert!(notes.iter().any(|n| n.starts_with("5B answered after ")));
    }

    #[test]
    fn nonsense_is_not_taken_for_an_answer() {
        let (sticks, _) = search(&sleepy(0, 200), 2, Duration::from_secs(20));
        assert_eq!(sticks, [0x5A, 0x5B]);
    }

    #[test]
    fn asking_again_ends_when_nothing_answers() {
        let (sticks, notes) = search(&sleepy(usize::MAX, 0), 2, BRIEFLY);
        assert!(sticks.is_empty());
        assert!(notes.iter().any(|n| n.starts_with("5A asked ")));
        assert_eq!(
            notes.last().unwrap(),
            "the memory itself answers: 52 0C, 53 0C"
        );
    }

    /// Two sticks in slots 52 and 53, whose lights refuse 24 transfers out of
    /// 25, whatever they are, as in a report from a ROG STRIX X570-F.
    struct FaintBus {
        lights: FakeBus,
        transfers: Mutex<usize>,
    }

    impl FaintBus {
        fn new() -> Self {
            Self {
                lights: FakeBus::new(0x0101, 4),
                transfers: Mutex::default(),
            }
        }

        fn passes(&self) -> Result<(), DeviceError> {
            let mut transfers = self.transfers.lock().unwrap();
            *transfers += 1;
            if transfers.is_multiple_of(25) {
                Ok(())
            } else {
                Err(DeviceError::Io("nobody".into()))
            }
        }
    }

    impl Smbus for FaintBus {
        fn read_byte(&self, address: u8, register: u8) -> Result<u8, DeviceError> {
            match address {
                0x52 | 0x53 => Ok(0x0C),
                0x5A | 0x5B => {
                    self.passes()?;
                    self.lights.read_byte(0x58, register)
                }
                _ => Err(DeviceError::Io("nobody".into())),
            }
        }

        fn write_byte(&self, address: u8, register: u8, value: u8) -> Result<(), DeviceError> {
            assert!([0x5A, 0x5B].contains(&address));
            self.passes()?;
            self.lights.write_byte(address, register, value)
        }

        fn write_block(&self, address: u8, register: u8, bytes: &[u8]) -> Result<(), DeviceError> {
            self.passes()?;
            self.lights.write_block(address, register, bytes)
        }
    }

    #[test]
    fn lights_that_refuse_most_transfers_are_found_and_colored() {
        let bus = FaintBus::new();
        let writes = Arc::clone(&bus.lights.writes);
        let mut found = connect(Box::new(bus), 2);
        assert_eq!(found.devices.len(), 1, "{:?}", found.notes);
        assert_eq!(found.devices[0].info().led_count(), 20);
        writes.lock().unwrap().clear();

        found.devices[0].apply(&[Rgb::new(1, 2, 3); 20]).unwrap();
        let writes = writes.lock().unwrap();
        let sent: Vec<_> = writes.iter().map(|w| (w.0, w.1)).collect();
        assert_eq!(sent, [(0x5A, COLORS), (0x5B, COLORS)]);
    }

    /// Two sticks in slots 52 and 53, whose lights only say what they are until
    /// they are switched to normal mode, as in a report from a ROG STRIX X570-F.
    struct StuckBus {
        lights: FakeBus,
        /// Whether the switch to normal mode works.
        wakes: bool,
        awake: Mutex<Vec<u8>>,
        switches: Arc<Mutex<Vec<(u8, u8)>>>,
    }

    impl StuckBus {
        fn new(wakes: bool) -> Self {
            Self {
                lights: FakeBus::new(0x0101, 4),
                wakes,
                awake: Mutex::default(),
                switches: Arc::default(),
            }
        }

        fn answers(&self, address: u8) -> Result<(), DeviceError> {
            if self.awake.lock().unwrap().contains(&address) {
                Ok(())
            } else {
                Err(DeviceError::Io("nobody".into()))
            }
        }
    }

    impl Smbus for StuckBus {
        fn read_byte(&self, address: u8, register: u8) -> Result<u8, DeviceError> {
            match (address, register) {
                (0x52 | 0x53, _) => Ok(0x0C),
                (0x5A | 0x5B, FAMILY | MODEL) => self.lights.read_byte(0x58, register),
                _ => {
                    self.answers(address)?;
                    self.lights.read_byte(0x58, register)
                }
            }
        }

        fn write_byte(&self, address: u8, register: u8, value: u8) -> Result<(), DeviceError> {
            if register == SWITCH_MODE {
                self.switches.lock().unwrap().push((address, value));
                if self.wakes {
                    self.awake.lock().unwrap().push(address);
                }
                return Ok(());
            }
            self.answers(address)?;
            self.lights.write_byte(address, register, value)
        }

        fn write_block(&self, _: u8, _: u8, _: &[u8]) -> Result<(), DeviceError> {
            panic!("no colour may be sent while searching");
        }
    }

    #[test]
    fn stuck_lights_are_switched_to_normal_mode() {
        let bus = StuckBus::new(true);
        let (sticks, notes) = search(&bus, 2, Duration::from_secs(20));
        assert_eq!(sticks, [0x5A, 0x5B], "{notes:?}");
        assert_eq!(*bus.switches.lock().unwrap(), [(0x5A, 1), (0x5B, 1)]);
        assert!(notes.iter().any(|n| n.starts_with("5A woken up")));
    }

    #[test]
    fn lights_that_stay_stuck_are_not_switched_forever() {
        let bus = StuckBus::new(false);
        let (sticks, _) = search(&bus, 2, Duration::from_secs(3));
        assert!(sticks.is_empty());
        let switches = bus.switches.lock().unwrap();
        assert_eq!(switches.len(), 2 * WAKES);
        assert!(switches.iter().all(|(_, value)| *value == NORMAL_MODE));
    }

    #[test]
    fn lights_that_answer_are_never_switched() {
        // `FakeBus` notes every write.
        let bus = FaintBus::new();
        assert_eq!(search(&bus, 2, Duration::from_secs(20)).0, [0x5A, 0x5B]);
        let writes = bus.lights.writes.lock().unwrap();
        assert!(writes.iter().all(|w| w.1 != SWITCH_MODE));
    }

    #[test]
    fn an_unknown_controller_is_reported_and_never_written_to() {
        let mut bus = FakeBus::new(0x0100, 4);
        bus.family = 0x00;
        let (sticks, notes) = search(&bus, 2, BRIEFLY);
        assert!(sticks.is_empty());
        assert_eq!(notes, ["58 unknown, 00 04", "5A unknown, 00 04"]);
        assert!(bus.writes.lock().unwrap().is_empty());
    }

    #[test]
    fn doubtful_controllers_are_left_alone() {
        let mut damaged = FakeBus::new(0x0100, 4);
        damaged.checksum ^= 1;
        for bus in [FakeBus::new(0x0100, 3), FakeBus::new(0x0700, 4), damaged] {
            let found = connect(Box::new(bus), 2);
            assert!(found.devices.is_empty());
            assert!(found.notes[0].contains("not supported"));
        }
    }
}
