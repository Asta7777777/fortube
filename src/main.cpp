#include "draw.hpp"
#include "player.hpp"
#include <windowsx.h>
#include "version.h"

namespace ft {
constexpr wchar_t prefs[] = L"Software\\ForTube";
constexpr wchar_t runKey[] = L"Software\\Microsoft\\Windows\\CurrentVersion\\Run";
constexpr UINT timerScan = 1, timerHelper = 2, timerNet = 3;
enum Choice { Review = 1, Video, Subs, WatchGame, AtLogin, Portable, Exit, About };
static const UINT taskbarCreated = RegisterWindowMessageW(L"TaskbarCreated");
struct Download {
    wstring version, error;
    bool checkOnly = false, openAfter = false, automatic = false;
};
struct Controller {
    HWND window = nullptr;
    Page page;
    Handle video = CreateJobObjectW(nullptr, jobName);
    float scale = 1;
    Watch detection;
    bool enabled = true, demo = false, down = false, tracking = false, net = false, closing = false,
         subs = false;
    int pressed = noHit;
    u64 ticket = 0;
    HANDLE helper = nullptr;
    vector<Target> plan;
    std::thread scanner, fetcher;
    std::unique_ptr<View> result;
    Download download;
    HICON icon = nullptr;
    void repaint() { InvalidateRect(window, nullptr, FALSE); }
    int alert(const wstring &message, UINT flags = MB_ICONINFORMATION | MB_OK) {
        return MessageBoxW(IsWindowVisible(window) ? window : nullptr, message.c_str(), L"ForTube",
                           flags | MB_SETFOREGROUND);
    }
    void tray(DWORD action, const wstring &message = L"") {
        NOTIFYICONDATAW t{};
        t.cbSize = sizeof(t);
        t.hWnd = window;
        t.uID = 1;
        t.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
        t.uCallbackMessage = WM_TRAY;
        t.hIcon = icon;
        const wchar_t *tip =
            enabled ? L"ForTube   /   Следим за запуском Fortnite" : L"ForTube   /   Наблюдение выключено";
        StringCchCopyW(t.szTip, 128, tip);
        if (!message.empty()) {
            t.uFlags |= NIF_INFO;
            t.dwInfoFlags = NIIF_INFO;
            StringCchCopyW(t.szInfoTitle, 64, L"ForTube");
            StringCchCopyW(t.szInfo, 256, message.c_str());
        }
        Shell_NotifyIconW(action, &t);
    }
    void position(HMONITOR monitor, UINT dpi) {
        MONITORINFO m{};
        m.cbSize = sizeof(m);
        GetMonitorInfoW(monitor, &m);
        auto r = m.rcWork;
        int w = r.right - r.left, h = r.bottom - r.top;
        scale =
            std::max(.4f, std::min({dpi / 96.f, (w - 18) / float(W), (h - 24) / float(fixed + 3 * rowH)}));
        page.visible = std::clamp((int((h - 24) / scale) - fixed) / rowH, 3, 7);
        page.scroll(page.offset);
        int width = int(std::ceil(scale * W)), height = int(std::ceil(scale * page.height()));
        SetWindowPos(window, nullptr, r.left + (w - width) / 2, r.top + (h - height) / 2, width, height,
                     SWP_NOZORDER | SWP_NOACTIVATE);
    }
    void inspect(const wstring &status = L"") {
        if (page.busy || page.sampling || demo || closing)
            return;
        page.status = status;
        page.sampling = true;
        page.selected.clear();
        page.focus = page.hover = -1;
        pressed = noHit;
        repaint();
        if (scanner.joinable())
            scanner.join();
        scanner = std::thread([this] {
            try {
                result = std::make_unique<View>(measure(video));
            } catch (...) {
                result.reset();
            }
            PostMessageW(window, WM_SCAN, 0, 0);
        });
    }
    void show(bool automatic = false) {
        if (!IsWindowVisible(window)) {
            POINT point{};
            GetCursorPos(&point);
            position(MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST), GetDpiForWindow(window));
            if (!demo) {
                page.view = {};
                page.view.game = automatic;
            }
            ShowWindow(window, automatic ? SW_SHOWNOACTIVATE : SW_SHOW);
        }
        if (!automatic)
            SetForegroundWindow(window);
        else {
            SetWindowPos(window, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            SetWindowPos(window, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            FLASHWINFO f{sizeof(f), window, FLASHW_TRAY, 4, 0};
            FlashWindowEx(&f);
            tray(NIM_MODIFY, L"Fortnite запущен. Нажми здесь, чтобы выбрать приложения.");
        }
        if (!page.busy && page.selected.empty())
            inspect();
        repaint();
    }
    void hide() {
        if (page.busy)
            return;
        if (demo) {
            DestroyWindow(window);
            return;
        }
        page.selected.clear();
        page.view.rows.clear();
        page.focus = -1;
        page.hover = -1;
        ShowWindow(window, SW_HIDE);
    }
    void confirm() {
        if (demo) {
            alert(L"Это пример. Никакие приложения не будут закрыты.");
            return;
        }
        if (page.sampling || page.busy || closing)
            return;
        plan = page.targets();
        if (plan.empty())
            return;
        if (plan.size() > maxTargets) {
            alert(L"Выбери меньше приложений за один раз.");
            return;
        }
        if (BCryptGenRandom(nullptr, reinterpret_cast<PUCHAR>(&ticket), sizeof(ticket),
                            BCRYPT_USE_SYSTEM_PREFERRED_RNG) != 0 ||
            !ticket) {
            alert(L"Не удалось подтвердить выбор. Ничего не закрыто.");
            return;
        }
        page.busy = true;
        page.hover = -1;
        page.status = L"Подтверди завершение в окне Windows";
        repaint();
        auto path = selfPath();
        auto args = L"--apply " + to_wstring(reinterpret_cast<UINT_PTR>(window)) + L" " + to_wstring(ticket);
        SHELLEXECUTEINFOW op{};
        op.cbSize = sizeof(op);
        op.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
        op.hwnd = window;
        op.lpVerb = L"runas";
        op.lpFile = path.c_str();
        op.lpParameters = args.c_str();
        op.nShow = SW_HIDE;
        if (!ShellExecuteExW(&op) || !op.hProcess) {
            page.busy = false;
            ticket = 0;
            plan.clear();
            page.status = L"Завершение отменено. Ничего не закрыто.";
            repaint();
            return;
        }
        helper = op.hProcess;
        SetTimer(window, timerHelper, 120, nullptr);
        page.status = L"Проверяем выбранные процессы…";
        repaint();
    }
    LRESULT requested(WPARAM i, LPARAM request) const {
        if (!page.busy || !ticket || static_cast<u64>(request) != ticket || i > 2 * plan.size())
            return 0;
        if (!i)
            return LRESULT(plan.size());
        const auto &t = plan[(i - 1) / 2];
        if (!(i % 2))
            return static_cast<LRESULT>(t.born);
        return static_cast<LRESULT>((u64(t.app) << 32) | t.pid);
    }
    void completed() {
        if (!helper || WaitForSingleObject(helper, 0) != WAIT_OBJECT_0)
            return;
        KillTimer(window, timerHelper);
        DWORD code = 0;
        GetExitCodeProcess(helper, &code);
        CloseHandle(helper);
        helper = nullptr;
        page.busy = false;
        ticket = 0;
        auto count = plan.size();
        plan.clear();
        page.selected.clear();
        if (!code || code > count + 1) {
            inspect(L"Не удалось подтвердить завершение. Список обновлён.");
            return;
        }
        auto msg = L"Завершено процессов  " + to_wstring(code - 1) + L" из " + to_wstring(count);
        if (code - 1 < count)
            msg += L"   /   Остальные уже вышли или защищены";
        inspect(msg);
    }
    void checkGame() {
        if (demo || closing || !enabled)
            return;
        bool playing = fortnite();
        if (detection.tick(playing, true)) {
            if (!IsWindowVisible(window))
                show(true);
            else {
                page.view.game = true;
                repaint();
            }
        } else if (!playing && detection.down == 6 && page.view.game) {
            page.view.game = false;
            repaint();
        }
    }
    bool autostart() {
        return regString(HKEY_CURRENT_USER, runKey, L"ForTube") == quote(selfPath()) + L" --watch";
    }
    void startup() {
        LSTATUS ok;
        if (autostart())
            ok = RegDeleteKeyValueW(HKEY_CURRENT_USER, runKey, L"ForTube");
        else {
            auto text = quote(selfPath()) + L" --watch";
            ok = RegSetKeyValueW(HKEY_CURRENT_USER, runKey, L"ForTube", REG_SZ, text.c_str(),
                                 DWORD((text.size() + 1) * sizeof(wchar_t)));
        }
        if (ok != ERROR_SUCCESS)
            alert(L"Windows не сохранила настройку автозапуска.");
    }
    void portable(bool launch, bool automatic = false, const wstring &v = L"") {
        if (net || closing)
            return;
        net = true;
        runtime::cancel = false;
        runtime::progress = 0;
        download = {v, {}, v.empty(), launch, automatic};
        if (fetcher.joinable())
            fetcher.join();
        fetcher = std::thread([this] {
            try {
                if (download.checkOnly)
                    download.version = runtime::latest();
                else
                    download.error = runtime::install(download.version);
            } catch (...) {
                download.error =
                    L"Не получилось подготовить Brave. Проверь доступ к сети и папке LocalAppData.";
            }
            PostMessageW(window, WM_FETCH, 0, 0);
        });
        if (!automatic) {
            if (!IsWindowVisible(window))
                show();
            SetTimer(window, timerNet, 400, nullptr);
            progress();
        }
    }
    void progress() {
        if (!net)
            return;
        int n = runtime::progress;
        page.status = runtime::cancel      ? L"Отменяем загрузку…"
                      : download.checkOnly ? L"Проверяем версию Brave…"
                      : n < 0 ? (n == -1 ? L"Проверяем SHA-256…" : L"Распаковываем и проверяем подпись…")
                              : L"Загрузка Brave   /   " + to_wstring(n) + L" МБ   /   Отмена через меню";
        repaint();
    }
    void fetched() {
        if (fetcher.joinable())
            fetcher.join();
        net = false;
        KillTimer(window, timerNet);
        if (closing) {
            DestroyWindow(window);
            return;
        }
        if (!download.automatic)
            page.status.clear();
        repaint();
        if (runtime::cancel)
            return;
        if (!download.error.empty()) {
            alert(download.error, MB_ICONWARNING);
            return;
        }
        if (download.checkOnly) {
            auto v = download.version;
            if (v.empty()) {
                if (!download.automatic)
                    alert(L"Не удалось проверить релиз Brave на GitHub. Проверь сеть и повтори позже.");
                return;
            }
            if (portableVersion() == v && findEngine().id == L"private-brave") {
                if (!download.automatic)
                    alert(L"Установлена последняя стабильная версия Brave.");
                return;
            }
            wstring prompt =
                L"Скачать Brave " + v +
                L" с GitHub для окна YouTube?\n\nОколо 250 МБ для загрузки, до 1 ГБ для распаковки. Файлы "
                L"останутся только в папке ForTube. Системный браузер не изменится.";
            if (alert(prompt, MB_YESNO | MB_ICONQUESTION) == IDYES)
                portable(download.openAfter, false, v);
            return;
        }
        if (download.openAfter)
            play(subs, false);
        else
            alert(L"Готово. Новая версия заработает при следующем запуске окна YouTube.");
    }
    void play(bool subscriptions = false, bool check = true) {
        if (demo || closing)
            return;
        if (!subscriptions && focusPlayer(video))
            return;
        auto engine = findEngine();
        if (!engine) {
            if (net) {
                show();
                return;
            }
            subs = subscriptions;
            portable(true);
            return;
        }
        if (!openPlayer(engine, video, subscriptions)) {
            alert(L"Не удалось открыть отдельное окно YouTube. В меню можно загрузить локальную копию Brave.",
                  MB_ICONWARNING);
            return;
        }
        if (check && engine.id == L"private-brave" && !net)
            portable(false, true);
    }
    void quit() {
        if (page.busy)
            return;
        if (net) {
            runtime::cancel = true;
            closing = true;
            ShowWindow(window, SW_HIDE);
            return;
        }
        DestroyWindow(window);
    }
    void menu(POINT pt) {
        if (page.busy || demo)
            return;
        HMENU m = CreatePopupMenu();
        auto add = [&](UINT id, const wchar_t *name, bool checked = false) {
            AppendMenuW(m, MF_STRING | (checked ? MF_CHECKED : 0), id, name);
        };
        add(Review, L"Фоновые приложения");
        add(Video, L"Открыть YouTube");
        add(Subs, L"Мои подписки");
        AppendMenuW(m, MF_SEPARATOR, 0, nullptr);
        add(WatchGame, L"Спрашивать при запуске Fortnite", enabled);
        add(AtLogin, L"Запускать в трее вместе с Windows", autostart());
        add(Portable, net ? L"Отменить загрузку Brave" : L"Отдельная копия Brave — загрузить или обновить");
        AppendMenuW(m, MF_SEPARATOR, 0, nullptr);
        add(About, L"О ForTube");
        add(Exit, L"Выйти из ForTube");
        SetForegroundWindow(window);
        auto cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_RIGHTALIGN, pt.x, pt.y, 0, window,
                                  nullptr);
        DestroyMenu(m);
        PostMessageW(window, WM_NULL, 0, 0);
        switch (cmd) {
        case Review:
            show();
            break;
        case Video:
            play();
            break;
        case Subs:
            play(true);
            break;
        case AtLogin:
            startup();
            break;
        case WatchGame: {
            enabled = !enabled;
            detection = {};
            DWORD n = enabled ? 1 : 0;
            if (RegSetKeyValueW(HKEY_CURRENT_USER, prefs, L"Watch", REG_DWORD, &n, sizeof(n)) !=
                ERROR_SUCCESS)
                alert(L"Настройка сохранена только до выхода.");
            tray(NIM_MODIFY);
            break;
        }
        case Portable:
            if (net)
                runtime::cancel = true;
            else
                portable(false);
            break;
        case About:
            alert(
                L"ForTube  " FT_VERSION_W L"    /    Windows x64\n\nДвойной щелчок по значку открывает "
                                          L"YouTube. Один щелчок показывает приложения. Закрытие окна "
                                          L"оставляет ForTube в трее.\n\nF5 обновляет показатели и "
                                          L"сбрасывает выбор. Стрелки и пробел выделяют строки. Esc скрывает "
                                          L"список.\n\nВ списке только известные приложения текущего "
                                          L"пользователя. GPU показывает самый занятый блок, RAM — оценку "
                                          L"памяти. Завершение принудительное, сохрани работу заранее.");
            break;
        case Exit:
            quit();
            break;
        }
    }
    void action(int hit, int y) {
        if (hit == noHit || page.busy)
            return;
        if (hit >= 0 && hit < int(page.view.rows.size())) {
            page.toggle(hit);
            page.focus = hit;
        } else
            switch (hit) {
            case closeBtn:
            case skipBtn:
                hide();
                return;
            case resetBtn:
                page.selected.clear();
                break;
            case moreBtn: {
                POINT pt{};
                GetCursorPos(&pt);
                menu(pt);
                return;
            }
            case tubeBtn:
                play();
                return;
            case forceBtn:
                confirm();
                return;
            case refreshBtn:
                inspect();
                return;
            case trackBtn:
                page.scroll((y - top) * page.remaining() / (rowH * page.visible));
                break;
            case ramBtn:
            case cpuBtn:
            case gpuBtn:
                page.sort = hit == ramBtn ? Column::Ram : hit == cpuBtn ? Column::Cpu : Column::Gpu;
                order(page.view.rows, page.sort);
                page.scroll(0);
                page.focus = -1;
                break;
            }
        if (page.selected.count(3))
            page.status = L"Закрытие Epic может прервать загрузку или сеанс игры";
        else
            page.status.clear();
        repaint();
    }
    void key(WPARAM k) {
        if (page.busy)
            return;
        if (k == VK_ESCAPE) {
            hide();
            return;
        }
        if (k == VK_F5) {
            inspect();
            return;
        }
        if (k == VK_F2) {
            play();
            return;
        }
        if (page.sampling || page.view.rows.empty())
            return;
        int &i = page.focus;
        if (k == VK_SPACE) {
            if (i >= 0)
                action(i, 0);
            return;
        }
        if (k == VK_DOWN || k == VK_UP || k == VK_HOME || k == VK_END || k == VK_PRIOR || k == VK_NEXT) {
            if (k == VK_HOME)
                i = 0;
            else if (k == VK_END)
                i = int(page.view.rows.size()) - 1;
            else
                i = std::clamp(i + (k == VK_DOWN   ? 1
                                    : k == VK_UP   ? -1
                                    : k == VK_NEXT ? page.visible
                                                   : -page.visible),
                               0, int(page.view.rows.size()) - 1);
            page.scroll(std::clamp(page.offset, i - page.visible + 1, i));
            repaint();
        }
    }
    LRESULT message(UINT msg, WPARAM wp, LPARAM lp) {
        int x = int(GET_X_LPARAM(lp) / scale), y = int(GET_Y_LPARAM(lp) / scale);
        if (msg == taskbarCreated && !demo) {
            tray(NIM_ADD);
            return 0;
        }
        switch (msg) {
        case WM_OPEN:
            if (wp == 1)
                show();
            else if (!wp)
                play();
            return 0;
        case WM_TRAY:
            if (lp == WM_RBUTTONUP) {
                POINT pt;
                GetCursorPos(&pt);
                menu(pt);
            }
            if (lp == WM_LBUTTONUP) {
                SetTimer(window, 6, GetDoubleClickTime(), nullptr);
            }
            if (lp == WM_LBUTTONDBLCLK) {
                KillTimer(window, 6);
                down = true;
                play();
            }
            if (lp == WM_LBUTTONUP && down) {
                down = false;
                KillTimer(window, 6);
            }
            if (lp == NIN_BALLOONUSERCLICK)
                show();
            return 0;
        case WM_TIMER:
            if (wp == timerScan)
                checkGame();
            if (wp == timerNet)
                progress();
            if (wp == timerHelper)
                completed();
            if (wp == 6) {
                KillTimer(window, 6);
                show();
            }
            return 0;
        case WM_REVIEW:
            return requested(wp, lp);
        case WM_FETCH:
            fetched();
            return 0;
        case WM_SCAN:
            if (scanner.joinable())
                scanner.join();
            if (result) {
                page.apply(std::move(*result));
                result.reset();
            } else {
                page.sampling = false;
                page.status = L"Ошибка измерения. Нажми F5 для повтора.";
            }
            repaint();
            return 0;
        case WM_DPICHANGED:
            position(MonitorFromRect(reinterpret_cast<RECT *>(lp), MONITOR_DEFAULTTONEAREST), HIWORD(wp));
            repaint();
            return 0;
        case WM_ERASEBKGND:
            return 1;
        case WM_PAINT: {
            PAINTSTRUCT ps;
            HDC dc = BeginPaint(window, &ps);
            {
                auto b = render(page, scale);
                Gdiplus::Graphics target(dc);
                target.DrawImage(b.get(), 0, 0, int(b->GetWidth()), int(b->GetHeight()));
            }
            EndPaint(window, &ps);
            return 0;
        }
        case WM_LBUTTONDOWN:
            if (y < 52 && x < 594) {
                ReleaseCapture();
                SendMessageW(window, WM_NCLBUTTONDOWN, HTCAPTION, 0);
                return 0;
            }
            pressed = page.hit(x, y);
            if (pressed >= 0)
                SetCapture(window);
            return 0;
        case WM_LBUTTONUP: {
            int start = pressed;
            pressed = noHit;
            ReleaseCapture();
            if (start != noHit && start == page.hit(x, y))
                action(start, y);
            return 0;
        }
        case WM_CAPTURECHANGED:
            pressed = noHit;
            return 0;
        case WM_MOUSEMOVE: {
            if (!tracking) {
                TRACKMOUSEEVENT tm{sizeof(tm), TME_LEAVE, window, 0};
                TrackMouseEvent(&tm);
                tracking = true;
            }
            if (pressed == trackBtn && wp & MK_LBUTTON)
                page.scroll((y - top) * page.remaining() / (rowH * page.visible));
            auto hit = page.hit(x, y);
            if (page.hover != hit || pressed == trackBtn) {
                page.hover = hit;
                repaint();
            }
            SetCursor(LoadCursorW(nullptr, hit >= 0 ? IDC_HAND : IDC_ARROW));
            return 0;
        }
        case WM_MOUSELEAVE:
            tracking = false;
            page.hover = -1;
            repaint();
            return 0;
        case WM_MOUSEWHEEL:
            if (!page.busy) {
                auto delta = GET_WHEEL_DELTA_WPARAM(wp);
                page.scroll(page.offset + (delta > 0 ? -2 : 2));
                repaint();
            }
            return 0;
        case WM_KEYDOWN:
            key(wp);
            return 0;
        case WM_CLOSE:
            hide();
            return 0;
        case WM_QUERYENDSESSION:
            return TRUE;
        case WM_DESTROY:
            if (!demo)
                tray(NIM_DELETE);
            PostQuitMessage(0);
            return 0;
        }
        return DefWindowProcW(window, msg, wp, lp);
    }
    static LRESULT CALLBACK dispatch(HWND w, UINT m, WPARAM a, LPARAM b) {
        auto *c = reinterpret_cast<Controller *>(GetWindowLongPtrW(w, GWLP_USERDATA));
        if (m == WM_NCCREATE) {
            c = static_cast<Controller *>(reinterpret_cast<CREATESTRUCTW *>(b)->lpCreateParams);
            c->window = w;
            SetWindowLongPtrW(w, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(c));
        }
        if (!c)
            return DefWindowProcW(w, m, a, b);
        return c->message(m, a, b);
    }
    int start(HINSTANCE inst, const wstring &mode) {
        demo = mode == L"--demo";
        if (!video) {
            alert(L"Windows не создала защищённую группу для YouTube.");
            return 1;
        }
        GraphicsSession drawing;
        if (!drawing.token)
            return 1;
        WNDCLASSEXW wc{};
        wc.cbSize = sizeof(wc);
        wc.style = CS_DROPSHADOW;
        wc.lpfnWndProc = dispatch;
        wc.hInstance = inst;
        wc.lpszClassName = demo ? L"ForTube.Demo" : windowClass;
        wc.hIcon = icon = LoadIconW(inst, MAKEINTRESOURCEW(1));
        wc.hCursor = LoadCursorW(nullptr, IDC_ARROW);
        if (!RegisterClassExW(&wc) ||
            !CreateWindowExW(WS_EX_APPWINDOW, wc.lpszClassName, L"ForTube", WS_POPUP | WS_SYSMENU, 0, 0, W,
                             page.height(), nullptr, nullptr, inst, this))
            return 1;
        if (demo) {
            page = samplePage();
            page.status = L"Предпросмотр   /   Пример данных, завершение отключено";
            show();
        } else {
            DWORD n = 1, bytes = sizeof(n);
            if (RegGetValueW(HKEY_CURRENT_USER, prefs, L"Watch", RRF_RT_REG_DWORD, nullptr, &n, &bytes) ==
                ERROR_SUCCESS)
                enabled = n != 0;
            tray(NIM_ADD);
            SetTimer(window, timerScan, 2000, nullptr);
            if (mode == L"--review")
                show();
            else if (mode != L"--watch")
                play();
        }
        MSG msg{};
        while (GetMessageW(&msg, nullptr, 0, 0) > 0) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if (scanner.joinable())
            scanner.join();
        if (fetcher.joinable())
            fetcher.join();
        if (helper)
            CloseHandle(helper);
        return 0;
    }
};
} // namespace ft
int WINAPI wWinMain(HINSTANCE instance, HINSTANCE, LPWSTR, int) {
    using namespace ft;
    int count = 0;
    LPWSTR *args = CommandLineToArgvW(GetCommandLineW(), &count);
    if (!args)
        return 1;
    vector<wstring> argv(args, args + count);
    LocalFree(args);
    const auto mode = count > 1 ? argv[1] : L"";
    if (mode == L"--apply") {
        if (count != 4)
            return 0;
        auto owner = reinterpret_cast<HWND>(wcstoull(argv[2].c_str(), nullptr, 10));
        return confirmedStop(owner, wcstoull(argv[3].c_str(), nullptr, 10));
    }
    if (mode != L"--demo" && mode != L"--watch" && mode != L"--review" && !mode.empty())
        return 2;
    if (elevated() && mode != L"--demo") {
        MessageBoxW(nullptr,
                    L"Запусти ForTube обычным двойным щелчком. Права администратора нужны только для "
                    L"завершения выбранных программ. Окно Google должно работать без повышения прав.",
                    L"ForTube", MB_OK | MB_ICONINFORMATION);
        return 1;
    }
    Handle unique = CreateMutexW(nullptr, FALSE, mode == L"--demo" ? nullptr : L"Local\\ForTube.Main.v1");
    if (GetLastError() == ERROR_ALREADY_EXISTS && mode != L"--demo") {
        for (int i = 0; i < 30; i++) {
            HWND existing = FindWindowW(windowClass, nullptr);
            if (existing) {
                DWORD pid = 0;
                GetWindowThreadProcessId(existing, &pid);
                AllowSetForegroundWindow(pid);
                PostMessageW(existing, WM_OPEN, mode == L"--review" ? 1 : mode == L"--watch" ? 2 : 0, 0);
                return 0;
            }
            Sleep(50);
        }
        return 1;
    }
    auto init = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    int status = 1;
    try {
        Controller c;
        status = c.start(instance, mode);
    } catch (...) {
        MessageBoxW(nullptr, L"Не удалось запустить ForTube. Проверь доступ к папке LocalAppData.",
                    L"ForTube", MB_ICONERROR);
    }
    if (SUCCEEDED(init))
        CoUninitialize();
    return status;
}
