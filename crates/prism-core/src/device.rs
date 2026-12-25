use crate::{drivers::Detection, Rgb};
use serde::Serialize;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DeviceKind {
    Motherboard,
    Memory,
    Gpu,
    Cooler,
    Case,
    Keyboard,
    Mousepad,
    Monitor,
    Other,
}

#[derive(Debug, Clone, Serialize)]
pub struct Zone {
    pub name: String,
    pub leds: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeviceInfo {
    /// Stable across restarts, because saved settings refer to it.
    pub id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub zones: Vec<Zone>,
    /// Set when the user must say how many LEDs are plugged in, up to this many.
    pub max_leds: Option<usize>,
    /// True for demonstration devices that drive no real hardware.
    pub simulated: bool,
}

impl DeviceInfo {
    pub fn led_count(&self) -> usize {
        self.zones.iter().map(|z| z.leds).sum()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum DeviceError {
    #[error("device communication failed: {0}")]
    Io(String),
    /// Not a failure: Prism closes, or something newer must be sent.
    #[error("stopped")]
    Stopped,
}

/// A controllable piece of hardware.
pub trait Device: Send {
    fn info(&self) -> &DeviceInfo;

    /// Shortest time between two writes, for hardware on a slow bus.
    fn min_interval(&self) -> Duration {
        Duration::ZERO
    }

    /// Sends one colour per LED, zones concatenated in declaration order.
    /// There are fewer colours than LEDs when the user shortened the strip.
    fn apply(&mut self, colors: &[Rgb]) -> Result<(), DeviceError>;
}

/// Finds the devices of one hardware family.
///
/// Implementations must identify hardware with certainty before writing to it.
pub trait Provider {
    fn name(&self) -> &'static str;
    fn detect(&self) -> Result<Detection, DeviceError>;
}
