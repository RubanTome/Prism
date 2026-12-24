//! Listens to what the PC plays, for the effects that follow music.
//!
//! Sound is turned into a few levels in memory. It is never stored or sent.

use std::{
    f32::consts::{PI, TAU},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, PoisonError,
    },
    thread::JoinHandle,
};

pub const BANDS: usize = 16;
const WINDOW: usize = 2048;
const HOP: usize = WINDOW / 2;
const LOWEST: f32 = 40.0;
const HIGHEST: f32 = 12_000.0;
/// Quietest sound that still counts, in decibels. Very low, because Windows
/// applies its volume before the capture.
const FLOOR: f32 = -85.0;
/// Distance from the loudest recent sound to darkness, in decibels.
const RANGE: f32 = 32.0;
/// Part of a level that remains after each analysis when the sound stops.
const RELEASE: f32 = 0.82;

/// What the lights react to. Every number runs from 0.0 to 1.0.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Levels {
    pub volume: f32,
    pub bass: f32,
    /// From low to high notes.
    pub bands: [f32; BANDS],
}

impl Levels {
    /// Level at `position` along a device, blended between neighbouring bands.
    pub fn band_at(&self, position: f32) -> f32 {
        let at = position.clamp(0.0, 1.0) * (BANDS - 1) as f32;
        let low = at as usize;
        let high = (low + 1).min(BANDS - 1);
        self.bands[low] + (self.bands[high] - self.bands[low]) * at.fract()
    }
}

/// Turns samples into levels.
struct Analyzer {
    rate: f32,
    samples: Vec<f32>,
    /// Loudest recent band in decibels, so quiet playback still fills the lights.
    ceiling: f32,
    levels: Levels,
}

impl Analyzer {
    fn new(rate: f32) -> Self {
        Self {
            rate,
            samples: Vec::with_capacity(WINDOW * 2),
            ceiling: FLOOR + RANGE,
            levels: Levels::default(),
        }
    }

    /// Adds mono samples, and returns new levels once there are enough.
    fn push(&mut self, samples: impl IntoIterator<Item = f32>) -> Option<Levels> {
        self.samples.extend(samples);
        let mut updated = false;
        while self.samples.len() >= WINDOW {
            self.analyze();
            self.samples.drain(..HOP);
            updated = true;
        }
        updated.then_some(self.levels)
    }

    fn analyze(&mut self) {
        let mut re: Vec<f32> = self.samples[..WINDOW]
            .iter()
            .enumerate()
            .map(|(i, s)| s * (0.5 - 0.5 * (TAU * i as f32 / WINDOW as f32).cos()))
            .collect();
        let mut im = vec![0.0; WINDOW];
        fft(&mut re, &mut im);

        let bin = |frequency: f32| (frequency * WINDOW as f32 / self.rate) as usize;
        let edge = |band: usize| LOWEST * (HIGHEST / LOWEST).powf(band as f32 / BANDS as f32);
        let mut decibels = [0.0; BANDS];
        for (band, value) in decibels.iter_mut().enumerate() {
            let first = bin(edge(band)).clamp(1, WINDOW / 2 - 1);
            let last = bin(edge(band + 1)).clamp(first + 1, WINDOW / 2);
            let peak = (first..last)
                .map(|i| re[i].hypot(im[i]))
                .fold(0.0, f32::max);
            // 4 / WINDOW undoes the transform and the window; high notes carry less energy.
            *value = 20.0 * (peak * 4.0 / WINDOW as f32).max(1e-6).log10() + band as f32 * 0.8;
        }

        let loudest = decibels.iter().copied().fold(FLOOR, f32::max);
        self.ceiling = loudest.max(self.ceiling - 0.05).max(FLOOR + RANGE);
        for (level, value) in self.levels.bands.iter_mut().zip(decibels) {
            let target = ((value - self.ceiling) / RANGE + 1.0).clamp(0.0, 1.0);
            *level = target.max(*level * RELEASE);
        }
        let bands = &self.levels.bands;
        self.levels.bass = bands[..4].iter().copied().fold(0.0, f32::max);
        self.levels.volume = bands.iter().sum::<f32>() / BANDS as f32;
    }
}

/// In-place radix-2 transform. The length must be a power of two.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let shift = usize::BITS - n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> shift;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut half = 1;
    while half < n {
        for k in 0..half {
            let (sin, cos) = (-PI * k as f32 / half as f32).sin_cos();
            for a in (k..n).step_by(half * 2) {
                let b = a + half;
                let (x, y) = (re[b] * cos - im[b] * sin, re[b] * sin + im[b] * cos);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                re[a] += x;
                im[a] += y;
            }
        }
        half *= 2;
    }
}

/// Listens on its own thread for as long as it exists.
pub struct Listener {
    levels: Arc<Mutex<Levels>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Listener {
    pub fn start() -> Self {
        let levels = Arc::new(Mutex::new(Levels::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (shared, stopped) = (Arc::clone(&levels), Arc::clone(&stop));
        let thread = std::thread::Builder::new()
            .name("prism-audio".into())
            .spawn(move || listen(&shared, &stopped))
            .ok();
        Self {
            levels,
            stop,
            thread,
        }
    }

    pub fn levels(&self) -> Levels {
        *self.levels.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(not(windows))]
fn listen(_: &Mutex<Levels>, _: &AtomicBool) {}

#[cfg(windows)]
fn listen(levels: &Mutex<Levels>, stop: &AtomicBool) {
    use std::time::Duration;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

    let set = |new: Levels| *levels.lock().unwrap_or_else(PoisonError::into_inner) = new;
    // SAFETY: balanced by CoUninitialize below, on the same thread.
    let initialized = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    while !stop.load(Ordering::Relaxed) {
        // Ends when the output device changes or disappears: open the new one.
        if let Err(e) = loopback::capture(stop, &set) {
            eprintln!("sound capture stopped: {e}");
        }
        set(Levels::default());
        for _ in 0..10 {
            if !stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
    if initialized {
        // SAFETY: every COM object was dropped when `capture` returned.
        unsafe { CoUninitialize() };
    }
}

#[cfg(windows)]
mod loopback {
    use super::{Analyzer, Levels, HOP};
    use std::{
        sync::atomic::{AtomicBool, Ordering},
        time::{Duration, Instant},
    };
    use windows::{
        core::{Error, Result},
        Win32::{
            Foundation::E_NOTIMPL,
            Media::Audio::{
                eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDevice,
                IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT,
                AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX,
            },
            System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL},
        },
    };

    const POLL: Duration = Duration::from_millis(10);
    const DEVICE_CHECK: Duration = Duration::from_secs(2);
    /// 100 ms, in units of 100 ns.
    const BUFFER: i64 = 1_000_000;

    fn id(device: &IMMDevice) -> Result<String> {
        // SAFETY: Windows returns a string that the caller frees.
        unsafe {
            let id = device.GetId()?;
            let text = String::from_utf16_lossy(id.as_wide());
            CoTaskMemFree(Some(id.0 as _));
            Ok(text)
        }
    }

    /// Reads the default output until it changes or `stop` is set.
    pub fn capture(stop: &AtomicBool, set: &impl Fn(Levels)) -> Result<()> {
        // SAFETY: standard WASAPI use. Buffers are read before they are released,
        // within the length and format that Windows gives.
        unsafe {
            let outputs: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let output = outputs.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let current = id(&output)?;
            let client: IAudioClient = output.Activate(CLSCTX_ALL, None)?;

            let format = client.GetMixFormat()?;
            let WAVEFORMATEX {
                nChannels: channels,
                nSamplesPerSec: rate,
                wBitsPerSample: bits,
                ..
            } = *format;
            let started = client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                BUFFER,
                0,
                format,
                None,
            );
            CoTaskMemFree(Some(format as _));
            started?;
            // The Windows mixer works in 32-bit floating point.
            if bits != 32 || channels == 0 {
                return Err(Error::from_hresult(E_NOTIMPL));
            }
            let capture: IAudioCaptureClient = client.GetService()?;
            client.Start()?;

            let mut analyzer = Analyzer::new(rate as f32);
            let mut heard = Instant::now();
            let mut checked = Instant::now();
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(POLL);
                while capture.GetNextPacketSize()? > 0 {
                    let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                    capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                    let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                    let new = if silent || data.is_null() {
                        analyzer.push(std::iter::repeat_n(0.0, frames as usize))
                    } else {
                        let count = frames as usize * channels as usize;
                        let samples = std::slice::from_raw_parts(data as *const f32, count);
                        analyzer.push(
                            samples
                                .chunks(channels as usize)
                                .map(|frame| frame.iter().sum::<f32>() / channels as f32),
                        )
                    };
                    capture.ReleaseBuffer(frames)?;
                    if let Some(levels) = new {
                        set(levels);
                    }
                    heard = Instant::now();
                }
                // Windows sends nothing while nothing plays: let the lights fade.
                if heard.elapsed() > Duration::from_millis(100) {
                    let hop = Duration::from_secs_f32(HOP as f32 / rate as f32);
                    heard += hop;
                    if let Some(levels) = analyzer.push(std::iter::repeat_n(0.0, HOP)) {
                        set(levels);
                    }
                }
                if checked.elapsed() > DEVICE_CHECK {
                    checked = Instant::now();
                    if id(&outputs.GetDefaultAudioEndpoint(eRender, eConsole)?)? != current {
                        return Ok(());
                    }
                }
            }
            client.Stop()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(frequency: f32, volume: f32, count: usize) -> impl Iterator<Item = f32> {
        (0..count).map(move |i| volume * (TAU * frequency * i as f32 / 48_000.0).sin())
    }

    #[test]
    fn a_low_note_lights_the_bass_only() {
        let levels = Analyzer::new(48_000.0).push(tone(70.0, 0.5, 9600)).unwrap();
        assert!(levels.bass > 0.95, "{levels:?}");
        assert!(levels.bands[10..].iter().all(|b| *b < 0.1), "{levels:?}");
    }

    #[test]
    fn quiet_music_is_raised_and_silence_is_dark() {
        let mut analyzer = Analyzer::new(48_000.0);
        let quiet = analyzer.push(tone(3000.0, 0.1, 9600)).unwrap();
        assert!(quiet.band_at(0.8) > 0.5, "{quiet:?}");
        let silence = analyzer.push(std::iter::repeat_n(0.0, 48_000)).unwrap();
        assert!(silence.volume < 0.01, "{silence:?}");
    }

    #[test]
    fn nothing_changes_until_the_window_is_full() {
        assert_eq!(Analyzer::new(48_000.0).push(tone(70.0, 0.5, 100)), None);
    }

    #[test]
    fn listening_starts_and_stops_on_any_machine() {
        // Also passes on CI machines, which have no sound card.
        let listener = Listener::start();
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(listener.levels().volume <= 1.0);
    }
}
