#include "../src/draw.hpp"
#include "../src/player.hpp"
#include "browser.hpp"
#include <iostream>
using namespace ft;
#define REQUIRE(c)                                                                                           \
    do {                                                                                                     \
        if (!(c)) {                                                                                          \
            std::cerr << "FAILED " << #c << " line " << __LINE__ << " winerr " << GetLastError()             \
                      << std::endl;                                                                          \
            return 1;                                                                                        \
        }                                                                                                    \
    } while (false)

int wmain(int argc, wchar_t **argv) {
    if (argc == 2 && wstring(argv[1]) == L"--stand-in") {
        Sleep(45000);
        return 0;
    }
    GraphicsSession draw;
    REQUIRE(draw.token);
    // No browser, private user data, real game or running app is used as a termination target.
    std::cout << "standalone check process WS (bytes): " << ram(GetCurrentProcess()) << std::endl;
    REQUIRE(!safePath(L"C:\\Windows\\System32\\chrome.exe"));
    REQUIRE(!safePath(L"C:\\Users\\Me\\AppData\\Local\\ForTube\\runtime\\v1.2.3\\brave.exe"));
    REQUIRE(!safePath(L"C:\\Games\\browser.exe"));
    REQUIRE(confirmedStop(nullptr, 1) == 0);
    REQUIRE(fraction(10000000, 1000, 20) == 5.0);
    auto tmp = fs::absolute(L"out") /
               (L"fixture-" + to_wstring(GetCurrentProcessId()) + L"-" + to_wstring(GetTickCount64()));
    REQUIRE(fs::create_directory(tmp));
    auto fake = tmp / L"chrome.exe";
    fs::copy_file(selfPath(), fake);
    {
        std::ofstream f(tmp / L"hash");
        f << "abc";
    }
    REQUIRE(runtime::sha256(tmp / L"hash") ==
            L"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    Handle job = CreateJobObjectW(nullptr, nullptr);
    REQUIRE(job);
    auto args = quote(fake.wstring()) + L" --stand-in";
    PROCESS_INFORMATION web{}, normal{};
    STARTUPINFOW si{};
    si.cb = sizeof(si);
    REQUIRE(launchInJob(job, fake, args, web));
    REQUIRE(CreateProcessW(fake.c_str(), args.data(), nullptr, nullptr, FALSE, CREATE_NO_WINDOW, nullptr,
                           nullptr, &si, &normal));
    Handle wh = web.hProcess, nh = normal.hProcess, wt = web.hThread, nt = normal.hThread;
    REQUIRE(WaitForSingleObject(wh, 250) == WAIT_TIMEOUT && WaitForSingleObject(nh, 0) == WAIT_TIMEOUT);
    REQUIRE(protectedProcess(wh, job));
    REQUIRE(!protectedProcess(nh, job));
    u64 b1 = 0, b2 = 0, c = 0;
    REQUIRE(times(wh, b1, c) && times(nh, b2, c));
    REQUIRE(!stopOne(job, {web.dwProcessId, b1, 0}));
    REQUIRE(!stopOne(job, {normal.dwProcessId, b2 + 1, 0}));
    REQUIRE(!stopOne(job, {normal.dwProcessId, b2, 1}));
    REQUIRE(!stopOne(nullptr, {normal.dwProcessId, b2, 0}));
    REQUIRE(WaitForSingleObject(nh, 0) == WAIT_TIMEOUT);
    if (session() != 0) {
        auto view = measure(job);
        bool found = false;
        for (auto &row : view.rows)
            for (auto &target : row.targets) {
                REQUIRE(target.pid != web.dwProcessId);
                if (target.pid == normal.dwProcessId)
                    found = true;
            }
        REQUIRE(found);
        REQUIRE(stopOne(job, {normal.dwProcessId, b2, 0}));
        REQUIRE(WaitForSingleObject(wh, 0) == WAIT_TIMEOUT);
        std::cout << "OK: normal fixture closed, ForTube job fixture stayed alive." << std::endl;
    } else {
        REQUIRE(!stopOne(job, {normal.dwProcessId, b2, 0}));
        REQUIRE(TerminateProcess(nh, 0));
        std::cout << "Session zero: verified service-session rejection instead of interactive termination."
                  << std::endl;
    }
    REQUIRE(TerminateProcess(wh, 0));
    WaitForSingleObject(wh, 2000);
    WaitForSingleObject(nh, 2000);
    if (GetEnvironmentVariableW(L"FORTUBE_TEST_BROWSER", nullptr, 0)) {
        REQUIRE(browserSmoke(tmp));
    }
    std::error_code ec;
    fs::remove_all(tmp, ec);
    auto page = samplePage();
    CLSID png = {0x557cf406, 0x1a04, 0x11d3, {0x9a, 0x73, 0x00, 0x00, 0xf8, 0x1e, 0xf3, 0x2e}};
    for (float scale : {1.f, 1.25f, 1.5f, 2.f}) {
        auto image = render(page, scale);
        REQUIRE(image->GetWidth() == unsigned(std::ceil(scale * W)));
        Gdiplus::Color pixel;
        REQUIRE(image->GetPixel(5, 5, &pixel) == Gdiplus::Ok);
        REQUIRE((pixel.GetValue() & 0xffffff) == ink);
        if (scale == 1.25f)
            REQUIRE(image->Save(L"out\\preview.png", &png, nullptr) == Gdiplus::Ok);
    }
    std::cout << "OK: native render at 100%, 125%, 150%, 200%. No real applications closed." << std::endl;
    return 0;
}
