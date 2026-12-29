//! Public HLS and DASH playlists use Windows' adaptive reader, without an
//! HTML renderer. ForTube owns a single small D3D target and its readback.
use super::{Command, Event, Frame, Worker};
use std::sync::{
    atomic::{AtomicU8, Ordering},
    Arc,
};
use std::time::{Duration, Instant};
use windows::{
    core::{Interface, Result, HSTRING},
    Foundation::{IReference, PropertyValue, TimeSpan, TypedEventHandler, Uri},
    Graphics::DirectX::Direct3D11::IDirect3DSurface,
    Media::{Core::MediaSource, Playback::MediaPlayer, Streaming::Adaptive::AdaptiveMediaSource},
    Win32::{
        Foundation::{E_FAIL, HMODULE},
        Graphics::{
            Direct3D::*,
            Direct3D11::*,
            Dxgi::{Common::*, IDXGISurface},
        },
        System::WinRT::{
            Direct3D11::CreateDirect3D11SurfaceFromDXGISurface, RoInitialize, RoUninitialize,
            RO_INIT_MULTITHREADED,
        },
    },
};

struct Device {
    context: ID3D11DeviceContext,
    target: ID3D11Texture2D,
    stage: ID3D11Texture2D,
    surface: IDirect3DSurface,
    w: u32,
    h: u32,
}
impl Device {
    fn new(width: u32, height: u32) -> Result<Self> {
        if width == 0 || height == 0 {
            return Err(E_FAIL.into());
        }
        let scale = (640.0 / width as f64).min(360.0 / height as f64).min(1.0);
        let w = ((width as f64 * scale) as u32 & !1).max(2);
        let h = ((height as f64 * scale) as u32 & !1).max(2);
        unsafe {
            let mut dev = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut dev),
                None,
                None,
            )?;
            let dev = dev.ok_or(E_FAIL)?;
            let context = dev.GetImmediateContext()?;
            let mut desc = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                ..Default::default()
            };
            let mut target = None;
            dev.CreateTexture2D(&desc, None, Some(&mut target))?;
            let target = target.ok_or(E_FAIL)?;
            let surface =
                CreateDirect3D11SurfaceFromDXGISurface(&target.cast::<IDXGISurface>()?)?.cast()?;
            desc.BindFlags = 0;
            desc.Usage = D3D11_USAGE_STAGING;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let mut stage = None;
            dev.CreateTexture2D(&desc, None, Some(&mut stage))?;
            Ok(Self {
                w,
                h,
                surface,
                context,
                stage: stage.ok_or(E_FAIL)?,
                target,
            })
        }
    }
    fn copy(&self, p: &MediaPlayer, worker: &Worker, ms: u64) -> Result<Frame> {
        let mut pixels = worker
            .spare
            .lock()
            .map(|mut p| std::mem::take(&mut *p))
            .unwrap_or_default();
        let stride = self.w * 4;
        pixels.resize((stride * self.h) as usize, 0);
        p.CopyFrameToVideoSurface(&self.surface)?;
        unsafe {
            self.context.CopyResource(&self.stage, &self.target);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&self.stage, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let valid = !mapped.pData.is_null() && mapped.RowPitch >= stride;
            if valid {
                for (i, row) in pixels.chunks_exact_mut(stride as usize).enumerate() {
                    std::ptr::copy_nonoverlapping(
                        mapped.pData.cast::<u8>().add(i * mapped.RowPitch as usize),
                        row.as_mut_ptr(),
                        row.len(),
                    );
                }
            }
            self.context.Unmap(&self.stage, 0);
            if !valid {
                return Err(E_FAIL.into());
            }
        }
        Ok(Frame {
            pixels,
            w: self.w,
            h: self.h,
            stride,
            ms,
        })
    }
}
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}
struct Active(MediaPlayer);
impl Drop for Active {
    fn drop(&mut self) {
        let _ = self.0.Close();
    }
}
const FRAME: u8 = 1;
const FAIL: u8 = 2;
const END: u8 = 4;
const OPEN: u8 = 8;
pub(super) fn play(worker: &Worker, url: &str, title: &str, start: u64) -> Result<()> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let _apartment = Apartment;
    let uri = Uri::CreateUri(&HSTRING::from(url))?;
    let task = AdaptiveMediaSource::CreateFromUriAsync(&uri)?;
    let start_time = Instant::now();
    while task.Status()?.0 == 0 {
        if worker.stopped() || start_time.elapsed() > Duration::from_secs(6) {
            let _ = task.Cancel();
            return Err(E_FAIL.into());
        }
        std::thread::sleep(Duration::from_millis(32));
    }
    let stream = task.GetResults()?.MediaSource()?;
    let max: IReference<u32> = PropertyValue::CreateUInt32(900_000)?.cast()?;
    let _ = stream.SetInitialBitrate(650_000);
    let _ = stream.SetDesiredMaxBitrate(&max);
    let source = MediaSource::CreateFromAdaptiveMediaSource(&stream)?;
    let active = Active(MediaPlayer::new()?);
    let p = &active.0;
    p.SetAutoPlay(false)?;
    p.SetIsMuted(true)?;
    p.SetIsVideoFrameServerEnabled(true)?;
    let events = Arc::new(AtomicU8::new(0));
    macro_rules! watch {
        ($method:ident,$flag:expr) => {{
            let signal = events.clone();
            p.$method(&TypedEventHandler::new(move |_, _| {
                signal.fetch_or($flag, Ordering::Release);
                Ok(())
            }))?;
        }};
    }
    watch!(MediaFailed, FAIL);
    watch!(MediaOpened, OPEN);
    watch!(MediaEnded, END);
    watch!(VideoFrameAvailable, FRAME);
    p.SetSource(&source)?;
    let session = p.PlaybackSession()?;
    let seek = |ms: u64| {
        session.SetPosition(TimeSpan {
            Duration: (ms.min(86400000) * 10000) as i64,
        })
    };
    let mut device = None;
    let mut frames = 0;
    let mut last_time = start;
    let mut last_frame = Instant::now();
    let mut paused = false;
    while !worker.stopped() {
        let flags = events.swap(0, Ordering::Acquire);
        if flags & FAIL != 0 || (!paused && last_frame.elapsed() > Duration::from_secs(12)) {
            return Err(E_FAIL.into());
        }
        if flags & OPEN != 0 {
            if start > 0 {
                seek(start)?;
            }
            p.Play()?;
        }
        if flags & END != 0 {
            if frames == 0 {
                return Err(E_FAIL.into());
            }
            worker.event(Event::End {
                audio_packets: 1,
                video_frames: frames,
            });
            paused = true;
        }
        if flags & FRAME != 0 {
            last_frame = Instant::now();
            let time = session.Position()?.Duration.max(0) as u64 / 10000;
            if device.is_none()
                && session.NaturalVideoWidth()? > 0
                && session.NaturalVideoHeight()? > 0
            {
                device = Some(Device::new(
                    session.NaturalVideoWidth()?,
                    session.NaturalVideoHeight()?,
                )?);
            }
            if let Some(ref d) = device {
                if frames == 0
                    || (worker.visible.load(Ordering::Relaxed) && time.abs_diff(last_time) >= 30)
                {
                    let frame = d.copy(p, worker, time)?;
                    if frames == 0 {
                        worker.ready.set(true);
                        worker.event(Event::Ready {
                            title: title.into(),
                            duration: session.NaturalDuration()?.Duration.max(0) as u64 / 10000,
                            sound: true,
                        });
                        let Ok(Command::Begin {
                            paused: initial,
                            volume,
                            ..
                        }) = worker.rx.recv_timeout(Duration::from_secs(3))
                        else {
                            return Ok(());
                        };
                        paused = initial;
                        if paused {
                            p.Pause()?;
                        }
                        p.SetVolume(volume as f64 / 100.0)?;
                        p.SetIsMuted(false)?;
                    }
                    frames += 1;
                    last_time = time;
                    worker.frame(frame);
                }
            }
        }
        match worker.rx.recv_timeout(Duration::from_millis(16)) {
            Ok(Command::Pause(value)) => {
                paused = value;
                if value {
                    p.Pause()?
                } else {
                    last_frame = Instant::now();
                    p.Play()?
                }
            }
            Ok(Command::Seek(t)) => {
                paused = false;
                last_frame = Instant::now();
                seek(t)?;
                p.Play()?;
            }
            Ok(Command::Volume(n)) => p.SetVolume(n as f64 / 100.0)?,
            Ok(Command::Begin { .. }) | Ok(Command::Stop) => return Ok(()),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            _ => {}
        }
    }
    Ok(())
}
