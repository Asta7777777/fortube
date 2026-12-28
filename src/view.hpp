#pragma once
#include "catalog.hpp"
#include <cmath>
#include <cwchar>
#include <initializer_list>
namespace ft {
constexpr int W = 824, top = 208, rowH = 52, fixed = 330;
constexpr Id paper = 0xfafaf7, ink = 0x141521, plum = 0x5040d9, lime = 0xdffe54, muted = 0x606275,
             bright = 0xffffff, rule = 0xdfdfe4, accent = 0x4131bd;
constexpr int noHit = -1, closeBtn = 5001, moreBtn = 5002, tubeBtn = 5003, resetBtn = 5004, skipBtn = 5005,
              forceBtn = 5006, refreshBtn = 5007, ramBtn = 5008, cpuBtn = 5009, gpuBtn = 5010,
              trackBtn = 5011;
enum Align { left, center, right };
struct Point {
    int x, y;
};
inline wstring formatDecimal(double n, int decimals = 1) {
    wchar_t t[64] = {};
    swprintf(t, 64, L"%.*f", decimals, n);
    wstring s = t;
    std::replace(s.begin(), s.end(), L'.', L',');
    return s;
}
inline wstring sizeLabel(u64 bytes) {
    if (bytes >= 1073741824)
        return formatDecimal(bytes / 1073741824., 2) + L" ГБ";
    if (!bytes)
        return L"0 МБ";
    if (bytes < 1048576)
        return L"<1 МБ";
    return formatDecimal(bytes / 1048576., 0) + L" МБ";
}
inline wstring pc(double n) {
    if (n < 0)
        return L"—";
    return formatDecimal(n, n > 0 && n < 10 ? 1 : 0) + L"%";
}
inline Id tinted(Id c, Id bg, int percent) {
    Id result = 0;
    for (int i = 0; i < 24; i += 8)
        result |= ((((c >> i) & 255) * percent + ((bg >> i) & 255) * (100 - percent)) / 100) << i;
    return result;
}
struct Page {
    View view;
    Column sort = Column::Ram;
    int offset = 0, visible = 7, hover = -1, focus = -1;
    bool sampling = false, busy = false;
    wstring status;
    std::set<int> selected;
    int height() const { return fixed + visible * rowH; }
    int remaining() const { return std::max(0, int(view.rows.size()) - visible); }
    void scroll(int v) {
        offset = std::clamp(v, 0, remaining());
        hover = -1;
    }
    void toggle(int i) {
        if (i < 0 || i >= (int)view.rows.size() || busy || sampling)
            return;
        auto id = view.rows[i].app;
        if (!selected.erase(id))
            selected.insert(id);
        status.clear();
    }
    void apply(View result) {
        selected.clear();
        focus = hover = -1;
        offset = 0;
        view = std::move(result);
        order(view.rows, sort);
        sampling = false;
    }
    bool chosen(const Row &r) const { return selected.count(r.app) != 0; }
    int hit(int x, int y) const {
        if (x < 0 || x >= W || y < 0 || y >= height() || busy)
            return noHit;
        if (y < 52) {
            if (x >= 772)
                return closeBtn;
            if (x >= 720)
                return moreBtn;
            if (x >= 594)
                return tubeBtn;
        }
        if (y >= height() - 66 && y < height() - 20) {
            if (x >= 612 && x < 800 && !sampling && !selected.empty())
                return forceBtn;
            if (x >= 465 && x < 600)
                return skipBtn;
        }
        if (sampling)
            return noHit;
        if (y >= 166 && y < top) {
            if (x >= 648)
                return gpuBtn;
            if (x >= 535)
                return cpuBtn;
            if (x >= 361)
                return ramBtn;
            if (x < 53 && !selected.empty())
                return resetBtn;
        }
        if (y >= top && y < height() - 122) {
            if (x >= W - 18 && remaining())
                return trackBtn;
            auto i = offset + (y - top) / rowH;
            if (i < (int)view.rows.size())
                return i;
        }
        if (y >= height() - 122 && y < height() - 84 && x > 651)
            return refreshBtn;
        return noHit;
    }
    vector<Target> targets() const {
        vector<Target> out;
        for (auto &row : view.rows)
            if (chosen(row))
                out.insert(out.end(), row.targets.begin(), row.targets.end());
        return out;
    }
};
inline Page samplePage() {
    Page p;
    auto &v = p.view;
    const u64 mib = 1048576;
    v.total = 16077 * mib;
    v.free = 1434 * mib;
    v.player = 314 * mib;
    v.self = 12 * mib;
    v.game = true;
    v.rows = {{0, 1864 * mib, 2.1, 1.7, vector<Target>(19)}, {1, 565 * mib, 1.6, 43, vector<Target>(9)},
              {3, 368 * mib, .3, 0, vector<Target>(12)},     {4, 294 * mib, .7, 1.3, vector<Target>(6)},
              {5, 167 * mib, 1.4, 2.8, vector<Target>(4)},   {2, 83 * mib, .6, 24, vector<Target>(2)},
              {6, 43 * mib, .9, 2.8, vector<Target>(4)}};
    p.selected = {0, 2, 1, 6};
    return p;
}
// Single layout, used by Win32, the read-only preview and the documentation renderer.
template <class Canvas> void paint(Canvas &g, const Page &p) {
    const int H = p.height();
    auto &v = p.view;
    auto over = [&](int i) { return p.hover == i; };
    g.box(0, 0, W, H, paper);
    g.box(0, 0, W, 52, ink);
    g.poly(
        {{22, 40}, {30, 12}, {58, 12}, {55, 20}, {37, 20}, {36, 23}, {48, 23}, {46, 30}, {34, 30}, {31, 40}},
        lime);
    g.poly({{44, 32}, {44, 40}, {52, 36}}, bright);
    g.txt(65, 0, 160, 52, L"ForTube", 22, bright, true, left);
    if (over(tubeBtn))
        g.box(594, 0, 126, 52, 0x2d2e3e);
    g.box(609, 18, 24, 16, 0xfc3948);
    g.poly({{618, 21}, {618, 31}, {626, 26}}, bright);
    g.txt(641, 0, 79, 52, L"YouTube", 16, bright, true, left);
    if (over(moreBtn))
        g.box(720, 0, 52, 52, 0x2d2e3e);
    for (int x : {738, 746, 754})
        g.dot(x, 26, 2, bright);
    if (over(closeBtn))
        g.box(772, 0, 52, 52, 0xd64647);
    g.line(791, 19, 805, 33, 1.7f, bright);
    g.line(805, 19, 791, 33, 1.7f, bright);
    g.box(0, 52, W, 114, plum);
    // Flat racing stripes keep the title readable at low DPI.
    for (int x : {405, 443, 481}) {
        g.poly({{x, 166}, {x + 54, 52}, {x + 79, 52}, {x + 25, 166}}, 0x6152e5);
    }
    g.txt(25, 65, 412, 49, v.game ? L"Fortnite запущен" : L"Фоновые приложения", 31, bright, true, left);
    g.txt(27, 114, 404, 32, L"Выбери, что закрыть перед игрой", 17, 0xe7e6ff, false, left);
    int pct = v.total ? int((v.total - v.free) * 100. / v.total + .5) : 0;
    g.txt(554, 69, 126, 29, L"ПАМЯТЬ", 13, bright, true, left);
    g.txt(674, 60, 122, 40, v.total ? to_wstring(pct) + L"%" : L"—", 26, lime, true, right);
    for (int i = 0; i < 35; i++)
        g.box(554 + i * 7, 104, 5, 11, i * 100 < pct * 35 ? lime : 0x8176ec);
    g.txt(554, 120, 244, 30, v.total ? L"Доступно " + sizeLabel(v.free) : L"Измеряем нагрузку", 15, bright,
          false, left);
    g.box(0, 166, W, 42, 0xeeeeef);
    if (!p.selected.empty()) {
        g.box(25, 179, 17, 17, plum);
        g.box(29, 186, 9, 2, bright);
    } else {
        g.box(25, 179, 17, 17, 0xb7bac4);
        g.box(27, 181, 13, 13, 0xeeeeef);
    }
    g.txt(61, 166, 267, 42, L"ПРИЛОЖЕНИЕ    /    " + to_wstring(v.rows.size()), 13, muted, true, left);
    auto sortHead = [&](int x, int width, const wchar_t *t, Column c, int id) {
        const bool active = p.sort == c;
        g.txt(x, 166, width, 42, t, 13, active || over(id) ? accent : muted, true, right);
        if (active) {
            g.poly({{x + width + 6, 184}, {x + width + 16, 184}, {x + width + 11, 190}}, plum);
            g.box(x + width - 36, 205, 55, 3, plum);
        }
    };
    sortHead(380, 114, L"RAM", Column::Ram, ramBtn);
    sortHead(545, 78, L"CPU", Column::Cpu, cpuBtn);
    sortHead(668, 104, L"GPU", Column::Gpu, gpuBtn);
    u64 sum = 0, most = 1;
    for (auto &r : v.rows) {
        if (p.chosen(r))
            sum += r.bytes;
        most = std::max(most, r.bytes);
    }
    int visibleRows = std::min(p.visible, int(v.rows.size()) - p.offset);
    if (v.rows.empty()) {
        g.txt(0, top + 4, W, 46, p.sampling ? L"Собираем показатели…" : L"Нет приложений из списка", 19, ink,
              true, center);
        if (!p.sampling && p.visible >= 2)
            g.txt(0, top + 46, W, 27, L"Игра, YouTube и системные процессы защищены", 15, muted, false,
                  center);
    }
    for (int j = 0; j < visibleRows; j++) {
        const int i = p.offset + j, y = top + j * rowH;
        auto &r = v.rows[i];
        auto &a = catalog[r.app];
        bool chosen = p.chosen(r);
        Id bg = over(i) ? 0xe7e6fd : (chosen ? 0xf0f0ff : paper);
        g.box(0, y, W, rowH, bg);
        g.box(23, y + rowH - 1, 774, 1, rule);
        if (i == p.focus)
            g.box(0, y, 4, rowH, plum);
        if (chosen) {
            g.box(24, y + 17, 19, 19, plum);
            g.line(28, y + 26, 32, y + 30, 2, bright);
            g.line(32, y + 30, 39, y + 22, 2, bright);
        } else {
            g.box(24, y + 17, 19, 19, 0xa0a1af);
            g.box(26, y + 19, 15, 15, bg);
        }
        g.icon(61, y + 11, r.app);
        g.txt(105, y, 214, rowH, a.name, 16, ink, true, left);
        g.txt(319, y, 44, rowH, L"×" + to_wstring(r.targets.size()), 13, muted, false, left);
        g.txt(370, y - 2, 124, rowH, sizeLabel(r.bytes), 16, ink, true, right);
        g.box(402, y + 39, 92, 3, 0xdeddec);
        g.box(402, y + 39, std::max(1, int(92. * r.bytes / most)), 3, plum);
        g.txt(535, y, 88, rowH, pc(r.cpu), 16, r.cpu >= 10 ? accent : ink, r.cpu >= 10, right);
        g.txt(682, y, 90, rowH, pc(r.gpu), 16, r.gpu >= 15 ? 0xad3f13 : ink, r.gpu >= 15, right);
        if (r.gpu >= 15)
            g.box(782, y + 18, 3, 16, 0xf98051);
    }
    if (p.remaining() > 0) {
        int space = p.visible * rowH - 12;
        int thumb = std::max(22, space * p.visible / int(v.rows.size()));
        g.box(W - 11, top + 6, 4, space, rule);
        g.box(W - 12, top + 6 + (space - thumb) * p.offset / p.remaining(), 6, thumb,
              over(trackBtn) ? plum : 0x8e8f9c);
    }
    g.box(0, H - 122, W, 38, 0xececee);
    auto summary = L"ForTube  " + sizeLabel(v.self) + L"     /     YouTube  " +
                   (v.player ? sizeLabel(v.player) : L"закрыт");
    g.txt(25, H - 122, 620, 38, p.status.empty() ? summary : p.status, 14, p.status.empty() ? muted : accent,
          !p.status.empty(), left);
    g.txt(651, H - 122, 145, 38, p.sampling ? L"Замер…" : L"Обновить   F5", 14,
          over(refreshBtn) ? ink : accent, true, right);
    g.box(0, H - 84, W, 84, ink);
    auto label = p.selected.empty()
                     ? L"Ничего не выбрано"
                     : L"Выбрано  " + to_wstring(p.selected.size()) + L"    /    " + sizeLabel(sum);
    g.txt(25, H - 75, 419, 34, label, 19, bright, true, left);
    g.txt(25, H - 42, 440, 28, L"При завершении несохранённые данные пропадут", 14, 0xc0c1cc, false, left);
    if (over(skipBtn))
        g.box(465, H - 66, 135, 46, 0x303141);
    g.txt(465, H - 66, 135, 46, L"Пропустить", 16, bright, true, center);
    bool go = !p.busy && !p.selected.empty() && !p.sampling;
    g.box(612, H - 66, 188, 46, go ? (over(forceBtn) ? 0xedff9a : lime) : 0x363745);
    Id textCol = go ? ink : 0xbdbec8;
    int cy = H - 43;
    g.poly({{633, cy - 7}, {641, cy - 10}, {649, cy - 7}, {648, cy + 3}, {641, cy + 10}, {634, cy + 3}},
           textCol);
    g.txt(656, H - 66, 130, 46, p.busy ? L"Завершаем…" : L"Завершить", 17, textCol, true, center);
}
} // namespace ft
