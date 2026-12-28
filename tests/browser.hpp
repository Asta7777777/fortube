#pragma once
#include "../src/player.hpp"
#include <iostream>
namespace ft {
// CI only. Open a blank app window with a disposable profile. No authentication,
// remote debugging, user profile, real YouTube account or user applications.
inline bool browserSmoke(const fs::path &tmp) {
    auto chrome = folder(FOLDERID_ProgramFiles) / L"Google\\Chrome\\Application\\chrome.exe";
    if (!existsFile(chrome))
        chrome = folder(FOLDERID_ProgramFilesX86) / L"Google\\Chrome\\Application\\chrome.exe";
    if (!existsFile(chrome))
        return false;
    Handle job = CreateJobObjectW(nullptr, nullptr);
    if (!job)
        return false;
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION lifetime{};
    lifetime.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    if (!SetInformationJobObject(job, JobObjectExtendedLimitInformation, &lifetime, sizeof(lifetime)))
        return false;
    const auto profile = tmp / L"empty profile";
    auto command =
        quote(chrome.wstring()) + L" --user-data-dir=" + quote(profile.wstring()) +
        L" --no-first-run --no-default-browser-check --disable-background-mode --disable-extensions"
        L" --disable-background-networking --app=about:blank";
    PROCESS_INFORMATION process{};
    if (!launchInJob(job, chrome, command, process))
        return false;
    Handle root = process.hProcess, thread = process.hThread;
    PlayerLookup lookup{job};
    for (int i = 0; i < 80 && !lookup.window; i++) {
        Sleep(250);
        EnumWindows(locatePlayer, reinterpret_cast<LPARAM>(&lookup));
    }
    JOBOBJECT_BASIC_ACCOUNTING_INFORMATION state{};
    if (!QueryInformationJobObject(job, JobObjectBasicAccountingInformation, &state, sizeof(state), nullptr))
        return false;
    std::cout << "Chrome smoke: window=" << (lookup.window != nullptr)
              << ", processes=" << state.ActiveProcesses << ", profile=" << fs::exists(profile) << std::endl;
    if (!lookup.window || !fs::exists(profile) || state.ActiveProcesses < 2)
        return false;
    auto snap = measure(job);
    for (auto &row : snap.rows)
        for (auto &t : row.targets) {
            Handle handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, t.pid);
            BOOL inside = FALSE;
            if (handle && IsProcessInJob(handle, job, &inside) && inside)
                return false;
        }
    PostMessageW(lookup.window, WM_CLOSE, 0, 0);
    WaitForSingleObject(root, 3000);
    std::cout << "OK: Chrome app-mode processes excluded. Measured blank player group: "
              << snap.player / 1048576 << " MiB." << std::endl;
    return snap.player > 0;
}
} // namespace ft
