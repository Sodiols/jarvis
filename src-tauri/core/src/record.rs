//! Screen recording to an ordinary MP4 file, with Windows' own encoder. Only starts when the owner asks, and never uploads.
use crate::{
    desktop::{self, Com, Window},
    screen::{Canvas, Pixels},
};
use serde::Serialize;
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows::{
    core::{Interface, HSTRING},
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT},
        Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR, MONITORINFO, MONITOR_DEFAULTTOPRIMARY},
        Media::{
            Audio::{
                eCapture, eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT,
                AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                WAVEFORMATEX, WAVE_FORMAT_PCM,
            },
            MediaFoundation::*,
        },
        Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS},
        System::Com::{CoCreateInstance, CLSCTX_ALL, COINIT_MULTITHREADED},
        UI::WindowsAndMessaging::{DrawIconEx, GetCursorInfo, GetIconInfo, CURSORINFO, CURSOR_SHOWING, DI_NORMAL, ICONINFO},
    },
};

const RATE: u32 = 48_000;
/// Windows counts media time in tenths of a microsecond.
const TICKS: u64 = 10_000_000;
/// Stop before the disk is full, so the file can still be finished.
const LEAVE_FREE: u64 = 1 << 30;

#[derive(Clone)]
pub enum Source {
    Monitor(RECT),
    Window(Window),
}

#[derive(Clone, Copy)]
pub struct Options {
    pub frames: u32,
    pub microphone: bool,
    pub sound: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct State {
    pub path: PathBuf,
    pub paused: bool,
    /// How long the recording is so far, without the pauses.
    pub seconds: f64,
    pub what: String,
}

#[derive(Debug)]
pub struct Finished {
    pub path: PathBuf,
    pub seconds: f64,
}

struct Running {
    path: PathBuf,
    what: String,
    stop: Arc<AtomicBool>,
    clock: Arc<Mutex<Clock>>,
    work: JoinHandle<Result<Finished, String>>,
}

/// Time that stands still while paused.
struct Clock {
    before: Duration,
    since: Option<Instant>,
}
impl Clock {
    fn read(&self) -> Duration {
        self.before + self.since.map_or(Duration::ZERO, |s| s.elapsed())
    }
}

#[derive(Default)]
pub struct Recorder(Mutex<Option<Running>>);

impl Recorder {
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Running>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn start(&self, source: Source, what: &str, path: PathBuf, options: Options) -> Result<(), String> {
        let mut slot = self.lock();
        if slot.as_ref().is_some_and(|r| !r.work.is_finished()) {
            return Err("I'm already recording.".into());
        }
        let stop = Arc::new(AtomicBool::new(false));
        let clock = Arc::new(Mutex::new(Clock { before: Duration::ZERO, since: None }));
        let (ready, started) = mpsc::channel();
        let work = {
            let (stop, clock, path) = (stop.clone(), clock.clone(), path.clone());
            thread::spawn(move || {
                let result = record(&source, &path, options, &stop, &clock, &ready);
                if let Err(e) = &result {
                    let _ = ready.send(Err(e.clone()));
                }
                result
            })
        };
        // Wait for the first real picture, so "recording" is never said before it is true.
        started.recv_timeout(Duration::from_secs(8)).map_err(|_| {
            stop.store(true, Ordering::SeqCst);
            "Windows took too long to start recording.".to_string()
        })??;
        *slot = Some(Running { path, what: what.into(), stop, clock, work });
        Ok(())
    }

    /// Returns false when there is nothing to pause or resume.
    pub fn pause(&self, on: bool) -> bool {
        let slot = self.lock();
        let Some(running) = slot.as_ref().filter(|r| !r.work.is_finished()) else { return false };
        let mut clock = running.clock.lock().unwrap_or_else(|e| e.into_inner());
        if on == clock.since.is_none() {
            return false;
        }
        clock.before = clock.read();
        clock.since = (!on).then(Instant::now);
        true
    }

    /// Finishes the file. None when nothing was being recorded.
    pub fn stop(&self) -> Option<Result<Finished, String>> {
        let running = self.lock().take()?;
        running.stop.store(true, Ordering::SeqCst);
        Some(running.work.join().unwrap_or_else(|_| Err("The recording broke.".into())))
    }

    pub fn state(&self) -> Option<State> {
        let slot = self.lock();
        let r = slot.as_ref()?;
        let clock = r.clock.lock().unwrap_or_else(|e| e.into_inner());
        (!r.work.is_finished()).then(|| State { path: r.path.clone(), paused: clock.since.is_none(), seconds: clock.read().as_secs_f64(), what: r.what.clone() })
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop();
    }
}

fn say(e: windows::core::Error) -> String {
    format!("Windows could not record: {}", e.message())
}

fn record(source: &Source, path: &Path, options: Options, stop: &AtomicBool, clock: &Mutex<Clock>, ready: &mpsc::Sender<Result<(), String>>) -> Result<Finished, String> {
    let _pixels = Pixels::real();
    let _com = Com::start(COINIT_MULTITHREADED);
    let place = area(source).ok_or("That window can't be seen right now.")?;
    // The encoder needs even sizes.
    let (width, height) = ((place.right - place.left) & !1, (place.bottom - place.top) & !1);
    let canvas = Canvas::new(width, height)?;
    // Sound is set up first: if the owner asked for it and there is none, say so instead of recording silence.
    let mut ears = vec![];
    if options.sound {
        ears.push(Ear::open(true).map_err(|e| format!("I couldn't record the computer's sound: {}", e.message()))?);
    }
    if options.microphone {
        ears.push(Ear::open(false).map_err(|e| format!("I couldn't use the microphone: {}", e.message()))?);
    }
    unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) }.map_err(say)?;
    let result = (|| {
        let file = File::create(path, width as u32, height as u32, options.frames, !ears.is_empty())?;
        let step = Duration::from_secs_f64(1.0 / options.frames as f64);
        let (mut frames, mut sounds, mut told) = (0u64, 0u64, false);
        let mut last = Duration::ZERO;
        let mut next_check = Instant::now();
        while !stop.load(Ordering::SeqCst) {
            let began = Instant::now();
            let (now, paused) = {
                let mut c = clock.lock().unwrap_or_else(|e| e.into_inner());
                if !told {
                    c.since = Some(Instant::now());
                }
                (c.read(), c.since.is_none())
            };
            for ear in &mut ears {
                ear.listen(paused);
            }
            if !paused {
                // A closed or minimized window can't be pictured, so its last picture stays.
                if picture(source, &canvas).is_err() && !told {
                    return Err("Windows would not let me see the screen.".into());
                }
                file.frame(&canvas, now, step).map_err(say)?;
                frames += 1;
                last = now + step;
                if !ears.is_empty() {
                    let due = (last.as_secs_f64() * RATE as f64) as u64;
                    if due > sounds {
                        let mixed = mix(&mut ears, (due - sounds) as usize);
                        file.sound(&mixed, sounds).map_err(say)?;
                        sounds = due;
                    }
                }
                if !told {
                    let _ = ready.send(Ok(()));
                    told = true;
                }
            }
            if began >= next_check {
                next_check = began + Duration::from_secs(5);
                if free_space(path).is_some_and(|free| free < LEAVE_FREE) {
                    break;
                }
            }
            thread::sleep(step.saturating_sub(began.elapsed()));
        }
        if frames == 0 {
            return Err("Nothing was recorded.".into());
        }
        unsafe { file.writer.Finalize() }.map_err(say)?;
        Ok(Finished { path: path.to_path_buf(), seconds: last.as_secs_f64() })
    })();
    unsafe {
        let _ = MFShutdown();
    }
    if result.is_err() {
        // Only ever an unfinished file this recording created, which nothing can play.
        let _ = std::fs::remove_file(path);
    }
    result
}

fn area(source: &Source) -> Option<RECT> {
    match source {
        Source::Monitor(r) => Some(*r),
        Source::Window(w) => desktop::place(w.handle),
    }
}

/// The monitor a window is on, or the main one.
pub fn monitor_of(window: Option<&Window>) -> Option<RECT> {
    let _pixels = Pixels::real();
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let monitor = MonitorFromWindow(HWND(window.map_or(0, |w| w.handle) as *mut _), MONITOR_DEFAULTTOPRIMARY);
        GetMonitorInfoW(monitor, &mut info).as_bool().then_some(info.rcMonitor)
    }
}

/// Every monitor's place on the desktop, the main one first.
pub fn monitors() -> Vec<RECT> {
    unsafe extern "system" fn add(_: HMONITOR, _: HDC, r: *mut RECT, list: LPARAM) -> windows::core::BOOL {
        (*(list.0 as *mut Vec<RECT>)).push(*r);
        true.into()
    }
    let _pixels = Pixels::real();
    let mut all: Vec<RECT> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut all as isize));
    }
    // Windows puts the main monitor's corner at zero.
    all.sort_by_key(|r| (r.left != 0 || r.top != 0, r.left));
    all
}

fn picture(source: &Source, canvas: &Canvas) -> Result<(), String> {
    let corner = match source {
        Source::Monitor(r) => {
            canvas.grab(r.left, r.top)?;
            *r
        }
        Source::Window(w) => {
            let r = desktop::place(w.handle).filter(|_| !desktop::minimized(w.handle)).ok_or("not visible")?;
            // 2 asks for the fully drawn window, even where another one covers it.
            if !unsafe { PrintWindow(HWND(w.handle as *mut _), canvas.dc, PRINT_WINDOW_FLAGS(2)) }.as_bool() {
                canvas.grab(r.left, r.top)?;
            }
            r
        }
    };
    unsafe {
        let mut cursor = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
        if GetCursorInfo(&mut cursor).is_ok() && cursor.flags == CURSOR_SHOWING {
            let mut icon = ICONINFO::default();
            let spot = if GetIconInfo(cursor.hCursor.into(), &mut icon).is_ok() {
                let _ = windows::Win32::Graphics::Gdi::DeleteObject(icon.hbmMask.into());
                let _ = windows::Win32::Graphics::Gdi::DeleteObject(icon.hbmColor.into());
                POINT { x: icon.xHotspot as i32, y: icon.yHotspot as i32 }
            } else {
                POINT::default()
            };
            let _ = DrawIconEx(canvas.dc, cursor.ptScreenPos.x - corner.left - spot.x, cursor.ptScreenPos.y - corner.top - spot.y, cursor.hCursor.into(), 0, 0, 0, None, DI_NORMAL);
        }
    }
    Ok(())
}

fn free_space(path: &Path) -> Option<u64> {
    let drive = path.components().next()?.as_os_str().to_string_lossy().to_uppercase();
    sysinfo::Disks::new_with_refreshed_list().ok()?.iter().find(|d| d.mount_point().to_string_lossy().to_uppercase().starts_with(&drive)).map(|d| d.available_space())
}

struct File {
    writer: IMFSinkWriter,
    video: u32,
    audio: u32,
}

/// Two numbers in one, the way Windows stores sizes and ratios.
fn pair(a: u32, b: u32) -> u64 {
    (a as u64) << 32 | b as u64
}

impl File {
    fn create(path: &Path, width: u32, height: u32, frames: u32, sound: bool) -> Result<File, String> {
        let make = || -> windows::core::Result<File> {
            unsafe {
                let mut settings = None;
                MFCreateAttributes(&mut settings, 1)?;
                let settings: IMFAttributes = settings.expect("Windows made the settings");
                // Windows picks the graphics chip's encoder when it has one, and its own otherwise.
                settings.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
                let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path.as_os_str()), None, &settings)?;
                let shape = |t: &IMFMediaType| -> windows::core::Result<()> {
                    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                    t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                    t.SetUINT64(&MF_MT_FRAME_SIZE, pair(width, height))?;
                    t.SetUINT64(&MF_MT_FRAME_RATE, pair(frames, 1))?;
                    t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))
                };
                let out = MFCreateMediaType()?;
                shape(&out)?;
                out.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
                // About a tenth of a bit per pixel keeps screen text sharp.
                out.SetUINT32(&MF_MT_AVG_BITRATE, (width as u64 * height as u64 * frames as u64 / 10).clamp(1_500_000, 16_000_000) as u32)?;
                let video = writer.AddStream(&out)?;
                let input = MFCreateMediaType()?;
                shape(&input)?;
                input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
                input.SetUINT32(&MF_MT_DEFAULT_STRIDE, width * 4)?;
                writer.SetInputMediaType(video, &input, None)?;
                let mut audio = 0;
                if sound {
                    let kind = |format, bytes: u32| -> windows::core::Result<IMFMediaType> {
                        let t = MFCreateMediaType()?;
                        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                        t.SetGUID(&MF_MT_SUBTYPE, format)?;
                        t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                        t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE)?;
                        t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                        t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, bytes)?;
                        Ok(t)
                    };
                    audio = writer.AddStream(&kind(&MFAudioFormat_AAC, 20_000)?)?;
                    let input = kind(&MFAudioFormat_PCM, RATE * 4)?;
                    input.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
                    writer.SetInputMediaType(audio, &input, None)?;
                }
                writer.BeginWriting()?;
                Ok(File { writer, video, audio })
            }
        };
        make().map_err(say)
    }

    fn write(&self, stream: u32, bytes: &[u8], at: u64, long: u64) -> windows::core::Result<()> {
        unsafe {
            let buffer = MFCreateMemoryBuffer(bytes.len() as u32)?;
            let mut to = std::ptr::null_mut();
            buffer.Lock(&mut to, None, None)?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, bytes.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(bytes.len() as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(at as i64)?;
            sample.SetSampleDuration(long as i64)?;
            self.writer.WriteSample(stream, &sample)
        }
    }

    fn frame(&self, canvas: &Canvas, at: Duration, long: Duration) -> windows::core::Result<()> {
        let ticks = |d: Duration| (d.as_nanos() / 100) as u64;
        self.write(self.video, canvas.pixels(), ticks(at), ticks(long))
    }

    fn sound(&self, samples: &[i16], from: u64) -> windows::core::Result<()> {
        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        self.write(self.audio, &bytes, from * TICKS / RATE as u64, (samples.len() as u64 / 2) * TICKS / RATE as u64)
    }
}

/// One place sound comes from: the microphone, or whatever the computer is playing.
struct Ear {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    heard: VecDeque<i16>,
}

impl Ear {
    fn open(playing: bool) -> windows::core::Result<Ear> {
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = devices.GetDefaultAudioEndpoint(if playing { eRender } else { eCapture }, eConsole)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let format = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 2, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 4, nBlockAlign: 4, wBitsPerSample: 16, cbSize: 0 };
            let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY | if playing { AUDCLNT_STREAMFLAGS_LOOPBACK } else { 0 };
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, TICKS as i64 / 2, 0, &format, None)?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Ear { client, capture, heard: VecDeque::new() })
        }
    }

    /// Takes in what has arrived. What is heard during a pause is thrown away.
    fn listen(&mut self, forget: bool) {
        unsafe {
            while self.capture.GetNextPacketSize().unwrap_or(0) > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                if self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None).is_err() {
                    break;
                }
                let n = frames as usize * 2;
                if !forget {
                    if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                        self.heard.extend(std::iter::repeat_n(0, n));
                    } else {
                        self.heard.extend(std::slice::from_raw_parts(data.cast::<i16>(), n));
                    }
                }
                let _ = self.capture.ReleaseBuffer(frames);
            }
        }
        // The sound card's clock runs a little differently from the computer's, so drop what has fallen behind.
        let extra = self.heard.len().saturating_sub(RATE as usize);
        self.heard.drain(..extra & !1);
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

/// Exactly `frames` stereo moments of everything heard, with silence where nothing was.
fn mix(ears: &mut [Ear], frames: usize) -> Vec<i16> {
    let mut all = vec![0i32; frames * 2];
    for ear in ears {
        let have = ear.heard.len().min(all.len());
        for (sum, s) in all.iter_mut().zip(ear.heard.drain(..have)) {
            *sum += s as i32;
        }
    }
    all.into_iter().map(|s| s.clamp(i16::MIN as i32, i16::MAX as i32) as i16).collect()
}

/// Opens a finished recording the way a player would, and returns its length in seconds.
pub fn play_length(path: &Path) -> Result<f64, String> {
    let _com = Com::start(COINIT_MULTITHREADED);
    let read = || -> windows::core::Result<f64> {
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
            let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), None)?;
            let length = reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)?;
            let (mut flags, mut sample) = (0, None);
            reader.ReadSample(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, 0, None, Some(&mut flags), None, Some(&mut sample))?;
            sample.ok_or(windows::core::Error::from(MF_E_INVALID_FILE_FORMAT))?.cast::<IMFSample>()?;
            Ok(u64::try_from(&length)? as f64 / TICKS as f64)
        }
    };
    let length = read().map_err(|e| format!("The file can't be played: {}", e.message()));
    unsafe {
        let _ = MFShutdown();
    }
    length
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records the real screen for a few seconds: `cargo test -p jarvis-core --lib -- --ignored records --nocapture`.
    #[test]
    #[ignore = "records the real screen"]
    fn records_pauses_and_finishes_a_file_that_plays() {
        let path = std::env::temp_dir().join(format!("jarvis-record-{}.mp4", std::process::id()));
        let r = Recorder::default();
        r.start(Source::Monitor(monitors()[0]), "test", path.clone(), Options { frames: 20, microphone: false, sound: true }).unwrap();
        assert!(r.start(Source::Monitor(monitors()[0]), "test", path.clone(), Options { frames: 20, microphone: false, sound: false }).is_err(), "one at a time");
        thread::sleep(Duration::from_secs(3));
        assert!(r.pause(true) && !r.pause(true));
        thread::sleep(Duration::from_secs(2));
        assert!(r.pause(false));
        thread::sleep(Duration::from_secs(2));
        let done = r.stop().unwrap().unwrap();
        let length = play_length(&path).unwrap();
        println!("{done:?}, plays for {length} s, {} KB at {}", std::fs::metadata(&path).unwrap().len() / 1024, path.display());
        assert!((4.5..6.0).contains(&length), "the pause must not be in the file: {length}");
        assert!(r.stop().is_none() && r.state().is_none());
        if std::env::var("KEEP").is_err() {
            std::fs::remove_file(&path).unwrap();
        }
    }
}
