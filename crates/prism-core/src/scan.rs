//! Read-only hardware inventory.
//!
//! Nothing here opens or writes to a device: drivers do, and `HardwareReport`
//! only repeats what they noted. Serial numbers are left out on
//! purpose, because reports are meant to be shared.

use crate::drivers::{corsair_ram, smbus::Access};
use serde::Serialize;

#[derive(Debug, Clone, Default, Serialize)]
pub struct HardwareReport {
    pub motherboard: Option<String>,
    pub graphics: Vec<GraphicsCard>,
    pub memory: Vec<MemoryModule>,
    /// What the lights of the memory still need, when a driver exists for them.
    pub memory_access: Option<Access>,
    pub usb: Vec<UsbDevice>,
    /// What each driver found or why it gave up, in English.
    pub drivers: Vec<String>,
    /// Running programs that also control lights and may fight with Prism.
    pub conflicts: Vec<String>,
    /// Parts of the scan that failed, in English.
    pub problems: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GraphicsCard {
    pub name: String,
    /// PCI vendor, device and subsystem ids as Windows writes them.
    pub pci_id: String,
}

/// A memory stick, as the firmware describes it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MemoryModule {
    pub maker: String,
    pub part: String,
    /// The lighting family of this part, when Prism knows it has lights.
    pub family: Option<&'static str>,
    /// Whether a driver exists for this part.
    pub supported: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct UsbDevice {
    pub vendor_id: u16,
    pub product_id: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub interface: i32,
    pub name: String,
    /// The lighting family these ids belong to, when Prism knows it.
    pub family: Option<&'static str>,
    /// Whether a driver exists for this family.
    pub supported: bool,
}

/// Lighting family of a USB device, and whether a driver exists for it.
///
/// Ids come from OpenRGB (GPL-2.0-or-later), the Linux kernel driver for
/// Waterforce coolers, OpenRGB issue 2386 and liquidctl issue 167.
fn family(vendor: u16, product: u16) -> Option<(&'static str, bool)> {
    Some(match (vendor, product) {
        (0x0B05, 0x18F3 | 0x1939 | 0x19AF | 0x1AA6 | 0x1BED) => ("ASUS Aura motherboard", true),
        (0x0B05, 0x1867 | 0x1872 | 0x18A3 | 0x18A5) => ("ASUS Aura addressable", false),
        (0x04D9, 0x0348 | 0x0356) => ("Ducky keyboard", true),
        (
            0x1038,
            0x150A | 0x150D | 0x1514 | 0x1516 | 0x1518 | 0x151A | 0x151C | 0x151E | 0x1520,
        ) => ("SteelSeries QcK Prism", true),
        (0x1044, 0x7A46) => ("Gigabyte AORUS Liquid Cooler", true),
        (0x1044, 0x7A4D | 0x7A51) | (0x0414, 0x7A5E) => ("Gigabyte AORUS Waterforce", false),
        (0x187C, 0x1006 | 0x1007) => ("Alienware AW2521HF monitor", true),
        (0x187C, 0x1005 | 0x1008..=0x100C) => ("Alienware monitor", false),
        _ => return None,
    })
}

/// Corsair memory with lights, by the start of its part number.
fn memory_family(part: &str) -> Option<&'static str> {
    let (prefix, rest) = part.split_at_checked(3)?;
    if !rest.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    Some(match prefix {
        "CMW" => "Corsair Vengeance RGB Pro",
        "CMH" => "Corsair Vengeance RGB",
        "CMT" => "Corsair Dominator Platinum RGB",
        "CMR" => "Corsair Vengeance RGB",
        "CMG" => "Corsair Vengeance RGB RS",
        _ => return None,
    })
}

/// Reads the memory sticks out of the SMBIOS tables of the firmware.
///
/// The tables also hold serial numbers, which are not read.
fn memory_modules(mut table: &[u8]) -> Vec<MemoryModule> {
    const MEMORY_DEVICE: u8 = 17;
    const SIZE: usize = 0x0C;
    const MAKER: usize = 0x17;
    const PART: usize = 0x1A;

    let mut modules = Vec::new();
    while let [kind, length, ..] = *table {
        let length = usize::from(length);
        let Some((fields, rest)) = table.split_at_checked(length).filter(|_| length >= 4) else {
            break;
        };
        // Texts follow the fields, each ended by a zero, and the last by two.
        let Some(end) = rest.windows(2).position(|pair| pair == [0, 0]) else {
            break;
        };
        let text = |field: usize| {
            let number = usize::from(fields.get(field).copied()?).checked_sub(1)?;
            let text = rest[..end].split(|byte| *byte == 0).nth(number)?;
            Some(String::from_utf8_lossy(text).trim().to_owned())
        };
        let occupied = fields
            .get(SIZE..SIZE + 2)
            .is_some_and(|size| size != [0, 0]);
        if kind == MEMORY_DEVICE && occupied {
            let part = text(PART).unwrap_or_default();
            modules.push(MemoryModule {
                maker: text(MAKER).unwrap_or_default(),
                family: memory_family(&part),
                supported: corsair_ram::is_supported(&part),
                part,
            });
        }
        table = &rest[end + 2..];
    }
    modules
}

/// Programs known to drive the same lights, by executable name.
const RIVALS: [(&str, &str); 9] = [
    ("signalrgb.exe", "SignalRGB"),
    ("signalrgbservice.exe", "SignalRGB"),
    ("openrgb.exe", "OpenRGB"),
    ("lightingservice.exe", "ASUS Aura (LightingService)"),
    ("armourycrate.exe", "ASUS Armoury Crate"),
    ("rgbfusion.exe", "Gigabyte RGB Fusion"),
    ("gcc.exe", "Gigabyte Control Center"),
    ("icue.exe", "Corsair iCUE"),
    ("steelseriesgg.exe", "SteelSeries GG"),
];

/// The memory sticks of this computer, or none when the firmware hides them.
#[cfg(windows)]
pub fn memory() -> Vec<MemoryModule> {
    system::firmware_tables()
        .map(|tables| memory_modules(&tables))
        .unwrap_or_default()
}

/// Name of the motherboard, as its manufacturer wrote it.
#[cfg(windows)]
pub fn motherboard() -> Option<String> {
    system::motherboard().ok()
}

#[cfg(not(windows))]
pub fn motherboard() -> Option<String> {
    None
}

#[cfg(windows)]
pub fn scan() -> HardwareReport {
    let mut report = HardwareReport::default();
    match system::usb() {
        Ok(usb) => report.usb = usb,
        Err(e) => report.problems.push(format!("USB: {e}")),
    }
    match system::motherboard() {
        Ok(name) => report.motherboard = Some(name),
        Err(e) => report.problems.push(format!("Motherboard: {e}")),
    }
    match system::graphics() {
        Ok(cards) => report.graphics = cards,
        Err(e) => report.problems.push(format!("Graphics: {e}")),
    }
    match system::firmware_tables() {
        Ok(tables) => report.memory = memory_modules(&tables),
        Err(e) => report.problems.push(format!("Memory: {e}")),
    }
    if report.memory.iter().any(|stick| stick.supported) {
        report.memory_access = Some(crate::drivers::smbus::access());
    }
    match system::processes() {
        Ok(running) => {
            for (file, name) in RIVALS {
                if running.iter().any(|p| p == file) && !report.conflicts.iter().any(|c| c == name)
                {
                    report.conflicts.push(name.into());
                }
            }
        }
        Err(e) => report.problems.push(format!("Programs: {e}")),
    }
    report
}

#[cfg(not(windows))]
pub fn scan() -> HardwareReport {
    HardwareReport {
        problems: vec!["Hardware detection is only available on Windows".into()],
        ..Default::default()
    }
}

#[cfg(windows)]
mod system {
    use super::{family, GraphicsCard, UsbDevice};
    use std::io;
    use windows::Win32::{
        Foundation::CloseHandle,
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
                TH32CS_SNAPPROCESS,
            },
            SystemInformation::{GetSystemFirmwareTable, FIRMWARE_TABLE_PROVIDER},
        },
    };
    use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};

    /// The SMBIOS structures, without the header Windows puts before them.
    pub fn firmware_tables() -> io::Result<Vec<u8>> {
        const SMBIOS: FIRMWARE_TABLE_PROVIDER =
            FIRMWARE_TABLE_PROVIDER(u32::from_be_bytes(*b"RSMB"));
        const HEADER: usize = 8;
        // SAFETY: without a buffer, the call only returns the size it needs.
        let size = unsafe { GetSystemFirmwareTable(SMBIOS, 0, None) };
        let mut data = vec![0; size as usize];
        // SAFETY: the slice carries its own length.
        let written = unsafe { GetSystemFirmwareTable(SMBIOS, 0, Some(&mut data)) } as usize;
        if written <= HEADER || written > data.len() {
            return Err(io::Error::last_os_error());
        }
        data.truncate(written);
        data.drain(..HEADER);
        Ok(data)
    }

    /// Lower case executable names of the running programs.
    pub fn processes() -> windows::core::Result<Vec<String>> {
        let mut names = Vec::new();
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        // SAFETY: `entry` declares its size, and the snapshot is closed once read.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
            let mut next = Process32FirstW(snapshot, &mut entry);
            while next.is_ok() {
                let name = &entry.szExeFile;
                let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
                names.push(String::from_utf16_lossy(&name[..end]).to_lowercase());
                next = Process32NextW(snapshot, &mut entry);
            }
            CloseHandle(snapshot)?;
        }
        Ok(names)
    }

    pub fn usb() -> Result<Vec<UsbDevice>, hidapi::HidError> {
        let api = hidapi::HidApi::new()?;
        let mut devices: Vec<UsbDevice> = api
            .device_list()
            .filter(|d| d.vendor_id() != 0)
            .map(|d| (d, family(d.vendor_id(), d.product_id())))
            .map(|(d, family)| UsbDevice {
                vendor_id: d.vendor_id(),
                product_id: d.product_id(),
                usage_page: d.usage_page(),
                usage: d.usage(),
                interface: d.interface_number(),
                name: d.product_string().unwrap_or_default().trim().to_owned(),
                family: family.map(|(name, _)| name),
                supported: family.is_some_and(|(_, supported)| supported),
            })
            .collect();
        devices.sort();
        devices.dedup();
        Ok(devices)
    }

    pub fn motherboard() -> io::Result<String> {
        let bios =
            RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"HARDWARE\DESCRIPTION\System\BIOS")?;
        let vendor: String = bios.get_value("BaseBoardManufacturer")?;
        let product: String = bios.get_value("BaseBoardProduct")?;
        Ok(format!("{} {}", vendor.trim(), product.trim()))
    }

    pub fn graphics() -> io::Result<Vec<GraphicsCard>> {
        // Unlike Enum\PCI, this key is rebuilt at boot and lists active adapters only.
        let video = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"HARDWARE\DEVICEMAP\VIDEO")?;
        let mut cards = Vec::new();
        for (_, value) in video.enum_values().flatten() {
            let path = value.to_string();
            let path = path.trim_matches('"').replace(r"\\", r"\");
            let Some((_, key)) = path.split_once(r"\Machine\") else {
                continue;
            };
            let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(key) else {
                continue;
            };
            let id: String = key.get_value("MatchingDeviceId").unwrap_or_default();
            if !id.to_ascii_uppercase().starts_with(r"PCI\") {
                continue;
            }
            let card = GraphicsCard {
                name: key.get_value("DriverDesc").unwrap_or_default(),
                pci_id: id.to_ascii_uppercase(),
            };
            if !cards.contains(&card) {
                cards.push(card);
            }
        }
        Ok(cards)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_ids_are_named_and_others_are_not() {
        assert_eq!(
            family(0x0B05, 0x18F3),
            Some(("ASUS Aura motherboard", true))
        );
        assert_eq!(
            family(0x1044, 0x7A46),
            Some(("Gigabyte AORUS Liquid Cooler", true))
        );
        assert!(family(0x187C, 0x1006).is_some_and(|(_, supported)| supported));
        assert!(family(0x187C, 0x100C).is_some_and(|(_, supported)| !supported));
        assert_eq!(family(0x0B05, 0x0001), None);
    }

    /// An SMBIOS structure holding `texts`, with the fields in `set`.
    fn structure(kind: u8, set: &[(usize, u8)], texts: &[&str]) -> Vec<u8> {
        let mut bytes = vec![0; 0x28];
        bytes[0] = kind;
        bytes[1] = 0x28;
        for (at, value) in set {
            bytes[*at] = *value;
        }
        for text in texts {
            bytes.extend(text.as_bytes());
            bytes.push(0);
        }
        // Without any text there are still two zeros.
        bytes.extend(if texts.is_empty() {
            vec![0, 0]
        } else {
            vec![0]
        });
        bytes
    }

    #[test]
    fn memory_sticks_are_read_without_their_serial_number() {
        let stick: &[(usize, u8)] = &[(0x0D, 0x20), (0x17, 2), (0x18, 3), (0x1A, 4)];
        let mut table = structure(1, &[], &["Some PC"]);
        table.extend(structure(17, &[], &[]));
        table.extend(structure(
            17,
            stick,
            &["DIMM 1", "Corsair", "SECRET", "CMW16GX4M2C3200C16  "],
        ));
        table.extend(structure(
            17,
            stick,
            &["DIMM 2", "Corsair", "SECRET", "CMK16GX4M2B3200C16"],
        ));
        let found = memory_modules(&table);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].maker, "Corsair");
        assert_eq!(found[0].part, "CMW16GX4M2C3200C16");
        assert_eq!(found[0].family, Some("Corsair Vengeance RGB Pro"));
        assert!(found[0].supported);
        assert_eq!(found[1].family, None);
        assert!(!found[1].supported);
        assert!(!format!("{found:?}").contains("SECRET"));
    }

    #[test]
    fn damaged_tables_are_survived() {
        let table = structure(17, &[(0x0D, 0x20), (0x1A, 9)], &["A"]);
        assert_eq!(memory_modules(&table)[0].part, "");
        for end in 0..table.len() {
            memory_modules(&table[..end]);
        }
        assert!(memory_modules(&[17, 0, 0, 0, 0, 0]).is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn scan_reports_this_machine() {
        // Runs on any Windows machine, including CI virtual machines without USB.
        let report = scan();
        println!("{report:#?}");
        assert!(report.motherboard.is_some() || !report.problems.is_empty());
    }
}
