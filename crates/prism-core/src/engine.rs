use crate::{Device, DeviceInfo, Lighting, Rgb};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::{mpsc, Arc, Mutex, MutexGuard, PoisonError},
    thread::JoinHandle,
    time::{Duration, Instant},
};

const FRAME: Duration = Duration::from_millis(33);

/// Everything the user can change about the lights.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LightingState {
    pub power: bool,
    /// Applies to every device without an override.
    pub shared: Lighting,
    /// Device id to its own lighting.
    pub overrides: BTreeMap<String, Lighting>,
}

impl Default for LightingState {
    fn default() -> Self {
        Self {
            power: true,
            shared: Lighting::default(),
            overrides: BTreeMap::new(),
        }
    }
}

impl LightingState {
    pub fn sanitized(mut self) -> Self {
        self.shared = self.shared.sanitized();
        for lighting in self.overrides.values_mut() {
            *lighting = lighting.sanitized();
        }
        self
    }

    fn lighting_for(&self, id: &str) -> Lighting {
        let mut lighting = self.overrides.get(id).copied().unwrap_or(self.shared);
        if !self.power {
            lighting.brightness = 0.0;
        }
        lighting
    }
}

/// Last colours sent, by device id.
pub type Frame = BTreeMap<String, Vec<Rgb>>;

enum Command {
    Set(LightingState),
    Stop,
}

/// Owns the devices on a dedicated thread.
///
/// The thread sleeps until the next command while nothing is animated, so
/// static lighting costs no CPU time.
pub struct Engine {
    commands: mpsc::Sender<Command>,
    frame: Arc<Mutex<Frame>>,
    devices: Vec<DeviceInfo>,
    thread: Option<JoinHandle<()>>,
}

impl Engine {
    pub fn start(devices: Vec<Box<dyn Device>>, state: LightingState) -> Self {
        let (commands, receiver) = mpsc::channel();
        let frame = Arc::new(Mutex::new(Frame::new()));
        let infos = devices.iter().map(|d| d.info().clone()).collect();
        let shared_frame = Arc::clone(&frame);
        let thread = std::thread::Builder::new()
            .name("prism-engine".into())
            .spawn(move || run(devices, state.sanitized(), receiver, shared_frame))
            .expect("the engine thread must start");
        Self {
            commands,
            frame,
            devices: infos,
            thread: Some(thread),
        }
    }

    pub fn devices(&self) -> &[DeviceInfo] {
        &self.devices
    }

    pub fn set_state(&self, state: LightingState) {
        // Sending only fails once the thread has stopped, when nothing is left to light.
        let _ = self.commands.send(Command::Set(state.sanitized()));
    }

    pub fn frame(&self) -> Frame {
        lock(&self.frame).clone()
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn lock(frame: &Mutex<Frame>) -> MutexGuard<'_, Frame> {
    frame.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Slot {
    device: Box<dyn Device>,
    phase: f32,
    sent: Vec<Rgb>,
}

fn run(
    devices: Vec<Box<dyn Device>>,
    mut state: LightingState,
    commands: mpsc::Receiver<Command>,
    frame: Arc<Mutex<Frame>>,
) {
    let mut slots: Vec<Slot> = devices
        .into_iter()
        .map(|device| Slot {
            device,
            phase: 0.0,
            sent: Vec::new(),
        })
        .collect();
    let mut last = Instant::now();

    loop {
        let now = Instant::now();
        // Capped so animations do not jump after an idle period or system sleep.
        let elapsed = (now - last).min(FRAME * 2).as_secs_f32();
        last = now;

        let animated = render(&mut slots, &state, elapsed, &frame);

        let first = if animated {
            match commands.recv_timeout(FRAME.saturating_sub(now.elapsed())) {
                Ok(command) => Some(command),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match commands.recv() {
                Ok(command) => Some(command),
                Err(_) => return,
            }
        };
        // Dragging a slider queues many states: only the newest one matters.
        for command in first.into_iter().chain(commands.try_iter()) {
            match command {
                Command::Set(new) => state = new,
                Command::Stop => return,
            }
        }
    }
}

/// Renders every device and returns whether another frame is needed.
fn render(slots: &mut [Slot], state: &LightingState, elapsed: f32, frame: &Mutex<Frame>) -> bool {
    let mut animated = false;
    for slot in slots {
        let info = slot.device.info();
        let lighting = state.lighting_for(&info.id);
        animated |= lighting.is_animated();
        slot.phase = (slot.phase + elapsed * lighting.frequency()).fract();

        let count = info.led_count();
        let colors: Vec<Rgb> = (0..count)
            .map(|i| lighting.sample(slot.phase, i as f32 / count as f32))
            .collect();
        if colors == slot.sent {
            continue;
        }
        let id = info.id.clone();
        // A failed write is not recorded, so the next render tries it again.
        if slot.device.apply(&colors).is_ok() {
            slot.sent.clone_from(&colors);
            lock(frame).insert(id, colors);
        }
    }
    animated
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DeviceError, DeviceKind, Effect, Zone};
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Probe {
        info: DeviceInfo,
        writes: Arc<AtomicUsize>,
    }

    impl Device for Probe {
        fn info(&self) -> &DeviceInfo {
            &self.info
        }
        fn apply(&mut self, colors: &[Rgb]) -> Result<(), DeviceError> {
            assert_eq!(colors.len(), 4);
            self.writes.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    fn probe(id: &str) -> (Box<dyn Device>, Arc<AtomicUsize>) {
        let writes = Arc::new(AtomicUsize::new(0));
        let device = Probe {
            info: DeviceInfo {
                id: id.into(),
                name: id.into(),
                kind: DeviceKind::Other,
                zones: vec![Zone {
                    name: "Main".into(),
                    leds: 4,
                }],
                simulated: true,
            },
            writes: Arc::clone(&writes),
        };
        (Box::new(device), writes)
    }

    fn solid(color: Rgb) -> Lighting {
        Lighting {
            effect: Effect::Static,
            color,
            brightness: 1.0,
            speed: 0.5,
        }
    }

    fn wait_for(engine: &Engine, check: impl Fn(&Frame) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !check(&engine.frame()) {
            assert!(Instant::now() < deadline, "unexpected {:?}", engine.frame());
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn overrides_win_over_shared_lighting_and_power_wins_over_both() {
        let (red, blue) = (Rgb::new(255, 0, 0), Rgb::new(0, 0, 255));
        let mut state = LightingState {
            shared: solid(red),
            ..Default::default()
        };
        state.overrides.insert("b".into(), solid(blue));
        let engine = Engine::start(vec![probe("a").0, probe("b").0], state.clone());
        wait_for(&engine, |f| {
            f.get("a") == Some(&vec![red; 4]) && f.get("b") == Some(&vec![blue; 4])
        });

        state.power = false;
        engine.set_state(state);
        wait_for(&engine, |f| {
            f.len() == 2 && f.values().flatten().all(|c| *c == Rgb::BLACK)
        });
    }

    #[test]
    fn static_lighting_writes_once() {
        let (device, writes) = probe("a");
        let state = LightingState {
            shared: solid(Rgb::new(1, 2, 3)),
            ..Default::default()
        };
        let engine = Engine::start(vec![device], state.clone());
        wait_for(&engine, |f| f.contains_key("a"));
        engine.set_state(state);
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(writes.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn animated_lighting_keeps_writing() {
        let (device, writes) = probe("a");
        let engine = Engine::start(vec![device], LightingState::default());
        let deadline = Instant::now() + Duration::from_secs(5);
        while writes.load(Ordering::SeqCst) < 3 {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(engine);
    }
}
