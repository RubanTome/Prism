//! The few HID operations drivers need, replaceable in tests.

use crate::DeviceError;

pub trait Hid: Send {
    /// Sends an output report. The first byte is the report id.
    fn write(&self, report: &[u8]) -> Result<(), DeviceError>;
    /// Sends a feature report. The first byte is the report id.
    fn feature(&self, report: &[u8]) -> Result<(), DeviceError>;
    /// Waits for an input report. Returns its length, 0 when none came in time.
    fn read(&self, buffer: &mut [u8], timeout_ms: i32) -> Result<usize, DeviceError>;
}

/// Which USB interface to open. Everything must match.
#[derive(Clone, Copy)]
pub struct Target {
    pub vendor: u16,
    pub products: &'static [u16],
    pub interface: Option<i32>,
    pub usage_page: Option<u16>,
}

/// An interface that matched, with its product id.
pub type Opened = (u16, Result<Box<dyn Hid>, DeviceError>);

#[cfg(windows)]
pub fn open(target: Target) -> Result<Vec<Opened>, DeviceError> {
    let api = hidapi::HidApi::new().map_err(io)?;
    Ok(api
        .device_list()
        .filter(|d| {
            d.vendor_id() == target.vendor
                && target.products.contains(&d.product_id())
                && target.interface.is_none_or(|i| i == d.interface_number())
                && target.usage_page.is_none_or(|p| p == d.usage_page())
        })
        .map(|d| {
            let opened = d.open_device(&api).map_err(io);
            (d.product_id(), opened.map(|h| Box::new(h) as Box<dyn Hid>))
        })
        .collect())
}

#[cfg(not(windows))]
pub fn open(_: Target) -> Result<Vec<Opened>, DeviceError> {
    Ok(Vec::new())
}

#[cfg(windows)]
fn io(error: hidapi::HidError) -> DeviceError {
    DeviceError::Io(error.to_string())
}

#[cfg(windows)]
impl Hid for hidapi::HidDevice {
    fn write(&self, report: &[u8]) -> Result<(), DeviceError> {
        hidapi::HidDevice::write(self, report)
            .map(|_| ())
            .map_err(io)
    }

    fn feature(&self, report: &[u8]) -> Result<(), DeviceError> {
        self.send_feature_report(report).map_err(io)
    }

    fn read(&self, buffer: &mut [u8], timeout_ms: i32) -> Result<usize, DeviceError> {
        self.read_timeout(buffer, timeout_ms).map_err(io)
    }
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::sync::{Arc, Mutex};

    type Answer = dyn Fn(&[u8]) -> Option<Vec<u8>> + Send + Sync;

    /// Records what is sent, and answers the requests `answer` knows.
    #[derive(Clone)]
    pub struct FakeHid {
        pub sent: Arc<Mutex<Vec<Vec<u8>>>>,
        pending: Arc<Mutex<Vec<Vec<u8>>>>,
        answer: Arc<Answer>,
    }

    impl FakeHid {
        pub fn new(answer: impl Fn(&[u8]) -> Option<Vec<u8>> + Send + Sync + 'static) -> Self {
            Self {
                sent: Arc::default(),
                pending: Arc::default(),
                answer: Arc::new(answer),
            }
        }

        pub fn take(&self) -> Vec<Vec<u8>> {
            std::mem::take(&mut self.sent.lock().unwrap())
        }
    }

    impl Hid for FakeHid {
        fn write(&self, report: &[u8]) -> Result<(), DeviceError> {
            self.sent.lock().unwrap().push(report.to_vec());
            if let Some(reply) = (self.answer)(report) {
                self.pending.lock().unwrap().push(reply);
            }
            Ok(())
        }

        fn feature(&self, report: &[u8]) -> Result<(), DeviceError> {
            self.write(report)
        }

        fn read(&self, buffer: &mut [u8], _: i32) -> Result<usize, DeviceError> {
            let Some(reply) = self.pending.lock().unwrap().pop() else {
                return Ok(0);
            };
            buffer[..reply.len()].copy_from_slice(&reply);
            Ok(reply.len())
        }
    }
}
