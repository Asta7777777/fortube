#pragma once
#include "windows.hpp"
namespace ft {
inline bool existsFile(const fs::path &p) {
    std::error_code ec;
    return !p.empty() && fs::is_regular_file(p, ec);
}
inline fs::path folder(REFKNOWNFOLDERID id) {
    PWSTR p = nullptr;
    if (FAILED(SHGetKnownFolderPath(id, 0, nullptr, &p)))
        return {};
    fs::path dir = p;
    CoTaskMemFree(p);
    return dir;
}
inline wstring regString(HKEY hive, const wstring &key, const wchar_t *name = nullptr) {
    wchar_t text[4096]{};
    DWORD len = sizeof(text);
    if (RegGetValueW(hive, key.c_str(), name, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, nullptr, text, &len) !=
        ERROR_SUCCESS)
        return {};
    return text;
}
struct Engine {
    fs::path binary;
    wstring id;
    explicit operator bool() const { return !binary.empty(); }
};
inline wstring portableVersion() {
    std::string version;
    std::ifstream file(dataDir() / L"runtime" / L"current");
    if (!std::getline(file, version))
        return {};
    wstring v(version.begin(), version.end());
    return validVersion(v) ? v : L"";
}
inline bool trustedFile(const fs::path &path) {
    WINTRUST_FILE_INFO file{};
    file.cbStruct = sizeof(file);
    file.pcwszFilePath = path.c_str();
    WINTRUST_DATA data{};
    data.cbStruct = sizeof(data);
    data.dwUIChoice = WTD_UI_NONE;
    data.fdwRevocationChecks = WTD_REVOKE_NONE;
    data.dwUnionChoice = WTD_CHOICE_FILE;
    data.pFile = &file;
    data.dwStateAction = WTD_STATEACTION_VERIFY;
    data.dwProvFlags = WTD_CACHE_ONLY_URL_RETRIEVAL;
    GUID action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    auto status = WinVerifyTrust(nullptr, &action, &data);
    data.dwStateAction = WTD_STATEACTION_CLOSE;
    WinVerifyTrust(nullptr, &action, &data);
    return status == ERROR_SUCCESS;
}
inline Engine findEngine() {
    auto ver = portableVersion();
    if (!ver.empty()) {
        auto exe = dataDir() / L"runtime" / ver / L"brave.exe";
        if (existsFile(exe) && trustedFile(exe))
            return {exe, L"private-brave"};
    }
    const fs::path tries[] = {L"Google\\Chrome\\Application\\chrome.exe",
                              L"BraveSoftware\\Brave-Browser\\Application\\brave.exe",
                              L"Microsoft\\Edge\\Application\\msedge.exe",
                              L"Vivaldi\\Application\\vivaldi.exe", L"Chromium\\Application\\chrome.exe"};
    const fs::path roots[] = {folder(FOLDERID_ProgramFiles), folder(FOLDERID_ProgramFilesX86),
                              dataDir().parent_path()};
    for (auto &path : tries) {
        auto exe = path.filename().wstring();
        auto id = path.stem().wstring();
        for (auto &base : roots) {
            if (!base.empty() && existsFile(base / path))
                return {base / path, id};
        }
        for (auto hive : {HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE}) {
            wstring registered =
                regString(hive, L"SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\" + exe);
            if (registered.size() > 2 && registered.front() == L'"' && registered.back() == L'"')
                registered = registered.substr(1, registered.size() - 2);
            if (lower(leaf(registered)) == exe && fs::path(registered).is_absolute() &&
                existsFile(registered))
                return {registered, id};
        }
    }
    return {};
}
inline bool isWindowOfJob(HWND w, HANDLE job) {
    DWORD pid = 0;
    GetWindowThreadProcessId(w, &pid);
    if (!pid || !IsWindowVisible(w) || GetWindow(w, GW_OWNER))
        return false;
    Handle process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
    BOOL inJob = FALSE;
    return process && IsProcessInJob(process, job, &inJob) && inJob;
}
struct PlayerLookup {
    HANDLE job;
    HWND window = nullptr;
};
inline BOOL CALLBACK locatePlayer(HWND w, LPARAM data) {
    auto &search = *reinterpret_cast<PlayerLookup *>(data);
    if (isWindowOfJob(w, search.job)) {
        search.window = w;
        return FALSE;
    }
    return TRUE;
}
inline bool focusPlayer(HANDLE job) {
    PlayerLookup lookup{job};
    EnumWindows(locatePlayer, reinterpret_cast<LPARAM>(&lookup));
    if (!lookup.window)
        return false;
    if (IsIconic(lookup.window))
        ShowWindowAsync(lookup.window, SW_RESTORE);
    SetForegroundWindow(lookup.window);
    return true;
}
// Attach the browser atomically before any of its subprocesses start. A named job
// survives tray restarts while the YouTube process tree is alive. Never kill this job.
inline bool launchInJob(HANDLE job, const fs::path &exe, wstring args, PROCESS_INFORMATION &out) {
    SIZE_T size = 0;
    InitializeProcThreadAttributeList(nullptr, 1, 0, &size);
    vector<BYTE> bytes(size);
    STARTUPINFOEXW si{};
    si.StartupInfo.cb = sizeof(si);
    si.lpAttributeList = reinterpret_cast<LPPROC_THREAD_ATTRIBUTE_LIST>(bytes.data());
    if (!job || !InitializeProcThreadAttributeList(si.lpAttributeList, 1, 0, &size))
        return false;
    bool ok = UpdateProcThreadAttribute(si.lpAttributeList, 0, PROC_THREAD_ATTRIBUTE_JOB_LIST, &job,
                                        sizeof(job), nullptr, nullptr) &&
              CreateProcessW(exe.c_str(), args.data(), nullptr, nullptr, FALSE, EXTENDED_STARTUPINFO_PRESENT,
                             nullptr, exe.parent_path().c_str(), &si.StartupInfo, &out);
    DeleteProcThreadAttributeList(si.lpAttributeList);
    return ok;
}
inline bool openPlayer(const Engine &b, HANDLE job, bool subscriptions = false) {
    if (!b || elevated())
        return false;
    const auto base = dataDir();
    if (base.empty())
        return false;
    fs::path profile = base / L"video" / b.id;
    std::error_code ec;
    fs::create_directories(profile, ec);
    if (ec)
        return false;
    // Keep Google sign-in in a real browser profile. No embedded credential fields,
    // cookie import, DevTools port, browser automation, extension or API key.
    wstring cmd = quote(b.binary.wstring()) + L" --user-data-dir=" + quote(profile.wstring()) +
                  L" --no-first-run --no-default-browser-check --disable-background-mode --disable-extensions"
                  L" --app=https://www.youtube.com/" +
                  (subscriptions ? L"feed/subscriptions" : L"");
    PROCESS_INFORMATION pi{};
    if (!launchInJob(job, b.binary, cmd, pi))
        return false;
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    return true;
}
namespace runtime {
struct Net {
    HINTERNET h;
    explicit Net(HINTERNET v) : h(v) {}
    ~Net() {
        if (h)
            WinHttpCloseHandle(h);
    }
    operator HINTERNET() const { return h; }
};
inline std::atomic<int> progress{0};
inline std::atomic<bool> cancel{false};
inline wstring transfer(const wstring &path, const fs::path &file = {}, bool redirect = false) {
    Net session(WinHttpOpen(L"ForTube/1", WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_NO_PROXY_NAME,
                            WINHTTP_NO_PROXY_BYPASS, 0));
    if (!session)
        return {};
    WinHttpSetTimeouts(session, 12000, 15000, 20000, 45000);
    Net host(WinHttpConnect(session, L"github.com", INTERNET_DEFAULT_HTTPS_PORT, 0));
    if (!host)
        return {};
    Net request(WinHttpOpenRequest(host, L"GET", path.c_str(), nullptr, WINHTTP_NO_REFERER,
                                   WINHTTP_DEFAULT_ACCEPT_TYPES, WINHTTP_FLAG_SECURE));
    if (!request)
        return {};
    DWORD policy = redirect ? WINHTTP_OPTION_REDIRECT_POLICY_NEVER
                            : WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP;
    if (!WinHttpSetOption(request, WINHTTP_OPTION_REDIRECT_POLICY, &policy, sizeof(policy)) ||
        !WinHttpSendRequest(request, nullptr, 0, nullptr, 0, 0, 0) ||
        !WinHttpReceiveResponse(request, nullptr))
        return {};
    DWORD status = 0, size = sizeof(status);
    if (!WinHttpQueryHeaders(request, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, 0, &status,
                             &size, 0))
        return {};
    if (redirect) {
        wchar_t location[1024]{};
        size = sizeof(location);
        if (status < 300 || status >= 400 ||
            !WinHttpQueryHeaders(request, WINHTTP_QUERY_LOCATION, 0, location, &size, 0))
            return {};
        return location;
    }
    if (status != 200)
        return {};
    std::ofstream out;
    std::string txt;
    if (!file.empty()) {
        out.open(file, std::ios::binary | std::ios::trunc);
        if (!out)
            return {};
    }
    vector<char> buf(131072);
    u64 bytes = 0;
    for (;;) {
        DWORD n = 0;
        if (cancel || !WinHttpReadData(request, buf.data(), static_cast<DWORD>(buf.size()), &n))
            return {};
        if (!n)
            break;
        bytes += n;
        if (bytes > 600ull * 1024 * 1024)
            return {};
        if (file.empty()) {
            if (bytes > 4096)
                return {};
            txt.append(buf.data(), n);
        } else {
            out.write(buf.data(), n);
            if (!out)
                return {};
            progress = static_cast<int>(bytes / 1048576);
        }
    }
    if (file.empty())
        return wstring(txt.begin(), txt.end());
    out.close();
    return out ? L"ok" : L"";
}
inline wstring latest() {
    const wstring base = L"/brave/brave-browser/releases/";
    auto url = transfer(base + L"latest", {}, true);
    for (auto prefix : {L"https://github.com" + base + L"tag/", base + L"tag/"}) {
        if (url.find(prefix) != 0)
            continue;
        auto v = url.substr(prefix.size());
        if (validVersion(v))
            return v;
    }
    return {};
}
inline wstring sha256(const fs::path &p) {
    BCRYPT_ALG_HANDLE alg = nullptr;
    BCRYPT_HASH_HANDLE hash = nullptr;
    if (BCryptOpenAlgorithmProvider(&alg, BCRYPT_SHA256_ALGORITHM, nullptr, 0) != 0)
        return {};
    wstring result;
    if (BCryptCreateHash(alg, &hash, nullptr, 0, nullptr, 0, 0) == 0) {
        std::ifstream in(p, std::ios::binary);
        vector<char> buf(131072);
        BYTE bytes[32]{};
        while (in) {
            in.read(buf.data(), buf.size());
            if (in.gcount() && BCryptHashData(hash, reinterpret_cast<BYTE *>(buf.data()),
                                              static_cast<ULONG>(in.gcount()), 0) != 0) {
                in.setstate(std::ios::badbit);
                break;
            }
        }
        if (in.eof() && !in.bad() && BCryptFinishHash(hash, bytes, 32, 0) == 0) {
            for (auto b : bytes) {
                const wchar_t *hex = L"0123456789abcdef";
                result += hex[b >> 4];
                result += hex[b & 15];
            }
        }
        BCryptDestroyHash(hash);
    }
    BCryptCloseAlgorithmProvider(alg, 0);
    return result;
}
inline bool unpack(const fs::path &zip, const fs::path &dir) {
    wchar_t system[MAX_PATH] = {};
    if (!GetSystemDirectoryW(system, MAX_PATH))
        return false;
    auto tar = fs::path(system) / L"tar.exe";
    if (!existsFile(tar))
        return false;
    wstring cmd = quote(tar.wstring()) + L" -xf " + quote(zip.wstring()) + L" -C " + quote(dir.wstring());
    STARTUPINFOW si{};
    si.cb = sizeof(si);
    PROCESS_INFORMATION pi{};
    if (!CreateProcessW(tar.c_str(), cmd.data(), nullptr, nullptr, FALSE, CREATE_NO_WINDOW, nullptr, system,
                        &si, &pi))
        return false;
    Handle process = pi.hProcess, thread = pi.hThread;
    if (WaitForSingleObject(process, 240000) != WAIT_OBJECT_0)
        return false;
    DWORD result = 1;
    return GetExitCodeProcess(process, &result) && !result;
}
inline wstring install(const wstring &v) {
    if (elevated() || !validVersion(v) || dataDir().empty())
        return L"Не удалось определить версию Brave.";
    auto root = dataDir() / L"runtime", folder = root / v;
    auto path = L"/brave/brave-browser/releases/download/" + v + L"/brave-" + v + L"-win32-x64.zip";
    auto digest = lower(transfer(path + L".sha256").substr(0, 64));
    if (digest.size() != 64 || digest.find_first_not_of(L"0123456789abcdef") != wstring::npos)
        return L"GitHub не вернул контрольную сумму Brave. Проверь подключение.";
    fs::create_directories(root);
    auto tmp = root / (L"download-" + to_wstring(GetTickCount64()));
    if (!fs::create_directory(tmp))
        return L"Папка загрузки недоступна.";
    struct Cleanup {
        fs::path p;
        ~Cleanup() {
            std::error_code ec;
            fs::remove_all(p, ec);
        }
    } cleanup{tmp};
    auto zip = tmp / L"brave.zip", dir = tmp / L"files";
    fs::create_directory(dir);
    if (transfer(path, zip).empty())
        return L"Загрузка не завершена. Проверь интернет и свободное место.";
    progress = -1;
    if (cancel || sha256(zip) != digest)
        return L"SHA-256 архива Brave не совпал. Загрузка отменена.";
    progress = -2;
    if (!unpack(zip, dir))
        return L"Не удалось распаковать Brave. Проверь доступность tar.exe в Windows.";
    if (cancel || !trustedFile(dir / L"brave.exe"))
        return L"Подпись brave.exe не подтверждена. Запуск отменён.";
    if (fs::exists(folder)) {
        if (!trustedFile(folder / L"brave.exe"))
            return L"Проверь папку ForTube в LocalAppData. Копия Brave повреждена.";
    } else
        fs::rename(dir, folder);
    auto next = root / L"current.tmp";
    std::ofstream file(next);
    file << std::string(v.begin(), v.end());
    file.close();
    if (!file || !MoveFileExW(next.c_str(), (root / L"current").c_str(),
                              MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH))
        return L"Windows не смогла сохранить версию Brave.";
    return {};
}
} // namespace runtime
} // namespace ft
