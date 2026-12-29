//! Only direct URLs from the currently playing document are candidates.
//! Keep the official player when the page doesn't supply a usable stream.
use crate::{engine::Clip, lang::Text as T};
use serde_json::Value;
pub type Outcome<A> = Result<A, T>;
pub struct Source {
    pub video: String,
    pub audio: Option<String>,
}
pub struct Playback {
    pub clip: Clip,
    pub position: u64,
    pub paused: bool,
    pub volume: u8,
    pub title: String,
    pub sources: Vec<Source>,
}

pub fn media_url(s: &str) -> bool {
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

// Prefer 360p for a small playback surface. Reserve a retry for an independent
// combined MP4, so a failed adaptive audio request cannot take it down too.
fn candidates(data: &Value) -> Vec<Source> {
    let mut tracks = Vec::new();
    let mut audio = None;
    for kind in ["formats", "adaptiveFormats"] {
        for f in data[kind].as_array().into_iter().flatten().take(32) {
            if ["drmFamilies", "drmTrackType", "signatureCipher", "cipher"]
                .iter()
                .any(|k| f.get(*k).is_some())
            {
                continue;
            }
            let Some(url) = f["url"].as_str().filter(|u| media_url(u)) else {
                continue;
            };
            let mime = f["mimeType"].as_str().unwrap_or("");
            if mime.starts_with("audio/mp4") && mime.contains("mp4a") {
                if audio.is_none() || f["audioTrack"]["audioIsDefault"] == true {
                    audio = Some(url);
                }
                continue;
            }
            if !mime.starts_with("video/mp4")
                || !["avc1", "vp09", "av01"].iter().any(|c| mime.contains(c))
            {
                continue;
            }
            let Some(h) = f["height"].as_u64().filter(|v| (1..=720).contains(v)) else {
                continue;
            };
            if f["fps"].as_u64().unwrap_or(30) > 30 {
                continue;
            }
            tracks.push((h, mime.contains("mp4a"), mime.contains("avc1"), url));
        }
    }
    tracks.retain(|(_, muxed, _, _)| *muxed || audio.is_some());
    tracks.sort_by_key(|(h, muxed, h264, _)| (h.abs_diff(360), !*muxed, !*h264));
    if tracks.first().is_some_and(|t| !t.1) {
        if let Some(i) = tracks.iter().position(|t| t.1) {
            tracks.swap(1, i);
        }
    }
    let mut sources: Vec<Source> = vec![];
    for (_, muxed, _, url) in tracks {
        if sources.iter().any(|s| s.video == url) {
            continue;
        }
        sources.push(Source {
            video: url.into(),
            audio: if muxed { None } else { audio.map(String::from) },
        });
        if sources.len() == 3 {
            break;
        }
    }
    sources
}

pub fn snapshot(mut clip: Clip, response: &str, volume: u8) -> Outcome<Playback> {
    if response.len() > 512 * 1024 {
        return Err(T::ResponseLimit);
    }
    let v: Value = serde_json::from_str(response).map_err(|_| T::NoStream)?;
    let details = &v["videoDetails"];
    if details["videoId"].as_str() != Some(&clip.id) {
        return Err(T::VideoChanged);
    }
    if v["playabilityStatus"]["status"] != "OK"
        || details["isPrivate"] == true
        || details["isLive"] == true
    {
        return Err(T::Denied);
    }
    let sources = candidates(&v["streamingData"]);

    let position = v["time"]
        .as_f64()
        .filter(|t| (0.0..86400.0).contains(t))
        .map(|s| (s * 1000.0) as u64)
        .unwrap_or(u64::from(clip.start) * 1000);
    clip.start = (position / 1000) as u32;
    Ok(Playback {
        clip,
        position,
        sources,
        title: details["title"]
            .as_str()
            .unwrap_or("YouTube")
            .chars()
            .filter(|c| !c.is_control())
            .take(160)
            .collect(),
        paused: v["paused"].as_bool().unwrap_or(false),
        volume: v["volume"]
            .as_u64()
            .filter(|n| *n <= 100)
            .map(|n| n as u8)
            .unwrap_or(volume),
    })
}
#[cfg(test)]
fn transfer(clip: Clip, response: &str, volume: u8) -> Outcome<Playback> {
    let s = snapshot(clip, response, volume)?;
    if s.sources.is_empty() {
        Err(T::NoStream)
    } else {
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    const PREFIX: &str = "https://r1.example.googlevideo.com/videoplayback?expire=1&x=";
    fn c() -> Clip {
        crate::engine::clip("https://youtu.be/01a_bcDdE-2?t=31").unwrap()
    }
    fn page() -> Value {
        json!({"videoDetails":{"videoId":c().id,"title":"Test"},"playabilityStatus":{"status":"OK"},
        "streamingData":{"formats":[{"height":360,"url":format!("{PREFIX}combined"),"mimeType":"video/mp4; codecs=\"avc1, mp4a\""}],
        "adaptiveFormats":[{"height":1080,"url":format!("{PREFIX}big"),"mimeType":"video/mp4; codecs=\"avc1\""},
        {"height":720,"url":format!("{PREFIX}video"),"mimeType":"video/mp4; codecs=\"avc1\""},
        {"url":format!("{PREFIX}audio"),"mimeType":"audio/mp4; codecs=\"mp4a\""}]}})
    }
    #[test]
    fn low_memory_prefers_combined_360p_before_adaptive() {
        let mut v = page();
        let data = &mut v["streamingData"];
        let choices = candidates(data);
        assert_eq!(choices.len(), 2);
        assert_eq!(choices[1].video, format!("{PREFIX}video"));
        assert_eq!(
            choices[1].audio.as_ref().unwrap(),
            &format!("{PREFIX}audio")
        );
        assert_eq!(choices[0].video, format!("{PREFIX}combined"));
        assert!(choices[0].audio.is_none());
        data["adaptiveFormats"][2]["mimeType"] = "audio/webm".into();
        assert_eq!(candidates(data).len(), 1);
        assert!(candidates(data)[0].audio.is_none());
    }
    #[test]
    fn fallback_on_missing_mismatched_live_and_restricted_video() {
        for raw in ["null", "{}", "", r#"{"time":100}"#] {
            assert!(transfer(c(), raw, 80).is_err());
        }
        let mut v = page();
        v["videoDetails"]["videoId"] = "abcdefghijk".into();
        assert_eq!(
            transfer(c(), &v.to_string(), 80).err(),
            Some(T::VideoChanged)
        );
        for key in ["isPrivate", "isLive"] {
            let mut v = page();
            v["videoDetails"][key] = true.into();
            assert_eq!(transfer(c(), &v.to_string(), 80).err(), Some(T::Denied));
        }
        let mut v = page();
        v["playabilityStatus"]["status"] = "LOGIN_REQUIRED".into();
        assert_eq!(transfer(c(), &v.to_string(), 80).err(), Some(T::Denied));
    }
    #[test]
    fn rejects_foreign_and_protected_urls() {
        let mut v = page();
        v["streamingData"]["adaptiveFormats"] = Value::Null;
        for key in ["signatureCipher", "cipher", "drmFamilies", "drmTrackType"] {
            let mut bad = v.clone();
            bad["streamingData"]["formats"][0][key] = "x".into();
            assert!(transfer(c(), &bad.to_string(), 80).is_err());
        }
        for u in [
            "https://googlevideo.com.evil.example/video",
            "https://example.org@a.googlevideo.com/videoplayback?t=2",
            "file:///tmp/x",
            "blob:https://www.youtube.com/a",
        ] {
            v["streamingData"]["formats"][0]["url"] = u.into();
            assert!(transfer(c(), &v.to_string(), 80).is_err());
        }
    }
    #[test]
    fn selection_is_bounded_and_deduplicated() {
        let mut v = page();
        let track = &v["streamingData"]["formats"][0];
        let mut many = vec![track.clone(), track.clone()];
        for i in 0..10 {
            let mut t = track.clone();
            t["url"] = format!("{PREFIX}{i}").into();
            many.push(t);
        }
        v["streamingData"]["formats"] = many.into();
        let result = transfer(c(), &v.to_string(), 80).unwrap();
        assert_eq!(result.sources.len(), 3);
        assert_ne!(result.sources[1].video, result.sources[2].video);
    }
    #[test]
    fn captures_subsecond_time_pause_and_mute() {
        let mut v = page();
        v["time"] = 94.375.into();
        v["paused"] = true.into();
        v["volume"] = 0.into();
        let p = transfer(c(), &v.to_string(), 80).unwrap();
        assert_eq!((p.clip.start, p.position, p.volume), (94, 94375, 0));
        assert!(p.paused);
    }
    #[test]
    fn permits_mp4_with_optional_windows_codecs() {
        for codec in ["av01", "vp09"] {
            let page = page().to_string().replace("avc1", codec);
            assert_eq!(transfer(c(), &page, 80).unwrap().sources.len(), 2);
        }
    }
}
