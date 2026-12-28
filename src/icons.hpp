#pragma once
#include "view.hpp"
namespace ft {
template <class T> void symbol(T &g, int x, int y, int i) {
    auto &a = catalog[i];
    int cx = x + 15, cy = y + 15;
    if (i == 0) {
        g.dot(cx, cy, 15, 0x24ad65);
        g.poly({{x + 3, y + 6},
                {x + 9, y + 1},
                {x + 15, y},
                {x + 22, y + 2},
                {x + 28, y + 8},
                {x + 15, y + 9},
                {x + 9, y + 17}},
               0xef4e3e);
        g.poly({{cx, y + 8},
                {x + 28, y + 8},
                {x + 30, y + 14},
                {x + 28, y + 22},
                {x + 22, y + 28},
                {cx, y + 30},
                {x + 21, y + 17}},
               0xfbbf34);
        g.dot(cx, cy, 8, bright);
        g.dot(cx, cy, 6, 0x3480ee);
    } else if (i == 1) {
        g.dot(cx, cy, 15, ink);
        g.poly({{x + 4, y + 12},
                {x + 9, y + 8},
                {cx, y + 12},
                {cx, y + 19},
                {x + 9, y + 15},
                {x + 9, y + 21},
                {x + 4, y + 18}},
               0xffb235);
        g.poly({{x + 26, y + 12},
                {x + 21, y + 8},
                {cx, y + 12},
                {cx, y + 19},
                {x + 21, y + 15},
                {x + 21, y + 21},
                {x + 26, y + 18}},
               bright);
    } else if (i == 2) {
        g.dot(cx, cy, 15, 0x237ebd);
        g.box(x + 5, y + 7, 20, 14, bright);
        g.box(x + 7, y + 9, 16, 10, 0x237ebd);
        g.box(x + 12, y + 22, 6, 2, bright);
        g.dot(cx, y + 14, 3, bright);
    } else if (i == 3) {
        g.poly({{x + 2, y}, {x + 28, y}, {x + 28, y + 24}, {cx, y + 30}, {x + 2, y + 24}}, ink);
        g.txt(x + 1, y + 1, 28, 21, L"EPIC", 10, bright, true, center);
        g.box(x + 11, y + 21, 8, 2, bright);
    } else if (i == 4) {
        g.dot(cx, cy, 15, 0x5865f2);
        g.poly({{x + 4, y + 19},
                {x + 8, y + 9},
                {x + 12, y + 8},
                {x + 13, y + 10},
                {x + 17, y + 10},
                {x + 18, y + 8},
                {x + 22, y + 9},
                {x + 26, y + 19},
                {x + 21, y + 22},
                {x + 19, y + 20},
                {x + 11, y + 20},
                {x + 9, y + 22}},
               bright);
        g.dot(x + 11, cy, 2, 0x5865f2);
        g.dot(x + 19, cy, 2, 0x5865f2);
    } else if (i == 5) {
        g.dot(cx, cy, 15, 0x23ce69);
        for (int j = 0; j < 3; j++) {
            g.line(x + 6 + j, y + 10 + 5 * j, x + 14, y + 9 + 5 * j, 2.4f, ink);
            g.line(x + 14, y + 9 + 5 * j, x + 24 - j, y + 12 + 5 * j, 2.4f, ink);
        }
    } else if (i == 6) {
        g.dot(cx, cy, 14, ink);
        g.dot(cx, cy, 11, 0xfe8569);
        g.box(x, y + 14, 30, 2, ink);
        g.box(x + 14, y, 2, 30, ink);
        g.dot(cx, cy, 4, bright);
    } else {
        g.dot(cx, cy, 15, a.color);
        g.txt(x, y, 30, 30, a.mark, wcslen(a.mark) > 1 ? 13 : 17, ink, true, center);
    }
}
} // namespace ft
