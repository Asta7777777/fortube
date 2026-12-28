// Documents the exact native layout on systems without a Windows desktop.
#include "../src/icons.hpp"
#include <iostream>
#include <locale>
#include <codecvt>
using namespace ft;
using std::wcout;
const wchar_t *color(Id rgb) {
    static wchar_t c[8];
    swprintf(c, 8, L"#%06x", rgb);
    return c;
}
struct Svg {
    void box(int x, int y, int w, int h, Id c) {
        wcout << L"<rect x='" << x << L"' y='" << y << L"' width='" << w << L"' height='" << h << L"' fill='"
              << color(c) << L"'/>\n";
    }
    void dot(int x, int y, int r, Id c) {
        wcout << L"<circle cx='" << x << L"' cy='" << y << L"' r='" << r << L"' fill='" << color(c)
              << L"'/>\n";
    }
    void line(int x, int y, int xx, int yy, float t, Id c) {
        wcout << L"<line x1='" << x << L"' y1='" << y << L"' x2='" << xx << L"' y2='" << yy
              << L"' stroke-width='" << t << L"' stroke='" << color(c) << L"'/>\n";
    }
    void poly(std::initializer_list<Point> ps, Id c) {
        wcout << L"<polygon points='";
        for (auto p : ps)
            wcout << p.x << L"," << p.y << L" ";
        wcout << L"' fill='" << color(c) << L"'/>\n";
    }
    void txt(int x, int y, int w, int h, const wstring &s, int sz, Id c, bool bold, Align a) {
        auto pos = a == left ? x : a == center ? x + w / 2 : x + w;
        wcout << L"<text x='" << pos << L"' y='" << y + h / 2 + sz * .35 << L"' font-size='" << sz
              << L"' font-weight='" << (bold ? 700 : 400) << L"' text-anchor='"
              << (a == left     ? L"start"
                  : a == center ? L"middle"
                                : L"end")
              << L"' fill='" << color(c) << L"'>" << s << L"</text>\n";
    }
    void icon(int x, int y, int i) { symbol(*this, x, y, i); }
};
int main() {
    std::locale::global(std::locale("C.UTF-8"));
    wcout.imbue(std::locale());
    auto p = samplePage();
    wcout << L"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 " << W << L" " << p.height()
          << L"' width='" << W << L"' height='" << p.height()
          << L"' font-family='Segoe UI,Arial,Liberation Sans,sans-serif'>\n";
    Svg g;
    paint(g, p);
    wcout << L"</svg>\n";
}
