#pragma once
#ifndef UNICODE
#define UNICODE
#define _UNICODE
#endif
#define NOMINMAX
#define _WIN32_WINNT 0x0A00
#define WINVER 0x0A00
#include <windows.h>
#include <shellapi.h>
#include <shlobj.h>
#include <tlhelp32.h>
#include <psapi.h>
#include <pdh.h>
#include <pdhmsg.h>
#include <bcrypt.h>
#include <strsafe.h>
#include <gdiplus.h>
#include <winhttp.h>
#include <wintrust.h>
#include <softpub.h>
#include <atomic>
#include <memory>
#include <thread>
#include <filesystem>
#include <fstream>
#include <cstring>
#include <cwctype>
#include <cmath>
#include <sstream>
#include "catalog.hpp"

namespace ft {
namespace fs = std::filesystem;
constexpr wchar_t windowClass[] = L"ForTube.Review.v1";
constexpr wchar_t jobName[] = L"Local\\ForTube.Video.Session.v1";
constexpr UINT WM_REVIEW = WM_APP + 21, WM_TRAY = WM_APP + 22, WM_SCAN = WM_APP + 23, WM_OPEN = WM_APP + 24,
               WM_FETCH = WM_APP + 25;
constexpr UINT maxTargets = 1024;
struct Handle {
    HANDLE value;
    Handle(HANDLE h = nullptr) : value(h == INVALID_HANDLE_VALUE ? nullptr : h) {}
    ~Handle() {
        if (value)
            CloseHandle(value);
    }
    Handle(const Handle &) = delete;
    Handle &operator=(const Handle &) = delete;
    operator HANDLE() const { return value; }
};
inline wstring selfPath() {
    wstring s(32768, L'\0');
    s.resize(GetModuleFileNameW(nullptr, s.data(), static_cast<DWORD>(s.size())));
    return s;
}
inline wstring procPath(HANDLE h) {
    wstring s(32768, L'\0');
    DWORD n = static_cast<DWORD>(s.size());
    if (!QueryFullProcessImageNameW(h, 0, s.data(), &n))
        return {};
    s.resize(n);
    return s;
}
inline wstring quote(const wstring &s) {
    return L"\"" + s + L"\"";
}
inline fs::path dataDir() {
    PWSTR s = nullptr;
    if (FAILED(SHGetKnownFolderPath(FOLDERID_LocalAppData, 0, nullptr, &s)))
        return {};
    fs::path result = fs::path(s) / L"ForTube";
    CoTaskMemFree(s);
    return result;
}
inline bool elevated() {
    Handle tok;
    TOKEN_ELEVATION info{};
    DWORD len = 0;
    return !OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &tok.value) ||
           !GetTokenInformation(tok, TokenElevation, &info, sizeof(info), &len) || info.TokenIsElevated;
}
inline DWORD session() {
    static const DWORD s = []() {
        DWORD n = 0;
        ProcessIdToSessionId(GetCurrentProcessId(), &n);
        return n;
    }();
    return s;
}
inline bool sameSession(DWORD pid) {
    DWORD n = 0;
    return session() != 0 && ProcessIdToSessionId(pid, &n) && n == session();
}
inline vector<BYTE> sid(HANDLE process) {
    Handle token;
    if (!OpenProcessToken(process, TOKEN_QUERY, &token.value))
        return {};
    BYTE buf[sizeof(TOKEN_USER) + SECURITY_MAX_SID_SIZE];
    DWORD size = 0;
    if (!GetTokenInformation(token, TokenUser, buf, sizeof(buf), &size))
        return {};
    auto id = reinterpret_cast<TOKEN_USER *>(buf)->User.Sid;
    auto first = static_cast<BYTE *>(id);
    return {first, first + GetLengthSid(id)};
}
inline bool sameUser(HANDLE h) {
    static auto mine = sid(GetCurrentProcess());
    return !mine.empty() && sid(h) == mine;
}
inline u64 number(FILETIME t) {
    return (static_cast<u64>(t.dwHighDateTime) << 32) | t.dwLowDateTime;
}
inline bool times(HANDLE h, u64 &birth, u64 &cpu) {
    FILETIME a{}, b{}, c{}, d{};
    if (!GetProcessTimes(h, &a, &b, &c, &d))
        return false;
    birth = number(a);
    cpu = number(c) + number(d);
    return birth != 0;
}
inline bool protectedProcess(HANDLE h, HANDLE video) {
    BOOL inJob = FALSE;
    return !video || !IsProcessInJob(h, video, &inJob) || inJob;
}
inline bool safePath(const wstring &path) {
    static const auto os = []() {
        wchar_t buf[MAX_PATH] = {};
        GetWindowsDirectoryW(buf, MAX_PATH);
        return lower(buf) + L"\\";
    }();
    const auto p = lower(path);
    if (p.size() < 4 || p[1] != L':' || p[2] != L'\\' || p.find(os) == 0 ||
        p.find(L"\\fortube\\runtime\\") != wstring::npos)
        return false;
    if (leaf(p) == L"browser.exe" && p.find(L"\\yandex\\") == wstring::npos)
        return false;
    if (leaf(p) == L"zen.exe" && p.find(L"\\zen") == wstring::npos)
        return false;
    return true;
}
// Called during inspection AND just before termination, on the very handle used for the operation.
inline bool eligible(HANDLE h, HANDLE video, const Target &expected) {
    BOOL critical = TRUE;
    if (!h || expected.app < 0 || expected.pid == GetCurrentProcessId() || GetProcessId(h) != expected.pid ||
        !sameSession(expected.pid) || !sameUser(h) || protectedProcess(h, video) ||
        !IsProcessCritical(h, &critical) || critical)
        return false;
    auto p = procPath(h);
    u64 start = 0, cpu = 0;
    return safePath(p) && appFor(leaf(p)) == expected.app && times(h, start, cpu) && start == expected.born;
}
inline bool stopOne(HANDLE video, const Target &t) {
    Handle h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | SYNCHRONIZE, FALSE, t.pid);
    if (!eligible(h, video, t) || WaitForSingleObject(h, 0) != WAIT_TIMEOUT)
        return false;
    return TerminateProcess(h, 1) && WaitForSingleObject(h, 1200) == WAIT_OBJECT_0;
}
// There is deliberately no command-line API for terminating a PID or executable.
// The elevated instance can only consume a live selection from the matching, busy ForTube window.
inline int confirmedStop(HWND owner, u64 ticket) {
    if (!elevated() || !ticket || !IsWindow(owner))
        return 0;
    DWORD pid = 0;
    GetWindowThreadProcessId(owner, &pid);
    wchar_t kind[80] = {};
    GetClassNameW(owner, kind, 80);
    Handle parent = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE, FALSE, pid);
    if (!parent || !sameSession(pid) || !sameUser(parent) || wstring(kind) != windowClass ||
        _wcsicmp(procPath(parent).c_str(), selfPath().c_str()) != 0)
        return 0;
    Handle video = OpenJobObjectW(JOB_OBJECT_QUERY, FALSE, jobName);
    if (!video)
        return 0;
    auto read = [&](UINT i) -> u64 {
        DWORD_PTR data = 0;
        DWORD current = 0;
        GetWindowThreadProcessId(owner, &current);
        if (current != pid || WaitForSingleObject(parent, 0) != WAIT_TIMEOUT ||
            !SendMessageTimeoutW(owner, WM_REVIEW, i, static_cast<LPARAM>(ticket),
                                 SMTO_BLOCK | SMTO_ABORTIFHUNG, 1800, &data))
            return 0;
        return data;
    };
    auto count = read(0);
    if (!count || count > maxTargets)
        return 0;
    vector<Target> plan;
    for (UINT i = 0; i < count; i++) {
        auto packed = read(2 * i + 1);
        auto birth = read(2 * i + 2);
        if (!packed || !birth || packed >> 32 >= std::size(catalog))
            return 0;
        plan.push_back({static_cast<Id>(packed), birth, static_cast<int>(packed >> 32)});
    }
    int done = 0;
    for (auto &t : plan) {
        if (!IsWindow(owner) || WaitForSingleObject(parent, 0) != WAIT_TIMEOUT)
            break;
        if (stopOne(video, t))
            done++;
    }
    return done + 1;
}

inline bool fortnite() {
    Handle snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    PROCESSENTRY32W e{};
    e.dwSize = sizeof(e);
    if (snap && Process32FirstW(snap, &e))
        do {
            if (isGame(e.szExeFile) && sameSession(e.th32ProcessID))
                return true;
        } while (Process32NextW(snap, &e));
    return false;
}
inline u64 ram(HANDLE proc) {
    // PROCESS_MEMORY_COUNTERS_EX2 is missing in some SDKs.
    struct Counters {
        PROCESS_MEMORY_COUNTERS_EX base;
        SIZE_T privateWS;
        ULONGLONG sharedCommit;
    } c{};
    auto ptr = reinterpret_cast<PROCESS_MEMORY_COUNTERS *>(&c);
    if (GetProcessMemoryInfo(proc, ptr, sizeof(c)) && c.privateWS)
        return c.privateWS;
    return GetProcessMemoryInfo(proc, ptr, sizeof(c.base)) ? c.base.WorkingSetSize : 0;
}
inline double fraction(u64 ticks, u64 elapsed, unsigned cores) {
    return elapsed && cores ? std::min(100., ticks / (100. * elapsed * cores)) : 0.;
}
struct GPU {
    PDH_HQUERY query = nullptr;
    PDH_HCOUNTER counter = nullptr;
    GPU() {
        if (PdhOpenQueryW(nullptr, 0, &query) == ERROR_SUCCESS &&
            PdhAddEnglishCounterW(query, L"\\GPU Engine(*)\\Utilization Percentage", 0, &counter) ==
                ERROR_SUCCESS)
            PdhCollectQueryData(query);
    }
    ~GPU() {
        if (query)
            PdhCloseQuery(query);
    }
    using Values = std::map<Id, std::map<wstring, double>>;
    Values sample() {
        Values result;
        if (!counter || PdhCollectQueryData(query) != ERROR_SUCCESS)
            return {};
        DWORD bytes = 0, n = 0;
        if (PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &bytes, &n, nullptr) !=
                static_cast<PDH_STATUS>(PDH_MORE_DATA) ||
            bytes > 64 * 1024 * 1024)
            return {};
        vector<BYTE> buf(bytes + 4096);
        bytes = static_cast<DWORD>(buf.size());
        auto vals = reinterpret_cast<PDH_FMT_COUNTERVALUE_ITEM_W *>(buf.data());
        if (PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &bytes, &n, vals) != ERROR_SUCCESS)
            return {};
        for (DWORD i = 0; i < n; ++i) {
            auto &item = vals[i];
            auto name = item.szName;
            if (!name || wcsncmp(name, L"pid_", 4) != 0 || item.FmtValue.CStatus > 1)
                continue;
            wchar_t *end = nullptr;
            Id pid = wcstoul(name + 4, &end, 10);
            if (pid && end && *end == L'_')
                result[pid][end] += std::max(0., item.FmtValue.doubleValue);
        }
        return result;
    }
};
inline View measure(HANDLE video) {
    View view;
    GPU gpu;
    std::map<Id, std::pair<u64, u64>> before;
    auto tick = GetTickCount64();
    {
        Handle snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        PROCESSENTRY32W e{};
        e.dwSize = sizeof(e);
        if (snap && Process32FirstW(snap, &e))
            do {
                if (appFor(e.szExeFile) < 0 || !sameSession(e.th32ProcessID))
                    continue;
                Handle h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, e.th32ProcessID);
                u64 born = 0, cpu = 0;
                if (h && times(h, born, cpu))
                    before[e.th32ProcessID] = {born, cpu};
            } while (Process32NextW(snap, &e));
    }
    Sleep(880);
    auto values = gpu.sample();
    auto elapsed = GetTickCount64() - tick;
    SYSTEM_INFO si{};
    GetSystemInfo(&si);
    MEMORYSTATUSEX mem{};
    mem.dwLength = sizeof(mem);
    GlobalMemoryStatusEx(&mem);
    view.total = mem.ullTotalPhys;
    view.free = mem.ullAvailPhys;
    view.self = ram(GetCurrentProcess());
    std::map<int, Row> groups;
    std::map<int, std::map<wstring, double>> engines;
    Handle snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    PROCESSENTRY32W e{};
    e.dwSize = sizeof(e);
    if (snap && Process32FirstW(snap, &e))
        do {
            Id pid = e.th32ProcessID;
            if (!sameSession(pid))
                continue;
            if (isGame(e.szExeFile))
                view.game = true;
            int idx = appFor(e.szExeFile);
            if (idx < 0)
                continue;
            Handle proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
            u64 born = 0, cpu = 0;
            if (!proc || !times(proc, born, cpu))
                continue;
            BOOL inJob = FALSE;
            if (!IsProcessInJob(proc, video, &inJob))
                continue;
            if (inJob) {
                view.player += ram(proc);
                continue;
            }
            Target t{pid, born, idx};
            if (!eligible(proc, video, t))
                continue;
            auto &row = groups[idx];
            row.app = idx;
            row.bytes += ram(proc);
            row.targets.push_back(t);
            auto prev = before.find(pid);
            if (prev != before.end() && prev->second.first == born && cpu >= prev->second.second) {
                row.cpu = std::max(row.cpu, 0.) +
                          fraction(cpu - prev->second.second, elapsed, si.dwNumberOfProcessors);
                for (auto &v : values[pid])
                    engines[idx][v.first] += v.second;
            }
        } while (Process32NextW(snap, &e));
    for (auto &[idx, row] : groups) {
        for (auto &pair : engines[idx])
            row.gpu = std::min(100., std::max(row.gpu, pair.second));
        std::sort(row.targets.begin(), row.targets.end(), [](auto &a, auto &b) { return a.pid < b.pid; });
        view.rows.push_back(row);
    }
    order(view.rows, Column::Ram);
    return view;
}
} // namespace ft
