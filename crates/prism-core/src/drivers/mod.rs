//! Drivers for real hardware.
//!
//! Each driver only opens hardware whose ids match exactly, and never writes
//! lighting to the permanent memory of a device: a restart brings back its own.
//! Only the pictures of screens are stored, when the user sends one.

pub mod alienware;
pub mod aorus_cooler;
mod aorus_cooler_lcd;
pub mod aura;
pub mod corsair_ram;
mod cpu;
pub mod ducky;
pub mod hid;
pub mod smbus;
pub mod steelseries;

#[cfg(windows)]
pub mod gigabyte_gpu;
#[cfg(windows)]
mod gigabyte_lcd;
#[cfg(windows)]
mod nvapi;
#[cfg(windows)]
mod nvml;
#[cfg(windows)]
mod pawnio;

use crate::{Device, Provider, Screen};

/// What a search for hardware found.
#[derive(Default)]
pub struct Detection {
    pub devices: Vec<Box<dyn Device>>,
    pub screens: Vec<Box<dyn Screen>>,
    /// What happened, in English, for the hardware report. No serial numbers.
    pub notes: Vec<String>,
}

/// Searches with every driver. A driver that fails does not stop the others.
pub fn detect() -> Detection {
    let providers: Vec<Box<dyn Provider>> = vec![
        Box::new(aura::Aura),
        #[cfg(windows)]
        Box::new(gigabyte_gpu::GigabyteGpu),
        Box::new(aorus_cooler::AorusCooler),
        Box::new(corsair_ram::CorsairRam),
        Box::new(ducky::Ducky),
        Box::new(steelseries::SteelSeries),
        Box::new(alienware::Alienware),
    ];
    let mut all = Detection::default();
    for provider in providers {
        let name = provider.name();
        match provider.detect() {
            Ok(found) => {
                if found.notes.is_empty() {
                    all.notes.push(format!("{name}: nothing found"));
                }
                all.notes
                    .extend(found.notes.into_iter().map(|n| format!("{name}: {n}")));
                all.devices.extend(found.devices);
                all.screens.extend(found.screens);
            }
            Err(e) => all.notes.push(format!("{name}: {e}")),
        }
    }
    all
}
