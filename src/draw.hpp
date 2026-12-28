#pragma once
#include "windows.hpp"
#include "icons.hpp"
namespace ft {
struct Canvas {
    Gdiplus::Graphics g;
    Gdiplus::FontFamily face{L"Segoe UI"};
    std::map<int, std::unique_ptr<Gdiplus::Font>> fonts;
    explicit Canvas(Gdiplus::Image *bitmap, float scale) : g(bitmap) {
        g.SetPageUnit(Gdiplus::UnitPixel);
        g.ScaleTransform(scale, scale);
        g.SetSmoothingMode(Gdiplus::SmoothingModeAntiAlias);
        g.SetTextRenderingHint(Gdiplus::TextRenderingHintAntiAliasGridFit);
    }
    static Gdiplus::Color rgb(Id c) { return Gdiplus::Color(0xff000000 | c); }
    void box(int x, int y, int w, int h, Id c) {
        Gdiplus::SolidBrush b(rgb(c));
        g.SetSmoothingMode(Gdiplus::SmoothingModeNone);
        g.FillRectangle(&b, x, y, w, h);
        g.SetSmoothingMode(Gdiplus::SmoothingModeAntiAlias);
    }
    void dot(int x, int y, int r, Id c) {
        Gdiplus::SolidBrush b(rgb(c));
        g.FillEllipse(&b, x - r, y - r, 2 * r, 2 * r);
    }
    void line(int x, int y, int x2, int y2, float stroke, Id c) {
        Gdiplus::Pen p(rgb(c), stroke);
        g.DrawLine(&p, x, y, x2, y2);
    }
    void poly(std::initializer_list<Point> ps, Id c) {
        Gdiplus::SolidBrush b(rgb(c));
        vector<Gdiplus::Point> points;
        for (auto p : ps)
            points.emplace_back(p.x, p.y);
        g.FillPolygon(&b, points.data(), int(points.size()));
    }
    void txt(int x, int y, int w, int h, const wstring &s, int sz, Id c, bool bold, Align a) {
        auto &font = fonts[sz * 2 + (int)bold];
        if (!font)
            font = std::make_unique<Gdiplus::Font>(
                face.GetLastStatus() == Gdiplus::Ok ? &face : Gdiplus::FontFamily::GenericSansSerif(),
                float(sz), bold ? Gdiplus::FontStyleBold : Gdiplus::FontStyleRegular, Gdiplus::UnitPixel);
        Gdiplus::StringFormat f(Gdiplus::StringFormatFlagsNoWrap);
        f.SetAlignment(a == left    ? Gdiplus::StringAlignmentNear
                       : a == right ? Gdiplus::StringAlignmentFar
                                    : Gdiplus::StringAlignmentCenter);
        f.SetLineAlignment(Gdiplus::StringAlignmentCenter);
        f.SetTrimming(Gdiplus::StringTrimmingEllipsisCharacter);
        Gdiplus::SolidBrush brush(rgb(c));
        g.DrawString(s.c_str(), -1, font.get(), Gdiplus::RectF(float(x), float(y), float(w), float(h)), &f,
                     &brush);
    }
    void icon(int x, int y, int i) { symbol(*this, x, y, i); }
};
inline std::unique_ptr<Gdiplus::Bitmap> render(const Page &page, float scale) {
    auto result = std::make_unique<Gdiplus::Bitmap>(
        int(std::ceil(W * scale)), int(std::ceil(page.height() * scale)), PixelFormat32bppPARGB);
    Canvas draw(result.get(), scale);
    paint(draw, page);
    return result;
}
struct GraphicsSession {
    ULONG_PTR token = 0;
    GraphicsSession() {
        Gdiplus::GdiplusStartupInput input;
        Gdiplus::GdiplusStartup(&token, &input, nullptr);
    }
    ~GraphicsSession() {
        if (token)
            Gdiplus::GdiplusShutdown(token);
    }
};
} // namespace ft
