//! The small screens built into some devices.
//!
//! Each screen has a thread of its own, because sending a picture takes up to
//! a few minutes. It sleeps unless there is something to send, and pictures
//! stay on disk: nothing is kept in memory.

use crate::{DeviceError, Rgb};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread::JoinHandle,
    time::Duration,
};

/// Pause after several failed readings, which may come back.
const FEED_RETRY: Duration = Duration::from_secs(30);
/// Longest sleep during an upload before looking whether it must stop.
const NAP: Duration = Duration::from_millis(100);
const SHOW_ATTEMPTS: usize = 3;
const SHOW_RETRY: Duration = Duration::from_millis(1500);
const MIN_SECONDS: u8 = 1;
/// Delay and number of frames, before the pixels of a picture file.
const HEADER: usize = 4;

/// Something a built-in look can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Reading {
    Temperature,
    Clock,
    Usage,
    Fan,
    Pump,
    MemoryClock,
    MemoryUsage,
    Power,
    Threads,
    Name,
}

pub type Readings = BTreeMap<Reading, u32>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Content {
    /// One of the looks drawn by the screen itself.
    Readings,
    /// The picture or animation the user sent.
    Picture,
    /// The animated character of the maker.
    Mascot,
    /// The other ones in turn.
    Cycle,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ScreenInfo {
    /// Id of the device that carries the screen.
    pub id: String,
    pub width: u16,
    pub height: u16,
    pub round: bool,
    /// The readings each built-in look can show.
    pub looks: Vec<Vec<Reading>>,
    /// Whether the looks take a colour.
    pub tinted: bool,
    pub contents: Vec<Content>,
    pub can_turn_off: bool,
    /// The furthest place, from the top left, where the screen can write the
    /// readings over a picture. Missing when it cannot write them at all.
    pub readings_on_picture: Option<[u8; 2]>,
    pub max_frames: usize,
    /// Longest time each reading or each content can stay.
    pub max_seconds: u8,
    /// Quarter turns of the picture that keep its shape.
    pub turns: Vec<u8>,
    /// How long an upload takes at most, so that the user knows it before.
    pub times: UploadTimes,
}

/// In seconds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct UploadTimes {
    pub picture: u32,
    /// An animation takes this, then more for each of its frames.
    pub animation: u32,
    pub frame: u32,
}

impl ScreenInfo {
    fn frame_size(&self) -> usize {
        usize::from(self.width) * usize::from(self.height) * 2
    }
}

/// Everything the user can change about a screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenState {
    pub on: bool,
    pub content: Content,
    pub look: usize,
    pub readings: Vec<Reading>,
    /// Time each reading or each content stays.
    pub seconds: u8,
    pub color: Rgb,
    /// Quarter turns of the picture, for a screen that is not mounted upright.
    pub turn: u8,
    /// What `Content::Cycle` goes through.
    pub cycle: Vec<Content>,
    /// Draws the readings over the picture.
    pub over_picture: bool,
    /// Where they start, in pixels from the top left.
    pub place: [u8; 2],
}

impl Default for ScreenState {
    fn default() -> Self {
        Self {
            on: true,
            content: Content::Readings,
            look: 0,
            readings: vec![Reading::Temperature, Reading::Fan, Reading::Name],
            seconds: 5,
            color: Rgb::new(0, 255, 255),
            turn: 0,
            cycle: vec![Content::Readings, Content::Picture],
            over_picture: true,
            place: [146, 64],
        }
    }
}

impl ScreenState {
    fn sanitized(mut self, info: &ScreenInfo) -> Self {
        self.look = self.look.min(info.looks.len().saturating_sub(1));
        self.seconds = self.seconds.clamp(MIN_SECONDS, info.max_seconds);
        if !info.contents.contains(&self.content) {
            self.content = Content::Readings;
        }
        if !info.turns.contains(&self.turn) {
            self.turn = 0;
        }
        self.on |= !info.can_turn_off;
        match info.readings_on_picture {
            Some([x, y]) => self.place = [self.place[0].min(x), self.place[1].min(y)],
            None => self.over_picture = false,
        }
        self.cycle
            .retain(|c| *c != Content::Cycle && info.contents.contains(c));
        self
    }

    /// Leaves out the picture while the screen does not hold a whole one.
    fn without_picture(mut self) -> Self {
        self.cycle.retain(|c| *c != Content::Picture);
        if self.content == Content::Picture {
            self.content = Content::Readings;
        }
        if self.cycle.is_empty() && self.content == Content::Cycle {
            self.content = Content::Readings;
        }
        self
    }

    /// Whether the screen needs new readings all the time.
    pub fn is_live(&self) -> bool {
        self.on
            && (self.shows(Content::Readings)
                || (self.over_picture && !self.readings.is_empty() && self.shows(Content::Picture)))
    }

    /// Whether `content` is shown, now or in its turn.
    pub fn shows(&self, content: Content) -> bool {
        self.content == content || (self.content == Content::Cycle && self.cycle.contains(&content))
    }

    /// The readings that the current look can show.
    pub fn shown_readings<'a>(
        &'a self,
        info: &'a ScreenInfo,
    ) -> impl Iterator<Item = Reading> + 'a {
        let known = info.looks.get(self.look).map(Vec::as_slice);
        (known.unwrap_or_default().iter().copied()).filter(|r| self.readings.contains(r))
    }
}

/// Pixels ready for a screen: RGB565, low byte first, from the top left.
pub struct Picture {
    /// Time each frame stays, in milliseconds.
    pub delay: u16,
    pub frames: Vec<Vec<u8>>,
}

impl Picture {
    fn read(bytes: &[u8], info: &ScreenInfo) -> Option<Self> {
        let (header, pixels) = bytes.split_at_checked(HEADER)?;
        let count = usize::from(u16::from_le_bytes([header[2], header[3]]));
        let whole =
            (1..=info.max_frames).contains(&count) && pixels.len() == count * info.frame_size();
        whole.then(|| Self {
            delay: u16::from_le_bytes([header[0], header[1]]),
            frames: pixels
                .chunks_exact(info.frame_size())
                .map(<[u8]>::to_vec)
                .collect(),
        })
    }

    /// Turns every frame clockwise by `quarters`. Odd quarters need a square.
    fn turned(mut self, quarters: u8, info: &ScreenInfo) -> Self {
        let (w, h) = (usize::from(info.width), usize::from(info.height));
        if quarters.is_multiple_of(4) || (quarters % 2 == 1 && w != h) {
            return self;
        }
        for frame in &mut self.frames {
            let source = frame.clone();
            for (i, pixel) in frame.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let (x, y) = (i % w, i / w);
                let (from_x, from_y) = match quarters % 4 {
                    1 => (y, w - 1 - x),
                    2 => (w - 1 - x, h - 1 - y),
                    _ => (w - 1 - y, x),
                };
                let at = (from_y * w + from_x) * 2;
                pixel.copy_from_slice(&source[at..at + 2]);
            }
        }
        self
    }
}

/// Lets an upload wait, tell how far it is, and stop when it is not wanted any more.
pub struct Pace<'a> {
    pub stopped: &'a dyn Fn() -> bool,
    pub progress: &'a dyn Fn(f32),
    /// False in tests, where no hardware needs time.
    pub real: bool,
}

impl Pace<'_> {
    pub fn wait(&self, time: Duration) -> Result<(), DeviceError> {
        let mut left = if self.real { time } else { Duration::ZERO };
        loop {
            if (self.stopped)() {
                return Err(DeviceError::Stopped);
            }
            if left.is_zero() {
                return Ok(());
            }
            let nap = left.min(NAP);
            std::thread::sleep(nap);
            left -= nap;
        }
    }
}

/// A screen that can be controlled.
pub trait Screen: Send {
    fn info(&self) -> &ScreenInfo;

    /// Shows what `state` asks for. `animated` tells which kind of picture the
    /// screen holds.
    fn show(&mut self, state: &ScreenState, animated: bool) -> Result<(), DeviceError>;

    /// Stores a picture in the screen, which keeps it without power.
    /// This wears its memory, so it only happens when the user asks.
    fn upload(&mut self, picture: &Picture, pace: &Pace) -> Result<(), DeviceError>;

    /// How often this program must send values, when it must.
    fn feed_every(&self, _: &ScreenState) -> Option<Duration> {
        None
    }

    /// Sends live values, and returns them for the window.
    fn feed(&mut self) -> Result<Readings, DeviceError> {
        Ok(Readings::new())
    }
}

/// The picture the user chose last.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PictureStatus {
    pub frames: usize,
    pub delay: u16,
    /// Whether the screen holds all of it.
    pub sent: bool,
    /// Changes with each picture, so that the window knows when to read it again.
    pub number: u32,
}

/// What the window shows about a screen.
#[derive(Debug, Clone, Serialize)]
pub struct ScreenStatus {
    pub info: ScreenInfo,
    pub state: ScreenState,
    /// False until the user changes something: Prism then leaves the screen alone.
    pub configured: bool,
    pub picture: Option<PictureStatus>,
    /// How much of the picture is sent, from 0 to 1.
    pub progress: Option<f32>,
    pub error: Option<String>,
    pub readings: Readings,
}

/// What is kept from one start to the next.
#[derive(Serialize, Deserialize)]
struct Saved {
    state: ScreenState,
    picture: Option<PictureStatus>,
}

struct Desk {
    status: ScreenStatus,
    show: bool,
    upload: bool,
    stop: bool,
}

struct Worker {
    desk: Mutex<Desk>,
    called: Condvar,
    /// Settings and picture of this screen, without extension.
    file: PathBuf,
    changed: Changed,
}

/// What is new about a screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum News {
    /// Only its readings, which move all the time.
    Readings,
    Other,
}

/// Told each time what the window shows about a screen changes, in order.
type Changed = Arc<dyn Fn(&ScreenStatus, News) + Send + Sync>;

/// Owns the screens. Dropping it stops them, uploads included.
pub struct Screens {
    workers: Vec<Arc<Worker>>,
    threads: Vec<JoinHandle<()>>,
}

impl Screens {
    /// `changed` is called from other threads, and must not use the screens.
    pub fn start(screens: Vec<Box<dyn Screen>>, dir: &Path, changed: Changed) -> Self {
        let mut workers = Vec::new();
        let mut threads = Vec::new();
        for screen in screens {
            let info = screen.info().clone();
            let worker = Arc::new(Worker::open(info, dir, Arc::clone(&changed)));
            workers.push(Arc::clone(&worker));
            let thread = std::thread::Builder::new()
                .name("prism-screen".into())
                .spawn(move || worker.run(screen))
                .expect("the screen thread must start");
            threads.push(thread);
        }
        Self { workers, threads }
    }

    pub fn list(&self) -> Vec<ScreenStatus> {
        (self.workers.iter())
            .map(|w| w.desk().status.clone())
            .collect()
    }

    fn worker(&self, id: &str) -> Option<&Arc<Worker>> {
        (self.workers.iter()).find(|w| w.desk().status.info.id == id)
    }

    pub fn set(&self, id: &str, state: ScreenState) {
        if let Some(worker) = self.worker(id) {
            worker.call(|desk| {
                // The turn belongs to the picture, which has to be sent again for it.
                let turn = desk.status.state.turn;
                desk.status.state = ScreenState { turn, ..state }.sanitized(&desk.status.info);
                desk.status.configured = true;
                desk.show = true;
            });
        }
    }

    /// Keeps a picture and sends it. `pixels` holds whole frames, upright, and
    /// `turn` the quarter turns that the screen needs.
    pub fn set_picture(&self, id: &str, delay: u16, turn: u8, pixels: &[u8]) -> io::Result<()> {
        let worker = self.worker(id).ok_or(io::ErrorKind::NotFound)?;
        let info = worker.desk().status.info.clone();
        let frames = pixels.len() / info.frame_size();
        let mut bytes = Vec::with_capacity(HEADER + pixels.len());
        bytes.extend(delay.to_le_bytes());
        bytes.extend((frames as u16).to_le_bytes());
        bytes.extend(pixels);
        if Picture::read(&bytes, &info).is_none() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        // The upload reads the file with the desk locked, so it never sees half of it.
        let mut desk = worker.desk();
        write(&worker.picture_file(), &bytes)?;
        let number = desk.status.picture.as_ref().map_or(0, |p| p.number) + 1;
        desk.status.picture = Some(PictureStatus {
            frames,
            delay,
            sent: false,
            number,
        });
        desk.status.state.turn = if info.turns.contains(&turn) { turn } else { 0 };
        desk.status.state.content = Content::Picture;
        desk.status.state.on = true;
        desk.status.configured = true;
        desk.status.error = None;
        desk.upload = true;
        drop(desk);
        worker.call(|_| {});
        Ok(())
    }

    /// Sends the last picture again, after a failure.
    pub fn retry(&self, id: &str) {
        if let Some(worker) = self.worker(id) {
            worker.call(|desk| {
                desk.upload = desk.status.picture.is_some();
                desk.status.error = None;
            });
        }
    }

    /// Drops the picture, and stops sending it.
    pub fn forget_picture(&self, id: &str) {
        if let Some(worker) = self.worker(id) {
            worker.call(|desk| {
                desk.status.picture = None;
                desk.status.error = None;
                desk.status.state.content = Content::Readings;
                desk.upload = false;
                desk.show = true;
                let _ = fs::remove_file(worker.picture_file());
            });
        }
    }

    /// The pixels of the picture the user chose, all frames in a row.
    pub fn picture(&self, id: &str) -> Option<Vec<u8>> {
        let mut bytes = fs::read(self.worker(id)?.picture_file()).ok()?;
        (bytes.len() > HEADER).then(|| {
            bytes.drain(..HEADER);
            bytes
        })
    }

    /// Screens that keep failing, with the reason.
    pub fn failures(&self) -> Vec<String> {
        (self.list().into_iter())
            .filter_map(|s| Some(format!("Screen of {}: {}", s.info.id, s.error?)))
            .collect()
    }
}

impl Drop for Screens {
    fn drop(&mut self) {
        for worker in &self.workers {
            worker.desk().stop = true;
            worker.called.notify_all();
        }
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

impl Worker {
    fn open(info: ScreenInfo, dir: &Path, changed: Changed) -> Self {
        let file = dir.join(&info.id);
        let saved = fs::read(file.with_extension("json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Saved>(&bytes).ok());
        let configured = saved.is_some();
        let (state, picture) = saved.map_or_else(Default::default, |s| (s.state, s.picture));
        // An upload that was cut short left half a picture in the screen.
        let upload = picture.as_ref().is_some_and(|p| !p.sent);
        Self {
            desk: Mutex::new(Desk {
                status: ScreenStatus {
                    state: state.sanitized(&info),
                    info,
                    configured,
                    picture,
                    progress: None,
                    error: None,
                    readings: Readings::new(),
                },
                show: configured,
                upload,
                stop: false,
            }),
            called: Condvar::new(),
            file,
            changed,
        }
    }

    fn picture_file(&self) -> PathBuf {
        self.file.with_extension("bin")
    }

    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes what the thread has to do, saves it and wakes the thread.
    fn call(&self, change: impl FnOnce(&mut Desk)) {
        let mut desk = self.desk();
        change(&mut desk);
        self.save(&desk);
        (self.changed)(&desk.status, News::Other);
        drop(desk);
        self.called.notify_all();
    }

    /// Changes what the window sees.
    fn tell(&self, change: impl FnOnce(&mut ScreenStatus)) {
        let mut desk = self.desk();
        change(&mut desk.status);
        (self.changed)(&desk.status, News::Other);
    }

    fn save(&self, desk: &Desk) {
        let saved = Saved {
            state: desk.status.state.clone(),
            picture: desk.status.picture.clone(),
        };
        let written = serde_json::to_vec_pretty(&saved)
            .map_err(io::Error::from)
            .and_then(|bytes| write(&self.file.with_extension("json"), &bytes));
        if let Err(e) = written {
            eprintln!("could not save a screen: {e}");
        }
    }

    fn run(&self, mut screen: Box<dyn Screen>) {
        let mut failures = 0;
        loop {
            let mut desk = self.desk();
            let feed = (screen.feed_every(&desk.status.state))
                .filter(|_| desk.status.configured)
                .map(|every| match failures < SHOW_ATTEMPTS {
                    true => every,
                    false => FEED_RETRY,
                });
            if feed.is_none() && !desk.status.readings.is_empty() {
                // Nothing measures them any more, so they would be wrong soon.
                desk.status.readings.clear();
                (self.changed)(&desk.status, News::Other);
            }
            let idle = |d: &mut Desk| !(d.stop || d.show || d.upload);
            desk = if let Some(pause) = feed {
                (self.called.wait_timeout_while(desk, pause, idle))
                    .unwrap_or_else(PoisonError::into_inner)
                    .0
            } else {
                (self.called.wait_while(desk, idle)).unwrap_or_else(PoisonError::into_inner)
            };
            if desk.stop {
                return;
            }
            let upload = std::mem::take(&mut desk.upload);
            let show = std::mem::take(&mut desk.show) || upload;
            drop(desk);
            if upload {
                self.send_picture(screen.as_mut());
            }
            if show {
                failures = 0;
                self.show(screen.as_mut());
            } else if feed.is_some() {
                match screen.feed() {
                    Ok(readings) => {
                        if failures >= SHOW_ATTEMPTS {
                            self.tell(|status| status.error = None);
                        }
                        failures = 0;
                        let mut desk = self.desk();
                        if desk.status.readings != readings {
                            desk.status.readings = readings;
                            (self.changed)(&desk.status, News::Readings);
                        }
                    }
                    Err(e) => {
                        failures += 1;
                        if failures == SHOW_ATTEMPTS {
                            self.tell(|status| status.error = Some(e.to_string()));
                        }
                    }
                }
            }
        }
    }

    fn send_picture(&self, screen: &mut dyn Screen) {
        let picture = {
            let desk = self.desk();
            let read = fs::read(self.picture_file()).ok();
            read.and_then(|bytes| Picture::read(&bytes, &desk.status.info))
                .map(|p| p.turned(desk.status.state.turn, &desk.status.info))
        };
        let Some(picture) = picture else {
            self.call(|desk| desk.status.picture = None);
            return;
        };
        self.call(|desk| {
            desk.status.progress = Some(0.0);
            desk.status.error = None;
            // Not true any more from the first byte on.
            if let Some(picture) = &mut desk.status.picture {
                picture.sent = false;
            }
        });
        let pace = Pace {
            stopped: &|| {
                let desk = self.desk();
                desk.stop || desk.upload || desk.status.picture.is_none()
            },
            progress: &|part| {
                let percent = |p: f32| (p * 100.0) as u32;
                let shown = self.desk().status.progress.unwrap_or_default();
                if percent(part) != percent(shown) {
                    self.tell(|status| status.progress = Some(part));
                }
            },
            real: true,
        };
        let result = screen.upload(&picture, &pace);
        self.call(|desk| {
            desk.status.progress = None;
            // A newer picture is waiting: this one is not what the screen should hold.
            let sent = result.is_ok() && !desk.upload;
            if let Some(picture) = &mut desk.status.picture {
                picture.sent = sent;
            }
            if let Err(e) = result {
                desk.status.error =
                    (!matches!(e, DeviceError::Stopped)).then(|| format!("upload: {e}"));
            }
        });
    }

    fn show(&self, screen: &mut dyn Screen) {
        for attempt in 1.. {
            let (state, animated) = {
                let desk = self.desk();
                if desk.stop || desk.upload {
                    return;
                }
                let picture = desk.status.picture.as_ref().filter(|p| p.sent);
                let state = desk.status.state.clone();
                match picture {
                    Some(picture) => (state, picture.frames > 1),
                    None => (state.without_picture(), false),
                }
            };
            match screen.show(&state, animated) {
                Ok(()) => {
                    // A failed upload stays worth telling.
                    let upload_failed = |e: &String| e.starts_with("upload");
                    if (self.desk().status.error.as_ref()).is_some_and(|e| !upload_failed(e)) {
                        self.tell(|status| status.error = None);
                    }
                    return;
                }
                Err(e) if attempt >= SHOW_ATTEMPTS => {
                    self.tell(|status| status.error = Some(e.to_string()));
                    return;
                }
                Err(_) => std::thread::sleep(SHOW_RETRY),
            }
        }
    }
}

/// Goes through a temporary file so a crash cannot leave a half-written one.
fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    fs::write(&temporary, bytes)?;
    fs::rename(temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn info() -> ScreenInfo {
        ScreenInfo {
            id: "tiny".into(),
            width: 2,
            height: 2,
            round: false,
            looks: vec![vec![Reading::Fan], vec![Reading::Fan, Reading::Name]],
            tinted: true,
            contents: vec![Content::Readings, Content::Picture, Content::Cycle],
            can_turn_off: true,
            readings_on_picture: Some([160, 98]),
            max_frames: 2,
            max_seconds: 30,
            turns: vec![0, 1, 2, 3],
            times: UploadTimes {
                picture: 1,
                animation: 1,
                frame: 1,
            },
        }
    }

    #[derive(Debug, Clone, PartialEq)]
    enum Event {
        Shown(Content, bool),
        Uploaded(Vec<Vec<u8>>),
        Stopped,
    }

    struct Fake {
        info: ScreenInfo,
        events: Arc<Mutex<Vec<Event>>>,
        time: Duration,
        fails: bool,
    }

    impl Screen for Fake {
        fn info(&self) -> &ScreenInfo {
            &self.info
        }
        fn show(&mut self, state: &ScreenState, animated: bool) -> Result<(), DeviceError> {
            let event = Event::Shown(state.content, animated);
            self.events.lock().unwrap().push(event);
            Ok(())
        }
        fn upload(&mut self, picture: &Picture, pace: &Pace) -> Result<(), DeviceError> {
            if self.fails {
                return Err(DeviceError::Io("no answer".into()));
            }
            (pace.progress)(0.5);
            pace.wait(self.time)
                .inspect_err(|_| self.events.lock().unwrap().push(Event::Stopped))?;
            let event = Event::Uploaded(picture.frames.clone());
            self.events.lock().unwrap().push(event);
            Ok(())
        }
    }

    /// A folder that disappears with the test.
    struct Folder(PathBuf);
    impl Folder {
        fn new(name: &str) -> Self {
            let name = format!("prism-screen-{name}-{}", std::process::id());
            Self(std::env::temp_dir().join(name))
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    type Events = Arc<Mutex<Vec<Event>>>;

    fn start(folder: &Folder, time: Duration, fails: bool) -> (Screens, Events) {
        let events = Events::default();
        let fake = Fake {
            info: info(),
            events: Arc::clone(&events),
            time,
            fails,
        };
        let screens = Screens::start(vec![Box::new(fake)], &folder.0, Arc::new(|_, _| {}));
        (screens, events)
    }

    fn until(screens: &Screens, done: impl Fn(&ScreenStatus) -> bool) -> ScreenStatus {
        let start = Instant::now();
        loop {
            let status = screens.list().remove(0);
            if done(&status) {
                return status;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "{status:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn wait_events(events: &Events, count: usize) -> Vec<Event> {
        let start = Instant::now();
        while events.lock().unwrap().len() < count {
            assert!(start.elapsed() < Duration::from_secs(5), "{events:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
        events.lock().unwrap().clone()
    }

    #[test]
    fn a_screen_is_left_alone_until_the_user_changes_it() {
        let folder = Folder::new("alone");
        let (screens, events) = start(&folder, Duration::ZERO, false);
        std::thread::sleep(Duration::from_millis(50));
        assert!(events.lock().unwrap().is_empty());
        screens.set("tiny", ScreenState::default());
        wait_events(&events, 1);
        drop(screens);

        // From then on its settings come back at each start.
        let (_screens, events) = start(&folder, Duration::ZERO, false);
        assert_eq!(
            wait_events(&events, 1),
            [Event::Shown(Content::Readings, false)]
        );
    }

    #[test]
    fn a_picture_is_sent_once_and_kept() {
        let folder = Folder::new("picture");
        let (screens, events) = start(&folder, Duration::ZERO, false);
        let pixels: Vec<u8> = (0..16).collect();
        screens.set_picture("tiny", 80, 0, &pixels).unwrap();
        until(&screens, |s| s.picture.as_ref().is_some_and(|p| p.sent));
        assert_eq!(
            wait_events(&events, 2),
            [
                Event::Uploaded(vec![pixels[..8].to_vec(), pixels[8..].to_vec()]),
                Event::Shown(Content::Picture, true)
            ]
        );
        assert_eq!(screens.picture("tiny").unwrap(), pixels);
        assert!(screens.set_picture("tiny", 80, 0, &pixels[..7]).is_err());
        assert!(screens.set_picture("tiny", 80, 0, &[0; 24]).is_err());
        drop(screens);

        let (_screens, events) = start(&folder, Duration::ZERO, false);
        assert_eq!(
            wait_events(&events, 1),
            [Event::Shown(Content::Picture, true)]
        );
    }

    #[test]
    fn stopping_does_not_wait_for_an_upload_which_starts_again_later() {
        let folder = Folder::new("stop");
        let (screens, events) = start(&folder, Duration::from_secs(60), false);
        screens.set_picture("tiny", 0, 0, &[1; 8]).unwrap();
        until(&screens, |s| s.progress == Some(0.5));
        let start_of_drop = Instant::now();
        drop(screens);
        assert!(start_of_drop.elapsed() < Duration::from_secs(2));
        assert_eq!(*events.lock().unwrap(), [Event::Stopped]);

        let (_screens, events) = start(&folder, Duration::ZERO, false);
        assert_eq!(
            wait_events(&events, 2),
            [
                Event::Uploaded(vec![vec![1; 8]]),
                Event::Shown(Content::Picture, false)
            ]
        );
    }

    #[test]
    fn a_forgotten_picture_is_not_sent_any_more() {
        let folder = Folder::new("forget");
        let (screens, events) = start(&folder, Duration::from_secs(60), false);
        screens.set_picture("tiny", 0, 0, &[1; 8]).unwrap();
        until(&screens, |s| s.progress == Some(0.5));
        screens.forget_picture("tiny");
        let status = until(&screens, |s| s.progress.is_none());
        assert_eq!((status.picture, status.error), (None, None));
        assert!(screens.picture("tiny").is_none());
        assert_eq!(
            wait_events(&events, 2)[..2],
            [Event::Stopped, Event::Shown(Content::Readings, false)]
        );
    }

    #[test]
    fn a_broken_picture_is_never_shown() {
        let folder = Folder::new("broken");
        let (screens, events) = start(&folder, Duration::ZERO, true);
        screens.set_picture("tiny", 0, 0, &[1; 8]).unwrap();
        let status = until(&screens, |s| s.error.is_some());
        assert_eq!(status.picture.map(|p| p.sent), Some(false));
        assert_eq!(
            wait_events(&events, 1),
            [Event::Shown(Content::Readings, false)]
        );
    }

    #[test]
    fn pictures_turn_clockwise() {
        // a b    c a
        // c d    d b
        let picture = |quarters| {
            let frames = vec![b"aabbccdd".to_vec()];
            let picture = Picture { delay: 0, frames };
            picture.turned(quarters, &info()).frames.remove(0)
        };
        assert_eq!(picture(0), b"aabbccdd");
        assert_eq!(picture(1), b"ccaaddbb");
        assert_eq!(picture(2), b"ddccbbaa");
        assert_eq!(picture(3), b"bbddaacc");
    }

    #[test]
    fn a_state_only_asks_for_what_the_screen_can_do() {
        let mut info = info();
        info.can_turn_off = false;
        info.turns = vec![0, 2];
        let state = ScreenState {
            on: false,
            content: Content::Mascot,
            look: 9,
            seconds: 0,
            turn: 1,
            cycle: vec![Content::Cycle, Content::Mascot, Content::Picture],
            ..Default::default()
        }
        .sanitized(&info);
        assert!(state.on);
        assert_eq!(state.content, Content::Readings);
        assert_eq!((state.look, state.seconds, state.turn), (1, 1, 0));
        assert_eq!(state.cycle, [Content::Picture]);
        assert!(state.without_picture().cycle.is_empty());
    }
}
