//! Simulated devices, used while no supported hardware is present.

use crate::{
    drivers::Detection,
    screen::{Content, Pace, Picture, Reading, Readings, ScreenInfo, ScreenState, UploadTimes},
    Device, DeviceError, DeviceInfo, DeviceKind, Provider, Rgb, Screen, Zone,
};
use std::time::Duration;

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

/// Pretends to be a screen, with the speed of a real one.
struct DemoScreen {
    info: ScreenInfo,
    fed: u32,
}

impl Screen for DemoScreen {
    fn info(&self) -> &ScreenInfo {
        &self.info
    }

    fn show(&mut self, _: &ScreenState, _: bool) -> Result<(), DeviceError> {
        Ok(())
    }

    fn upload(&mut self, picture: &Picture, pace: &Pace) -> Result<(), DeviceError> {
        let steps = 50 * picture.frames.len();
        for step in 1..=steps {
            pace.wait(Duration::from_millis(100))?;
            (pace.progress)(step as f32 / steps as f32);
        }
        Ok(())
    }

    fn feed_every(&self, state: &ScreenState) -> Option<Duration> {
        state.is_live().then_some(Duration::from_secs(1))
    }

    fn feed(&mut self) -> Result<Readings, DeviceError> {
        self.fed += 1;
        let some = |low: u32, step: u32| low + (self.fed * step) % 40;
        Ok(Readings::from([
            (Reading::Temperature, some(48, 1)),
            (Reading::Clock, some(1800, 7)),
            (Reading::Usage, some(50, 3)),
            (Reading::Fan, some(1200, 9)),
            (Reading::Pump, some(2400, 9)),
            (Reading::MemoryClock, 9500),
            (Reading::MemoryUsage, some(30, 1)),
            (Reading::Power, some(180, 5)),
            (Reading::Threads, 16),
        ]))
    }
}

fn screens() -> Vec<Box<dyn Screen>> {
    use Reading::*;
    let gpu = vec![
        Temperature,
        Clock,
        Usage,
        Fan,
        MemoryClock,
        MemoryUsage,
        Power,
    ];
    let every = [
        Content::Readings,
        Content::Picture,
        Content::Mascot,
        Content::Cycle,
    ];
    let card = ScreenInfo {
        id: "demo-gpu".into(),
        width: 320,
        height: 170,
        round: false,
        looks: vec![gpu; 3],
        tinted: false,
        contents: every.into(),
        can_turn_off: true,
        readings_on_picture: Some([160, 98]),
        max_seconds: 30,
        max_frames: 60,
        turns: vec![0, 2],
        times: UploadTimes {
            picture: 35,
            animation: 130,
            frame: 20,
        },
    };
    let cooler = ScreenInfo {
        id: "demo-cooler".into(),
        width: 320,
        height: 320,
        round: true,
        looks: vec![
            vec![Temperature, Clock, Name],
            vec![Temperature, Clock, Name],
            vec![Temperature, Clock, Name],
            vec![Temperature, Clock, Fan, Pump, Threads, Name],
        ],
        tinted: true,
        contents: every[..2].into(),
        can_turn_off: false,
        readings_on_picture: None,
        max_seconds: 3,
        max_frames: 1,
        turns: vec![0, 1, 2, 3],
        times: UploadTimes {
            picture: 52,
            animation: 52,
            frame: 0,
        },
    };
    [card, cooler]
        .map(|info| Box::new(DemoScreen { info, fed: 0 }) as Box<dyn Screen>)
        .into()
}

impl Provider for DemoProvider {
    fn name(&self) -> &'static str {
        "demo"
    }

    fn detect(&self) -> Result<Detection, DeviceError> {
        let specs = [
            ("motherboard", "Motherboard", DeviceKind::Motherboard, 8),
            ("memory", "Memory", DeviceKind::Memory, 20),
            ("gpu", "Graphics card", DeviceKind::Gpu, 12),
            ("cooler", "Liquid cooler", DeviceKind::Cooler, 16),
            ("case", "Case fans", DeviceKind::Case, 24),
        ];
        let devices = specs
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
                    max_leds: None,
                    simulated: true,
                })) as Box<dyn Device>
            })
            .collect();
        Ok(Detection {
            devices,
            screens: screens(),
            notes: Vec::new(),
        })
    }
}
