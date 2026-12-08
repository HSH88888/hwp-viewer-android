#!/usr/bin/env python3
"""앱 아이콘 — 파랑 바탕에 접힌 종이, 파란 `ㅎ`, 남색 `HWP` 띠 (1안).

한글 문서 앱이라는 걸 한눈에 알아보게, 종이 한 장 위에 `ㅎ` 을 크게 놓고
아래에 `HWP` 띠를 둘렀습니다. 2048px 로 크게 그린 뒤 LANCZOS 로 줄여
48·72·96·144·192 다섯 벌을 모두 또렷하게 만듭니다.

    python3 tools/make_icon.py   → app/res/mipmap-*/ic_launcher.png
"""
import os

from PIL import Image, ImageDraw, ImageFont

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SIZES = {"mdpi": 48, "hdpi": 72, "xhdpi": 96, "xxhdpi": 144, "xxxhdpi": 192}

BASE = 480          # 아이콘 좌표계(480 = 아이콘 한 변)
RENDER = 2048       # 실제로 그리는 크기 (4배 남짓)
K = RENDER / float(BASE)

SANS = "/usr/share/fonts/pickle-hwp/NotoSansCJKkr-Regular.otf"
BOLD = "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf"

BLUE = (25, 118, 210)        # #1976D2
DEEP = (13, 71, 161)         # #0D47A1
FOLD = (187, 222, 251)       # #BBDEFB
PAPER = (255, 255, 255)

# 480 좌표계에서 잰 값 (icon-option-1.png 의 오른쪽 아이콘과 같은 비율)
RADIUS = 108                 # 바탕 둥근 모서리
PAGE = (110, 68, 370, 412)   # 종이 (왼, 위, 오른, 아래)
FOLD_SIZE = 61               # 접힌 모서리 한 변
BADGE = (85, 282, 395, 376)  # HWP 띠
BADGE_RADIUS = 20
H_MARK = (240, 182)          # `ㅎ` 가운데
H_HEIGHT = 76                # `ㅎ` 높이
BADGE_TEXT = (240, 329)      # HWP 글자 가운데
BADGE_TEXT_HEIGHT = 50       # HWP 글자 높이(대문자 높이)


def px(value):
    return value * K


def draw_mark(size):
    """`ㅎ` 하나를 원하는 높이로 그려 (그림, 위치) 로 돌려줍니다."""
    probe = ImageFont.truetype(SANS, 400)
    box = probe.getbbox("ㅎ")
    height = box[3] - box[1]
    font = ImageFont.truetype(SANS, max(8, int(round(400 * size / float(height)))))
    box = font.getbbox("ㅎ")
    width = box[2] - box[0]
    image = Image.new("RGBA", (max(1, width + 8), max(1, box[3] - box[1] + 8)), (0, 0, 0, 0))
    ImageDraw.Draw(image).text((4 - box[0], 4 - box[1]), "ㅎ", font=font, fill=BLUE + (255,))
    return image, box


def draw_badge_text():
    """`HWP` 를 대문자 높이에 맞춰 흰색으로."""
    probe = ImageFont.truetype(BOLD, 400)
    box = probe.getbbox("HWP")
    height = box[3] - box[1]
    font = ImageFont.truetype(BOLD, max(8, int(round(400 * BADGE_TEXT_HEIGHT * K / float(height)))))
    box = font.getbbox("HWP")
    image = Image.new("RGBA", (box[2] - box[0] + 8, box[3] - box[1] + 8), (0, 0, 0, 0))
    ImageDraw.Draw(image).text((4 - box[0], 4 - box[1]), "HWP", font=font, fill=PAPER + (255,))
    return image


def render():
    icon = Image.new("RGBA", (RENDER, RENDER), (0, 0, 0, 0))
    d = ImageDraw.Draw(icon)

    # 1) 파란 바탕
    d.rounded_rectangle([0, 0, RENDER - 1, RENDER - 1], radius=px(RADIUS), fill=BLUE + (255,))

    # 2) 종이 — 오른쪽 위 모서리를 잘라 접은 모양
    left, top, right, bottom = PAGE
    fold = FOLD_SIZE
    page = [
        (px(left), px(top)),
        (px(right - fold), px(top)),
        (px(right), px(top + fold)),
        (px(right), px(bottom)),
        (px(left), px(bottom)),
    ]
    d.polygon(page, fill=PAPER + (255,))
    # 접힌 면
    d.polygon([(px(right - fold), px(top)), (px(right), px(top)),
               (px(right), px(top + fold))], fill=FOLD + (255,))

    # 3) `ㅎ`
    mark, _box = draw_mark(H_HEIGHT * K)
    icon.alpha_composite(mark, (int(round(px(H_MARK[0]) - mark.width / 2.0)),
                                int(round(px(H_MARK[1]) - mark.height / 2.0))))

    # 4) HWP 띠
    d.rounded_rectangle([px(BADGE[0]), px(BADGE[1]), px(BADGE[2]), px(BADGE[3])],
                        radius=px(BADGE_RADIUS), fill=DEEP + (255,))

    # 5) HWP
    label = draw_badge_text()
    icon.alpha_composite(label, (int(round(px(BADGE_TEXT[0]) - label.width / 2.0)),
                                 int(round(px(BADGE_TEXT[1]) - label.height / 2.0))))
    return icon


def main():
    big = render()
    big.save("/workspace/tmp/icon-2048.png")
    for name, size in SIZES.items():
        folder = os.path.join(HERE, "app", "res", "mipmap-" + name)
        os.makedirs(folder, exist_ok=True)
        icon = big.resize((size, size), Image.LANCZOS)
        path = os.path.join(folder, "ic_launcher.png")
        icon.save(path)
        print("saved", path, size)


if __name__ == "__main__":
    main()
