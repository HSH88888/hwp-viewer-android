#!/usr/bin/env python3
"""앱 아이콘 — 종이 한 장과 먹빛 초록 책갈피.

    python3 tools/make_icon.py   → app/res/mipmap-*/ic_launcher.png
"""
import os

from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SIZES = {"mdpi": 48, "hdpi": 72, "xhdpi": 96, "xxhdpi": 144, "xxxhdpi": 192}

DESK = (239, 234, 224)
PAPER = (255, 253, 248)
INK = (35, 33, 30)
ACCENT = (46, 92, 75)
LINE = (205, 197, 181)

K = 8  # 크게 그린 뒤 줄입니다


def draw_icon(size):
    scale = size / 48.0
    big = Image.new("RGBA", (size * K, size * K), (0, 0, 0, 0))
    d = ImageDraw.Draw(big)

    def box(x0, y0, x1, y1):
        return [x0 * K, y0 * K, x1 * K, y1 * K]

    d.rounded_rectangle(box(0, 0, size, size), radius=11 * scale * K, fill=DESK)
    # 종이
    d.rounded_rectangle(box(9 * scale, 6 * scale, 39 * scale, 42 * scale),
                        radius=2.4 * scale * K, fill=PAPER, outline=LINE,
                        width=max(1, int(scale * K * 0.4)))
    # 글줄
    y = 13.5
    for width in (20, 18, 21, 14, 19):
        d.rounded_rectangle(box(14 * scale, y * scale, (14 + width) * scale, (y + 1.6) * scale),
                            radius=0.8 * scale * K, fill=LINE)
        y += 4.1
    # 표 한 칸
    d.rectangle(box(14 * scale, 33 * scale, 34 * scale, 39 * scale), outline=INK,
                width=max(1, int(scale * K * 0.55)))
    d.line(box(14 * scale, 36 * scale, 34 * scale, 36 * scale), fill=INK,
           width=max(1, int(scale * K * 0.55)))
    d.line(box(24 * scale, 33 * scale, 24 * scale, 39 * scale), fill=INK,
           width=max(1, int(scale * K * 0.55)))
    # 책갈피
    d.polygon([(30 * scale * K, 6 * scale * K), (36 * scale * K, 6 * scale * K),
               (36 * scale * K, 16 * scale * K), (33 * scale * K, 13 * scale * K),
               (30 * scale * K, 16 * scale * K)], fill=ACCENT)

    return big.resize((size, size), Image.LANCZOS)


def main():
    for name, size in SIZES.items():
        folder = os.path.join(HERE, "app", "res", "mipmap-" + name)
        os.makedirs(folder, exist_ok=True)
        icon = draw_icon(size)
        path = os.path.join(folder, "ic_launcher.png")
        icon.save(path)
        print("saved", path, size)


if __name__ == "__main__":
    main()
