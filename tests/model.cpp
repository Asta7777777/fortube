#include "../src/view.hpp"
#include <cassert>
#include <iostream>
using namespace ft;
int main() {
    size_t names = 0;
    for (const App &a : catalog) {
        auto s = wstring(a.files);
        names += 1 + std::count(s.begin(), s.end(), L'|');
        assert(!s.empty() && wcslen(a.name) > 0);
        for (auto c : s)
            assert((c > 31 && c <= 127) || (c >= 0x410 && c < 0x450));
    }
    assert(names == fileIndex().size());
    for (const auto &[name, id] : fileIndex()) {
        assert(name.size() > 4 && name.substr(name.size() - 4) == L".exe" && !isGame(name));
        assert(id >= 0 && id < (int)std::size(catalog));
    }
    assert(appFor(L"cHrOmE.eXe") == 0 && appFor(L"MedalEncoder.exe") == 1);
    assert(appFor(L"EpicWebHelper.exe") == appFor(L"EpicGamesLauncher.exe"));
    for (auto n :
         {L"FortniteClient-Win64-Shipping.exe", L"EasyAntiCheat_EOS.exe", L"explorer.exe", L"MsMpEng.exe",
          L"System", L"ForTube.exe", L"svchost.exe", L"services.exe", L"csrss.exe", L"cmd.exe",
          L"NotChrome.exe", L"nvidia container.exe", L"powershell.exe", L"steamservice.exe", L"lsass.exe"})
        assert(appFor(n) < 0);
    assert(isGame(L"FORTNITECLIENT-WIN64-SHIPPING.EXE"));
    assert(!isGame(L"FortniteLauncher.exe") && !isGame(L"EpicGamesLauncher.exe"));
    int count = 0;
    Watch w;
    for (int i = 0; i < 30; i++)
        count += w.tick(true, true);
    assert(count == 1);
    for (int i = 0; i < 5; i++)
        w.tick(false, true);
    for (int i = 0; i < 10; i++)
        count += w.tick(true, true);
    assert(count == 1);
    for (int i = 0; i < 6; i++)
        w.tick(false, true);
    for (int i = 0; i < 4; i++)
        count += w.tick(true, true);
    assert(count == 2);
    Watch off;
    for (int i = 0; i < 30; i++)
        assert(!off.tick(true, false));
    assert(validVersion(L"v1.101.68") && !validVersion(L"v1.2.3/../") && !validVersion(L"v1..3") &&
           !validVersion(L"v1.2.3-beta"));
    Page p;
    p.apply(samplePage().view);
    assert(p.selected.empty() && p.targets().empty() && p.hit(680, p.height() - 51) == noHit);
    assert(p.hit(45, 221) == 0);
    p.toggle(0);
    assert(p.targets().size() == 19);
    assert(p.hit(680, p.height() - 51) == forceBtn);
    p.visible = 3;
    p.scroll(500);
    assert(p.offset == 4 && p.hit(60, 225) == 4);
    order(p.view.rows, Column::Gpu);
    assert(p.view.rows[0].app == 1 && p.targets().size() == 19);
    p.busy = true;
    p.toggle(0);
    assert(p.selected.size() == 1 && p.hit(650, p.height() - 46) == noHit);
    p.busy = false;
    p.apply(samplePage().view);
    assert(p.selected.empty());
    std::cout << "OK model: " << std::size(catalog) << " app groups, " << names
              << " executable names. Guards, watch, selection and layout passed.\n";
}
