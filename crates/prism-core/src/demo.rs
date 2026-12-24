//! Simulated devices, used while no supported hardware is present.

use crate::{Device, DeviceError, DeviceInfo, DeviceKind, Provider, Rgb, Zone};

pub struct DemoProvider;

struct DemoDevice(DeviceInfo);

impl Device for DemoDevice {
    fn info(&self) -> &DeviceInfo {
        &self.0
    }

    fn apply(&mut self, _colors: &[Rgb]) -> Result<(), DeviceError> {
        Ok(())
    }
}

impl Provider for DemoProvider {
    fn name(&self) -> &'static str {
        "demo"
    }

    fn detect(&self) -> Result<Vec<Box<dyn Device>>, DeviceError> {
        let specs = [
            ("motherboard", "Motherboard", DeviceKind::Motherboard, 8),
            ("memory", "Memory", DeviceKind::Memory, 20),
            ("gpu", "Graphics card", DeviceKind::Gpu, 12),
            ("cooler", "Liquid cooler", DeviceKind::Cooler, 16),
            ("case", "Case fans", DeviceKind::Case, 24),
        ];
        Ok(specs
            .into_iter()
            .map(|(id, name, kind, leds)| {
                Box::new(DemoDevice(DeviceInfo {
                    id: format!("demo-{id}"),
                    name: name.into(),
                    kind,
                    zones: vec![Zone {
                        name: "Main".into(),
                        leds,
                    }],
                    simulated: true,
                })) as Box<dyn Device>
            })
            .collect())
    }
}
