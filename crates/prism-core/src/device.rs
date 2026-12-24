use crate::Rgb;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DeviceKind {
    Motherboard,
    Memory,
    Gpu,
    Cooler,
    Case,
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
}

/// A controllable piece of hardware.
pub trait Device: Send {
    fn info(&self) -> &DeviceInfo;

    /// Sends one colour per LED, zones concatenated in declaration order.
    fn apply(&mut self, colors: &[Rgb]) -> Result<(), DeviceError>;
}

/// Finds the devices of one hardware family.
///
/// Implementations must identify hardware with certainty before writing to it.
pub trait Provider {
    fn name(&self) -> &'static str;
    fn detect(&self) -> Result<Vec<Box<dyn Device>>, DeviceError>;
}
