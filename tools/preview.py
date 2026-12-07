#!/usr/bin/env python3
"""미리보기 4컷 — 실제 문서 내용과 이 앱의 화면 코드(Ui·DocView·ViewerActivity)의
색·치수·문구를 그대로 옮겨 그린 목업입니다.

문서 본문은 **진짜 Rust 코어가 뽑은 결과**(`cargo run --example dump -- --json`)로 그리고,
배치 규칙(여백·줄 높이·표 칸 폭)은 Layout.java 와 같은 숫자를 씁니다.

    python3 tools/preview.py   →  downloads/hwp-viewer-1.0.0-preview.png
"""
import json
import os
import subprocess
import sys

from PIL import Image, ImageDraw, ImageFont

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = "/workspace/downloads/hwp-viewer-1.0.0-preview.png"
SANS = "/usr/share/fonts/pickle-hwp/NotoSansCJKkr-Regular.otf"
SERIF = "/usr/share/fonts/pickle-hwp/NotoSerifCJKkr-Regular.otf"
# 굵은 글꼴이 따로 없어 같은 글꼴로 그립니다(모양은 같고 굵기만 다름)
SANS_BOLD = SANS
SERIF_BOLD = SERIF

# Ui.java 색
DESK = (239, 234, 224)
PAPER = (255, 253, 248)
CARD = (255, 255, 255)
INK = (35, 33, 30)
SUB = (139, 131, 119)
LINE = (220, 213, 198)
ACCENT = (46, 92, 75)
ACCENT_SOFT = (230, 237, 231)
HILITE = (255, 226, 106)
HILITE_CUR = (255, 194, 74)

DARK_DESK = (14, 15, 16)
DARK_PAPER = (26, 27, 29)
DARK_CARD = (33, 35, 38)
DARK_INK = (233, 228, 216)
DARK_SUB = (142, 140, 132)
DARK_LINE = (51, 54, 58)
DARK_ACCENT = (127, 183, 159)
DARK_ACCENT_SOFT = (35, 48, 43)

K = 2                      # 2배로 그린 뒤 줄입니다
PANEL_W, PANEL_H = 420, 900
GAP = 26

_fonts = {}


def font(path, size):
    key = (path, round(size * K))
    if key not in _fonts:
        _fonts[key] = ImageFont.truetype(path, max(6, int(round(size * K))))
    return _fonts[key]


def P(value):
    return int(round(value * K))


def measure(text, path, size):
    return font(path, size).getlength(text) / K


def text(d, xy, string, size, color, path=SANS, anchor="la"):
    d.text((P(xy[0]), P(xy[1])), string, font=font(path, size), fill=color, anchor=anchor)


def rect(d, box, radius=0, fill=None, outline=None, width=1):
    b = [P(box[0]), P(box[1]), P(box[2]), P(box[3])]
    if radius:
        d.rounded_rectangle(b, P(radius), fill=fill, outline=outline, width=max(1, P(width)))
    else:
        d.rectangle(b, fill=fill, outline=outline, width=max(1, P(width)))


# ── 문서 읽기 ────────────────────────────────────────────────────────────────

def load_doc(sample):
    env = dict(os.environ)
    env.setdefault("CARGO_HOME", "/workspace/.cargo")
    env.setdefault("RUSTUP_HOME", "/workspace/.rustup")
    env["PATH"] = env["CARGO_HOME"] + "/bin:" + env.get("PATH", "")
    env.setdefault("CC", "/workspace/toolchain/cc-gnu.sh")
    env.setdefault("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER", "/workspace/toolchain/cc-gnu.sh")
    result = subprocess.run(
        ["cargo", "run", "-q", "--example", "dump", "--", sample, "--json"],
        cwd=os.path.join(HERE, "rust"), env=env, capture_output=True, text=True)
    if result.returncode != 0:
        print("코어 실행 실패:", result.stderr[-400:], file=sys.stderr)
        sys.exit(1)
    payload = result.stdout
    start = payload.find("{")
    return json.loads(payload[start:])


# ── 지면 배치 (Layout.java 와 같은 규칙) ────────────────────────────────────

def wrap_paragraph(para, width, unit, bold_font, regular_font):
    """문단 → 줄 목록. 줄마다 [(글자, 폭, 크기, 굵게, 시작위치, 끝위치)]"""
    lines = []
    current = []
    current_width = 0.0
    current_height = 0.0
    offset = 0
    for run in para["runs"]:
        size = run["size"] * unit
        path = bold_font if run["bold"] else regular_font
        body = run["t"]
        i = 0
        while i < len(body):
            j = i
            while j < len(body) and body[j] == " ":
                j += 1
            while j < len(body) and body[j] != " ":
                j += 1
            while j < len(body) and body[j] == " ":
                j += 1
            token = body[i:j]
            token_width = measure(token, path, size) if token else 0.0
            if current and current_width + token_width > width:
                lines.append((current, current_width, current_height))
                current, current_width, current_height = [], 0.0, 0.0
            if token_width > width and not current:
                # 한 단어가 한 줄보다 길면 글자로 자릅니다
                piece = ""
                for ch in token:
                    trial = piece + ch
                    if measure(trial, path, size) > width and piece:
                        current.append((piece, measure(piece, path, size), size, run["bold"]))
                        lines.append((current, sum(p[1] for p in current), size * 1.62))
                        current, piece = [], ch
                    else:
                        piece = trial
                if piece:
                    current.append((piece, measure(piece, path, size), size, run["bold"]))
                    current_width += current[-1][1]
                    current_height = max(current_height, size * 1.62)
            else:
                if token:
                    current.append((token, token_width, size, run["bold"]))
                    current_width += token_width
                    current_height = max(current_height, size * 1.62)
            i = j
        offset += len(body)
    if current:
        lines.append((current, current_width, current_height))
    if not lines:
        lines.append(([], 0.0, para["runs"][0]["size"] * unit * 1.62 if para["runs"] else 10 * unit * 1.62))
    return lines


def layout_table(table, available, unit, bold_font, regular_font, inner=4):
    cols = max(table["cols"], 1)
    rows = max(table["rows"], 1)
    widths = [0.0] * cols
    for cell in table["cells"]:
        if cell["c"] >= cols:
            continue
        share = cell["w"] / cell["cs"] if cell["w"] else 0.0
        widths[cell["c"]] = max(widths[cell["c"]], share)
    known = [w for w in widths if w > 0]
    average = (sum(known) / len(known)) if known else 1.0
    widths = [w if w > 0 else average for w in widths]
    total = sum(widths) or 1.0
    scale = available / total
    widths = [w * scale for w in widths]
    col_x = [0.0]
    for w in widths:
        col_x.append(col_x[-1] + w)

    row_heights = [0.0] * rows
    placed = []
    for cell in table["cells"]:
        if cell["r"] >= rows or cell["c"] >= cols:
            continue
        last_col = min(cols, cell["c"] + cell["cs"]) - 1
        left = col_x[cell["c"]]
        right = col_x[last_col + 1]
        inner_width = max(8.0, right - left - inner * 2)
        lines = []
        align = "left"
        for block in cell["blocks"]:
            if block["type"] != "p":
                continue
            if not lines:
                align = block["align"]
            lines.extend(wrap_paragraph(block, inner_width, unit, bold_font, regular_font))
        height = sum(line[2] for line in lines) + inner * 1.75
        placed.append({"left": left, "width": right - left, "lines": lines, "align": align,
                       "height": height, "row": cell["r"], "row_end": min(rows, cell["r"] + cell["rs"])})
        share = height / max(1, cell["rs"])
        for r in range(cell["r"], min(rows, cell["r"] + cell["rs"])):
            row_heights[r] = max(row_heights[r], share)
    for r in range(rows):
        if row_heights[r] <= 0:
            row_heights[r] = 10 * unit * 1.62
    row_y = [0.0]
    for h in row_heights:
        row_y.append(row_y[-1] + h)
    return {"width": available, "height": row_y[-1], "cells": placed, "row_y": row_y,
            "rows": rows, "row_heights": row_heights}


def slice_table(table, from_row, to_row):
    offset = table["row_y"][from_row]
    cells = []
    for cell in table["cells"]:
        if not (from_row <= cell["row"] < to_row):
            continue
        copy = dict(cell)
        copy["row"] = cell["row"] - from_row
        copy["row_end"] = min(to_row, cell["row_end"]) - from_row
        cells.append(copy)
    return {"width": table["width"], "height": table["row_y"][to_row] - offset, "cells": cells,
            "row_y": [value - offset for value in table["row_y"][from_row:to_row + 1]],
            "rows": to_row - from_row,
            "row_heights": table["row_heights"][from_row:to_row], "offset": offset}


def build_page(doc, view, unit, font_scale=1.0):
    unit = unit * font_scale
    page_width = view["width"]
    padding = max(14.0, page_width * 0.055)
    content = page_width - padding * 2
    page_height = page_width * 1.414
    pages = []
    items = []
    y = 0.0

    def new_page():
        nonlocal items, y
        pages.append(items)
        items = []
        y = 0.0

    for block in doc["blocks"]:
        if block["type"] == "p":
            for segs, width, height in wrap_paragraph(block, content, unit, SERIF_BOLD, SERIF):
                if y + height > page_height and y > 0:
                    new_page()
                items.append({"kind": "line", "y": y, "height": height, "segs": segs,
                              "width": width, "align": block["align"]})
                y += height
            y += max(2.0, 3.2 * unit)
        elif block["type"] == "table":
            table = layout_table(block, content, unit, SERIF_BOLD, SERIF)
            row = 0
            while row < table["rows"]:
                room = page_height - y
                if table["row_heights"][row] > room and y > 0:
                    new_page()
                    room = page_height
                end = row
                used = 0.0
                while end < table["rows"] and used + table["row_heights"][end] <= room:
                    used += table["row_heights"][end]
                    end += 1
                if end == row:
                    end = row + 1
                part = slice_table(table, row, end)
                part["y"] = y
                items.append({"kind": "table", "y": y, "table": part})
                y += part["height"]
                row = end
                if row < table["rows"]:
                    new_page()
            y += 6 * unit
        if y > page_height:
            new_page()
    pages.append(items)
    return {"pages": pages, "width": page_width, "height": page_height, "padding": padding,
            "content": content, "unit": unit}


# ── 화면 그리기 ─────────────────────────────────────────────────────────────

def draw_toolbar(d, view, dark, title, page_label, status):
    ink = DARK_INK if dark else INK
    sub = DARK_SUB if dark else SUB
    text(d, (18, 26), "←", 22, ink, SANS)
    text(d, (46, 24), title, 15.5, ink, SANS_BOLD)
    label = "주간" if dark else "야간"
    rect(d, (view["width"] - 52, 12, view["width"] - 8, 44), 8,
         DARK_CARD if dark else CARD, DARK_LINE if dark else LINE, 1)
    text(d, (view["width"] - 30, 28), label, 12.5, ink, SANS, "mm")

    chips = ["작게", "보통", "크게"]
    x = 10
    active = 2 if view.get("big") else 1
    for i, chip in enumerate(chips):
        width = 48
        fill = (DARK_ACCENT_SOFT if dark else ACCENT_SOFT) if i == active else (DARK_CARD if dark else CARD)
        stroke = (DARK_ACCENT if dark else ACCENT) if i == active else (DARK_LINE if dark else LINE)
        rect(d, (x, 62, x + width, 94), 8, fill, stroke, 1)
        text(d, (x + width / 2, 78), chip, 12, (DARK_ACCENT if dark else ACCENT) if i == active else ink, SANS, "mm")
        x += width + 6
    x += 10
    for label, width in (("검색", 74), ("복사", 50), ("PDF로 저장", 88)):
        rect(d, (x, 62, x + width, 94), 8, DARK_CARD if dark else CARD, DARK_LINE if dark else LINE, 1)
        text(d, (x + width / 2, 78), label, 12, ink, SANS, "mm")
        x += width + 6

    text(d, (14, view["height"] - 22), status, 11, sub, SANS)
    text(d, (view["width"] - 14, view["height"] - 22), page_label, 11, sub, SANS, "ra")


def draw_search_bar(d, view, dark, query, hit_label):
    ink = DARK_INK if dark else INK
    sub = DARK_SUB if dark else SUB
    rect(d, (12, 108, view["width"] - 150, 148), 9, DARK_CARD if dark else CARD, DARK_LINE if dark else LINE, 1)
    text(d, (24, 128), query, 13, ink, SANS, "lm")
    text(d, (view["width"] - 124, 128), hit_label, 11, sub, SANS, "rm")
    for i, glyph in enumerate(("▲", "▼", "×")):
        text(d, (view["width"] - 104 + i * 30, 128), glyph, 12, ink, SANS, "mm")


def draw_doc(d, box, built, dark, hits=None, current=None, page_index=0):
    """box = (x, y, width, heightRoom)"""
    paper = DARK_PAPER if dark else PAPER
    ink = DARK_INK if dark else INK
    line_color = DARK_LINE if dark else LINE
    sub = DARK_SUB if dark else SUB
    x0, y0, width, room = box
    page = built["pages"][min(page_index, len(built["pages"]) - 1)]
    padding = built["padding"]
    height = built["height"]
    d.rectangle([P(x0), P(y0), P(x0 + width), P(y0 + room)], fill=(DARK_DESK if dark else DESK))
    rect(d, (x0 + 2, y0 + 3, x0 + width + 2, y0 + height + 3), 0, (0, 0, 0, 40) if not dark else (0, 0, 0, 120))
    rect(d, (x0, y0, x0 + width, y0 + height), 0, paper, line_color, 1)

    for item in page:
        top = y0 + item["y"]
        if top > y0 + room:
            break
        if item["kind"] == "line":
            width_line = item["width"]
            offset = 0.0
            if item["align"] == "center":
                offset = max(0.0, (built["content"] - width_line) / 2)
            elif item["align"] == "right":
                offset = max(0.0, built["content"] - width_line)
            cursor = x0 + padding + offset
            for seg_text, seg_width, size, bold in item["segs"]:
                path = SERIF_BOLD if bold else SERIF
                if hits and seg_text.strip():
                    # 검색어 하이라이트
                    local = 0
                    while True:
                        at = seg_text.find(hits, local)
                        if at < 0:
                            break
                        before = measure(seg_text[:at], path, size)
                        hit_width = measure(hits, path, size)
                        d.rectangle([P(cursor + before), P(top + 1),
                                     P(cursor + before + hit_width), P(top + item["height"] - 1)],
                                    fill=HILITE_CUR if current else HILITE)
                        local = at + len(hits)
                text(d, (cursor, top + size * 1.2), seg_text, size, ink, path, "ls")
                cursor += seg_width
        elif item["kind"] == "table":
            table = item["table"]
            left = x0 + padding
            top_t = top
            rect(d, (left, top_t, left + table["width"], top_t + table["height"]), 0,
                 (32, 33, 36) if dark else (255, 255, 255), line_color, 1)
            for cell in table["cells"]:
                cx = left + cell["left"]
                cy = top_t + table["row_y"][cell["row"]]
                bottom = top_t + table["row_y"][cell["row_end"]]
                rect(d, (cx, cy, cx + cell["width"], bottom), 0, None, line_color, 1)
                inner = 4.0
                ly = cy + inner * 0.9
                for segs, width_c, height_c in cell["lines"]:
                    offset = 0.0
                    if cell["align"] == "center":
                        offset = max(0.0, (cell["width"] - inner * 2 - width_c) / 2)
                    elif cell["align"] == "right":
                        offset = max(0.0, cell["width"] - inner * 2 - width_c)
                    cursor = cx + inner + offset
                    for seg_text, seg_width, size, bold in segs:
                        path = SERIF_BOLD if bold else SERIF
                        text(d, (cursor, ly + size * 1.2), seg_text, size, ink, path, "ls")
                        cursor += seg_width
                    ly += height_c
    # 쪽 번호
    text(d, (x0 + width / 2, y0 + height - 10), str(page_index + 1), 9, sub, SERIF, "ms")


def panel_main(data, dark=False, big=False, query=None, hit_label="", hits=None, current=True, page_index=0, page_text="1 / 3 쪽"):
    view = {"width": PANEL_W, "height": PANEL_H, "big": big}
    img = Image.new("RGBA", (PANEL_W * K, PANEL_H * K), (DARK_DESK if dark else DESK) + (255,))
    d = ImageDraw.Draw(img)
    d.rectangle([0, 0, P(PANEL_W), P(PANEL_H)], fill=(DARK_DESK if dark else DESK))

    unit = 1.24 * (1.24 if big else 1.0)
    built = build_page(data, view, unit)
    top = 154 if query else 100
    room = PANEL_H - top - 34
    draw_doc(d, (10, top, PANEL_W - 20, room), built, dark, hits=query, current=current, page_index=page_index)

    if query:
        draw_search_bar(d, view, dark, query, hit_label)
    draw_toolbar(d, view, dark,
                 data.get("title") or "채용 공고문",
                 page_text,
                 "HWP · 문단 650개 · 그림 0개" if not big else "HWP · 글자 크게")
    return img


def panel_home():
    img = Image.new("RGBA", (PANEL_W * K, PANEL_H * K), DESK + (255,))
    d = ImageDraw.Draw(img)
    d.rectangle([0, 0, P(PANEL_W), P(PANEL_H)], fill=DESK)
    text(d, (22, 40), "HWP 뷰어", 27, INK, SERIF_BOLD)
    text(d, (22, 80), "한글 문서(.hwp · .hwpx)를 그대로 펼쳐 봅니다", 13, SUB, SANS)
    rect(d, (22, 112, PANEL_W - 22, 164), 12, ACCENT)
    text(d, (PANEL_W / 2, 138), "문서 열기", 15.5, (255, 255, 255), SANS_BOLD, "mm")

    text(d, (24, 190), "최근 문서", 13, SUB, SANS)
    items = [("근로복지공단 채용 공고문.hwp", "12월 8일 00:52"),
             ("회칙(2027).hwp", "12월 8일 00:41"),
             ("취업희망 신청서.hwp", "12월 7일 22:10"),
             ("화성시 가족센터 공고.hwp", "12월 6일 20:15")]
    y = 214
    for name, when in items:
        rect(d, (18, y, PANEL_W - 18, y + 58), 12, CARD, LINE, 1)
        text(d, (34, y + 16), name, 14, INK, SANS)
        text(d, (34, y + 36), when, 11, SUB, SANS)
        text(d, (PANEL_W - 40, y + 29), "×", 17, SUB, SANS, "mm")
        y += 66
    text(d, (PANEL_W / 2, PANEL_H - 26), "표·그림·글자 크기까지 · 인터넷 없이 기기 안에서 읽습니다",
         11, SUB, SANS, "mm")
    return img


def caption(img, title, note):
    out = Image.new("RGBA", (img.width, img.height + P(46)), (0, 0, 0, 0))
    out.paste(img, (0, 0))
    d = ImageDraw.Draw(out)
    text(d, (P(4), img.height / K + 8), title, 14, INK, SANS_BOLD)
    text(d, (P(4), img.height / K + 28), note, 11.5, SUB, SANS)
    return out


def main():
    data = load_doc(os.path.join(HERE, "samples", "notice.hwp"))
    frames = [
        caption(panel_home(), "① 문서 열기", "최근 문서에서 바로 · .hwp / .hwpx"),
        caption(panel_main(data, page_index=2, page_text="3 / 34 쪽"),
                "② 본문 + 표", "Rust 가 읽은 문단·표를 종이처럼"),
        caption(panel_main(data, query="채용", hit_label="6/23", page_index=1, page_text="2 / 34 쪽"),
                "③ 검색", "'채용' 강조 · 다음 이동 (6/23)"),
        caption(panel_main(data, dark=True, big=True, page_index=2, page_text="3 / 47 쪽"),
                "④ 야간 모드 · 글자 크게", "다크 모드 · 작게/보통/크게"),
    ]
    width = sum(frame.width for frame in frames) + P(GAP) * (len(frames) - 1)
    height = max(frame.height for frame in frames)
    sheet = Image.new("RGBA", (width, height), (255, 255, 255, 0))
    x = 0
    for frame in frames:
        sheet.paste(frame, (x, 0), frame)
        x += frame.width + P(GAP)
    sheet = sheet.resize((sheet.width // K, sheet.height // K), Image.LANCZOS)
    background = Image.new("RGBA", (sheet.width + 48, sheet.height + 48), (246, 243, 236, 255))
    background.paste(sheet, (24, 24), sheet)
    background.convert("RGB").save(OUT)
    print("saved", OUT, background.size)


if __name__ == "__main__":
    main()
