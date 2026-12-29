//! Hand off one existing video, never a browser session. Only unchanged,
//! directly supplied MP4 URLs are accepted. No signature or DRM handling.
use crate::engine::Clip;
use serde_json::Value;
pub type Outcome<T> = Result<T, &'static str>;

pub struct Source {
    pub video: String,
    pub audio: Option<String>,
    pub title: String,
}
pub struct Playback {
    pub clip: Clip,
    pub paused: bool,
    pub volume: u8,
    pub source: Option<Source>,
}
const DENIED: &str = "Для этого видео нужен обычный YouTube.";
const UNAVAILABLE: &str = "YouTube не предоставил совместимый MP4-поток.";
pub const MAX_HEIGHT: u64 = 720;

// A page may navigate during ExecuteScript. Never start a different video or
// apply a stale timestamp to the requested ID.
pub fn transfer(mut clip: Clip, response: &str, volume: u8) -> Outcome<Playback> {
    let mut paused = false;
    let mut volume = volume;
    let mut source = None;
    if response.len() <= 512 * 1024 {
        if let Ok(v) = serde_json::from_str::<Value>(response) {
            if let Some(id) = v["videoDetails"]["videoId"].as_str() {
                if id != clip.id {
                    return Err("Ролик сменился. Открой его в YouTube ещё раз.");
                }
                if let Some(t) = v["time"].as_f64().filter(|t| (0.0..86400.0).contains(t)) {
                    clip.start = t as u32;
                }
                paused = v["paused"].as_bool().unwrap_or(false);
                if let Some(level) = v["volume"].as_u64().filter(|n| *n <= 100) {
                    volume = level as u8;
                }
                match supplied(&v, &clip, MAX_HEIGHT) {
                    Ok(found) => source = Some(found),
                    Err(UNAVAILABLE) => {}
                    Err(e) => return Err(e),
                }
            }
        }
    }
    Ok(Playback {
        clip,
        source,
        paused,
        volume,
    })
}
fn object(s: &str) -> Option<Value> {
    let data = s.trim_start();
    if !data.starts_with('{') {
        return None;
    }
    serde_json::Deserializer::from_str(data)
        .into_iter::<Value>()
        .next()?
        .ok()
}
fn media_url(s: &str) -> bool {
    let Some((host, path)) = s.strip_prefix("https://").and_then(|s| s.split_once('/')) else {
        return false;
    };
    host.ends_with(".googlevideo.com")
        && host.split('.').all(|label| !label.is_empty())
        && !s.contains('#')
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
        && path.starts_with("videoplayback?")
        && s.len() < 16384
        && s.bytes().all(|b| b.is_ascii_graphic() && b != b'\\')
}
fn watch(doc: &str, c: &Clip, max_height: u64) -> Outcome<Source> {
    let marker = "ytInitialPlayerResponse";
    let v = doc
        .split(marker)
        .skip(1)
        .take(8)
        .find_map(|tail| {
            let rest = tail
                .trim_start()
                .strip_prefix('=')
                .or_else(|| tail.strip_prefix("\"] ="))?;
            object(rest)
        })
        .ok_or("YouTube не открыл видео. Возможно, требуется вход или согласие.")?;
    supplied(&v, c, max_height)
}
fn supplied(v: &Value, c: &Clip, max_height: u64) -> Outcome<Source> {
    match v["playabilityStatus"]["status"].as_str() {
        Some("OK") => {}
        None => return Err(UNAVAILABLE),
        _ => return Err(DENIED),
    }
    let details = &v["videoDetails"];
    if details["videoId"].as_str() != Some(&c.id)
        || details["isPrivate"] == true
        || details["isLive"] == true
    {
        return Err(DENIED);
    }
    let mut combined = None;
    let mut video = None;
    let mut audio = None;
    let data = &v["streamingData"];
    for kind in ["formats", "adaptiveFormats"] {
        for f in data[kind].as_array().into_iter().flatten() {
            if f.get("drmFamilies").is_some()
                || f.get("drmTrackType").is_some()
                || f.get("signatureCipher").is_some()
                || f.get("cipher").is_some()
            {
                continue;
            }
            let Some(url) = f["url"].as_str().filter(|u| media_url(u)) else {
                continue;
            };
            let mime = f["mimeType"].as_str().unwrap_or("");
            if mime.starts_with("audio/mp4") && mime.contains("mp4a") {
                audio.get_or_insert(url);
                continue;
            }
            if !mime.starts_with("video/mp4") || !mime.contains("avc1") {
                continue;
            }
            let Some(h) = f["height"].as_u64().filter(|&v| v > 0 && v <= max_height) else {
                continue;
            };
            if f["fps"].as_u64().unwrap_or(30) > 30 {
                continue;
            }
            let best = if kind == "formats" && mime.contains("mp4a") {
                &mut combined
            } else {
                &mut video
            };
            if best.is_none_or(|(old, _)| h > old) {
                *best = Some((h, url))
            }
        }
    }
    let (_, url, other) = match (combined, video, audio) {
        (base, Some((h, url)), Some(a)) if base.is_none_or(|(height, _)| h > height) => {
            (h, url, Some(a.to_owned()))
        }
        (Some((h, url)), _, _) => (h, url, None),
        _ => return Err(UNAVAILABLE),
    };
    Ok(Source {
        video: url.into(),
        audio: other,
        title: details["title"]
            .as_str()
            .unwrap_or("YouTube")
            .chars()
            .filter(|c| !c.is_control())
            .take(160)
            .collect(),
    })
}
#[cfg(windows)]
pub fn open(c: &Clip) -> Outcome<Source> {
    let page = fetch(&format!("/watch?v={}", c.id))?;
    watch(&page, c, MAX_HEIGHT)
}
#[cfg(windows)]
fn fetch(path: &str) -> Outcome<String> {
    use crate::monitor::wide;
    use std::ptr::{null, null_mut};
    use windows_sys::{w, Win32::Networking::WinHttp::*};
    struct H(*mut std::ffi::c_void);
    impl Drop for H {
        fn drop(&mut self) {
            unsafe {
                if !self.0.is_null() {
                    WinHttpCloseHandle(self.0);
                }
            }
        }
    }
    const NETWORK: &str = "Не удалось подключиться к YouTube. Проверь интернет.";
    const LIMIT: usize = 6 * 1024 * 1024;
    unsafe {
        let sess = H(WinHttpOpen(
            w!("ForTube/3.0 (Windows)"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ));
        if sess.0.is_null() || WinHttpSetTimeouts(sess.0, 6000, 6000, 8000, 10000) == 0 {
            return Err(NETWORK);
        }
        let conn = H(WinHttpConnect(sess.0, w!("www.youtube.com"), 443, 0));
        if conn.0.is_null() {
            return Err(NETWORK);
        }
        let req = H(WinHttpOpenRequest(
            conn.0,
            w!("GET"),
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ));
        let never = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
        if req.0.is_null()
            || WinHttpSetOption(
                req.0,
                WINHTTP_OPTION_REDIRECT_POLICY,
                (&never as *const u32).cast(),
                4,
            ) == 0
            || WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(req.0, null_mut()) == 0
        {
            return Err(NETWORK);
        }
        let mut status = 0u32;
        let mut size = 4;
        if WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut size,
            null_mut(),
        ) == 0
        {
            return Err(NETWORK);
        }
        if status != 200 {
            return Err(DENIED);
        }
        let mut out = Vec::new();
        let mut buf = [0u8; 32768];
        loop {
            let mut used = 0;
            if WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut used) == 0 {
                return Err(NETWORK);
            }
            if used == 0 {
                break;
            }
            if out.len() + used as usize > LIMIT {
                return Err("Слишком большой ответ YouTube.");
            }
            out.extend_from_slice(&buf[..used as usize]);
        }
        String::from_utf8(out).map_err(|_| NETWORK)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::clip;
    const URL: &str = "https://r1.example.googlevideo.com/videoplayback?expire=1&x=abc";
    fn c() -> Clip {
        clip("https://youtu.be/01a_bcDdE-2?t=31").unwrap()
    }
    fn page(status: &str, url: &str) -> String {
        let d = serde_json::json!({"playabilityStatus":{"status":status},"videoDetails":{"videoId":c().id,"title":"Test"},"streamingData":{"formats":[{"height":360,"url":url,"mimeType":"video/mp4; codecs=\"avc1, mp4a\""}]}});
        format!("<script>var ytInitialPlayerResponse = {d};</script>")
    }
    #[test]
    fn direct_unchanged() {
        let src = watch(&page("OK", URL), &c(), 720).unwrap();
        assert_eq!(src.video, URL);
        assert!(src.audio.is_none());

        assert!(watch(&page("OK", URL), &c(), 240).is_err());
    }
    #[test]
    fn refuses_restricted_and_foreign() {
        assert_eq!(
            watch(&page("LOGIN_REQUIRED", URL), &c(), 720).err(),
            Some(DENIED)
        );
        assert!(watch(
            &page("OK", URL).replace("\"url\"", "\"signatureCipher\""),
            &c(),
            720
        )
        .is_err());
        for url in [
            "https://googlevideo.com.evil.example/video",
            "https://example.org@a.googlevideo.com/videoplayback?t=2",
            "file:///tmp/x",
        ] {
            assert!(watch(&page("OK", url), &c(), 720).is_err())
        }
    }
    #[test]
    fn quality_limit_always_keeps_audio() {
        let v = serde_json::json!({
            "playabilityStatus":{"status":"OK"},
            "videoDetails":{"videoId":c().id,"title":"Test"},
            "streamingData":{
                "formats":[{"height":360,"url":format!("{URL}&combined"),"mimeType":"video/mp4; codecs=\"avc1, mp4a\""}],
                "adaptiveFormats":[
                    {"height":1080,"url":format!("{URL}&big"),"mimeType":"video/mp4; codecs=\"avc1\""},
                    {"height":720,"url":format!("{URL}&video"),"mimeType":"video/mp4; codecs=\"avc1\""},
                    {"url":format!("{URL}&audio"),"mimeType":"audio/mp4; codecs=\"mp4a\""}
                ]
            }
        });
        let page = format!("var ytInitialPlayerResponse = {v};");
        let eco = watch(&page, &c(), 360).unwrap();
        assert!(eco.video.ends_with("&combined") && eco.audio.is_none());
        let balanced = watch(&page, &c(), 720).unwrap();
        assert!(balanced.video.ends_with("&video"));
        assert!(balanced.audio.unwrap().ends_with("&audio"));
        let missing = watch(&page.replace("audio/mp4", "audio/webm"), &c(), 720).unwrap();
        assert!(missing.video.ends_with("&combined"));
    }
    #[test]
    fn only_the_current_video_is_accepted() {
        let mut v = serde_json::json!({"time":94.98,"paused":true,"volume":0,"videoDetails":{"videoId":c().id},"playabilityStatus":{"status":"OK"}});
        let p = transfer(c(), &v.to_string(), 80).unwrap();
        assert_eq!(p.clip.start, 94);
        assert!(p.paused && p.volume == 0 && p.source.is_none());
        v["videoDetails"]["videoId"] = "abcdefghijk".into();
        assert!(transfer(c(), &v.to_string(), 80).is_err());
        assert_eq!(transfer(c(), "null", 80).unwrap().clip.start, 31);
    }
    #[test]
    fn handoff_preserves_ready_urls_without_modifying_them() {
        let j = page("OK", URL);
        let doc = j
            .split_once(" = ")
            .unwrap()
            .1
            .split_once(";</script>")
            .unwrap()
            .0;
        assert_eq!(transfer(c(), doc, 80).unwrap().source.unwrap().video, URL);
        assert!(transfer(c(), &doc.replace("OK", "LOGIN_REQUIRED"), 80).is_err());
        assert!(transfer(c(), &doc.replace("url", "signatureCipher"), 80)
            .unwrap()
            .source
            .is_none());
    }
}
