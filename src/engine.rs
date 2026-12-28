//! Browser-independent navigation, memory lifetime and game detection.
use crate::catalog::APPS;
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Clip {
    pub id: String,
    pub start: u32,
}
fn timestamp(s: &str) -> Option<u32> {
    let (mut value, mut part) = (0u32, 0u32);
    for c in s.chars() {
        if let Some(n) = c.to_digit(10) {
            part = part.checked_mul(10)?.checked_add(n)?;
            continue;
        }
        let scale = match c {
            's' => 1,
            'm' => 60,
            'h' => 3600,
            _ => return None,
        };
        value = value.checked_add(part.checked_mul(scale)?)?;
        part = 0;
    }
    value.checked_add(part)
}
fn split(url: &str) -> Option<(&str, &str)> {
    let url = url.strip_prefix("https://")?;
    if url.chars().any(|c| c.is_control() || c == '\\') {
        return None;
    }
    let (host, path) = url.split_once('/').unwrap_or((url, ""));
    Some((host, path))
}
pub fn clip(url: &str) -> Option<Clip> {
    let (host, tail) = split(url)?;
    let tail = tail.split('#').next()?;
    let (path, params) = tail.split_once('?').unwrap_or((tail, ""));
    let param = |name: &str| {
        params
            .split('&')
            .filter_map(|s| s.split_once('='))
            .find(|p| p.0 == name)
            .map(|p| p.1)
    };
    let id = match host {
        "youtu.be" => path.split('/').next()?,
        "www.youtube.com"
        | "youtube.com"
        | "m.youtube.com"
        | "music.youtube.com"
        | "www.youtube-nocookie.com" => match path.split('/').next()? {
            "watch" => param("v")?,
            "shorts" | "embed" | "live" => path.split('/').nth(1)?,
            _ => return None,
        },
        _ => return None,
    };
    if id.len() != 11
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
    {
        return None;
    }
    let start = param("t")
        .or_else(|| param("start"))
        .and_then(timestamp)
        .unwrap_or(0);
    Some(Clip {
        id: id.into(),
        start,
    })
}
pub fn app_for(name: &str) -> Option<usize> {
    APPS.iter()
        .position(|a| a.1.split('|').any(|e| e.eq_ignore_ascii_case(name)))
}
pub fn is_game(name: &str) -> bool {
    [
        "FortniteClient-Win64-Shipping.exe",
        "FortniteClient-Win64-Shipping_EAC_EOS.exe",
        "FortniteClient-Win64-Shipping_BE.exe",
    ]
    .iter()
    .any(|s| name.eq_ignore_ascii_case(s))
}
#[derive(Default)]
pub struct Watch {
    up: u8,
    down: u8,
    sent: bool,
}
impl Watch {
    pub fn tick(&mut self, active: bool) -> bool {
        if active {
            self.down = 0;
            self.up = self.up.saturating_add(1);
            if self.up >= 3 && !self.sent {
                self.sent = true;
                return true;
            }
        } else {
            self.up = 0;
            self.down = self.down.saturating_add(1);
            if self.down >= 6 {
                self.sent = false
            }
        }
        false
    }
}
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub pid: u32,
    pub born: u64,
    pub group: usize,
}
#[derive(Default, Clone)]
pub struct Row {
    pub group: usize,
    pub targets: Vec<Target>,
    pub ram: u64,
    pub cpu: Option<f64>,
    pub gpu: Option<f64>,
    pub selected: bool,
}
#[derive(Default)]
pub struct Snapshot {
    pub rows: Vec<Row>,
    pub total: u64,
    pub free: u64,
}
impl Snapshot {
    pub fn sort(&mut self, by: usize) {
        self.rows.sort_by(|a, b| match by {
            1 => b
                .cpu
                .partial_cmp(&a.cpu)
                .unwrap_or(std::cmp::Ordering::Equal),
            2 => b
                .gpu
                .partial_cmp(&a.gpu)
                .unwrap_or(std::cmp::Ordering::Equal),
            _ => b.ram.cmp(&a.ram),
        });
    }
    pub fn plan(&self) -> Vec<Target> {
        self.rows
            .iter()
            .filter(|r| r.selected)
            .flat_map(|r| r.targets.iter().copied())
            .collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parsing() {
        let id = "01a_bcDdE-2";
        for s in [
            "https://youtu.be/01a_bcDdE-2?t=1m5s",
            "https://www.youtube.com/watch?v=01a_bcDdE-2&start=65",
            "https://m.youtube.com/shorts/01a_bcDdE-2?t=65s",
            "https://youtube.com/live/01a_bcDdE-2?t=65",
        ] {
            let c = clip(s).unwrap();
            assert_eq!(c.id, id);
            assert_eq!(c.start, 65);
        }
        assert!(clip("https://youtube.com@other.example/watch?v=01a_bcDdE-2").is_none());
        assert!(clip("file:///C:/bad").is_none());
    }
    #[test]
    fn protect() {
        let mut set = std::collections::BTreeSet::new();
        for (i, a) in APPS.iter().enumerate() {
            for exe in a.1.split('|') {
                assert!(set.insert(exe));
                assert!(!is_game(exe));
                assert_eq!(app_for(exe), Some(i))
            }
        }
        for exe in [
            "msedgewebview2.exe",
            "ForTube.exe",
            "winlogon.exe",
            "explorer.exe",
            "svchost.exe",
            "FortniteClient-Win64-Shipping.exe",
            "EasyAntiCheat_EOS.exe",
            "MsMpEng.exe",
            "steamservice.exe",
            "notchrome.exe",
        ] {
            assert_eq!(app_for(exe), None)
        }
        assert_eq!(APPS.len(), 78);
        assert_eq!(set.len(), 129);
    }
    #[test]
    fn once_per_launch() {
        let mut w = Watch::default();
        assert_eq!((0..30).filter(|_| w.tick(true)).count(), 1);
        for _ in 0..4 {
            w.tick(false);
        }
        assert!(!w.tick(true));
        for _ in 0..6 {
            w.tick(false);
        }
        assert_eq!((0..12).filter(|_| w.tick(true)).count(), 1);
    }
    #[test]
    fn selection() {
        let mut s = Snapshot::default();
        let t = Target {
            pid: 42,
            born: 13,
            group: 0,
        };
        s.rows.push(Row {
            targets: vec![t],
            ..Default::default()
        });
        s.rows.push(Row {
            group: 2,
            ram: 55,
            ..Default::default()
        });
        assert!(s.plan().is_empty());
        s.rows[0].selected = true;
        s.sort(0);
        assert_eq!(s.plan(), vec![t]);
    }
}
