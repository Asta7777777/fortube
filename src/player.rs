//! Rust playback loop over Windows codec APIs. Only a single pending frame
//! crosses the worker/UI boundary. A slow compositor never grows a FIFO.
use crate::{
    sound::Output,
    youtube::{self, Input, Item, Outcome},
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
const BAD_MEDIA: &str = "Не удалось открыть поток. Нужен доступный MP4 с кодеком H.264.";
const DECODE: &str = "Не удалось декодировать видео. Проверь кодеки Windows.";
const READ: &str = "Поток прервался. Открой видео ещё раз.";
const SEEK: &str = "Этот поток не поддерживает перемотку.";
const LIMIT: usize = 1920 * 1088 * 4;
static SESSION: Mutex<()> = Mutex::new(());
pub enum Command {
    Pause(bool),
    Volume(u8),
    Seek(u64),
    Stop,
}
pub enum Event {
    Results(Vec<Item>),
    Open {
        title: String,
        item: Option<Item>,
        width: u32,
        height: u32,
        duration: u64,
        sound: bool,
    },
    End {
        audio_packets: usize,
        video_frames: usize,
    },
    Failed(&'static str),
}
pub struct Frame {
    pub pixels: Vec<u8>,
    pub w: u32,
    pub h: u32,
    pub stride: u32,
    pub bottom_up: bool,
    pub ms: u64,
}
type Slot = Arc<Mutex<Option<Frame>>>;
pub struct Player {
    pub rx: Receiver<Event>,
    tx: Sender<Command>,
    slot: Slot,
    cancel: Arc<AtomicBool>,
}
impl Player {
    pub fn take(&self) -> Option<Frame> {
        self.slot.lock().ok()?.take()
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
    hwnd: usize,
    tx: Sender<Event>,
    rx: Receiver<Command>,
    slot: Slot,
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
pub fn start(hwnd: HWND, input: Input, max_height: u64, volume: u8) -> Player {
    let (to_app, rx) = mpsc::channel();
    let (tx, commands) = mpsc::channel();
    let slot = Arc::new(Mutex::new(None));
    let cancel = Arc::new(AtomicBool::new(false));
    let worker = Worker {
        hwnd: hwnd as usize,
        tx: to_app,
        rx: commands,
        slot: slot.clone(),
        cancel: cancel.clone(),
    };
    std::thread::spawn(move || {
        let Ok(_active) = SESSION.lock() else { return };
        if !worker.stopped() {
            if let Err(e) = run(&worker, input, max_height, volume) {
                worker.event(Event::Failed(e))
            }
        }
    });
    Player {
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
unsafe fn reader(url: &HSTRING, advanced: bool) -> windows_core::Result<IMFSourceReader> {
    let mut at = None;
    MFCreateAttributes(&mut at, 3)?;
    let attrs = at.unwrap();
    attrs.SetUINT32(
        if advanced {
            &MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING
        } else {
            &MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING
        },
        1,
    )?;
    attrs.SetUINT32(&MF_LOW_LATENCY, 1)?;
    let r = MFCreateSourceReaderFromURL(url, &attrs)?;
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
    bottom_up: bool,
}
impl ImageLayout {
    unsafe fn read(mt: &IMFMediaType) -> Outcome<Self> {
        let size = mt.GetUINT64(&MF_MT_FRAME_SIZE).map_err(|_| DECODE)?;
        let (w, h) = ((size >> 32) as u32, size as u32);
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 1920 * 1080 {
            return Err("Выбери видео с разрешением до 1080p.");
        }
        let pitch = mt
            .GetUINT32(&MF_MT_DEFAULT_STRIDE)
            .map(|p| p as i32)
            .unwrap_or(-((w * 4) as i32));
        let stride = pitch.unsigned_abs();
        if stride < w * 4 || stride % 4 != 0 || u64::from(stride) * u64::from(h) > LIMIT as u64 {
            return Err(DECODE);
        }
        Ok(Self {
            w,
            h,
            stride,
            bottom_up: pitch < 0,
        })
    }
}
struct Sample {
    data: Vec<u8>,
    ms: u64,
}
unsafe fn sample(r: &IMFSourceReader, id: u32) -> Outcome<Option<Sample>> {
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
            return Err("Формат изменился. Открой видео заново.");
        }
        let Some(packet) = packet else { continue };
        let buffer = packet.ConvertToContiguousBuffer().map_err(|_| DECODE)?;
        let mut ptr = null_mut();
        let mut n = 0;
        buffer
            .Lock(&mut ptr, None, Some(&mut n))
            .map_err(|_| DECODE)?;
        let limit = if id == AUDIO { 256 * 1024 } else { LIMIT };
        if ptr.is_null() || n == 0 || n as usize > limit {
            let _ = buffer.Unlock();
            return Err(DECODE);
        }
        let data = std::slice::from_raw_parts(ptr, n as usize).to_vec();
        buffer.Unlock().map_err(|_| DECODE)?;
        return Ok(Some(Sample {
            data,
            ms: time.max(0) as u64 / 10000,
        }));
    }
    Err(READ)
}
fn run(worker: &Worker, input: Input, max_height: u64, volume: u8) -> Outcome<()> {
    let (url, extra, title, item, from) = match input {
        Input::Search(text) => {
            worker.event(Event::Results(youtube::search(&text)?));
            return Ok(());
        }
        Input::Https(url) => (
            HSTRING::from(url),
            None,
            String::from("MP4  /  HTTPS"),
            None,
            0,
        ),
        Input::File(p) => {
            if !p.is_file() {
                return Err("Файл не найден.");
            }
            let title = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            (HSTRING::from(p.as_os_str()), None, title, None, 0)
        }
        Input::Watch(c) => {
            let from = u64::from(c.start) * 1000;
            let source = youtube::open(c, max_height)?;
            (
                HSTRING::from(source.video),
                source.audio,
                source.item.title.clone(),
                Some(source.item),
                from,
            )
        }
    };
    if worker.stopped() {
        return Ok(());
    }
    let _media = Media::init()?;
    unsafe {
        let mut video = reader(&url, true).map_err(|_| BAD_MEDIA)?;
        let native = video.GetNativeMediaType(VIDEO, 0).map_err(|_| BAD_MEDIA)?;
        if let Ok(wh) = native.GetUINT64(&MF_MT_FRAME_SIZE) {
            if (wh >> 32) * (wh & 0xffff_ffff) > 1920 * 1080 {
                return Err("Выбери видео с разрешением до 1080p.");
            }
        }
        let output = match select(&video, VIDEO, &MFMediaType_Video, &MFVideoFormat_RGB32) {
            Ok(t) => t,
            Err(_) => {
                drop(video);
                video = reader(&url, false).map_err(|_| BAD_MEDIA)?;
                select(&video, VIDEO, &MFMediaType_Video, &MFVideoFormat_RGB32)
                    .map_err(|_| DECODE)?
            }
        };
        let image = ImageLayout::read(&output)?;
        let duration = video
            .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
            .ok()
            .and_then(|d| PropVariantToInt64(&d).ok())
            .unwrap_or_default()
            .max(0) as u64
            / 10000;
        let separate = extra
            .map(|u| reader(&HSTRING::from(u), true))
            .transpose()
            .map_err(|_| BAD_MEDIA)?;
        let audio = separate.as_ref().unwrap_or(&video);
        let mut has_audio = false;
        let sound = if let Ok(format) = select(audio, AUDIO, &MFMediaType_Audio, &MFAudioFormat_PCM)
        {
            has_audio = true;
            Output::new(
                format.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(0),
                format
                    .GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)
                    .unwrap_or(0),
                format.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE).unwrap_or(0),
            )
        } else {
            let _ = audio.SetStreamSelection(AUDIO, false);
            None
        };
        worker.event(Event::Open {
            title,
            item,
            width: image.w,
            height: image.h,
            duration,
            sound: sound.is_some(),
        });
        let mut pipeline = Pipeline {
            video: &video,
            separate: separate.as_ref(),
            worker,
            image,
            sound,
            has_audio,
            volume,
            duration,
            frames: 0,
            packets: 0,
        };
        pipeline.play(from)
    }
}
struct Pipeline<'a> {
    video: &'a IMFSourceReader,
    separate: Option<&'a IMFSourceReader>,
    worker: &'a Worker,
    image: ImageLayout,
    sound: Option<Output>,
    has_audio: bool,
    volume: u8,
    duration: u64,
    frames: usize,
    packets: usize,
}
impl Pipeline<'_> {
    unsafe fn seek(&mut self, ms: u64) -> Outcome<()> {
        if let Some(s) = &mut self.sound {
            s.reset();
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
    unsafe fn play(&mut self, mut start: u64) -> Outcome<()> {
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
            let mut audio_end = !self.has_audio;
            let mut audio_until = 0;
            let mut paused = None;
            loop {
                if self.worker.stopped() {
                    return Ok(());
                }
                let Some(v) = sample(self.video, VIDEO)? else {
                    if self.frames == 0 {
                        return Err(DECODE);
                    }
                    self.worker.event(Event::End {
                        audio_packets: self.packets,
                        video_frames: self.frames,
                    });
                    match self.worker.rx.recv() {
                        Ok(Command::Seek(t)) => {
                            start = t;
                            reset = true;
                            continue 'session;
                        }
                        _ => return Ok(()),
                    }
                };
                if v.ms + 40 < start {
                    continue;
                }
                let expected = (self.image.stride * self.image.h) as usize;
                if v.data.len() < expected {
                    return Err(DECODE);
                }
                while !audio_end && audio_until <= v.ms.saturating_add(100) {
                    if self.worker.stopped() {
                        return Ok(());
                    }
                    let Some(a) = sample(self.separate.unwrap_or(self.video), AUDIO)? else {
                        audio_end = true;
                        break;
                    };
                    audio_until = a.ms;
                    if a.ms + 25 < start {
                        continue;
                    }
                    self.packets += 1;
                    if let Some(snd) = &mut self.sound {
                        snd.push(a.data, self.volume);
                    }
                }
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
                        Command::Stop => return Ok(()),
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
                    *base = Instant::now() - due;
                }
                self.frames += 1;
                self.worker.frame(Frame {
                    pixels: v.data,
                    w: self.image.w,
                    h: self.image.h,
                    stride: self.image.stride,
                    bottom_up: self.image.bottom_up,
                    ms: v.ms,
                });
            }
        }
    }
}
