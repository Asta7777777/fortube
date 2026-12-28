#pragma once
#include <algorithm>
#include <cstdint>
#include <map>
#include <set>
#include <string>
#include <vector>

namespace ft {
using std::wstring;
using u64 = std::uint64_t;
using Id = std::uint32_t;
using std::to_wstring;
using std::vector;

inline wstring lower(wstring s) {
    for (auto &c : s)
        if (c >= L'A' && c <= L'Z')
            c += 32;
    return s;
}
inline wstring leaf(const wstring &s) {
    return s.substr(s.find_last_of(L"\\/") + 1);
}
struct App {
    const wchar_t *name;
    const wchar_t *files;
    const wchar_t *mark;
    Id color;
};
// Exact file names only. No shell, anti-cheat, OS services, device drivers or generic runtimes.
inline const App catalog[] = {
    {L"Google Chrome", L"chrome.exe", L"C", 0x71afff},
    {L"Medal", L"medal.exe|medalencoder.exe|medalencoder64.exe|medalhelper.exe|medallauncher.exe", L"M",
     0xffad57},
    {L"Wallpaper Engine",
     L"wallpaper32.exe|wallpaper64.exe|wallpaperservice32.exe|wallpaperservice64.exe|webwallpaper32.exe|"
     L"webwallpaper64.exe",
     L"W", 0x6ecbfa},
    {L"Epic Games Launcher", L"epicgameslauncher.exe|epicwebhelper.exe", L"E", 0xd3d9e7},
    {L"Discord", L"discord.exe|discordptb.exe|discordcanary.exe", L"D", 0x9696ff},
    {L"Spotify", L"spotify.exe", L"S", 0x55db98},
    {L"Scope X", L"scopex.exe", L"X", 0xfd8871},
    {L"Microsoft Edge", L"msedge.exe", L"E", 0x66d8d1},
    {L"Brave", L"brave.exe", L"B", 0xff8962},
    {L"Firefox", L"firefox.exe", L"F", 0xffa051},
    {L"Opera", L"opera.exe|opera_crashreporter.exe", L"O", 0xff7388},
    {L"Vivaldi", L"vivaldi.exe", L"V", 0xff826e},
    {L"Yandex Browser", L"browser.exe", L"Я", 0xff8367},
    {L"Arc", L"arc.exe", L"A", 0xf5aeca},
    {L"Waterfox", L"waterfox.exe", L"W", 0x6bb2fc},
    {L"LibreWolf", L"librewolf.exe", L"L", 0x72cafe},
    {L"Zen Browser", L"zen.exe", L"Z", 0xf9ac6a},
    {L"Slack", L"slack.exe", L"S", 0xea91c8},
    {L"Microsoft Teams", L"teams.exe|ms-teams.exe", L"T", 0x959bff},
    {L"Telegram", L"telegram.exe", L"T", 0x79c6ff},
    {L"WhatsApp", L"whatsapp.exe", L"W", 0x57d998},
    {L"Signal", L"signal.exe", L"S", 0x74a7fd},
    {L"Zoom", L"zoom.exe", L"Z", 0x7ab5ff},
    {L"Viber", L"viber.exe", L"V", 0xc392ff},
    {L"Guilded", L"guilded.exe", L"G", 0xffd06a},
    {L"TeamSpeak", L"ts3client_win64.exe|ts3client_win32.exe|teamspeak.exe", L"T", 0x81b3ff},
    {L"Mumble", L"mumble.exe", L"M", 0x7cb6ed},
    {L"Element", L"element.exe", L"E", 0x6be6b2},
    {L"Steam", L"steam.exe|steamwebhelper.exe|gameoverlayui.exe", L"S", 0x77b4ef},
    {L"Battle.net", L"battle.net.exe|battle.net helper.exe", L"B", 0x79bcff},
    {L"EA app", L"eadesktop.exe|eacefsubprocess.exe", L"EA", 0xff8f72},
    {L"Ubisoft Connect", L"ubisoftconnect.exe|uplaywebcore.exe", L"U", 0xa3aaff},
    {L"GOG Galaxy", L"galaxyclient.exe|galaxyclient helper.exe|galaxyclient helper (renderer).exe", L"G",
     0xcc9af9},
    {L"Riot Client", L"riotclientux.exe|riotclientuxrender.exe|riotclientservices.exe", L"R", 0xff7784},
    {L"Rockstar Games", L"socialclubhelper.exe|rockstarservicehelper.exe", L"R", 0xffbd62},
    {L"Xbox", L"xboxpcapp.exe|xboxapp.exe", L"X", 0x7ae39a},
    {L"Overwolf",
     L"overwolf.exe|overwolfbrowser.exe|overwolflauncher.exe|overwolfhelper.exe|overwolfhelper64.exe", L"O",
     0xed99a8},
    {L"CurseForge", L"curseforge.exe", L"C", 0xff915f},
    {L"Faceit", L"faceit.exe", L"F", 0xff9861},
    {L"Prism Launcher", L"prismlauncher.exe", L"P", 0x69d3dd},
    {L"Minecraft Launcher", L"minecraftlauncher.exe", L"M", 0xa7dd71},
    {L"Lunar Client", L"lunar client.exe|lunarclient.exe", L"L", 0xb499fb},
    {L"Modrinth", L"modrinth app.exe", L"M", 0x66dfaa},
    {L"OBS Studio", L"obs64.exe|obs32.exe|obs-browser-page.exe", L"O", 0xc3b4ff},
    {L"Streamlabs", L"streamlabs desktop.exe|streamlabs obs.exe", L"S", 0x7ee4d9},
    {L"Outplayed", L"outplayed.exe", L"O", 0xbb9afa},
    {L"SteelSeries GG", L"steelseriesgg.exe|steelseriesggclient.exe|steelseriescapture.exe", L"G", 0xd3dfea},
    {L"Bandicam", L"bdcam.exe|bandicam.exe", L"B", 0xff9383},
    {L"ShareX", L"sharex.exe", L"S", 0x81bff9},
    {L"Discord overlay", L"discordhookhelper64.exe|discordhookhelper.exe", L"D", 0x9898ff},
    {L"Crosshair X", L"crosshairx.exe|crosshair x.exe", L"X", 0xfc9b75},
    {L"Lively Wallpaper",
     L"lively.exe|lively.ui.winui.exe|lively.playercefsharp.exe|lively.playermpv.exe|lively.wallpaper.exe",
     L"L", 0x88c8ff},
    {L"Rainmeter", L"rainmeter.exe", L"R", 0x6fc8f5},
    {L"PowerToys", L"powertoys.exe|powertoys.powerlauncher.exe|powertoys.awake.exe|powertoys.peek.ui.exe",
     L"P", 0xffbe6d},
    {L"VLC", L"vlc.exe", L"V", 0xffae5f},
    {L"mpv", L"mpv.exe", L"M", 0xd99bf1},
    {L"MusicBee", L"musicbee.exe", L"M", 0xffcd6a},
    {L"Apple Music", L"applemusic.exe", L"A", 0xff7c98},
    {L"iTunes", L"itunes.exe", L"i", 0xffb7e0},
    {L"TIDAL", L"tidal.exe", L"T", 0xd1d7ec},
    {L"Deezer", L"deezer.exe", L"D", 0xac96ff},
    {L"Yandex Music", L"yandexmusic.exe|yandex music.exe", L"Я", 0xffcc66},
    {L"Plex", L"plex.exe|plexamp.exe", L"P", 0xffb65d},
    {L"Netflix", L"netflix.exe", L"N", 0xff7d7a},
    {L"Notion", L"notion.exe", L"N", 0xd9dfe9},
    {L"Obsidian", L"obsidian.exe", L"O", 0xcb9eff},
    {L"Figma", L"figma.exe|figma_agent.exe", L"F", 0xfeae82},
    {L"CapCut", L"capcut.exe", L"C", 0xcbdae9},
    {L"Canva", L"canva.exe", L"C", 0x67d5f8},
    {L"ChatGPT", L"chatgpt.exe", L"G", 0x92e4c4},
    {L"Claude", L"claude.exe", L"C", 0xfa997c},
    {L"VS Code", L"code.exe|code - insiders.exe", L"V", 0x7ec5ff},
    {L"Cursor", L"cursor.exe", L"C", 0xd7d8f6},
    {L"GitHub Desktop", L"githubdesktop.exe", L"G", 0xa992f9},
    {L"Postman", L"postman.exe", L"P", 0xff9372},
    {L"Dropbox", L"dropbox.exe", L"D", 0x7fafff},
    {L"Google Drive", L"googledrivefs.exe", L"G", 0x73ddaa},
    {L"OneDrive", L"onedrive.exe", L"O", 0x8bc3ff}};
inline const std::map<wstring, int> &fileIndex() {
    static const auto idx = []() {
        std::map<wstring, int> table;
        int i = 0;
        for (auto &app : catalog) {
            wstring files = app.files;
            for (size_t p = 0;;) {
                auto end = files.find(L'|', p);
                table.emplace(files.substr(p, end - p), i);
                if (end == wstring::npos)
                    break;
                p = end + 1;
            }
            ++i;
        }
        return table;
    }();
    return idx;
}
inline int appFor(const wstring &name) {
    auto it = fileIndex().find(lower(name));
    return it == fileIndex().end() ? -1 : it->second;
}
inline bool isGame(const wstring &name) {
    auto n = lower(name);
    return n == L"fortniteclient-win64-shipping.exe" || n == L"fortniteclient-win64-shipping_eac_eos.exe" ||
           n == L"fortniteclient-win64-shipping_be.exe";
}
// Rising edge with a delay for launchers. Never treat a single missed poll as a new match.
struct Watch {
    int up = 0, down = 0;
    bool offered = false;
    bool tick(bool playing, bool enabled) {
        if (!playing) {
            up = 0;
            if (down < 6 && ++down == 6)
                offered = false;
            return false;
        }
        down = 0;
        if (up < 3)
            ++up;
        if (!enabled || offered || up < 3)
            return false;
        offered = true;
        return true;
    }
};
struct Target {
    Id pid{};
    u64 born{};
    int app = -1;
    bool operator==(const Target &b) const { return pid == b.pid && born == b.born && app == b.app; }
};
struct Row {
    int app = -1;
    u64 bytes = 0;
    double cpu = -1, gpu = -1;
    vector<Target> targets;
};
struct View {
    vector<Row> rows;
    u64 total = 0, free = 0, self = 0, player = 0;
    bool game = false;
};
enum class Column { Ram, Cpu, Gpu };
inline void order(vector<Row> &rs, Column by) {
    std::sort(rs.begin(), rs.end(), [by](const Row &a, const Row &b) {
        if (by == Column::Gpu && a.gpu != b.gpu)
            return a.gpu > b.gpu;
        if (by == Column::Cpu && a.cpu != b.cpu)
            return a.cpu > b.cpu;
        if (a.bytes != b.bytes)
            return a.bytes > b.bytes;
        return a.app < b.app;
    });
}
// Preserve selections only for the exact process set that the user reviewed.
inline bool unchanged(const Row &a, const Row &b) {
    return a.app == b.app && a.targets == b.targets;
}
inline bool validVersion(const wstring &s) {
    if (s.size() < 6 || s.size() > 32 || s[0] != L'v')
        return false;
    int dots = 0, n = 0;
    for (size_t i = 1; i < s.size(); i++) {
        if (s[i] == L'.' && n > 0) {
            ++dots;
            n = 0;
        } else if (s[i] >= L'0' && s[i] <= L'9')
            ++n;
        else
            return false;
    }
    return dots == 2 && n > 0;
}
} // namespace ft
