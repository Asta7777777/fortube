//! Seekable, read-only media source. WinHTTP fetches one bounded range at
//! a time instead of delegating the URL and read-ahead policy to the browser.
use crate::monitor::wide;
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
use windows::{
    core::{implement, w, Interface, Ref, Result, HRESULT},
    Win32::{Foundation::*, Media::MediaFoundation::*, System::Com::*},
};
use windows_sys::Win32::Networking::WinHttp::*;

const BLOCK: usize = 512 * 1024;
struct Handle(*mut c_void);
// Access to all WinHTTP handles is synchronous and serialized by the stream mutex.
unsafe impl Send for Handle {}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
impl Handle {
    fn new(h: *mut c_void) -> Option<Self> {
        if h.is_null() {
            None
        } else {
            Some(Self(h))
        }
    }
    fn header(&self, name: u32) -> Option<String> {
        let mut buf = [0u16; 128];
        let mut len = 256;
        if unsafe {
            WinHttpQueryHeaders(
                self.0,
                name,
                null(),
                buf.as_mut_ptr().cast(),
                &mut len,
                null_mut(),
            )
        } == 0
        {
            return None;
        }
        String::from_utf16(&buf[..len as usize / 2]).ok()
    }
}
struct Cache {
    conn: Handle,
    _session: Handle,
    path: Vec<u16>,
    cancel: Arc<AtomicBool>,
    offset: u64,
    len: u64,
    data: Vec<u8>,
}
impl Cache {
    fn open(url: &str, cancel: Arc<AtomicBool>) -> Option<Self> {
        let (host, path) = url.strip_prefix("https://")?.split_once('/')?;
        let permitted = crate::youtube::media_url(url);
        #[cfg(test)]
        let permitted = permitted
            || (host == "raw.githubusercontent.com"
                && path.starts_with("Asta7777777/fortube/")
                && (path.ends_with("/tests/clock.mp4") || path.ends_with("/tests/eco.mp4")));
        if !permitted || cancel.load(Ordering::Acquire) {
            return None;
        }
        unsafe {
            let session = Handle::new(WinHttpOpen(
                w!("ForTube/3.3").0,
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                null(),
                null(),
                0,
            ))?;
            if WinHttpSetTimeouts(session.0, 3000, 3500, 3500, 5000) == 0 {
                return None;
            }
            let conn = Handle::new(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
            let mut cache = Self {
                conn,
                _session: session,
                path: wide(&format!("/{path}")),
                cancel,
                offset: 0,
                len: 0,
                data: Vec::new(),
            };
            cache.fill(0)?;
            Some(cache)
        }
    }
    fn fill(&mut self, at: u64) -> Option<()> {
        if self.cancel.load(Ordering::Acquire) {
            return None;
        }
        let mut last = at.checked_add(BLOCK as u64 - 1)?;
        if self.len != 0 {
            last = last.min(self.len - 1)
        }
        let headers = wide(&format!(
            "Range: bytes={at}-{last}\r\nAccept-Encoding: identity\r\n"
        ));
        unsafe {
            let req = Handle::new(WinHttpOpenRequest(
                self.conn.0,
                w!("GET").0,
                self.path.as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE | WINHTTP_FLAG_ESCAPE_DISABLE,
            ))?;
            let disable = WINHTTP_DISABLE_REDIRECTS
                | WINHTTP_DISABLE_COOKIES
                | WINHTTP_DISABLE_AUTHENTICATION;
            if WinHttpSetOption(
                req.0,
                WINHTTP_OPTION_DISABLE_FEATURE,
                (&disable as *const u32).cast(),
                4,
            ) == 0
                || WinHttpSendRequest(
                    req.0,
                    headers.as_ptr(),
                    headers.len() as u32 - 1,
                    null(),
                    0,
                    0,
                    0,
                ) == 0
                || WinHttpReceiveResponse(req.0, null_mut()) == 0
            {
                return None;
            }
            let (total, n) = match req.header(WINHTTP_QUERY_STATUS_CODE)?.as_str() {
                "206" => {
                    let h = req.header(WINHTTP_QUERY_CONTENT_RANGE)?;
                    let (span, total) = h.trim().strip_prefix("bytes ")?.split_once('/')?;
                    let (a, b) = span.split_once('-')?;
                    let (a, b, total) = (
                        a.parse::<u64>().ok()?,
                        b.parse::<u64>().ok()?,
                        total.parse::<u64>().ok()?,
                    );
                    if a != at || b < a || b > last || b >= total {
                        return None;
                    }
                    (total, (b - a + 1) as usize)
                }
                "200" if at == 0 => {
                    let n = req
                        .header(WINHTTP_QUERY_CONTENT_LENGTH)?
                        .parse::<u64>()
                        .ok()?;
                    if n == 0 || n > BLOCK as u64 {
                        return None;
                    }
                    (n, n as usize)
                }
                _ => return None,
            };
            if total > i64::MAX as u64 || (self.len != 0 && total != self.len) {
                return None;
            }
            self.data.clear();
            self.data.resize(n, 0);
            let mut i = 0;
            while i < n {
                if self.cancel.load(Ordering::Acquire) {
                    self.data.clear();
                    return None;
                }
                let mut used = 0;
                if WinHttpReadData(
                    req.0,
                    self.data[i..].as_mut_ptr().cast(),
                    (n - i) as u32,
                    &mut used,
                ) == 0
                    || used == 0
                {
                    self.data.clear();
                    return None;
                }
                i += used as usize;
            }
            self.len = total;
            self.offset = at;
            Some(())
        }
    }
    fn copy(&mut self, pos: &mut u64, out: &mut [u8]) -> Option<usize> {
        let mut copied = 0;
        while *pos < self.len && copied < out.len() {
            if self.cancel.load(Ordering::Acquire) {
                return None;
            }
            if *pos < self.offset || *pos - self.offset >= self.data.len() as u64 {
                self.fill(*pos)?
            }
            let from = (*pos - self.offset) as usize;
            let n = (out.len() - copied).min(self.data.len() - from);
            out[copied..copied + n].copy_from_slice(&self.data[from..from + n]);
            copied += n;
            *pos += n as u64;
        }
        Some(copied)
    }
}
#[implement(IStream)]
struct MediaStream {
    cache: Arc<Mutex<Cache>>,
    position: Mutex<u64>,
    len: u64,
}
impl ISequentialStream_Impl for MediaStream_Impl {
    fn Read(&self, buf: *mut c_void, count: u32, read: *mut u32) -> HRESULT {
        unsafe {
            if !read.is_null() {
                *read = 0;
            }
        }
        if count == 0 {
            return S_OK;
        }
        if buf.is_null() {
            return E_POINTER;
        }
        let Ok(mut pos) = self.position.lock() else {
            return STG_E_READFAULT;
        };
        let Ok(mut cache) = self.cache.lock() else {
            return STG_E_READFAULT;
        };
        let out = unsafe { std::slice::from_raw_parts_mut(buf.cast::<u8>(), count as usize) };
        match cache.copy(&mut pos, out) {
            Some(n) => {
                unsafe {
                    if !read.is_null() {
                        *read = n as u32;
                    }
                }
                if n == out.len() {
                    S_OK
                } else {
                    S_FALSE
                }
            }
            None => STG_E_READFAULT,
        }
    }
    fn Write(&self, _: *const c_void, _: u32, _: *mut u32) -> HRESULT {
        STG_E_ACCESSDENIED
    }
}
impl IStream_Impl for MediaStream_Impl {
    fn Seek(&self, offset: i64, origin: STREAM_SEEK, new: *mut u64) -> Result<()> {
        let mut pos = self.position.lock().map_err(|_| STG_E_READFAULT)?;
        let base = match origin {
            STREAM_SEEK_SET => 0,
            STREAM_SEEK_CUR => *pos,
            STREAM_SEEK_END => self.len,
            _ => return Err(E_INVALIDARG.into()),
        };
        *pos = base.checked_add_signed(offset).ok_or(E_INVALIDARG)?;
        if !new.is_null() {
            unsafe { *new = *pos }
        }
        Ok(())
    }
    fn Stat(&self, out: *mut STATSTG, _: &STATFLAG) -> Result<()> {
        if out.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe {
            *out = STATSTG {
                cbSize: self.len,
                r#type: STGTY_STREAM.0 as u32,
                ..Default::default()
            };
        }
        Ok(())
    }
    fn Clone(&self) -> Result<IStream> {
        let position = Mutex::new(*self.position.lock().map_err(|_| STG_E_READFAULT)?);
        Ok(MediaStream {
            cache: self.cache.clone(),
            position,
            len: self.len,
        }
        .into())
    }
    fn SetSize(&self, _: u64) -> Result<()> {
        Err(STG_E_ACCESSDENIED.into())
    }
    fn CopyTo(&self, _: Ref<IStream>, _: u64, _: *mut u64, _: *mut u64) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn Commit(&self, _: &STGC) -> Result<()> {
        Ok(())
    }
    fn Revert(&self) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn LockRegion(&self, _: u64, _: u64, _: &LOCKTYPE) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn UnlockRegion(&self, _: u64, _: u64, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}

pub fn reader(
    url: &str,
    cancel: Arc<AtomicBool>,
    audio: bool,
    attrs: &IMFAttributes,
) -> Result<IMFSourceReader> {
    let cache = Cache::open(url, cancel).ok_or(STG_E_READFAULT)?;
    // WebM starts with an EBML header. Keep the signed URL untouched and
    // use the first range we already own for Windows format selection.
    let webm = cache.data.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]);
    let len = cache.len;
    let stream: IStream = MediaStream {
        cache: Arc::new(Mutex::new(cache)),
        position: Mutex::new(0),
        len,
    }
    .into();
    unsafe {
        let bytes = MFCreateMFByteStreamOnStream(&stream)?;
        if let Ok(meta) = bytes.cast::<IMFAttributes>() {
            let _ = meta.SetString(
                &MF_BYTESTREAM_CONTENT_TYPE,
                if webm {
                    if audio {
                        w!("audio/webm")
                    } else {
                        w!("video/webm")
                    }
                } else if audio {
                    w!("audio/mp4")
                } else {
                    w!("video/mp4")
                },
            );
            let _ = meta.SetString(
                &MF_BYTESTREAM_ORIGIN_NAME,
                if webm {
                    if audio {
                        w!("audio.webm")
                    } else {
                        w!("video.webm")
                    }
                } else if audio {
                    w!("audio.m4a")
                } else {
                    w!("video.mp4")
                },
            );
        }
        let reader = MFCreateSourceReaderFromByteStream(&bytes, attrs)?;
        #[cfg(test)]
        println!("READER rust_http=ok size={len} cap={BLOCK}");
        Ok(reader)
    }
}
