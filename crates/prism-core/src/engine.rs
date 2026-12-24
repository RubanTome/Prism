use crate::{
    audio::{Levels, Listener},
    effect::PHASE_CYCLES,
    ColorOrder, Device, DeviceInfo, Lighting, Rgb,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::{mpsc, Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread::JoinHandle,
    time::{Duration, Instant},
};

const FRAME: Duration = Duration::from_millis(33);
/// Pause after a first failed write: a busy bus is usually free again by then.
const FIRST_RETRY: Duration = Duration::from_millis(50);
/// The pause doubles up to this, so that an unplugged device costs nothing.
const LAST_RETRY: Duration = Duration::from_secs(2);
/// Fewer failures in a row are not worth telling the user about.
const REPORTED_FAILURES: u32 = 3;
const MAX_NAME: usize = 40;

/// Lighting the user saved under a name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomMode {
    pub name: String,
    pub lighting: Lighting,
}

/// Everything the user can change about the lights.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LightingState {
    pub power: bool,
    /// Applies to every device without an override.
    pub shared: Lighting,
    /// Device id to its own lighting.
    pub overrides: BTreeMap<String, Lighting>,
    /// Device id to the number of LEDs plugged in, where only the user knows.
    pub led_counts: BTreeMap<String, usize>,
    /// Device id to its channel order, for the devices that need another one.
    pub color_orders: BTreeMap<String, ColorOrder>,
    pub modes: Vec<CustomMode>,
}

impl Default for LightingState {
    fn default() -> Self {
        Self {
            power: true,
            shared: Lighting::default(),
            overrides: BTreeMap::new(),
            led_counts: BTreeMap::new(),
            color_orders: BTreeMap::new(),
            modes: Vec::new(),
        }
    }
}

impl LightingState {
    pub fn sanitized(mut self) -> Self {
        self.shared = self.shared.sanitized();
        self.overrides = std::mem::take(&mut self.overrides)
            .into_iter()
            .map(|(id, lighting)| (id, lighting.sanitized()))
            .collect();
        for mode in &mut self.modes {
            mode.name = mode.name.trim().chars().take(MAX_NAME).collect();
            mode.lighting = mode.lighting.clone().sanitized();
        }
        self.modes.retain(|mode| !mode.name.is_empty());
        self
    }

    fn lighting_for(&self, id: &str) -> Lighting {
        let mut lighting = self.overrides.get(id).unwrap_or(&self.shared).clone();
        if !self.power {
            lighting.brightness = 0.0;
        }
        lighting
    }

    /// LEDs to light on a device.
    fn led_count(&self, info: &DeviceInfo) -> usize {
        let chosen = info
            .max_leds
            .and_then(|max| Some((*self.led_counts.get(&info.id)?).clamp(1, max)));
        chosen.unwrap_or_else(|| info.led_count())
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
/// static lighting costs no CPU time. Each device is written to from a thread
/// of its own, because some take longer than a frame.
pub struct Engine {
    commands: mpsc::Sender<Command>,
    frame: Arc<Mutex<Frame>>,
    devices: Vec<DeviceInfo>,
    outputs: Vec<Arc<Output>>,
    thread: Option<JoinHandle<()>>,
}

impl Engine {
    pub fn start(devices: Vec<Box<dyn Device>>, state: LightingState) -> Self {
        let (commands, receiver) = mpsc::channel();
        let frame = Arc::new(Mutex::new(Frame::new()));
        let infos = devices.iter().map(|d| d.info().clone()).collect();
        let shared_frame = Arc::clone(&frame);
        let slots: Vec<Slot> = devices.into_iter().map(Slot::new).collect();
        let outputs = slots.iter().map(|s| Arc::clone(&s.output)).collect();
        let thread = std::thread::Builder::new()
            .name("prism-engine".into())
            .spawn(move || run(slots, state.sanitized(), receiver, shared_frame))
            .expect("the engine thread must start");
        Self {
            commands,
            frame,
            devices: infos,
            outputs,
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

    /// Devices that keep failing, with the reason.
    pub fn failures(&self) -> Vec<String> {
        let failed = |(info, output): (&DeviceInfo, &Arc<Output>)| {
            let error = lock(&output.job).error.clone()?;
            Some(format!("{}: {error}", info.name))
        };
        self.devices
            .iter()
            .zip(&self.outputs)
            .filter_map(failed)
            .collect()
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

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a writing thread has to do. Colours that were not sent in time are
/// replaced by newer ones.
#[derive(Default)]
struct Job {
    colors: Option<Vec<Rgb>>,
    stop: bool,
    error: Option<String>,
}

#[derive(Default)]
struct Output {
    job: Mutex<Job>,
    changed: Condvar,
}

impl Output {
    fn update(&self, change: impl FnOnce(&mut Job)) {
        change(&mut lock(&self.job));
        self.changed.notify_one();
    }

    /// Sleeps until there is something to send. None means stop.
    fn next(&self) -> Option<Vec<Rgb>> {
        let mut job = lock(&self.job);
        loop {
            if let Some(colors) = job.colors.take() {
                return Some(colors);
            }
            if job.stop {
                return None;
            }
            job = self
                .changed
                .wait(job)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Sleeps for `pause`, less if the engine stops.
    fn rest(&self, pause: Duration) {
        let _ = self
            .changed
            .wait_timeout_while(lock(&self.job), pause, |job| !job.stop);
    }
}

fn write_colors(mut device: Box<dyn Device>, output: &Output) {
    let mut failures: u32 = 0;
    while let Some(colors) = output.next() {
        let result = device.apply(&colors);
        let failed = result.is_err();
        failures = if failed {
            failures.saturating_add(1)
        } else {
            0
        };
        let mut job = lock(&output.job);
        job.error = result
            .err()
            .filter(|_| failures >= REPORTED_FAILURES)
            .map(|e| e.to_string());
        let stop = job.stop;
        if failed && !stop && job.colors.is_none() {
            // Static lighting sends nothing new, so this frame must be tried again.
            job.colors = Some(colors);
        }
        drop(job);
        if failed && stop {
            return;
        }
        let pause = if failed {
            retry_pause(failures)
        } else {
            device.min_interval()
        };
        if !pause.is_zero() {
            output.rest(pause);
        }
    }
}

fn retry_pause(failures: u32) -> Duration {
    let doublings = failures.saturating_sub(1).min(16);
    (FIRST_RETRY * (1 << doublings)).min(LAST_RETRY)
}

struct Slot {
    info: DeviceInfo,
    phase: f32,
    /// Last colours handed over, in the channel order of the device.
    sent: Vec<Rgb>,
    output: Arc<Output>,
    thread: Option<JoinHandle<()>>,
}

impl Slot {
    fn new(device: Box<dyn Device>) -> Self {
        let info = device.info().clone();
        let output = Arc::new(Output::default());
        let shared = Arc::clone(&output);
        let thread = std::thread::Builder::new()
            .name(format!("prism-{}", info.id))
            .spawn(move || write_colors(device, &shared))
            .expect("the writing thread must start");
        Self {
            info,
            phase: 0.0,
            sent: Vec::new(),
            output,
            thread: Some(thread),
        }
    }
}

impl Drop for Slot {
    /// Returns once the last colours are sent and the device is closed.
    fn drop(&mut self) {
        self.output.update(|job| job.stop = true);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(
    mut slots: Vec<Slot>,
    mut state: LightingState,
    commands: mpsc::Receiver<Command>,
    frame: Arc<Mutex<Frame>>,
) {
    let mut shared_phase = 0.0;
    let mut listener: Option<Listener> = None;
    let mut last = Instant::now();

    loop {
        let now = Instant::now();
        // Capped so animations do not jump after an idle period or system sleep.
        let elapsed = (now - last).min(FRAME * 2).as_secs_f32();
        last = now;

        // Sound is only captured while a visible effect needs it.
        let music = slots
            .iter()
            .any(|slot| state.lighting_for(&slot.info.id).follows_music());
        if music != listener.is_some() {
            listener = music.then(Listener::start);
        }
        let sound = listener.as_ref().map(Listener::levels).unwrap_or_default();

        advance(&mut shared_phase, &state.shared, elapsed);
        let animated = render(&mut slots, &state, shared_phase, elapsed, &sound, &frame);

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

fn advance(phase: &mut f32, lighting: &Lighting, elapsed: f32) {
    *phase = (*phase + elapsed * lighting.frequency()) % PHASE_CYCLES;
}

/// Renders every device and returns whether another frame is needed.
fn render(
    slots: &mut [Slot],
    state: &LightingState,
    shared_phase: f32,
    elapsed: f32,
    sound: &Levels,
    frame: &Mutex<Frame>,
) -> bool {
    let mut animated = false;
    for slot in slots {
        let lighting = state.lighting_for(&slot.info.id);
        animated |= lighting.is_animated();
        if state.overrides.contains_key(&slot.info.id) {
            advance(&mut slot.phase, &lighting, elapsed);
        } else {
            // Devices that share their lighting always move together.
            slot.phase = shared_phase;
        }

        let count = state.led_count(&slot.info);
        let colors: Vec<Rgb> = (0..count)
            .map(|i| lighting.sample(slot.phase, i as f32 / count as f32, sound))
            .collect();
        let order = state
            .color_orders
            .get(&slot.info.id)
            .copied()
            .unwrap_or_default();
        let arranged: Vec<Rgb> = colors.iter().map(|c| order.arrange(*c)).collect();
        if arranged == slot.sent {
            continue;
        }
        slot.output
            .update(|job| job.colors = Some(arranged.clone()));
        // The window shows the colours people should see, whatever the order.
        lock(frame).insert(slot.info.id.clone(), colors);
        slot.sent = arranged;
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
        /// Writes that fail before the first success.
        failures: usize,
    }

    impl Device for Probe {
        fn info(&self) -> &DeviceInfo {
            &self.info
        }
        fn apply(&mut self, colors: &[Rgb]) -> Result<(), DeviceError> {
            assert!(colors.len() <= 4);
            let write = self.writes.fetch_add(1, Ordering::SeqCst);
            if write < self.failures {
                return Err(DeviceError::Io("unplugged".into()));
            }
            Ok(())
        }
    }

    fn probe(id: &str) -> (Box<dyn Device>, Arc<AtomicUsize>) {
        failing_probe(id, 0)
    }

    fn failing_probe(id: &str, failures: usize) -> (Box<dyn Device>, Arc<AtomicUsize>) {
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
                max_leds: Some(4),
                simulated: true,
            },
            writes: Arc::clone(&writes),
            failures,
        };
        (Box::new(device), writes)
    }

    fn solid(color: Rgb) -> Lighting {
        Lighting {
            effect: Effect::Static,
            color,
            brightness: 1.0,
            speed: 0.5,
            ..Default::default()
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

    #[test]
    fn a_single_failure_is_retried_at_once_and_not_reported() {
        let (device, writes) = failing_probe("a", 1);
        let state = LightingState {
            shared: solid(Rgb::new(1, 2, 3)),
            ..Default::default()
        };
        let engine = Engine::start(vec![device], state);
        let start = Instant::now();
        while writes.load(Ordering::SeqCst) < 2 {
            assert!(engine.failures().is_empty());
            assert!(start.elapsed() < LAST_RETRY);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn retries_slow_down_for_a_missing_device() {
        assert_eq!(retry_pause(1), FIRST_RETRY);
        assert_eq!(retry_pause(2), FIRST_RETRY * 2);
        assert_eq!(retry_pause(u32::MAX), LAST_RETRY);
    }

    #[test]
    fn a_channel_order_changes_what_is_sent_but_not_what_is_shown() {
        let (device, writes) = probe("a");
        let mut state = LightingState {
            shared: solid(Rgb::new(1, 2, 3)),
            ..Default::default()
        };
        let engine = Engine::start(vec![device], state.clone());
        // Colours not sent yet would be replaced, and written only once.
        let deadline = Instant::now() + Duration::from_secs(5);
        while writes.load(Ordering::SeqCst) < 1 {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        state.color_orders.insert("a".into(), ColorOrder::Grb);
        engine.set_state(state);
        let deadline = Instant::now() + Duration::from_secs(5);
        while writes.load(Ordering::SeqCst) < 2 {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(engine.frame()["a"], vec![Rgb::new(1, 2, 3); 4]);
    }

    #[test]
    fn repeated_failures_are_reported_until_a_write_succeeds() {
        let count = REPORTED_FAILURES as usize + 1;
        let (device, writes) = failing_probe("a", count);
        let state = LightingState {
            shared: solid(Rgb::new(1, 2, 3)),
            ..Default::default()
        };
        let engine = Engine::start(vec![device], state);
        let deadline = Instant::now() + LAST_RETRY * 5;
        let mut reported = false;
        while writes.load(Ordering::SeqCst) <= count || !engine.failures().is_empty() {
            reported |= !engine.failures().is_empty();
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(reported);
    }

    #[test]
    fn the_user_chooses_how_many_leds_a_strip_has() {
        let mut state = LightingState::default();
        state.led_counts.insert("a".into(), 3);
        state.led_counts.insert("b".into(), 900);
        let engine = Engine::start(vec![probe("a").0, probe("b").0], state);
        wait_for(&engine, |f| {
            f.get("a").map(Vec::len) == Some(3) && f.get("b").map(Vec::len) == Some(4)
        });
    }

    #[test]
    fn custom_modes_need_a_name() {
        let mode = |name: &str| CustomMode {
            name: name.into(),
            lighting: Lighting::default(),
        };
        let state = LightingState {
            modes: vec![mode("  Night  "), mode("  ")],
            ..Default::default()
        }
        .sanitized();
        assert_eq!(state.modes, [mode("Night")]);
    }
}
