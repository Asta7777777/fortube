//! Only installed, non-elevated copies can update. No service or resident helper.
use crate::monitor::wide;
use std::{
    ffi::c_void,
    fs::{self, OpenOptions},
    io::{Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
};
use windows_sys::{
    w,
    Win32::{
        Foundation::HWND,
        Networking::WinHttp::*,
        Security::Cryptography::*,
        UI::{
            Shell::IsUserAnAdmin,
            WindowsAndMessaging::{PostMessageW, WM_APP},
        },
    },
};
pub const READY: u32 = WM_APP + 28;
static BUSY: AtomicBool = AtomicBool::new(false);
static NEXT: Mutex<Option<Package>> = Mutex::new(None);
const REPO: &str = "/Asta7777777/fortube";
struct Handle(*mut c_void);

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
struct Hash(BCRYPT_HASH_HANDLE);
impl Drop for Hash {
    fn drop(&mut self) {
        unsafe {
            BCryptDestroyHash(self.0);
        }
    }
}
fn verified(f: &mut std::fs::File, expected: &str) -> bool {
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
            == expected
    }
}
fn get(host: &str, path: &str, limit: usize, mut output: impl Write) -> Option<usize> {
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("ForTube-Update"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        if WinHttpSetTimeouts(session.0, 4000, 5000, 6000, 15000) == 0 {
            return None;
        }
        let conn = Handle::new(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
        let req = Handle::new(WinHttpOpenRequest(
            conn.0,
            w!("GET"),
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let disable = WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
        if WinHttpSetOption(
            req.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&disable as *const u32).cast(),
            4,
        ) == 0
            || WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(req.0, null_mut()) == 0
            || req.header(WINHTTP_QUERY_STATUS_CODE)? != "200"
        {
            return None;
        }
        let mut buf = [0u8; 32768];
        let mut total = 0;
        loop {
            let mut n = 0;
            if WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) == 0 {
                return None;
            }
            if n == 0 {
                return Some(total);
            }
            total += n as usize;
            if total > limit {
                return None;
            }
            output.write_all(&buf[..n as usize]).ok()?;
        }
    }
}
fn version(s: &str) -> Option<[u32; 3]> {
    let mut parts = s.split('.');
    let mut out = [0; 3];
    for n in &mut out {
        let part = parts.next()?;
        if !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *n = part.parse().ok()?;
    }
    parts.next().is_none().then_some(out)
}
fn asset(data: &[u8], current: &str) -> Option<(String, String, usize)> {
    let info: serde_json::Value = serde_json::from_slice(data).ok()?;
    let tag = info["tag_name"].as_str()?;
    if info["draft"] != false
        || info["prerelease"] != false
        || version(tag.strip_prefix('v')?)? <= version(current)?
    {
        return None;
    }
    let path = format!("{REPO}/releases/download/{tag}/ForTube-Setup.exe");
    let file = info["assets"]
        .as_array()?
        .iter()
        .find(|f| f["name"] == "ForTube-Setup.exe")?;
    let sha = file["digest"].as_str()?.strip_prefix("sha256:")?;
    let size = file["size"].as_u64()?;
    if file["browser_download_url"] != format!("https://github.com{path}")
        || sha.len() != 64
        || !sha.bytes().all(|b| b.is_ascii_hexdigit())
        || !(100_000..=64 * 1024 * 1024).contains(&size)
    {
        return None;
    }
    Some((path, sha.into(), size as usize))
}
struct Package {
    path: PathBuf,
    lock: Option<fs::File>,
}
impl Drop for Package {
    fn drop(&mut self) {
        self.lock.take();
        let _ = fs::remove_file(&self.path);
    }
}
fn fetch(current: &str) -> Option<Package> {
    let mut data = Vec::new();
    get(
        "api.github.com",
        &format!("/repos{REPO}/releases/latest"),
        512 * 1024,
        &mut data,
    )?;
    let (path, sha, size) = asset(&data, current)?;
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("ForTube/Updates");
    fs::create_dir_all(&dir).ok()?;
    let tmp = dir.join(format!("Setup-{sha}.exe"));
    if tmp.exists() {
        fs::remove_file(&tmp).ok()?
    }
    let mut out = OpenOptions::new()
        .create_new(true)
        .write(true)
        .share_mode(0)
        .open(&tmp)
        .ok()?;
    let mut pkg = Package {
        path: tmp,
        lock: None,
    };
    let read = get("github.com", &path, size, &mut out);
    drop(out);
    if read? != size {
        return None;
    }
    let mut f = OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&pkg.path)
        .ok()?;
    if !verified(&mut f, &sha) {
        return None;
    }
    pkg.lock = Some(f);
    Some(pkg)
}
pub fn installed() -> bool {
    (unsafe { IsUserAnAdmin() == 0 })
        && std::env::current_exe()
            .ok()
            .is_some_and(|p| p.with_file_name("unins000.exe").is_file())
}
pub fn pending() -> bool {
    NEXT.lock().unwrap().is_some()
}
pub fn check(hwnd: HWND) {
    if pending() || !installed() || BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let handle = hwnd as usize;
    std::thread::spawn(move || {
        if let Some(pkg) = fetch(env!("CARGO_PKG_VERSION")) {
            *NEXT.lock().unwrap() = Some(pkg);
            unsafe {
                PostMessageW(handle as HWND, READY, 0, 0);
            }
        }
        BUSY.store(false, Ordering::Release);
    });
}
pub fn install(resume: bool) {
    if let Some(pkg) = NEXT.lock().unwrap().take() {
        let mut cmd = std::process::Command::new(&pkg.path);
        cmd.args([
            "/VERYSILENT",
            "/SUPPRESSMSGBOXES",
            "/NORESTART",
            "/SP-",
            "/NOCLOSEAPPLICATIONS",
        ]);
        if resume {
            cmd.arg("/RETRAY=1");
        }
        let _ = cmd.spawn();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verify_release_bytes() {
        let path = std::env::temp_dir().join(format!("ForTube-hash-{}.tmp", std::process::id()));
        fs::write(&path, b"abc").unwrap();
        let hash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(verified(&mut fs::File::open(&path).unwrap(), hash));
        fs::write(&path, b"abd").unwrap();
        assert!(!verified(&mut fs::File::open(&path).unwrap(), hash));
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn stable_update_only() {
        let mut data = serde_json::json!({"tag_name":"v3.10.0","draft":false,"prerelease":false,"assets":[{"name":"ForTube-Setup.exe","size":2500000,"digest":format!("sha256:{}","a".repeat(64)),"browser_download_url":format!("https://github.com{REPO}/releases/download/v3.10.0/ForTube-Setup.exe")}]});
        let yes = |v: &serde_json::Value, current: &str| {
            asset(v.to_string().as_bytes(), current).is_some()
        };
        assert!(yes(&data, "3.9.9"));
        assert!(!yes(&data, "3.10.0"));
        assert!(!yes(&data, "4.0.0"));
        data["prerelease"] = true.into();
        assert!(!yes(&data, "3.9.9"));
        data["prerelease"] = false.into();
        data["assets"][0]["browser_download_url"] = "https://example.com".into();
        assert!(!yes(&data, "3.9.9"));
    }
}
