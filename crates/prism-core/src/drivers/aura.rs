//! ASUS Aura motherboards: onboard lights, 12 V headers and ARGB headers.
//!
//! Ported from OpenRGB, AsusAuraUSBController and AsusAuraMainboardController,
//! by Martin Hartl (inlart) and Adam Honse (CalcProgrammer1).
//! SPDX-License-Identifier: GPL-2.0-or-later

use super::{
    hid::{self, Hid, Target},
    Detection,
};
use crate::{Device, DeviceError, DeviceInfo, DeviceKind, Provider, Rgb, Zone};
use std::{
    sync::{Arc, Condvar, Mutex, PoisonError},
    time::Duration,
};

const TARGETS: [Target; 2] = [
    Target {
        vendor: 0x0B05,
        products: &[0x18F3, 0x1939, 0x1AA6, 0x1BED],
        interface: None,
        usage_page: None,
    },
    Target {
        vendor: 0x0B05,
        products: &[0x19AF],
        interface: None,
        usage_page: Some(0xFF72),
    },
];

const REPORT: u8 = 0xEC;
const REPORT_SIZE: usize = 65;
const READ_TIMEOUT: i32 = 500;
const LEDS_PER_PACKET: usize = 20;
const DIRECT_MODE: u8 = 0xFF;
const ONBOARD_CHANNEL: u8 = 0x04;
const MAX_EFFECT_CHANNELS: u8 = 16;

/// Longest strip a first generation ARGB header can address. It is also the
/// default: lighting LEDs that do not exist is harmless, the reverse is not.
const HEADER_LEDS: usize = 120;

pub struct Aura;

impl Provider for Aura {
    fn name(&self) -> &'static str {
        "ASUS Aura"
    }

    fn detect(&self) -> Result<Detection, DeviceError> {
        let mut found = Detection::default();
        for target in TARGETS {
            for (product, opened) in hid::open(target)? {
                // Two controllers would share the same ids, and no board has two.
                if !found.devices.is_empty() {
                    break;
                }
                match opened.and_then(connect) {
                    Ok((devices, note)) => {
                        found.devices = devices;
                        found.notes.push(format!("{product:04X} ready, {note}"));
                    }
                    Err(e) => found.notes.push(format!("{product:04X}: {e}")),
                }
            }
        }
        Ok(found)
    }
}

type Connected = (Vec<Box<dyn Device>>, String);

fn connect(hid: Box<dyn Hid>) -> Result<Connected, DeviceError> {
    let firmware = ask(&*hid, 0x82, 0x02)?
        .map(|r| {
            String::from_utf8_lossy(&r[2..18])
                .trim_end_matches('\0')
                .to_owned()
        })
        .unwrap_or_default();
    let reply = ask(&*hid, 0xB0, 0x30)?
        .ok_or_else(|| DeviceError::Io("the controller did not describe itself".into()))?;
    let config = &reply[4..64];
    let onboard = config[0x1B] as usize;
    let rgb_headers = if config[0x1D] as usize <= onboard {
        config[0x1D] as usize
    } else {
        0
    };
    let argb_headers = config[0x02];
    let note = format!(
        "firmware {firmware}, {onboard} onboard LEDs of which {rgb_headers} 12 V headers, \
         {argb_headers} ARGB headers, config {}",
        config
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<String>()
    );
    // The direct channel of a header must stay clear of the onboard one.
    if argb_headers > ONBOARD_CHANNEL {
        return Err(DeviceError::Io(format!("unexpected description, {note}")));
    }

    let mut channels = effect_channels(&*hid, onboard > 0, argb_headers)?;
    if channels.is_empty() {
        channels = (0..argb_headers + u8::from(onboard > 0)).collect();
    }
    take_control(&*hid, &channels)?;
    let note = format!("{note}, effect channels {channels:?}");

    let bus = Arc::new(Bus::new(hid));
    let mut devices: Vec<Box<dyn Device>> = Vec::new();
    if onboard > 0 {
        devices.push(Box::new(Channel {
            info: DeviceInfo {
                id: "aura-mainboard".into(),
                name: crate::scan::motherboard().unwrap_or_else(|| "ASUS Aura".into()),
                kind: DeviceKind::Motherboard,
                zones: vec![Zone {
                    name: "Onboard".into(),
                    leds: onboard,
                }],
                max_leds: None,
                simulated: false,
            },
            bus: Arc::clone(&bus),
            channel: ONBOARD_CHANNEL,
            lit: 0,
        }));
    }
    for header in 0..argb_headers {
        devices.push(Box::new(Channel {
            info: DeviceInfo {
                id: format!("aura-header-{}", header + 1),
                name: format!("ARGB header {}", header + 1),
                kind: DeviceKind::Case,
                zones: vec![Zone {
                    name: "Header".into(),
                    leds: HEADER_LEDS,
                }],
                max_leds: Some(HEADER_LEDS),
                simulated: false,
            },
            bus: Arc::clone(&bus),
            channel: header,
            lit: 0,
        }));
    }
    Ok((devices, note))
}

fn packet(bytes: &[u8]) -> [u8; REPORT_SIZE] {
    let mut report = [0; REPORT_SIZE];
    report[0] = REPORT;
    report[1..=bytes.len()].copy_from_slice(bytes);
    report
}

/// Sends a request and returns the reply if it has the expected type.
fn ask(hid: &dyn Hid, request: u8, reply: u8) -> Result<Option<[u8; 65]>, DeviceError> {
    drain(hid)?;
    hid.write(&packet(&[request]))?;
    let mut buffer = [0; REPORT_SIZE];
    let length = hid.read(&mut buffer, READ_TIMEOUT)?;
    Ok((length > 0 && buffer[1] == reply).then_some(buffer))
}

/// Drops old replies, so the next one read answers the next request.
fn drain(hid: &dyn Hid) -> Result<(), DeviceError> {
    let mut buffer = [0; REPORT_SIZE];
    for _ in 0..64 {
        if hid.read(&mut buffer, 10)? == 0 {
            break;
        }
    }
    Ok(())
}

/// The effect channels the controller reports, or none if its answer is incomplete.
fn effect_channels(
    hid: &dyn Hid,
    has_onboard: bool,
    argb_headers: u8,
) -> Result<Vec<u8>, DeviceError> {
    let mut channels = Vec::new();
    let mut fixed = false;
    let mut headers = vec![false; argb_headers as usize];
    for channel in 0..MAX_EFFECT_CHANNELS {
        drain(hid)?;
        hid.write(&packet(&[0x31, channel]))?;
        hid.write(&packet(&[0xB1]))?;
        let mut reply = [0; REPORT_SIZE];
        let length = hid.read(&mut reply, READ_TIMEOUT)?;
        // A type of 0 marks the end of the list.
        if length == 0 || reply[1] != 0x31 || reply[2] != channel || reply[3] == 0 {
            break;
        }
        match reply[3] & 0xF0 {
            0x10 => fixed = true,
            0x20 => {
                if let Some(seen) = headers.get_mut((reply[3] & 0x0F) as usize) {
                    *seen = true;
                }
            }
            _ => {}
        }
        channels.push(channel);
    }
    let complete = (fixed || !has_onboard) && headers.iter().all(|seen| *seen);
    Ok(if complete { channels } else { Vec::new() })
}

/// Selects the first generation protocol, then stops the built-in effects.
fn take_control(hid: &dyn Hid, channels: &[u8]) -> Result<(), DeviceError> {
    hid.write(&packet(&[0x52, 0x53, 0x00, 0x01]))?;
    hid.read(&mut [0; REPORT_SIZE], 100)?;
    std::thread::sleep(Duration::from_millis(50));
    for channel in channels {
        hid.write(&packet(&[0x35, *channel, 0x00, 0x00, DIRECT_MODE]))?;
    }
    Ok(())
}

/// Lets the channels write in the order they asked.
///
/// A plain mutex may keep serving the thread that just released it. With long
/// strips the bus is always busy, and the onboard lights would lag behind.
struct Bus {
    hid: Mutex<Box<dyn Hid>>,
    /// The next ticket to hand out, and the one being served.
    tickets: Mutex<(u64, u64)>,
    served: Condvar,
}

impl Bus {
    fn new(hid: Box<dyn Hid>) -> Self {
        Self {
            hid: Mutex::new(hid),
            tickets: Mutex::default(),
            served: Condvar::new(),
        }
    }

    fn in_turn<T>(&self, work: impl FnOnce(&dyn Hid) -> T) -> T {
        let mut tickets = self.tickets.lock().unwrap_or_else(PoisonError::into_inner);
        let mine = tickets.0;
        tickets.0 += 1;
        drop(
            self.served
                .wait_while(tickets, |(_, serving)| *serving != mine)
                .unwrap_or_else(PoisonError::into_inner),
        );
        let result = work(&**self.hid.lock().unwrap_or_else(PoisonError::into_inner));
        self.tickets
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .1 += 1;
        self.served.notify_all();
        result
    }
}

struct Channel {
    info: DeviceInfo,
    /// Every channel goes through the same USB interface.
    bus: Arc<Bus>,
    channel: u8,
    /// LEDs covered by the last write.
    lit: usize,
}

impl Device for Channel {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn apply(&mut self, colors: &[Rgb]) -> Result<(), DeviceError> {
        // After the strip was shortened, its former end is turned off once.
        let mut padded = colors.to_vec();
        padded.resize(colors.len().max(self.lit), Rgb::BLACK);

        self.bus.in_turn(|hid| {
            let packets = padded.chunks(LEDS_PER_PACKET);
            let last = packets.len().saturating_sub(1);
            for (i, leds) in packets.enumerate() {
                let apply = if i == last { 0x80 } else { 0x00 };
                let offset = (i * LEDS_PER_PACKET) as u8;
                let mut bytes = vec![0x40, self.channel | apply, offset, leds.len() as u8];
                bytes.extend(leds.iter().flat_map(|c| [c.r, c.g, c.b]));
                hid.write(&packet(&bytes))?;
            }
            Ok::<_, DeviceError>(())
        })?;
        self.lit = colors.len();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drivers::hid::fake::FakeHid;

    /// Answers like a board with 5 onboard LEDs, 2 of them headers, and 2 ARGB headers.
    fn board() -> FakeHid {
        FakeHid::new(|request| {
            let mut reply = vec![0; REPORT_SIZE];
            reply[0] = REPORT;
            match request[1] {
                0x82 => {
                    reply[1] = 0x02;
                    reply[2..18].copy_from_slice(b"AULA3-6K75-0206\0");
                }
                0xB0 => {
                    reply[1] = 0x30;
                    reply[4 + 0x02] = 2;
                    reply[4 + 0x1B] = 5;
                    reply[4 + 0x1D] = 2;
                }
                _ => return None,
            }
            Some(reply)
        })
    }

    #[test]
    fn connecting_takes_control_without_saving_anything() {
        let hid = board();
        let (devices, note) = connect(Box::new(hid.clone())).unwrap();
        let ids: Vec<_> = devices.iter().map(|d| d.info().id.clone()).collect();
        assert_eq!(ids, ["aura-mainboard", "aura-header-1", "aura-header-2"]);
        assert_eq!(devices[0].info().led_count(), 5);
        assert!(note.contains("AULA3-6K75-0206"));

        let sent = hid.take();
        let direct: Vec<_> = sent.iter().filter(|p| p[1] == 0x35).collect();
        assert_eq!(direct.len(), 3);
        for (channel, p) in direct.iter().enumerate() {
            assert_eq!(p[..6], [0xEC, 0x35, channel as u8, 0, 0, 0xFF]);
        }
        // 0x3F would write to the permanent memory of the board.
        assert!(sent.iter().all(|p| p[1] != 0x3F && p.len() == REPORT_SIZE));
    }

    #[test]
    fn colors_are_split_into_packets_and_applied_by_the_last() {
        let hid = board();
        let (mut devices, _) = connect(Box::new(hid.clone())).unwrap();
        hid.take();

        devices[2].apply(&[Rgb::new(1, 2, 3); 45]).unwrap();
        let sent = hid.take();
        let headers: Vec<_> = sent.iter().map(|p| p[..8].to_vec()).collect();
        assert_eq!(
            headers,
            [
                [0xEC, 0x40, 0x01, 0, 20, 1, 2, 3],
                [0xEC, 0x40, 0x01, 20, 20, 1, 2, 3],
                [0xEC, 0x40, 0x81, 40, 5, 1, 2, 3],
            ]
        );

        devices[0].apply(&[Rgb::new(9, 8, 7); 5]).unwrap();
        assert_eq!(hid.take()[0][..8], [0xEC, 0x40, 0x84, 0, 5, 9, 8, 7]);
    }

    #[test]
    fn shortening_a_strip_turns_its_end_off() {
        let hid = board();
        let (mut devices, _) = connect(Box::new(hid.clone())).unwrap();
        devices[1].apply(&[Rgb::new(5, 5, 5); 4]).unwrap();
        hid.take();
        devices[1].apply(&[Rgb::new(5, 5, 5); 2]).unwrap();
        let sent = hid.take();
        assert_eq!(sent[0][4], 4);
        assert_eq!(sent[0][5..17], [5, 5, 5, 5, 5, 5, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn a_busy_channel_does_not_hold_the_others_back() {
        let hid = board();
        let (mut devices, _) = connect(Box::new(hid.clone())).unwrap();
        hid.take();
        let mut onboard = devices.remove(0);
        std::thread::scope(|scope| {
            for mut header in devices {
                scope.spawn(move || {
                    for _ in 0..200 {
                        header.apply(&[Rgb::new(1, 2, 3); 120]).unwrap();
                    }
                });
            }
            scope.spawn(move || {
                for _ in 0..200 {
                    onboard.apply(&[Rgb::new(9, 8, 7); 5]).unwrap();
                }
            });
        });
        // A frame of one channel is never cut by another one.
        let sent = hid.take();
        assert_eq!(sent.len(), 200 * (6 + 6 + 1));
        let mut open: Option<u8> = None;
        for p in sent {
            assert!(open.is_none_or(|c| c == p[2] & 0x7F));
            open = (p[2] & 0x80 == 0).then_some(p[2]);
        }
    }

    #[test]
    fn the_bus_serves_in_the_order_of_arrival() {
        let bus = Bus::new(Box::new(board()));
        let order = Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            bus.in_turn(|_| {
                for i in 0..4 {
                    let (bus, order) = (&bus, &order);
                    scope.spawn(move || bus.in_turn(|_| order.lock().unwrap().push(i)));
                    while bus.tickets.lock().unwrap().0 < i + 2 {
                        std::thread::yield_now();
                    }
                }
            });
        });
        assert_eq!(*order.lock().unwrap(), [0, 1, 2, 3]);
    }

    #[test]
    fn a_silent_controller_is_refused() {
        assert!(connect(Box::new(FakeHid::new(|_| None))).is_err());
    }
}
