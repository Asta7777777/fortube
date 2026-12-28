//! Public search and watch pages only. We never request account information,
//! handle cookies or compute signatures. A media URL must be supplied as-is.
use crate::engine::{clip, Clip};
use serde_json::Value;
pub type Outcome<T> = Result<T, &'static str>;
#[derive(Clone, Debug)]
pub struct Item {
    pub clip: Clip,
    pub title: String,
    pub by: String,
    pub length: String,
}
pub struct Source {
    pub video: String,
    pub audio: Option<String>,
    pub item: Item,
}
pub enum Input {
    Search(String),
    Watch(Clip),
    File(std::path::PathBuf),
    Https(String),
}
const DENIED: &str = "YouTube запросил вход или проверку. Этот ролик сейчас недоступен.";
const UNAVAILABLE: &str = "YouTube не выдал прямой поток MP4 для этого видео.";
const INVALID: &str = "Проверь ссылку YouTube или введи поисковый запрос.";
pub fn input(s: &str) -> Outcome<Input> {
    let s = s.trim();
    if s.is_empty() || s.len() > 2048 {
        return Err(INVALID);
    }
    let raw = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
        .unwrap_or(s);
    if let Some(c) = clip(&format!("https://{raw}")) {
        return Ok(Input::Watch(c));
    }
    if direct(s) {
        return Ok(Input::Https(s.to_owned()));
    }
    if s.contains("://")
        || s.contains("youtube.com/")
        || s.contains("youtu.be/")
        || s.starts_with("javascript:")
        || s.starts_with("file:")
    {
        return Err(INVALID);
    }
    Ok(Input::Search(s.to_string()))
}
fn query(s: &str) -> String {
    use std::fmt::Write;
    let mut q = String::from("/results?search_query=");
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            q.push(b as char)
        } else {
            let _ = write!(q, "%{b:02X}");
        }
    }
    q
}
fn field(v: &Value) -> String {
    let s = v["simpleText"]
        .as_str()
        .or_else(|| v["runs"][0]["text"].as_str())
        .or_else(|| v.as_str())
        .unwrap_or("");
    s.chars().filter(|c| !c.is_control()).take(200).collect()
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
fn results(doc: &str) -> Outcome<Vec<Item>> {
    let mut found = Vec::new();
    for tail in doc.split("\"videoRenderer\"").skip(1).take(100) {
        let Some(v) = tail.trim_start().strip_prefix(':').and_then(object) else {
            continue;
        };
        let Some(id) = v["videoId"].as_str() else {
            continue;
        };
        let Some(c) = clip(&format!("https://youtu.be/{id}")) else {
            continue;
        };
        if c.id != id || found.iter().any(|r: &Item| r.clip.id == c.id) {
            continue;
        }
        let title = field(&v["title"]);
        if title.is_empty() {
            continue;
        }
        found.push(Item {
            clip: c,
            title,
            by: field(&v["ownerText"]),
            length: field(&v["lengthText"]),
        });
        if found.len() >= 24 {
            break;
        }
    }
    if found.is_empty() {
        Err("Поиск не вернул видео. Попробуй вставить прямую ссылку YouTube.")
    } else {
        Ok(found)
    }
}
fn direct(s: &str) -> bool {
    let Some((host, rest)) = s.strip_prefix("https://").and_then(|s| s.split_once('/')) else {
        return false;
    };
    if !host.contains('.')
        || !host
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-'))
    {
        return false;
    }
    let path = rest.split('?').next().unwrap_or_default();
    s.bytes()
        .all(|c| c.is_ascii_graphic() && c != b'\\' && c != b'#')
        && path.to_ascii_lowercase().ends_with(".mp4")
}
fn media_url(s: &str) -> bool {
    let Some((host, path)) = s.strip_prefix("https://").and_then(|s| s.split_once('/')) else {
        return false;
    };
    host.ends_with(".googlevideo.com")
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
        && path.starts_with("videoplayback?")
        && s.len() < 16384
        && s.bytes().all(|b| b.is_ascii_graphic() && b != b'\\')
}
fn watch(doc: &str, c: Clip, max_height: u64) -> Outcome<Source> {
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
    match v["playabilityStatus"]["status"].as_str() {
        Some("OK") => {}
        Some("LOGIN_REQUIRED" | "AGE_CHECK_REQUIRED" | "CONTENT_CHECK_REQUIRED") => {
            return Err(DENIED)
        }
        _ => return Err("Ролик недоступен для открытого просмотра."),
    }
    let details = &v["videoDetails"];
    if details["videoId"].as_str() != Some(&c.id) {
        return Err(UNAVAILABLE);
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
    let (h, url, other) = match (combined, video, audio) {
        (base, Some((h, url)), Some(a)) if base.is_none_or(|(height, _)| h > height) => {
            (h, url, Some(a.to_owned()))
        }
        (Some((h, url)), _, _) => (h, url, None),
        _ => return Err(UNAVAILABLE),
    };
    Ok(Source {
        video: url.into(),
        audio: other,
        item: Item {
            clip: c,
            title: field(&details["title"]),
            by: field(&details["author"]),
            length: format!("{h}p"),
        },
    })
}
#[cfg(windows)]
pub fn search(s: &str) -> Outcome<Vec<Item>> {
    results(&fetch(&query(s))?)
}
#[cfg(windows)]
pub fn open(c: Clip, max_height: u64) -> Outcome<Source> {
    let page = fetch(&format!("/watch?v={}", c.id))?;
    watch(&page, c, max_height)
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
        let src = watch(&page("OK", URL), c(), 720).unwrap();
        assert_eq!(src.video, URL);
        assert!(src.audio.is_none());
        assert_eq!(src.item.clip.start, 31);
        assert!(watch(&page("OK", URL), c(), 240).is_err());
    }
    #[test]
    fn refuses_restricted_and_foreign() {
        assert_eq!(
            watch(&page("LOGIN_REQUIRED", URL), c(), 720).err(),
            Some(DENIED)
        );
        assert!(watch(
            &page("OK", URL).replace("\"url\"", "\"signatureCipher\""),
            c(),
            720
        )
        .is_err());
        for url in [
            "https://googlevideo.com.evil.example/video",
            "https://example.org@a.googlevideo.com/videoplayback?t=2",
            "file:///tmp/x",
        ] {
            assert!(watch(&page("OK", url), c(), 720).is_err())
        }
        assert!(input("https://youtube.com.evil.example").is_err());
        assert!(matches!(input("youtu.be/01a_bcDdE-2"), Ok(Input::Watch(_))));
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
        let eco = watch(&page, c(), 360).unwrap();
        assert!(eco.video.ends_with("&combined") && eco.audio.is_none());
        let balanced = watch(&page, c(), 720).unwrap();
        assert!(balanced.video.ends_with("&video"));
        assert!(balanced.audio.unwrap().ends_with("&audio"));
        let missing = watch(&page.replace("audio/mp4", "audio/webm"), c(), 720).unwrap();
        assert!(missing.video.ends_with("&combined"));
    }
    #[test]
    fn direct_video_input() {
        let url = "https://media.example/clock.mp4?sample=1";
        assert!(matches!(input(url),Ok(Input::Https(value)) if value==url));
        for s in [
            "https://a.com@b.com/a.mp4",
            "http://example.org/a.mp4",
            "file:///test.mp4",
            "https://example.org/a.mp4.exe",
        ] {
            assert!(input(s).is_err());
        }
    }
    #[test]
    fn public_search() {
        assert!(query("т &").ends_with("%D1%82%20%26"));
        let page = r#"[{"videoRenderer":{"videoId":"01a_bcDdE-2","title":{"runs":[{"text":"Example"}]}}}]"#;
        let items = results(&page.repeat(2)).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Example")
    }
}

#[cfg(all(test, windows))]
#[test]
fn public_playback_probe() {
    if std::env::var_os("FORTUBE_PROBE").is_none() {
        return;
    }
    let id = clip("https://youtu.be/jNQXAC9IVRw").unwrap();
    match search("Me at the zoo") {
        Ok(items) => println!("YT_SEARCH public_results={}", items.len()),
        Err(e) => println!("YT_SEARCH unavailable={e}"),
    }
    use crate::player::{self, Event};
    use std::time::{Duration, Instant};
    let p = player::start(std::ptr::null_mut(), Input::Watch(id), 720, 80);
    let at = Instant::now();
    let mut rendered = 0;
    let mut peak = 0;
    while at.elapsed() < Duration::from_secs(40) {
        while let Ok(message) = p.rx.try_recv() {
            match message {
                Event::Failed(reason) => {
                    println!("YT_SOURCE unavailable={reason}");
                    return;
                }
                Event::Open { width, height, .. } => println!("YT_OPEN {width}x{height}"),
                Event::End { .. } => return,
                _ => {}
            }
        }
        if let Some(frame) = p.take() {
            rendered += 1;
            peak = peak.max(crate::monitor::my_ram());
            if frame.ms >= 6000 {
                println!(
                    "YT_DECODE test_host frames={rendered} through_ms={} peak={peak}",
                    frame.ms
                );
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(12));
    }
    println!("YT_SOURCE timed out");
}
