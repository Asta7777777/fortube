//! Rust playback loop over Windows codec APIs. Only a single pending frame
//! crosses the worker/UI boundary. A slow compositor never grows a FIFO.
mod adaptive;
mod resolve;
use crate::lang::Text as T;
use crate::{
    sound::Output,
    youtube::{Outcome, Playback, Source},
};
use std::{
    ptr::null_mut,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use windows::{
    core::{GUID, HSTRING},
    Win32::{
        Media::MediaFoundation::*,
        System::Com::{
            CoInitializeEx, CoUninitialize,
            StructuredStorage::{PropVariantToInt64, PROPVARIANT},
            COINIT_MULTITHREADED,
        },
    },
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

pub const WAKE: u32 = WM_APP + 28;
const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
const BAD_MEDIA: T = T::BadMedia;
const DECODE: T = T::Decode;
const READ: T = T::Read;
const SEEK: T = T::Seek;
const LIMIT: usize = 1920 * 1088 * 4;
static SESSION: Mutex<()> = Mutex::new(());
pub enum Command {
    Begin {
        position: u64,
        paused: bool,
        volume: u8,
    },
    Pause(bool),
    Volume(u8),
    Seek(u64),
    Stop,
}
pub enum Event {
    Ready {
        title: String,
        duration: u64,
        sound: bool,
    },
    End {
        audio_packets: usize,
        video_frames: usize,
    },
    Failed(T),
}
pub struct Frame {
    pub pixels: Vec<u8>,
    pub w: u32,
    pub h: u32,
    pub stride: u32,

    pub ms: u64,
}
type Slot = Arc<Mutex<Option<Frame>>>;
pub struct Player {
    pub rx: Receiver<Event>,
    tx: Sender<Command>,
    slot: Slot,
    spare: Arc<Mutex<Vec<u8>>>,
    visible: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
}
impl Player {
    pub fn take(&self) -> Option<Frame> {
        self.slot.lock().ok()?.take()
    }
    #[cfg(test)]
    pub fn spare_bytes(&self) -> usize {
        self.spare.lock().unwrap().capacity()
    }
    pub fn visible(&self, on: bool) {
        self.visible.store(on, Ordering::Relaxed);
        // Keep only the displayed frame for instant restore. Release the
        // reusable full-size buffer while minimized or reviewing processes.
        if !on {
            if let Ok(mut spare) = self.spare.lock() {
                *spare = Vec::new();
            }
        }
    }
    pub fn recycle(&self, old: Frame) {
        if !self.visible.load(Ordering::Relaxed) {
            return;
        }
        if let Ok(mut spare) = self.spare.lock() {
            *spare = old.pixels;
        }
    }
    pub fn send(&self, c: Command) {
        let _ = self.tx.send(c);
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
        self.send(Command::Stop)
    }
}
struct Worker {
    ready: std::cell::Cell<bool>,
    hwnd: usize,
    tx: Sender<Event>,
    rx: Receiver<Command>,
    slot: Slot,
    spare: Arc<Mutex<Vec<u8>>>,
    visible: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
}
impl Worker {
    fn wake(&self) {
        unsafe {
            PostMessageW(self.hwnd as HWND, WAKE, 0, 0);
        }
    }
    fn event(&self, x: Event) {
        if self.tx.send(x).is_ok() {
            self.wake()
        }
    }
    fn stopped(&self) -> bool {
        self.cancel.load(Ordering::Acquire)
    }
    fn frame(&self, f: Frame) {
        let should_wake = if let Ok(mut slot) = self.slot.lock() {
            slot.replace(f).is_none()
        } else {
            false
        };
        if should_wake {
            self.wake()
        }
    }
}
pub fn start(hwnd: HWND, input: Playback) -> Player {
    let (to_app, rx) = mpsc::channel();
    let (tx, commands) = mpsc::channel();
    let slot = Arc::new(Mutex::new(None));
    let cancel = Arc::new(AtomicBool::new(false));
    let spare = Arc::new(Mutex::new(Vec::new()));
    let visible = Arc::new(AtomicBool::new(true));
    let worker = Worker {
        ready: std::cell::Cell::new(false),
        visible: visible.clone(),
        spare: spare.clone(),
        hwnd: hwnd as usize,
        tx: to_app,
        rx: commands,
        slot: slot.clone(),
        cancel: cancel.clone(),
    };
    std::thread::spawn(move || {
        let _active = SESSION.lock().unwrap_or_else(|e| e.into_inner());
        if !worker.stopped() {
            if let Err(e) = run(&worker, input) {
                worker.event(Event::Failed(e))
            }
        }
    });
    Player {
        spare,
        visible,
        rx,
        tx,
        slot,
        cancel,
    }
}
struct Media;
impl Media {
    fn init() -> Outcome<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED)
                .ok()
                .map_err(|_| DECODE)?;
            if MFStartup(MF_VERSION, MFSTARTUP_FULL).is_err() {
                CoUninitialize();
                return Err(DECODE);
            }
            Ok(Media)
        }
    }
}
impl Drop for Media {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
            CoUninitialize();
        }
    }
}
unsafe fn reader(
    path: &str,
    worker: &Worker,
    audio: bool,
) -> windows_core::Result<IMFSourceReader> {
    let mut at = None;
    MFCreateAttributes(&mut at, 3)?;
    let attrs = at.unwrap();
    attrs.SetUINT32(&MF_LOW_LATENCY, 1)?;
    let r = if path.starts_with("https://") {
        crate::network::reader(path, worker.cancel.clone(), audio, &attrs).or_else(|e| {
            if worker.stopped() {
                Err(e)
            } else {
                MFCreateSourceReaderFromURL(&HSTRING::from(path), &attrs)
            }
        })?
    } else {
        MFCreateSourceReaderFromURL(&HSTRING::from(path), &attrs)?
    };
    r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
    Ok(r)
}
unsafe fn select(
    r: &IMFSourceReader,
    id: u32,
    major: &GUID,
    sub: &GUID,
) -> windows_core::Result<IMFMediaType> {
    let t = MFCreateMediaType()?;
    t.SetGUID(&MF_MT_MAJOR_TYPE, major)?;
    t.SetGUID(&MF_MT_SUBTYPE, sub)?;
    r.SetStreamSelection(id, true)?;
    r.SetCurrentMediaType(id, None, &t)?;
    r.GetCurrentMediaType(id)
}
struct ImageLayout {
    w: u32,
    h: u32,
    stride: u32,
    matrix: crate::pixels::Matrix,
}
impl ImageLayout {
    unsafe fn read(mt: &IMFMediaType, visible: (u32, u32)) -> Outcome<Self> {
        if mt.GetGUID(&MF_MT_SUBTYPE).map_err(|_| T::Format)? != MFVideoFormat_NV12 {
            return Err(T::Format);
        }
        let size = mt.GetUINT64(&MF_MT_FRAME_SIZE).map_err(|_| DECODE)?;
        let (coded_w, coded_h) = ((size >> 32) as u32, size as u32);
        // H.264 decoders can announce macroblock-aligned storage after the
        // first packet (640x368 for 640x360). Keep the visible crop.
        let (w, h) = crate::pixels::visible_size((coded_w, coded_h), visible);
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 1920 * 1080 {
            return Err(T::Resolution);
        }
        let stride = mt.GetUINT32(&MF_MT_DEFAULT_STRIDE).unwrap_or(coded_w);
        #[cfg(test)]
        println!("LAYOUT coded={coded_w}x{coded_h} visible={w}x{h} stride={stride}");
        let bt709 = match mt.GetUINT32(&MF_MT_YUV_MATRIX).unwrap_or_default() {
            1 => true,
            2 => false,
            _ => h >= 720,
        };
        let full = mt.GetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE).unwrap_or_default()
            == MFNominalRange_0_255.0 as u32;
        Ok(Self {
            w,
            h,
            stride,
            matrix: crate::pixels::Matrix::new(bt709, full),
        })
    }
}
struct Sample {
    buffer: IMFMediaBuffer,
    ms: u64,
}
// Keep the decoder's NV12 allocation until presentation, then convert
// straight into a reusable display buffer without a second full-frame copy.
impl Sample {
    fn with_bytes<R>(&self, limit: usize, consume: impl FnOnce(&[u8]) -> R) -> Outcome<R> {
        unsafe {
            let mut ptr = null_mut();
            let mut n = 0;
            self.buffer
                .Lock(&mut ptr, None, Some(&mut n))
                .map_err(|_| DECODE)?;
            let result = if ptr.is_null() || n == 0 || n as usize > limit {
                Err(DECODE)
            } else {
                Ok(consume(std::slice::from_raw_parts(ptr, n as usize)))
            };
            self.buffer.Unlock().map_err(|_| DECODE)?;
            result
        }
    }
    fn pcm(&self) -> Outcome<Vec<u8>> {
        self.with_bytes(256 * 1024, |b| b.to_vec())
    }
}
unsafe fn pcm_format(mt: &IMFMediaType) -> Outcome<(u32, u32, u32)> {
    if mt.GetGUID(&MF_MT_SUBTYPE).map_err(|_| T::Format)? != MFAudioFormat_PCM {
        return Err(T::Format);
    }
    Ok((
        mt.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)
            .map_err(|_| T::Format)?,
        mt.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)
            .map_err(|_| T::Format)?,
        mt.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE)
            .map_err(|_| T::Format)?,
    ))
}
unsafe fn sample(
    r: &IMFSourceReader,
    id: u32,
    mut on_format: impl FnMut(&IMFMediaType) -> Outcome<()>,
) -> Outcome<Option<Sample>> {
    for _ in 0..64 {
        let (mut flags, mut time, mut packet) = (0, 0, None);
        r.ReadSample(
            id,
            0,
            None,
            Some(&mut flags),
            Some(&mut time),
            Some(&mut packet),
        )
        .map_err(|_| READ)?;
        if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
            return Err(READ);
        }
        if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
            return Ok(None);
        }
        if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
            // A format notification can arrive with the very first frame.
            // Revalidate the negotiated output without dropping that frame.
            let mt = r.GetCurrentMediaType(id).map_err(|_| T::Format)?;
            #[cfg(test)]
            println!("READER output_changed video={}", id == VIDEO);
            on_format(&mt)?;
        }
        let Some(packet) = packet else { continue };
        let buffer = packet.ConvertToContiguousBuffer().map_err(|_| DECODE)?;
        return Ok(Some(Sample {
            buffer,
            ms: time.max(0) as u64 / 10000,
        }));
    }
    Err(READ)
}
fn run(worker: &Worker, input: Playback) -> Outcome<()> {
    let mut error = BAD_MEDIA;
    let mut sources = input.sources;
    let mut manifests = input.manifests;
    for attempt in 0..2 {
        if attempt > 0 {
            if worker.stopped() || !input.public_lookup {
                break;
            }
            let Some(extra) = resolve::lookup(&input.clip.id, worker) else {
                break;
            };
            (sources, manifests) = extra;
        }
        for source in sources.drain(..) {
            if worker.stopped() {
                return Ok(());
            }
            match try_source(worker, source, input.position, &input.title, input.volume) {
                Ok(()) => return Ok(()),
                Err(e) if worker.ready.get() => return Err(e),
                Err(e) => {
                    #[cfg(test)]
                    println!("PROBE rejected={e:?}");
                    error = e;
                }
            }
        }
        for url in manifests.drain(..) {
            if worker.stopped() {
                return Ok(());
            }
            if adaptive::play(worker, &url, &input.title, input.position).is_ok() {
                return Ok(());
            }
            if worker.ready.get() {
                return Err(error);
            }
        }
    }
    Err(error)
}

fn try_source(worker: &Worker, source: Source, from: u64, title: &str, volume: u8) -> Outcome<()> {
    // The test target can exercise the same pattern over the network.
    // The shipping binary never accepts a test path or an arbitrary URL.
    #[cfg(test)]
    let path = if source.video == "https://fixture.googlevideo.com/videoplayback?fixture=missing" {
        println!("PROBE fixture=missing");
        std::env::current_dir()
            .unwrap()
            .join("tests/unreadable-test.mp4")
            .to_string_lossy()
            .into_owned()
    } else if source.video == "https://fixture.googlevideo.com/videoplayback?fixture=clock" {
        if let Ok(revision) = std::env::var("FORTUBE_CLOCK_COMMIT") {
            assert!(revision.len() == 40 && revision.bytes().all(|c| c.is_ascii_hexdigit()));
            let name = if std::env::var_os("FORTUBE_ECO_TEST").is_some() {
                "eco"
            } else {
                "clock"
            };
            println!("HANDOFF fixture=HTTPS {name}");
            format!(
                "https://raw.githubusercontent.com/Asta7777777/fortube/{revision}/tests/{name}.mp4"
            )
        } else {
            println!("HANDOFF fixture=local");
            std::env::current_dir()
                .map_err(|_| BAD_MEDIA)?
                .join("tests/clock.mp4")
                .to_string_lossy()
                .into_owned()
        }
    } else {
        source.video
    };
    #[cfg(not(test))]
    let path = source.video;

    let extra = source.audio;
    if worker.stopped() {
        return Ok(());
    }
    let _media = Media::init()?;
    unsafe {
        let video = reader(&path, worker, false).map_err(|_| BAD_MEDIA)?;
        let native = video.GetNativeMediaType(VIDEO, 0).map_err(|_| BAD_MEDIA)?;
        if let Ok(wh) = native.GetUINT64(&MF_MT_FRAME_SIZE) {
            if (wh >> 32) * (wh & 0xffff_ffff) > 1920 * 1080 {
                return Err(T::Resolution);
            }
        }
        let output =
            select(&video, VIDEO, &MFMediaType_Video, &MFVideoFormat_NV12).map_err(|_| DECODE)?;
        let size = native.GetUINT64(&MF_MT_FRAME_SIZE).unwrap_or(0);
        let image = ImageLayout::read(&output, ((size >> 32) as u32, size as u32))?;
        let duration = video
            .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
            .ok()
            .and_then(|d| PropVariantToInt64(&d).ok())
            .unwrap_or_default()
            .max(0) as u64
            / 10000;
        let separate = extra
            .map(|u| reader(&u, worker, true))
            .transpose()
            .map_err(|_| BAD_MEDIA)?;
        let audio = separate.as_ref().unwrap_or(&video);
        let format =
            select(audio, AUDIO, &MFMediaType_Audio, &MFAudioFormat_PCM).map_err(|_| DECODE)?;
        let pcm = pcm_format(&format)?;
        let sound = Output::new(pcm.0, pcm.1, pcm.2);
        // A missing audio track or output must not replace a working site
        // player with a silent video. The Windows test VM has no audio device.
        if !cfg!(test) && sound.is_none() {
            return Err(DECODE);
        }
        let mut pipeline = Pipeline {
            video: &video,
            separate: separate.as_ref(),
            worker,
            image,
            sound,
            pcm,
            volume,
            duration,
            frames: 0,
            packets: 0,
        };
        pipeline.play(from, title)
    }
}
struct Pipeline<'a> {
    video: &'a IMFSourceReader,
    separate: Option<&'a IMFSourceReader>,
    worker: &'a Worker,
    image: ImageLayout,
    sound: Option<Output>,
    pcm: (u32, u32, u32),
    volume: u8,
    duration: u64,
    frames: usize,
    packets: usize,
}
impl Pipeline<'_> {
    unsafe fn seek(&mut self, ms: u64) -> Outcome<()> {
        if let Some(s) = &mut self.sound {
            s.reset();
            s.pause(false);
        }
        let pos = PROPVARIANT::from((ms * 10000) as i64);
        self.video
            .SetCurrentPosition(&GUID::zeroed(), &pos)
            .map_err(|_| SEEK)?;
        if let Some(r) = self.separate {
            r.SetCurrentPosition(&GUID::zeroed(), &pos)
                .map_err(|_| SEEK)?;
        }
        Ok(())
    }
    unsafe fn play(&mut self, mut start: u64, title: &str) -> Outcome<()> {
        let mut start_paused = false;
        let mut reset = start > 0;
        'session: loop {
            if self.worker.stopped() {
                return Ok(());
            }
            if self.duration > 0 {
                start = start.min(self.duration.saturating_sub(100));
            }
            if reset {
                self.seek(start)?;
            }
            let mut clock: Option<Instant> = None;
            let mut audio_end = false;
            let mut audio_until = 0;
            let mut paused = None;
            loop {
                if self.worker.stopped() {
                    return Ok(());
                }
                let Some(v) = sample(self.video, VIDEO, |mt| {
                    self.image = ImageLayout::read(mt, (self.image.w, self.image.h))?;
                    Ok(())
                })?
                else {
                    if self.frames == 0 {
                        return Err(DECODE);
                    }
                    self.worker.event(Event::End {
                        audio_packets: self.packets,
                        video_frames: self.frames,
                    });
                    loop {
                        match self.worker.rx.recv() {
                            Ok(Command::Volume(v)) => self.volume = v,
                            Ok(Command::Pause(_)) => {}
                            Ok(Command::Seek(t)) => {
                                start = t;
                                reset = true;
                                continue 'session;
                            }
                            _ => return Ok(()),
                        }
                    }
                };
                if v.ms + 40 < start {
                    continue;
                }
                if start_paused {
                    if let Some(snd) = &self.sound {
                        snd.pause(true);
                    }
                }
                // Hold a small PCM lead in memory. Do not write to waveOut
                // until the UI has confirmed the old browser is gone.
                let mut pending_pcm = Vec::new();
                while !audio_end && audio_until <= v.ms.saturating_add(100) {
                    if self.worker.stopped() {
                        return Ok(());
                    }
                    let Some(a) = sample(self.separate.unwrap_or(self.video), AUDIO, |mt| {
                        if pcm_format(mt)? != self.pcm {
                            return Err(T::Format);
                        }
                        Ok(())
                    })?
                    else {
                        audio_end = true;
                        break;
                    };
                    audio_until = a.ms;
                    if a.ms + 25 < start {
                        continue;
                    }
                    self.packets += 1;
                    if !self.worker.ready.get() {
                        if pending_pcm.len() >= 32 {
                            return Err(DECODE);
                        }
                        pending_pcm.push(a.pcm()?);
                    } else if let Some(snd) = &mut self.sound {
                        snd.push(a.pcm()?, self.volume);
                    }
                }
                let (w, h) = (self.image.w as usize, self.image.h as usize);
                let base = clock.get_or_insert_with(Instant::now);
                let due =
                    Duration::from_millis(v.ms.saturating_sub(start).min(60 * 60 * 24 * 1000));
                loop {
                    let left = due.saturating_sub(base.elapsed());
                    let cmd = if paused.is_some() {
                        match self.worker.rx.recv() {
                            Ok(c) => c,
                            Err(_) => return Ok(()),
                        }
                    } else if left.is_zero() {
                        match self.worker.rx.try_recv() {
                            Ok(c) => c,
                            Err(TryRecvError::Disconnected) => return Ok(()),
                            Err(TryRecvError::Empty) => break,
                        }
                    } else {
                        match self.worker.rx.recv_timeout(left) {
                            Ok(c) => c,
                            Err(RecvTimeoutError::Disconnected) => return Ok(()),
                            Err(RecvTimeoutError::Timeout) => break,
                        }
                    };
                    match cmd {
                        Command::Stop | Command::Begin { .. } => return Ok(()),
                        Command::Volume(v) => self.volume = v,
                        Command::Seek(t) => {
                            start = t;
                            reset = true;
                            continue 'session;
                        }
                        Command::Pause(p) => {
                            if p && paused.is_none() {
                                paused = Some(Instant::now())
                            }
                            if !p {
                                if let Some(at) = paused.take() {
                                    *base += at.elapsed();
                                }
                            }
                            if let Some(s) = &self.sound {
                                s.pause(p);
                            }
                        }
                    }
                }
                if base.elapsed() > due + Duration::from_millis(300) {
                    *base = Instant::now().checked_sub(due).unwrap_or_else(Instant::now);
                }
                self.frames += 1;
                if !start_paused && self.frames > 1 && !self.worker.visible.load(Ordering::Relaxed)
                {
                    continue;
                }
                let storage = self
                    .worker
                    .spare
                    .lock()
                    .map(|mut p| std::mem::take(&mut *p))
                    .unwrap_or_default();
                let pixels = v
                    .with_bytes(LIMIT, |bytes| {
                        let pitch = if bytes.len() == w * h * 3 / 2 {
                            w
                        } else {
                            self.image.stride as usize
                        };
                        self.image.matrix.convert(bytes, w, h, pitch, storage)
                    })?
                    .ok_or(DECODE)?;
                drop(v.buffer);
                if !self.worker.ready.get() {
                    if pending_pcm.is_empty() || self.worker.stopped() {
                        return Err(DECODE);
                    }
                    self.worker.ready.set(true);
                    self.worker.event(Event::Ready {
                        title: title.into(),
                        duration: self.duration,
                        sound: self.sound.is_some(),
                    });
                    // A preview never emits frames or sound, even when the
                    // user cancels or the UI is slow to tear the browser down.
                    let Ok(Command::Begin {
                        position,
                        paused: play_paused,
                        volume,
                    }) = self.worker.rx.recv_timeout(Duration::from_secs(22))
                    else {
                        return Err(READ);
                    };
                    if self.worker.stopped() {
                        return Ok(());
                    }
                    start_paused = play_paused;
                    self.volume = volume;
                    if start.abs_diff(position) > 450 {
                        start = position;
                        reset = true;
                        self.frames = 0;
                        continue 'session;
                    }
                    *base = Instant::now();
                    if let Some(snd) = &mut self.sound {
                        snd.pause(start_paused);
                        for pcm in pending_pcm {
                            snd.push(pcm, self.volume);
                        }
                    }
                }
                self.worker.frame(Frame {
                    pixels,
                    w: self.image.w,
                    h: self.image.h,
                    stride: self.image.w * 4,

                    ms: v.ms,
                });
                if start_paused {
                    start_paused = false;
                    paused = Some(Instant::now());
                }
            }
        }
    }
}
