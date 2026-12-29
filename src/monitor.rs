//! The watcher only enumerates process names. Detailed sampling is on demand.
//! All checks run again on the same handle used to stop a confirmed task.
use crate::{catalog::APPS, engine::*};
use std::{
    collections::BTreeMap,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Security::*,
    System::{
        Diagnostics::ToolHelp::*, Performance::*, ProcessStatus::*, RemoteDesktop::*,
        SystemInformation::*, Threading::*,
    },
    UI::{Shell::*, WindowsAndMessaging::*},
};

pub const CLASS: &str = "ForTube.Native.2";
pub const REVIEW: u32 = WM_APP + 47;
pub const LIMIT: usize = 1024;
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn string(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|&n| n == 0).unwrap_or(s.len())])
}
pub struct Owned(pub HANDLE);
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
                CloseHandle(self.0);
            }
        }
    }
}
unsafe fn same_session(pid: u32) -> bool {
    let (mut a, mut b) = (0, 0);
    ProcessIdToSessionId(GetCurrentProcessId(), &mut a) != 0
        && a != 0
        && ProcessIdToSessionId(pid, &mut b) != 0
        && a == b
}
unsafe fn sid(p: HANDLE) -> Option<Vec<u8>> {
    let mut h = Owned(null_mut());
    if OpenProcessToken(p, TOKEN_QUERY, &mut h.0) == 0 {
        return None;
    }
    let mut buf = [0usize; 128];
    let mut len = 0;
    if GetTokenInformation(
        h.0,
        TokenUser,
        buf.as_mut_ptr().cast(),
        std::mem::size_of_val(&buf) as u32,
        &mut len,
    ) == 0
    {
        return None;
    }
    let s = (*(buf.as_ptr().cast::<TOKEN_USER>())).User.Sid;
    if IsValidSid(s) == 0 {
        return None;
    }
    Some(std::slice::from_raw_parts(s.cast::<u8>(), GetLengthSid(s) as usize).to_vec())
}
unsafe fn same_user(p: HANDLE) -> bool {
    let Some(me) = sid(GetCurrentProcess()) else {
        return false;
    };
    sid(p).is_some_and(|id| id == me)
}
fn ft(t: FILETIME) -> u64 {
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}
unsafe fn times(h: HANDLE) -> Option<(u64, u64)> {
    let mut t = [FILETIME::default(); 4];
    if GetProcessTimes(h, &mut t[0], &mut t[1], &mut t[2], &mut t[3]) == 0 {
        return None;
    }
    Some((ft(t[0]), ft(t[2]) + ft(t[3])))
}
unsafe fn path(h: HANDLE) -> Option<String> {
    let mut buf = vec![0u16; 32768];
    let mut len = buf.len() as u32;
    if QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..len as usize]).to_lowercase())
}
unsafe fn target(h: HANDLE) -> Option<Target> {
    if h.is_null() {
        return None;
    }
    let pid = GetProcessId(h);
    let mut critical = 1;
    if pid == GetCurrentProcessId()
        || !same_session(pid)
        || !same_user(h)
        || IsProcessCritical(h, &mut critical) == 0
        || critical != 0
    {
        return None;
    }
    let p = path(h)?;
    let mut win = [0u16; 512];
    let len = GetWindowsDirectoryW(win.as_mut_ptr(), 512);
    if len == 0
        || len >= 512
        || p.starts_with(&(string(&win).to_lowercase() + "\\"))
        || p.as_bytes().get(1..3) != Some(b":\\")
    {
        return None;
    }
    let name = p.rsplit('\\').next()?;
    if name == "browser.exe" && !p.contains("\\yandex\\")
        || name == "zen.exe" && !p.contains("\\zen")
    {
        return None;
    }
    let group = app_for(name)?;
    let (born, _) = times(h)?;
    Some(Target { pid, born, group })
}
fn processes(mut check: impl FnMut(u32, &[u16]) -> bool) -> bool {
    unsafe {
        let snap = Owned(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0));
        if snap.0 == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut e: PROCESSENTRY32W = zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap.0, &mut e) == 0 {
            return false;
        }
        loop {
            if check(e.th32ProcessID, &e.szExeFile) {
                return true;
            }
            if Process32NextW(snap.0, &mut e) == 0 {
                break;
            }
        }
        false
    }
}
pub fn game() -> bool {
    // Do not allocate a String for every process in a periodic snapshot.
    processes(|pid, name| game_name(name) && unsafe { same_session(pid) })
}
fn game_name(name: &[u16]) -> bool {
    let mut ascii = [0u8; 64];
    if name.first().copied().map(|n| n | 32) != Some(b'f' as u16) {
        return false;
    }
    for (i, &unit) in name.iter().take(ascii.len()).enumerate() {
        if unit == 0 {
            return std::str::from_utf8(&ascii[..i]).is_ok_and(is_game);
        }
        if unit > 127 {
            return false;
        }
        ascii[i] = unit as u8;
    }
    false
}
unsafe fn mem(h: HANDLE) -> u64 {
    let mut m: PROCESS_MEMORY_COUNTERS_EX2 = zeroed();
    let p = &mut m as *mut PROCESS_MEMORY_COUNTERS_EX2;
    if K32GetProcessMemoryInfo(h, p.cast(), size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32) != 0
        && m.PrivateWorkingSetSize > 0
    {
        return m.PrivateWorkingSetSize as u64;
    }
    if K32GetProcessMemoryInfo(h, p.cast(), size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32) != 0 {
        m.WorkingSetSize as u64
    } else {
        0
    }
}
/// Use the full resident working set for our own meter, including shared pages.
/// This matches Process.WorkingSet64 in the release benchmark on every OS.
pub fn my_ram() -> u64 {
    unsafe {
        let mut counters: PROCESS_MEMORY_COUNTERS = zeroed();
        if K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters,
            size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ) != 0
        {
            counters.WorkingSetSize as u64
        } else {
            0
        }
    }
}
pub fn process_ram(pid: u32) -> u64 {
    unsafe {
        let h = Owned(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid));
        if h.0.is_null() {
            0
        } else {
            mem(h.0)
        }
    }
}
struct Counters(PDH_HQUERY, PDH_HCOUNTER);
impl Drop for Counters {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() {
                PdhCloseQuery(self.0);
            }
        }
    }
}
impl Counters {
    unsafe fn start() -> Self {
        let mut c = Self(null_mut(), null_mut());
        if PdhOpenQueryW(null(), 0, &mut c.0) == 0
            && PdhAddEnglishCounterW(
                c.0,
                wide(r"\GPU Engine(*)\Utilization Percentage").as_ptr(),
                0,
                &mut c.1,
            ) == 0
        {
            PdhCollectQueryData(c.0);
        }
        c
    }
    unsafe fn end(&self, groups: &BTreeMap<u32, usize>) -> BTreeMap<(usize, String), f64> {
        let mut agg = BTreeMap::new();
        let (mut bytes, mut count) = (0, 0);
        if self.1.is_null()
            || PdhCollectQueryData(self.0) != 0
            || PdhGetFormattedCounterArrayW(
                self.1,
                PDH_FMT_DOUBLE,
                &mut bytes,
                &mut count,
                null_mut(),
            ) != PDH_MORE_DATA
            || bytes > 64 * 1024 * 1024
        {
            return agg;
        }
        bytes += 4096;
        let mut data = vec![0u64; bytes.div_ceil(8) as usize];
        let ptr = data.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        if PdhGetFormattedCounterArrayW(self.1, PDH_FMT_DOUBLE, &mut bytes, &mut count, ptr) != 0 {
            return agg;
        }
        for item in std::slice::from_raw_parts(ptr, count as usize) {
            if item.szName.is_null() || item.FmtValue.CStatus > 1 {
                continue;
            }
            let mut n = 0;
            while n < 1024 && *item.szName.add(n) != 0 {
                n += 1;
            }
            let name = String::from_utf16_lossy(std::slice::from_raw_parts(item.szName, n));
            if let Some((pid, engine)) = name.strip_prefix("pid_").and_then(|s| s.split_once('_')) {
                if let Some(g) = pid.parse::<u32>().ok().and_then(|p| groups.get(&p)) {
                    *agg.entry((*g, engine.to_owned())).or_insert(0.0) +=
                        item.FmtValue.Anonymous.doubleValue.max(0.);
                }
            }
        }
        agg
    }
}
pub fn sample() -> Snapshot {
    unsafe {
        let mut snap = Snapshot::default();
        let mut first = BTreeMap::new();
        let gpu = Counters::start();
        let start = Instant::now();
        processes(|pid, n| {
            if app_for(&string(n)).is_some() && same_session(pid) {
                let h = Owned(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid));
                if !h.0.is_null() {
                    if let Some(t) = times(h.0) {
                        first.insert(pid, t);
                    }
                }
            }
            false
        });
        std::thread::sleep(Duration::from_millis(850));
        let elapsed = start.elapsed().as_secs_f64();
        let mut info: SYSTEM_INFO = zeroed();
        GetSystemInfo(&mut info);
        let mut physical: MEMORYSTATUSEX = zeroed();
        physical.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        GlobalMemoryStatusEx(&mut physical);
        snap.total = physical.ullTotalPhys;
        snap.free = physical.ullAvailPhys;
        let mut groups = BTreeMap::new();
        let mut rows = BTreeMap::new();
        for (pid, (born, cpu)) in first {
            let h = Owned(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid));
            let Some(t) = target(h.0) else { continue };
            if t.born != born {
                continue;
            }
            let r = rows.entry(t.group).or_insert_with(|| Row {
                group: t.group,
                ..Default::default()
            });
            groups.insert(pid, t.group);
            r.ram += mem(h.0);
            r.targets.push(t);
            if let Some((_, now)) = times(h.0) {
                *r.cpu.get_or_insert(0.) += now.saturating_sub(cpu) as f64
                    / (100_000.0 * elapsed * info.dwNumberOfProcessors.max(1) as f64);
            }
        }
        for ((id, _), v) in gpu.end(&groups) {
            if let Some(r) = rows.get_mut(&id) {
                r.gpu = Some(r.gpu.unwrap_or(0.).max(v).min(100.));
            }
        }
        snap.rows = rows.into_values().collect();
        snap.sort(0);
        snap
    }
}
fn stop(t: Target) -> bool {
    unsafe {
        let h = Owned(OpenProcess(
            PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            t.pid,
        ));
        target(h.0) == Some(t)
            && WaitForSingleObject(h.0, 0) == WAIT_TIMEOUT
            && TerminateProcess(h.0, 1) != 0
            && WaitForSingleObject(h.0, 1500) == WAIT_OBJECT_0
    }
}
// An elevated helper has no CLI for a process name or PID. A single-use
// ticket points to the still-open, confirmed selection in our own window.
pub fn helper(owner: HWND, ticket: isize) -> i32 {
    unsafe {
        if ticket == 0 || IsUserAnAdmin() == 0 || IsWindow(owner) == 0 {
            return 0;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(owner, &mut pid);
        let mut class = [0u16; 80];
        GetClassNameW(owner, class.as_mut_ptr(), 80);
        let parent = Owned(OpenProcess(
            PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            pid,
        ));
        if parent.0.is_null()
            || string(&class) != CLASS
            || !same_session(pid)
            || !same_user(parent.0)
            || path(parent.0).is_none()
            || path(parent.0) != path(GetCurrentProcess())
        {
            return 0;
        }
        let read = |i| {
            let mut cur = 0;
            GetWindowThreadProcessId(owner, &mut cur);
            let mut result = 0;
            if cur != pid
                || WaitForSingleObject(parent.0, 0) != WAIT_TIMEOUT
                || SendMessageTimeoutW(
                    owner,
                    REVIEW,
                    i,
                    ticket,
                    SMTO_BLOCK | SMTO_ABORTIFHUNG,
                    2000,
                    &mut result,
                ) == 0
            {
                return 0;
            }
            result
        };
        let n = read(0);
        if n == 0 || n > LIMIT {
            return 0;
        }
        let mut targets = Vec::new();
        for i in 0..n {
            let packet = read(2 * i + 1);
            let born = read(2 * i + 2) as u64;
            let group = packet >> 32;
            if packet == 0 || born == 0 || group >= APPS.len() {
                return 0;
            }
            targets.push(Target {
                pid: packet as u32,
                born,
                group,
            });
        }
        let mut ok = 0;
        for t in targets {
            if IsWindow(owner) == 0 || WaitForSingleObject(parent.0, 0) != WAIT_TIMEOUT {
                break;
            }
            if stop(t) {
                ok += 1
            }
        }
        ok + 1
    }
}
pub fn request(owner: HWND, ticket: isize) -> Option<Owned> {
    unsafe {
        let path = wide(std::env::current_exe().ok()?.to_str()?);
        let arg = wide(&format!("--confirmed {} {}", owner as usize, ticket));
        let mut op: SHELLEXECUTEINFOW = zeroed();
        op.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        op.hwnd = owner;
        op.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
        op.lpVerb = windows_sys::w!("runas");
        op.lpFile = path.as_ptr();
        op.lpParameters = arg.as_ptr();
        op.nShow = SW_HIDE;
        if ShellExecuteExW(&mut op) == 0 || op.hProcess.is_null() {
            None
        } else {
            Some(Owned(op.hProcess))
        }
    }
}
pub fn finished(h: &Owned) -> Option<u32> {
    unsafe {
        if WaitForSingleObject(h.0, 0) != WAIT_OBJECT_0 {
            return None;
        }
        let mut c = 0;
        GetExitCodeProcess(h.0, &mut c);
        Some(c)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fast_game_match_is_exact() {
        assert!(game_name(&wide("fortniteclient-win64-shipping.exe")));
        assert!(game_name(&wide(
            "FortniteClient-Win64-Shipping_EAC_EOS.exe"
        )));
        assert!(!game_name(&wide("FortniteClient-Win64-Shipping.exe.old")));
        assert!(!game_name(&wide("FortniteLauncher.exe")));
        assert!(!game_name(&wide("Fortniteюмор.exe")));
        assert!(!game_name(&[]));
    }
    #[test]
    fn rejects_unconfirmed() {
        assert_eq!(helper(null_mut(), 0), 0);
        assert!(!stop(Target {
            pid: std::process::id(),
            born: 1,
            group: 0
        }));
    }
    #[test]
    fn ram_meter() {
        assert!(my_ram() > 0);
        let s = sample();
        assert!(s.total > 0);
        assert!(s.plan().is_empty());
    }
    #[test]
    fn only_a_reviewed_fixture_can_be_stopped() {
        use std::{
            fs,
            process::{Command, Stdio},
        };
        // The only candidate is a disposable copy of this test harness.
        if std::env::var_os("FORTUBE_SLEEP_FIXTURE").is_some() {
            std::thread::sleep(Duration::from_secs(8));
            return;
        }
        let dir = std::env::temp_dir().join(format!("ForTube-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let file = dir.join("MedalHelper.exe");
        fs::copy(std::env::current_exe().unwrap(), &file).unwrap();
        let mut fixture = Command::new(&file)
            .env("FORTUBE_SLEEP_FIXTURE", "1")
            .args([
                "--exact",
                "monitor::tests::only_a_reviewed_fixture_can_be_stopped",
            ])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let eligible = unsafe { same_session(fixture.id()) };
        if eligible {
            let record = unsafe {
                let h = Owned(OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION,
                    0,
                    fixture.id(),
                ));
                target(h.0).unwrap()
            };
            assert_eq!(record.pid, fixture.id());
            assert_eq!(Some(record.group), app_for("MedalHelper.exe"));
            assert!(!stop(Target {
                born: record.born + 1,
                ..record
            }));
            assert!(!stop(Target {
                group: record.group + 1,
                ..record
            }));
            assert!(fixture.try_wait().unwrap().is_none());
            assert!(stop(record));
            assert!(!stop(record));
        } else {
            // A Windows service session is never an eligible desktop.
            fixture.kill().unwrap();
        }
        fixture.wait().unwrap();
        fs::remove_dir_all(dir).unwrap();
    }
}
