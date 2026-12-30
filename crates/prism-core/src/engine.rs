use crate::{
    audio::{Levels, Listener},
    effect::PHASE_CYCLES,
    ColorOrder, Device, DeviceInfo, DeviceKind, Lighting, Rgb,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc, Condvar, Mutex, MutexGuard, PoisonError,
    },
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
/// Longest delay the user can give a device.
const MAX_DELAY_MS: u32 = 1000;
/// Least the user can keep of a channel, in percent, so that no light vanishes.
const MIN_BALANCE: u8 = 20;
const FULL_BALANCE: [u8; 3] = [100; 3];
/// A device slower than this does not hold the others back any further.
const MAX_LAG: Duration = Duration::from_millis(300);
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
    /// Ids of the devices that stay dark while the others shine.
    pub off: BTreeSet<String>,
    /// Device id to the number of LEDs plugged in, where only the user knows.
    pub led_counts: BTreeMap<String, usize>,
    /// Device id to its channel order, for the devices that need another one.
    pub color_orders: BTreeMap<String, ColorOrder>,
    /// Device id to extra milliseconds before it shows a colour, for the devices
    /// that are ahead of the others.
    pub delays: BTreeMap<String, u32>,
    /// Device id to the percentage it keeps of red, green and blue, since the
    /// same values do not look the same on every kind of LED.
    pub balances: BTreeMap<String, [u8; 3]>,
    pub modes: Vec<CustomMode>,
}

impl Default for LightingState {
    fn default() -> Self {
        Self {
            power: true,
            shared: Lighting::default(),
            overrides: BTreeMap::new(),
            off: BTreeSet::new(),
            led_counts: BTreeMap::new(),
            color_orders: BTreeMap::new(),
            delays: BTreeMap::new(),
            balances: BTreeMap::new(),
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
        for delay in self.delays.values_mut() {
            *delay = (*delay).min(MAX_DELAY_MS);
        }
        for percent in self.balances.values_mut().flatten() {
            *percent = (*percent).clamp(MIN_BALANCE, 100);
        }
        for mode in &mut self.modes {
            mode.name = mode.name.trim().chars().take(MAX_NAME).collect();
            mode.lighting = mode.lighting.clone().sanitized();
        }
        self.modes.retain(|mode| !mode.name.is_empty());
        self
    }

    pub fn is_on(&self, id: &str) -> bool {
        self.power && !self.off.contains(id)
    }

    /// Turns one device on or off. `all` lists every device, this one included.
    pub fn set_device_power<'a>(
        &mut self,
        id: &str,
        on: bool,
        all: impl Iterator<Item = &'a str> + Clone,
    ) {
        if !on {
            self.off.insert(id.into());
            // Otherwise turning everything on again would light nothing.
            if all.clone().all(|other| self.off.contains(other)) {
                self.power = false;
                self.off.clear();
            }
        } else if self.power {
            self.off.remove(id);
        } else {
            // The others were dark, and only this one was asked for.
            self.power = true;
            self.off = all.filter(|other| *other != id).map(Into::into).collect();
        }
    }

    fn lighting_for(&self, id: &str) -> Lighting {
        let mut lighting = self.overrides.get(id).unwrap_or(&self.shared).clone();
        if !self.is_on(id) {
            lighting.brightness = 0.0;
        }
        lighting
    }

    /// LEDs to light on a device.
    pub fn led_count(&self, info: &DeviceInfo) -> usize {
        let chosen = info
            .max_leds
            .and_then(|max| Some((*self.led_counts.get(&info.id)?).clamp(1, max)));
        chosen.unwrap_or_else(|| info.led_count())
    }
}

/// Last colours sent, by device id.
pub type Frame = BTreeMap<String, Vec<Rgb>>;

/// Numbers the frames. Shared by every engine, so that the first frame of a
/// new one always counts as newer.
static NUMBER: AtomicU64 = AtomicU64::new(0);

#[derive(Default)]
struct Latest {
    number: u64,
    frame: Frame,
    closed: bool,
}

/// The last frame, for those who show it.
#[derive(Default)]
pub struct Frames {
    latest: Mutex<Latest>,
    changed: Condvar,
}

impl Frames {
    /// Sleeps until there is a frame newer than `seen`, and gives its number.
    /// None after `patience`, or once the engine has stopped.
    pub fn newer_than(&self, seen: u64, patience: Duration) -> Option<(u64, Frame)> {
        let (latest, _) = self
            .changed
            .wait_timeout_while(lock(&self.latest), patience, |l| {
                l.number <= seen && !l.closed
            })
            .unwrap_or_else(PoisonError::into_inner);
        (latest.number > seen).then(|| (latest.number, latest.frame.clone()))
    }

    fn update(&self, change: impl FnOnce(&mut Latest)) {
        change(&mut lock(&self.latest));
        self.changed.notify_all();
    }
}

enum Command {
    Set(Box<LightingState>),
    Resend(DeviceKind),
    Stop,
}

/// Owns the devices on a dedicated thread.
///
/// The thread sleeps until the next command while nothing is animated, so
/// static lighting costs no CPU time. Each device is written to from a thread
/// of its own, because some take longer than a frame.
pub struct Engine {
    commands: mpsc::Sender<Command>,
    frames: Arc<Frames>,
    devices: Vec<DeviceInfo>,
    outputs: Vec<Arc<Output>>,
    thread: Option<JoinHandle<()>>,
}

impl Engine {
    pub fn start(devices: Vec<Box<dyn Device>>, state: LightingState) -> Self {
        let (commands, receiver) = mpsc::channel();
        let frames = Arc::new(Frames::default());
        let infos = devices.iter().map(|d| d.info().clone()).collect();
        let shared_frames = Arc::clone(&frames);
        let slots: Vec<Slot> = devices.into_iter().map(Slot::new).collect();
        let outputs = slots.iter().map(|s| Arc::clone(&s.output)).collect();
        let thread = std::thread::Builder::new()
            .name("prism-engine".into())
            .spawn(move || run(slots, state.sanitized(), receiver, &shared_frames))
            .expect("the engine thread must start");
        Self {
            commands,
            frames,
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
        let _ = self
            .commands
            .send(Command::Set(Box::new(state.sanitized())));
    }

    /// Sends the current colours again to devices that may have missed them.
    pub fn resend(&self, kind: DeviceKind) {
        let _ = self.commands.send(Command::Resend(kind));
    }

    pub fn frame(&self) -> Frame {
        lock(&self.frames.latest).frame.clone()
    }

    pub fn frames(&self) -> Arc<Frames> {
        Arc::clone(&self.frames)
    }

    /// How long each device takes to receive its colours, for the hardware report.
    pub fn timings(&self) -> Vec<String> {
        self.devices
            .iter()
            .zip(&self.outputs)
            .filter(|(info, _)| !info.simulated)
            .map(|(info, output)| {
                let job = lock(&output.job);
                let (lag, hold) = (job.lag.as_millis(), job.hold.as_millis());
                format!("{}: colors take {lag} ms, held back {hold} ms", info.name)
            })
            .collect()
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
        self.frames.update(|latest| latest.closed = true);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a writing thread has to do.
#[derive(Default)]
struct Job {
    /// Colours with the time to send them, oldest first. Colours that were not
    /// sent before newer ones are due are skipped.
    colors: VecDeque<(Instant, Vec<Rgb>)>,
    stop: bool,
    error: Option<String>,
    /// Usual time between the moment colours are due and the end of their write.
    lag: Duration,
    /// Time the last colours were held back, so slower devices can catch up.
    hold: Duration,
}

impl Job {
    /// The newest colours that are due, and since when.
    fn take_due(&mut self, now: Instant) -> Option<(Instant, Vec<Rgb>)> {
        let mut newest = None;
        while self.colors.front().is_some_and(|(due, _)| *due <= now) {
            newest = self.colors.pop_front();
        }
        newest
    }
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
    fn next(&self) -> Option<(Instant, Vec<Rgb>)> {
        let mut job = lock(&self.job);
        loop {
            if job.stop {
                // The last colours still go out, without waiting.
                return job.colors.drain(..).next_back();
            }
            let now = Instant::now();
            if let Some(colors) = job.take_due(now) {
                return Some(colors);
            }
            let due = job.colors.front().map(|(due, _)| *due);
            job = match due {
                Some(due) => {
                    self.changed
                        .wait_timeout(job, due - now)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                }
                None => self
                    .changed
                    .wait(job)
                    .unwrap_or_else(PoisonError::into_inner),
            };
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
    while let Some((due, colors)) = output.next() {
        let result = device.apply(&colors);
        let failed = result.is_err();
        failures = if failed {
            failures.saturating_add(1)
        } else {
            0
        };
        let mut job = lock(&output.job);
        if !failed {
            let lag = due.elapsed().min(MAX_LAG);
            job.lag = (job.lag * 7 + lag) / 8;
        }
        job.error = result
            .err()
            .filter(|_| failures >= REPORTED_FAILURES)
            .map(|e| e.to_string());
        let stop = job.stop;
        if failed && !stop && job.colors.is_empty() {
            // Static lighting sends nothing new, so this frame must be tried again.
            job.colors.push_back((Instant::now(), colors));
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
    frames: &Frames,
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
        let animated = render(&mut slots, &state, shared_phase, elapsed, &sound, frames);

        let first = if animated {
            // Waiting for a command with a limit is only precise to 16 ms on
            // Windows, which gave 22 frames a second. Sleeping is precise.
            std::thread::sleep(FRAME.saturating_sub(now.elapsed()));
            match commands.try_recv() {
                Ok(command) => Some(command),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => return,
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
                Command::Set(new) => state = *new,
                Command::Resend(kind) => slots
                    .iter_mut()
                    .filter(|slot| slot.info.kind == kind)
                    .for_each(|slot| slot.sent.clear()),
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
    frames: &Frames,
) -> bool {
    let mut animated = false;
    let mut shown = Vec::new();
    let now = Instant::now();
    // Every device aims for the moment the slowest one is ready.
    let slowest = slots
        .iter()
        .map(|slot| lock(&slot.output.job).lag)
        .max()
        .unwrap_or_default();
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
        let balance = state
            .balances
            .get(&slot.info.id)
            .copied()
            .unwrap_or(FULL_BALANCE);
        let arranged: Vec<Rgb> = colors
            .iter()
            .map(|c| order.arrange(c.balance(balance)))
            .collect();
        if arranged == slot.sent {
            continue;
        }
        let delay = state.delays.get(&slot.info.id).copied().unwrap_or_default();
        let delay = Duration::from_millis(delay.into());
        slot.output.update(|job| {
            job.hold = slowest.saturating_sub(job.lag) + delay;
            let due = now + job.hold;
            // A shorter delay replaces the colours that would now come too late.
            while job.colors.back().is_some_and(|(last, _)| *last > due) {
                job.colors.pop_back();
            }
            job.colors.push_back((due, arranged.clone()));
        });
        // The window shows the colours people should see, whatever the order and the balance.
        shown.push((slot.info.id.clone(), colors));
        slot.sent = arranged;
    }
    if !shown.is_empty() {
        frames.update(|latest| {
            latest.number = NUMBER.fetch_add(1, Ordering::Relaxed) + 1;
            latest.frame.extend(shown);
        });
    }
    animated
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DeviceError, Effect, Zone};
    use std::sync::atomic::AtomicUsize;

    struct Probe {
        info: DeviceInfo,
        writes: Arc<AtomicUsize>,
        /// Time a write takes.
        cost: Duration,
        log: Arc<Mutex<Vec<(Instant, Rgb)>>>,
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
            std::thread::sleep(self.cost);
            lock(&self.log).push((Instant::now(), colors[0]));
            Ok(())
        }
    }

    /// When a device finished showing each colour.
    type Log = Arc<Mutex<Vec<(Instant, Rgb)>>>;

    fn timed_probe(id: &str, cost_ms: u64) -> (Box<dyn Device>, Log) {
        let log = Log::default();
        let device = Probe {
            info: probe(id).0.info().clone(),
            writes: Arc::default(),
            cost: Duration::from_millis(cost_ms),
            log: Arc::clone(&log),
            failures: 0,
        };
        (Box::new(device), log)
    }

    /// Mean time by which `b` shows the same colours after `a`, in milliseconds.
    fn offset(a: &Log, b: &Log) -> f64 {
        let (a, b) = (lock(a), lock(b));
        // The start is left out: the times are still being learned.
        let gaps: Vec<f64> = (a.iter().skip(a.len() / 2))
            .filter_map(|(at, color)| {
                let (other, _) = b.iter().rev().find(|(_, c)| c == color)?;
                let late = other.saturating_duration_since(*at).as_secs_f64();
                let early = at.saturating_duration_since(*other).as_secs_f64();
                Some((late - early) * 1000.0)
            })
            .collect();
        assert!(gaps.len() >= 5, "only {} common colours", gaps.len());
        gaps.iter().sum::<f64>() / gaps.len() as f64
    }

    /// Runs a moving effect on an instant device and on a slow one.
    fn offset_with(delays: &[(&str, u32)]) -> f64 {
        let (fast, fast_log) = timed_probe("fast", 0);
        let (slow, slow_log) = timed_probe("slow", 100);
        let state = LightingState {
            shared: Lighting {
                effect: Effect::Cycle,
                ..Default::default()
            },
            delays: delays.iter().map(|(id, ms)| ((*id).into(), *ms)).collect(),
            ..Default::default()
        };
        let engine = Engine::start(vec![fast, slow], state);
        std::thread::sleep(Duration::from_secs(3));
        drop(engine);
        offset(&slow_log, &fast_log)
    }

    #[test]
    fn a_fast_device_waits_for_a_slow_one() {
        // Without waiting, the fast device would be about 100 ms ahead.
        let ahead = offset_with(&[]);
        assert!(ahead.abs() < 50.0, "{ahead} ms apart");
    }

    #[test]
    fn the_user_can_hold_a_device_back() {
        let behind = offset_with(&[("fast", 300)]);
        assert!((behind - 300.0).abs() < 80.0, "{behind} ms apart");
    }

    #[test]
    fn delays_are_limited() {
        let mut state = LightingState::default();
        state.delays.insert("a".into(), 60_000);
        assert_eq!(state.sanitized().delays["a"], MAX_DELAY_MS);
    }

    #[test]
    fn stopping_sends_the_last_colors_at_once() {
        let (device, log) = timed_probe("a", 0);
        let state = LightingState {
            shared: solid(Rgb::new(1, 2, 3)),
            delays: [("a".into(), MAX_DELAY_MS)].into(),
            ..Default::default()
        };
        let engine = Engine::start(vec![device], state);
        wait_for(&engine, |f| f.contains_key("a"));
        let start = Instant::now();
        drop(engine);
        assert!(start.elapsed() < Duration::from_millis(500));
        assert_eq!(lock(&log)[0].1, Rgb::new(1, 2, 3));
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
            cost: Duration::ZERO,
            log: Arc::default(),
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

        // Unless a device of that kind may have missed it.
        engine.resend(DeviceKind::Memory);
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(writes.load(Ordering::SeqCst), 1);
        engine.resend(DeviceKind::Other);
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(writes.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn frames_are_only_given_when_they_change() {
        let (device, _) = probe("a");
        let engine = Engine::start(
            vec![device],
            LightingState {
                shared: solid(Rgb::new(255, 0, 0)),
                ..Default::default()
            },
        );
        let frames = engine.frames();
        let long = Duration::from_secs(5);
        let (first, frame) = frames.newer_than(0, long).expect("a first frame");
        assert_eq!(frame["a"], vec![Rgb::new(255, 0, 0); 4]);
        assert!(frames
            .newer_than(first, Duration::from_millis(80))
            .is_none());

        engine.set_state(LightingState {
            shared: solid(Rgb::new(0, 255, 0)),
            ..Default::default()
        });
        let (second, frame) = frames.newer_than(first, long).expect("a new frame");
        assert_eq!(frame["a"], vec![Rgb::new(0, 255, 0); 4]);

        // Someone still waiting is let go when the engine stops.
        let start = Instant::now();
        let waiting = std::thread::spawn(move || frames.newer_than(second, long));
        drop(engine);
        assert!(waiting.join().unwrap().is_none());
        assert!(start.elapsed() < Duration::from_secs(2));

        // The first frame of the next engine is newer than any before.
        let (device, _) = probe("a");
        let engine = Engine::start(
            vec![device],
            LightingState {
                shared: solid(Rgb::BLACK),
                ..Default::default()
            },
        );
        assert!(engine.frames().newer_than(second, long).is_some());
    }

    #[test]
    fn animations_keep_their_pace() {
        let (device, _) = probe("a");
        let lighting = Lighting {
            effect: Effect::Spectrum,
            source: Some(crate::Source::Rainbow),
            speed: 1.0,
            ..solid(Rgb::BLACK)
        };
        let engine = Engine::start(
            vec![device],
            LightingState {
                shared: lighting,
                ..Default::default()
            },
        );
        let frames = engine.frames();
        let long = Duration::from_secs(5);
        let (mut seen, _) = frames.newer_than(0, long).unwrap();
        let mut gaps = Vec::new();
        for _ in 0..31 {
            let start = Instant::now();
            (seen, _) = frames.newer_than(seen, long).unwrap();
            gaps.push(start.elapsed());
        }
        // The median, because a busy computer may delay a few of them.
        gaps.sort();
        assert!(gaps[15] < FRAME + Duration::from_millis(7), "{gaps:?}");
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
    fn a_balance_changes_what_one_device_receives_but_not_what_is_shown() {
        let (plain, untouched) = timed_probe("plain", 0);
        let (tuned, log) = timed_probe("tuned", 0);
        let white = Rgb::new(255, 255, 255);
        let mut state = LightingState {
            shared: solid(white),
            ..Default::default()
        };
        // The balance is about the light, so it comes before the channel order.
        state.balances.insert("tuned".into(), [100, 80, 60]);
        state.color_orders.insert("tuned".into(), ColorOrder::Bgr);
        let engine = Engine::start(vec![plain, tuned], state);
        let deadline = Instant::now() + Duration::from_secs(5);
        while lock(&log).is_empty() || lock(&untouched).is_empty() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(lock(&log)[0].1, Rgb::new(153, 204, 255));
        assert_eq!(lock(&untouched)[0].1, white);
        assert_eq!(engine.frame()["tuned"], vec![white; 4]);
    }

    #[test]
    fn a_balance_never_puts_a_channel_out() {
        let mut state = LightingState::default();
        state.balances.insert("a".into(), [0, 50, 200]);
        assert_eq!(state.sanitized().balances["a"], [MIN_BALANCE, 50, 100]);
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
    fn one_device_can_be_turned_off_alone() {
        let all = ["a", "b"];
        let mut state = LightingState::default();
        state.set_device_power("a", false, all.into_iter());
        assert_eq!(state.lighting_for("a").brightness, 0.0);
        assert!(!state.is_on("a") && state.is_on("b"));

        state.set_device_power("b", false, all.into_iter());
        assert!(!state.power && state.off.is_empty());

        state.set_device_power("b", true, all.into_iter());
        assert!(!state.is_on("a") && state.is_on("b"));
        state.set_device_power("a", true, all.into_iter());
        assert!(state.is_on("a") && state.is_on("b"));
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
