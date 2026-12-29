//! Release a single dedicated WebView2 profile without touching other apps.
//! The UI keeps pumping messages while the browser finishes shutting down.
use super::*;
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::WAIT_OBJECT_0,
    System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
};

// Only read the video that the user explicitly selected. Do not copy the
// account, cookies, headers, complete player response or any cipher fields.
// Direct media URLs live just long enough to open the two media sources.
const SNAPSHOT: &str = r#"(() => {
    const p = document.querySelector('ytd-reel-video-renderer[is-active] #shorts-player') || document.getElementById('movie_player');
    const v = p?.querySelector('video.html5-main-video') || p?.querySelector('video');
    if (!p) return 'loading';
    if (p.classList.contains('ad-showing') || p.classList.contains('ad-interrupting')) return 'ad';
    if (v?.mediaKeys || v?.ended || (v && v.playbackRate !== 1)) return null;
    const current = p.getPlayerResponse?.();
    const initial = window.ytInitialPlayerResponse;
    const id = p.getVideoData?.()?.video_id || current?.videoDetails?.videoId || initial?.videoDetails?.videoId;
    if (!id) return 'loading';
    // YouTube can replace videos without navigating the document. Never
    // use data from the previous watch page, even as a secondary source.
    const candidates = [current, initial].filter(x => x?.videoDetails?.videoId === id);
    const d = candidates[0]?.videoDetails || {};
    const status = candidates.find(x=>x.playabilityStatus?.status)?.playabilityStatus?.status;
    if (!status || (status === 'OK' && v && v.readyState === 0)) return 'loading';
    const streams = status === 'OK' && !d.isPrivate && !d.isLive
        ? candidates.filter(x => x.playabilityStatus?.status === 'OK' &&
            !x.videoDetails.isPrivate && !x.videoDetails.isLive).map(x => x.streamingData) : [];
    function formats(entries) {
        return (Array.isArray(entries) ? entries : []).filter(f =>
            !f.drmFamilies && !f.drmTrackType && !f.signatureCipher && !f.cipher &&
            typeof f.url === 'string' && f.url.length < 16384 &&
            /^https:\/\/[a-zA-Z0-9.-]+\.googlevideo\.com\/videoplayback\?/.test(f.url) &&
            (f.mimeType?.startsWith('audio/mp4') || f.mimeType?.startsWith('audio/webm') ||
             ((f.mimeType?.startsWith('video/mp4') || f.mimeType?.startsWith('video/webm')) && f.height<=720 && (f.fps||30)<=30))
        ).map(({url, mimeType, height, fps, audioTrack}) =>
            ({url, mimeType, height, fps, audioTrack:{audioIsDefault:!!audioTrack?.audioIsDefault}}));
    }
    function collect(name) {
        const seen = new Set(), audio = [], video = [];
        for (const set of streams) {
            for (const f of formats(set?.[name])) {
                if (seen.has(f.url)) continue;
                seen.add(f.url);
                (f.mimeType.startsWith('audio/') ? audio : video).push(f);
            }
        }
        // Keep room for sound even when the video has many representations.
        audio.sort((a,b) => Number(b.audioTrack.audioIsDefault)-Number(a.audioTrack.audioIsDefault));
        video.sort((a,b) => Math.abs(a.height-360) - Math.abs(b.height-360));
        return [...video.slice(0,16), ...audio.slice(0,8)];
    }
    const time = p.getCurrentTime?.() ?? v?.currentTime;
    const direct = v?.currentSrc;
    const formatsNow = collect('formats');
    if (streams.length && typeof direct==='string' && direct.length<16384 &&
        /^https:\/\/[a-zA-Z0-9.-]+\.googlevideo\.com\/videoplayback\?/.test(direct) &&
        v.videoHeight>0 && v.videoHeight<=720 && !formatsNow.some(f=>f.url===direct)) {
        const u=new URL(direct);
        if(u.searchParams.get('mime')==='video/mp4' && !u.searchParams.has('range')) {
            formatsNow.unshift({url:direct,mimeType:'video/mp4; codecs="avc1, mp4a"',height:v.videoHeight});
        }
    }
    return {
        videoDetails:{videoId:id, title:String(d.title||'YouTube').slice(0,160),
            isPrivate:!!d.isPrivate, isLive:!!d.isLive, isUnlisted:!!(d.isUnlisted || candidates[0]?.microformat?.playerMicroformatRenderer?.isUnlisted)},
        playabilityStatus:{status,playableInEmbed:candidates[0]?.playabilityStatus?.playableInEmbed},
        time:Number.isFinite(time) ? time : null,
        paused:!!(v?.paused && v?.readyState > 1 && !v?.ended),
        volume: v ? (v.muted ? 0 : Math.round(v.volume*100)) : null,
        streamingData:{formats:formatsNow,adaptiveFormats:collect('adaptiveFormats'),
            hlsManifestUrl:streams.find(t=>t?.hlsManifestUrl)?.hlsManifestUrl,
            dashManifestUrl:streams.find(t=>t?.dashManifestUrl)?.dashManifestUrl}
    };
})()"#;

pub struct Capture {
    rx: Receiver<String>,
    since: Instant,
}
impl Capture {
    pub fn poll(&self) -> Option<String> {
        match self.rx.try_recv() {
            Ok(data) => Some(data),
            Err(mpsc::TryRecvError::Empty) if self.since.elapsed() < Duration::from_secs(2) => None,
            _ => Some(String::new()),
        }
    }
}

pub struct Closing {
    subscription: Option<(ICoreWebView2Environment5, i64)>,
    notification: Receiver<()>,
    handles: Vec<monitor::Owned>,
    notified: bool,
    started: Instant,
}
impl Closing {
    pub fn done(&mut self) -> bool {
        self.notified |= self.notification.try_recv().is_ok();
        let exited = !self.handles.is_empty()
            && self
                .handles
                .iter()
                .all(|h| unsafe { WaitForSingleObject(h.0, 0) == WAIT_OBJECT_0 });
        // On current runtimes the event covers the whole process collection,
        // including sub-processes created after the last snapshot.
        if self.subscription.is_some() {
            self.notified && (self.handles.is_empty() || exited)
        } else {
            exited
        }
    }
    pub fn timed_out(&self) -> bool {
        self.started.elapsed() >= Duration::from_secs(15)
    }
}
impl Drop for Closing {
    fn drop(&mut self) {
        if let Some((env, token)) = self.subscription.take() {
            unsafe {
                let _ = env.remove_BrowserProcessExited(token);
            }
        }
    }
}

impl Player {
    pub fn capture(&self) -> Option<Capture> {
        engine::clip(&self.source()?)?;
        let (tx, rx) = mpsc::channel();
        unsafe {
            self.web
                .ExecuteScript(
                    &HSTRING::from(SNAPSHOT),
                    &ExecuteScriptCompletedHandler::create(Box::new(move |result, value| {
                        if result.is_ok() && value.len() <= 512 * 1024 {
                            let _ = tx.send(value);
                        }
                        Ok(())
                    })),
                )
                .ok()?;
        }
        Some(Capture {
            rx,
            since: Instant::now(),
        })
    }
    pub fn process_handles(&self) -> Vec<monitor::Owned> {
        let mut handles = vec![];
        unsafe {
            let mut browser = 0;
            let _ = self.web.BrowserProcessId(&mut browser);
            let mut ids = vec![browser];
            if let Ok(infos) = self
                .env
                .cast::<ICoreWebView2Environment8>()
                .and_then(|v| v.GetProcessInfos())
            {
                let mut n = 0;
                let _ = infos.Count(&mut n);
                for i in 0..n {
                    let mut id = 0;
                    if infos
                        .GetValueAtIndex(i)
                        .and_then(|v| v.ProcessId(&mut id))
                        .is_ok()
                        && id > 0
                        && id as u32 != browser
                    {
                        ids.push(id as u32);
                    }
                }
            }
            for pid in ids.into_iter().filter(|id| *id != 0) {
                let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
                if !h.is_null() {
                    handles.push(monitor::Owned(h));
                }
            }
        }
        handles
    }
    pub fn close(self) -> Closing {
        let handles = self.process_handles();
        let (tx, notification) = mpsc::channel();
        let subscription = unsafe {
            self.env
                .cast::<ICoreWebView2Environment5>()
                .ok()
                .and_then(|env| {
                    let mut token = 0;
                    env.add_BrowserProcessExited(
                        &BrowserProcessExitedEventHandler::create(Box::new(move |_, _| {
                            let _ = tx.send(());
                            Ok(())
                        })),
                        &mut token,
                    )
                    .ok()?;
                    Some((env, token))
                })
        };
        // Drop closes the controller and releases all web references now.
        // The last environment reference is retired before playback starts.
        drop(self);
        Closing {
            subscription,
            notification,
            handles,
            notified: false,
            started: Instant::now(),
        }
    }
}
