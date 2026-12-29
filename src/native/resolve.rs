//! Optional public format lookup. The standalone app works without it.
//! Read a small subset of metadata through a pipe, never a browser profile.
//! The pinned tool must exit before ForTube opens any returned stream.
use super::Worker;
use crate::{
    monitor::Owned,
    youtube::{self, Source},
};
use std::{
    fs::OpenOptions,
    io::Read,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle, process::CommandExt},
    process::{Command, Stdio},
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Security::Cryptography::*,
    System::{JobObjects::*, Threading::CREATE_NO_WINDOW},
};

const DIGEST: &str = "4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6";
struct Hash(BCRYPT_HASH_HANDLE);
impl Drop for Hash {
    fn drop(&mut self) {
        unsafe {
            BCryptDestroyHash(self.0);
        }
    }
}
fn verified(f: &mut std::fs::File) -> bool {
    if !f
        .metadata()
        .is_ok_and(|s| s.is_file() && s.len() == 23_676_803)
    {
        return false;
    }
    unsafe {
        let mut h = null_mut();
        if BCryptCreateHash(
            BCRYPT_SHA256_ALG_HANDLE,
            &mut h,
            null_mut(),
            0,
            null(),
            0,
            0,
        ) < 0
        {
            return false;
        }
        let h = Hash(h);
        let mut block = [0u8; 32 * 1024];
        loop {
            let Ok(n) = f.read(&mut block) else {
                return false;
            };
            if n == 0 {
                break;
            }
            if BCryptHashData(h.0, block.as_ptr(), n as u32, 0) < 0 {
                return false;
            }
        }
        let mut digest = [0u8; 32];
        if BCryptFinishHash(h.0, digest.as_mut_ptr(), 32, 0) < 0 {
            return false;
        }
        digest
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
            == DIGEST
    }
}
pub(super) fn lookup(id: &str, worker: &Worker) -> Option<(Vec<Source>, Vec<String>)> {
    if worker.stopped()
        || id.len() != 11
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
    {
        return None;
    }
    #[cfg(test)]
    if id == "ForTube_000" {
        return None;
    }
    let path = std::env::current_exe()
        .ok()?
        .parent()?
        .join("ForTube-tools")
        .join("yt-dlp.exe");
    #[cfg(test)]
    let path = if id == "ForTube_001" {
        std::path::PathBuf::from(std::env::var_os("FORTUBE_RESOLVER_TEST")?)
    } else {
        path
    };
    let mut file = OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&path)
        .ok()?;
    if !verified(&mut file) || worker.stopped() {
        return None;
    }
    let job = unsafe {
        let h = CreateJobObjectW(null(), null());
        if h.is_null() {
            return None;
        }
        let job = Owned(h);
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            h,
            JobObjectExtendedLimitInformation,
            (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            std::mem::size_of_val(&info) as u32,
        ) == 0
        {
            return None;
        }
        job
    };
    let mut command = Command::new(&path);
    command.current_dir(path.parent()?).creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null())
        .env_remove("PYTHONPATH").env_remove("PYTHONHOME")
        .args(["--ignore-config","--no-plugin-dirs","--no-remote-components","--no-js-runtimes",
            "--no-cookies","--no-cookies-from-browser","--no-playlist","--no-cache-dir",
            "--no-check-formats","--no-warnings","--no-progress","--socket-timeout","4",
            "--retries","0","--extractor-retries","0","--skip-download","--simulate",
            "--print","%(id)s\t%(availability)s\t%(is_live)s\t%(age_limit)s\t%(formats.:.{protocol,ext,height,fps,vcodec,acodec,url,has_drm})j"]);
    #[cfg(test)]
    if id == "ForTube_001" {
        command
            .arg("--load-info-json")
            .arg(std::env::current_dir().ok()?.join("tests/resolver.json"))
            .stderr(Stdio::inherit());
    } else {
        command
            .arg("--")
            .arg(format!("https://www.youtube.com/watch?v={id}"));
    }
    #[cfg(not(test))]
    command
        .arg("--")
        .arg(format!("https://www.youtube.com/watch?v={id}"));
    let mut child = command.spawn().ok()?;
    if unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle()) } == 0 {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    }
    let pipe = child.stdout.take()?;
    let output = std::thread::spawn(move || {
        let mut out = String::new();
        pipe.take(1024 * 1024).read_to_string(&mut out).ok()?;
        Some(out)
    });
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait().ok()? {
            drop(job);
            if !status.success() {
                return None;
            }
            break;
        }
        if worker.stopped() || started.elapsed() > Duration::from_secs(8) {
            drop(job);
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(45));
    }
    let data = output.join().ok()??;
    youtube::public_formats(id, &data)
}
#[cfg(test)]
#[test]
fn official_helper_matches_pin() {
    if let Some(p) = std::env::var_os("FORTUBE_RESOLVER_TEST") {
        let mut f = std::fs::File::open(p).unwrap();
        assert!(verified(&mut f));
        let worker = Worker {
            ready: std::cell::Cell::new(false),
            hwnd: 0,
            tx: std::sync::mpsc::channel().0,
            rx: std::sync::mpsc::channel().1,
            slot: Default::default(),
            spare: Default::default(),
            visible: Default::default(),
            cancel: Default::default(),
        };
        let found = lookup("ForTube_001", &worker).expect("offline format resolution");
        assert_eq!(found.0.len(), 1);
        assert!(found.0[0].video.ends_with("fixture=clock"));
        println!("RESOLVER hash=ok returned=1 exited=ok");
    }
}
