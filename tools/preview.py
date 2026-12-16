#!/usr/bin/env python3
"""미리보기 (v1.1.6) — 실제 문서 내용과 이 앱의 화면 코드(UI·Layout·PagePainter)의
색·치수·문구를 그대로 옮겨 그린 목업입니다.

문서 본문은 **진짜 Rust 코어가 뽑은 결과**(`cargo run --example dump -- --json`)로 그리고,
배치 규칙(용지 여백·줄 간격·표 칸 여백·열 폭)은 Layout.java 와 같은 숫자를 씁니다.

    python3 tools/preview.py   →  downloads/hwp-viewer-1.1.6-preview.png
"""
import json
import os
import subprocess
import sys

from PIL import Image, ImageDraw, ImageFont

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.environ.get("PREVIEW_OUT", "/workspace/downloads/hwp-viewer-1.1.6-preview.png")
SANS = "/usr/share/fonts/pickle-hwp/NotoSansCJKkr-Regular.otf"
SERIF = "/usr/share/fonts/pickle-hwp/NotoSerifCJKkr-Regular.otf"
# 굵은 글꼴 파일이 따로 없어 같은 글꼴로 그립니다(모양은 같고 굵기만 다름).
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


def brightness(color):
    r, g, b = color[0], color[1], color[2]
    return (r * 299 + g * 587 + b * 114) / 1000.0


def ink_on_fill(ink, fill):
    """진한 칸 배경 위에서는 글자를 밝게 — PagePainter.inkOnFill 과 같은 규칙."""
    if fill is None:
        return ink
    if brightness(fill) >= 110 or brightness(ink) >= 150:
        return ink
    return (246, 245, 240)


def rgb(value, fallback=(0, 0, 0)):
    if not value:
        return fallback
    value = value.lstrip("#")
    if len(value) != 6:
        return fallback
    return (int(value[0:2], 16), int(value[2:4], 16), int(value[4:6], 16))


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


def save_hwpx(sample, out):
    env = dict(os.environ)
    env.setdefault("CARGO_HOME", "/workspace/.cargo")
    env.setdefault("RUSTUP_HOME", "/workspace/.rustup")
    env["PATH"] = env["CARGO_HOME"] + "/bin:" + env.get("PATH", "")
    env.setdefault("CC", "/workspace/toolchain/cc-gnu.sh")
    env.setdefault("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER", "/workspace/toolchain/cc-gnu.sh")
    result = subprocess.run(
        ["cargo", "run", "-q", "--example", "save", "--", sample, out],
        cwd=os.path.join(HERE, "rust"), env=env, capture_output=True, text=True)
    if result.returncode != 0:
        print("저장 실행 실패:", result.stderr[-400:], file=sys.stderr)
        return 0
    return os.path.getsize(out) if os.path.exists(out) else 0


# ── 지면 배치 (Layout.java 와 같은 규칙) ────────────────────────────────────

class View:
    def __init__(self, doc, width, unit, font_scale=1.0):
        page = doc.get("page", {})
        self.doc = doc
        self.width = width
        self.unit = unit * font_scale
        ratio = (page.get("h", 84188) / float(page.get("w", 59528))) or 1.414
        self.height = width * max(0.4, min(2.5, ratio))
        scale = width / float(page.get("w", 59528) or 59528)
        self.pad_l = max(6.0, min(width * 0.22, page.get("left", 4960) * scale))
        self.pad_r = max(6.0, min(width * 0.22, page.get("right", 4960) * scale))
        self.pad_t = max(6.0, min(self.height * 0.22, page.get("top", 5952) * scale))
        self.pad_b = max(6.0, min(self.height * 0.22, page.get("bottom", 2267) * scale))
        self.content = self.width - self.pad_l - self.pad_r
        self.body = self.height - self.pad_t - self.pad_b

    def hwp(self, value):
        """HWPUNIT → 글자 기준 px."""
        return (value or 0) / 100.0 * self.unit


def run_font(style):
    if style.get("sans"):
        return SANS_BOLD if style.get("bold") else SANS
    return SERIF_BOLD if style.get("bold") else SERIF


def wrap_para(view, para, width):
    """문단 → 줄 목록. 줄마다 (segs, 폭, 높이) — segs 는 (글자, 폭, 스타일)."""
    spacing = max(50.0, para.get("ls", 160))
    fixed = view.hwp(para.get("ls", 160)) if para.get("lsf") else 0.0
    indent = view.hwp(para.get("indent", 0))
    align = para.get("align", "justify")
    available = max(24.0, width - max(0.0, view.hwp(para.get("ml", 0)))
                    - max(0.0, view.hwp(para.get("mr", 0))))
    lines = []
    current = []
    current_width = 0.0
    current_height = 0.0

    def height_of(size):
        return max(size * 1.08, fixed if fixed > 0 else size * spacing / 100.0)

    def flush():
        nonlocal current, current_width, current_height
        if current:
            lines.append((current, current_width, current_height))
            current, current_width, current_height = [], 0.0, 0.0

    for run in para.get("runs", []):
        size = max(4.0, run.get("size", 10) * view.unit)
        path = run_font(run)
        body = run.get("t", "")
        parts = body.split("\n")
        for index, part in enumerate(parts):
            if index > 0:
                flush()
            i = 0
            while i < len(part):
                j = i
                while j < len(part) and part[j] == " ":
                    j += 1
                while j < len(part) and part[j] != " ":
                    j += 1
                while j < len(part) and part[j] == " ":
                    j += 1
                token = part[i:j]
                token_width = measure(token, path, size) if token else 0.0
                if current and current_width + token_width > available:
                    flush()
                if token_width > available and not current:
                    piece = ""
                    for ch in token:
                        trial = piece + ch
                        if measure(trial, path, size) > available and piece:
                            current.append((piece, measure(piece, path, size), run))
                            current_width += measure(piece, path, size)
                            current_height = max(current_height, height_of(size))
                            flush()
                            piece = ch
                        else:
                            piece = trial
                    if piece:
                        w = measure(piece, path, size)
                        current.append((piece, w, run))
                        current_width += w
                        current_height = max(current_height, height_of(size))
                else:
                    if token:
                        current.append((token, token_width, run))
                        current_width += token_width
                        current_height = max(current_height, height_of(size))
                i = j
    flush()
    if not lines:
        size = max(4.0, (para.get("runs", [{}])[0].get("size", 10) if para.get("runs") else 10) * view.unit)
        lines.append(([], 0.0, height_of(size)))
    # 양쪽 정렬 — 줄을 넘겨 이어지는 줄만 빈칸을 늘려 폭을 채웁니다.
    # 문단의 마지막 줄과 한 줄짜리 문단은 한글처럼 왼쪽에 그대로 둡니다.
    if align == "justify" and len(lines) > 1:
        for idx in range(len(lines) - 1):
            segs, line_width, line_height = lines[idx]
            target = available - (max(0.0, indent) if idx == 0 else 0.0)
            extra = target - line_width
            if extra <= 0.5:
                continue
            gaps = sum(seg[0].count(" ") for seg in segs)
            if gaps == 0:
                continue
            add = min(extra / gaps, max(2.0, line_height * 0.75))
            lines[idx] = ([(text, w + add * text.count(" "), run) for text, w, run in segs],
                          line_width + add * gaps, line_height)
    return lines, indent, align


def layout_table(view, table, available):
    cols = max(1, table.get("cols", 1))
    rows = max(1, table.get("rows", 1))
    widths = [0.0] * cols
    colw = table.get("colw", [])
    for index in range(min(cols, len(colw))):
        widths[index] = float(colw[index] or 0)
    for index in range(cols):
        if widths[index] <= 0:
            for cell in table.get("cells", []):
                if cell["c"] <= index < cell["c"] + max(1, cell["cs"]) and cell.get("w"):
                    widths[index] = max(widths[index], cell["w"] / float(max(1, cell["cs"])))
    known = [w for w in widths if w > 0]
    average = (sum(known) / len(known)) if known else 1000.0
    widths = [w if w > 0 else average for w in widths]
    total = sum(widths) or 1.0
    scale = available / total
    widths = [w * scale for w in widths]
    col_x = [0.0]
    for w in widths:
        col_x.append(col_x[-1] + w)

    row_heights = [0.0] * rows
    placed = []
    for cell in table.get("cells", []):
        if cell["r"] >= rows or cell["c"] >= cols:
            continue
        style = cell.get("style", {})
        pad = style.get("pad", [141, 141, 0, 0])
        pad_l = view.hwp(pad[0])
        pad_r = view.hwp(pad[1])
        pad_t = view.hwp(pad[2])
        pad_b = view.hwp(pad[3])
        last_col = min(cols, cell["c"] + max(1, cell["cs"])) - 1
        left = col_x[cell["c"]]
        right = col_x[last_col + 1]
        inner = max(10.0, right - left - pad_l - pad_r)
        lines = []
        align = "left"
        for block in cell.get("blocks", []):
            if block.get("type") != "p":
                continue
            if not lines:
                align = block.get("align", "left")
            para_lines, _indent, _align = wrap_para(view, block, inner)
            lines.extend(para_lines)
        height = pad_t + pad_b + sum(line[2] for line in lines)
        if height <= pad_t + pad_b:
            height += max(view.unit * 10 * 1.08, view.unit * 10 * 1.6)
        placed.append({"left": left, "width": right - left, "lines": lines, "align": align,
                       "height": height, "row": cell["r"],
                       "row_end": min(rows, cell["r"] + max(1, cell["rs"])),
                       "pad": (pad_l, pad_r, pad_t, pad_b), "style": style})
        share = height / max(1, cell["rs"])
        for r in range(cell["r"], min(rows, cell["r"] + max(1, cell["rs"]))):
            row_heights[r] = max(row_heights[r], share)
    for r in range(rows):
        if row_heights[r] <= 0:
            row_heights[r] = view.unit * 10 * 1.6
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
            "row_heights": table["row_heights"][from_row:to_row]}


def layout_blocks(view, blocks, width):
    """머리말·꼬리말처럼 한 덩어리로 놓는 블록들."""
    items = []
    y = 0.0
    for block in blocks:
        if block.get("type") == "p":
            lines, indent, align = wrap_para(view, block, width)
            y += view.hwp(block.get("sb", 0))
            for index, (segs, line_width, height) in enumerate(lines):
                items.append({"kind": "line", "y": y, "height": height, "segs": segs,
                              "width": line_width, "align": align,
                              "indent": indent if index == 0 else 0.0})
                y += height
            y += view.hwp(block.get("sa", 0))
        elif block.get("type") == "table":
            table = layout_table(view, block, width)
            table["y"] = y
            items.append({"kind": "table", "y": y, "table": table})
            y += table["height"] + view.hwp(120)
    return items, y


def build_page(view):
    # 머리말·꼬리말을 먼저 재서 본문 시작을 밀어 둡니다(덮이지 않게).
    header, header_h = layout_blocks(view, view.doc.get("header", []), view.content)
    footer, footer_h = layout_blocks(view, view.doc.get("footer", []), view.content)
    if header_h > 0:
        view.pad_t = max(view.pad_t, header_h + 14)
    if footer_h > 0:
        view.pad_b = max(view.pad_b, footer_h + 14)
    view.body = view.height - view.pad_t - view.pad_b
    pages = []
    items = []
    y = 0.0
    body = view.body

    def new_page():
        nonlocal items, y
        pages.append(items)
        items = []
        y = 0.0

    for block in view.doc.get("blocks", []):
        if block.get("type") == "p":
            # 문서가 `쪽 나누기` 를 걸어 둔 문단은 새 쪽에서 시작합니다.
            if block.get("pb") and (items or y > 0):
                new_page()
            y += view.hwp(block.get("sb", 0))
            lines, indent, align = wrap_para(view, block, view.content)
            for index, (segs, line_width, height) in enumerate(lines):
                if y + height > body and y > 0:
                    new_page()
                items.append({"kind": "line", "y": y, "height": height, "segs": segs,
                              "width": line_width, "align": align,
                              "indent": indent if index == 0 else 0.0})
                y += height
            y += view.hwp(block.get("sa", 0))
        elif block.get("type") == "table":
            table = layout_table(view, block, view.content)
            row = 0
            while row < table["rows"]:
                room = body - y
                if table["row_heights"][row] > room and y > 0:
                    new_page()
                    room = body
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
            y += view.hwp(200)
        if y > body:
            new_page()
    pages.append(items)
    view.pages = pages
    view.header = header
    view.header_h = header_h
    view.footer = footer
    view.footer_h = footer_h
    view.header_y = max(2.0, view.pad_t - header_h - 6.0)
    view.footer_y = max(view.pad_t, min(view.height - view.pad_b + 4.0,
                                       view.height - footer_h - 2.0))
    return view


# ── 화면 그리기 ─────────────────────────────────────────────────────────────

def draw_line_segs(d, view, segs, x, y, height, ink, page_number=1, shade_ok=True):
    cursor = x
    for seg_text, seg_width, run in segs:
        style = run
        size = max(4.0, style.get("size", 10) * view.unit)
        path = run_font(style)
        color = rgb(style.get("color"), (0, 0, 0))
        if color == (0, 0, 0):
            color = ink
        if style.get("pg"):
            seg_text = str(page_number)
        if style.get("shade") and shade_ok:
            rect(d, (cursor, y + 1, cursor + seg_width, y + height - 1), 0, rgb(style["shade"]))
        d.text((P(cursor), P(y + size * 1.02)), seg_text, font=font(path, size), fill=color, anchor="ls")
        if style.get("under") or style.get("strike"):
            if style.get("under"):
                ay = y + size * 1.02 + size * 0.14
                d.line([P(cursor), P(ay), P(cursor + seg_width), P(ay)], fill=color, width=max(1, P(size * 0.05)))
            if style.get("strike"):
                ay = y + size * 1.02 - size * 0.30
                d.line([P(cursor), P(ay), P(cursor + seg_width), P(ay)], fill=color, width=max(1, P(size * 0.05)))
        cursor += seg_width


def draw_items(d, view, items, x0, y0, ink, line_color, dark, page_number, selected=None, room=None):
    for item in items:
        top = y0 + item["y"]
        if room is not None and item["y"] > room:
            break
        if item["kind"] == "line":
            indent = item.get("indent", 0.0)
            available = view.content - indent
            offset = 0.0
            if item["align"] == "center":
                offset = max(0.0, (available - item["width"]) / 2)
            elif item["align"] == "right":
                offset = max(0.0, available - item["width"])
            cursor = x0 + view.pad_l + indent + offset
            draw_line_segs(d, view, item["segs"], cursor, top, item["height"], ink, page_number)
        elif item["kind"] == "table":
            table = item["table"]
            left = x0 + view.pad_l
            top_t = top
            for cell in table["cells"]:
                cx = left + cell["left"]
                cy = top_t + table["row_y"][cell["row"]]
                bottom = top_t + table["row_y"][cell["row_end"]]
                style = cell.get("style", {})
                if style.get("fill"):
                    rect(d, (cx, cy, cx + cell["width"], bottom), 0, rgb(style["fill"]))
                borders = style.get("borders", [])
                for side in range(4):
                    if side >= len(borders):
                        continue
                    border = borders[side]
                    if not border.get("k") or not border.get("w", 0):
                        continue
                    color = rgb(border.get("c"), (0, 0, 0))
                    if color == (0, 0, 0):
                        color = line_color
                    width = max(1.0, border.get("w", 0.12) * 2.83 * view.unit * 0.55)
                    if side == 0:
                        d.line([P(cx), P(cy), P(cx), P(bottom)], fill=color, width=max(1, P(width)))
                    elif side == 1:
                        d.line([P(cx + cell["width"]), P(cy), P(cx + cell["width"]), P(bottom)],
                               fill=color, width=max(1, P(width)))
                    elif side == 2:
                        d.line([P(cx), P(cy), P(cx + cell["width"]), P(cy)], fill=color, width=max(1, P(width)))
                    else:
                        d.line([P(cx), P(bottom), P(cx + cell["width"]), P(bottom)],
                               fill=color, width=max(1, P(width)))
                cell_fill = rgb(style.get("fill")) if style.get("fill") else None
                cell_ink = ink_on_fill(ink, cell_fill)
                pad_l, pad_r, pad_t, pad_b = cell["pad"]
                inner = max(4.0, cell["width"] - pad_l - pad_r)
                total = sum(line[2] for line in cell["lines"])
                available = max(0.0, bottom - cy - pad_t - pad_b)
                if style.get("valign") == "center":
                    ly = cy + pad_t + max(0.0, (available - total) / 2)
                elif style.get("valign") == "bottom":
                    ly = cy + pad_t + max(0.0, available - total)
                else:
                    ly = cy + pad_t
                for segs, line_width, height in cell["lines"]:
                    offset = 0.0
                    if cell["align"] == "center":
                        offset = max(0.0, (inner - line_width) / 2)
                    elif cell["align"] == "right":
                        offset = max(0.0, inner - line_width)
                    draw_line_segs(d, view, segs, cx + pad_l + offset, ly, height, cell_ink, page_number)
                    ly += height


def draw_page_at(d, view, x0, y0, width, dark, page_index, selected=None, room=None):
    """쪽 하나를 (x0, y0) 에 그립니다 — 미리보기의 두 쪽 보기가 나란히 놓을 수 있게."""
    paper = DARK_PAPER if dark else PAPER
    ink = DARK_INK if dark else INK
    line_color = DARK_LINE if dark else LINE
    sub = DARK_SUB if dark else SUB
    height = view.height
    if room is None:
        room = height
    rect(d, (x0 + 2, y0 + 3, x0 + width + 2, y0 + height + 3), 0,
         (0, 0, 0, 90) if dark else (0, 0, 0, 25))
    rect(d, (x0, y0, x0 + width, y0 + height), 0, paper, line_color, 1)
    draw_items(d, view, view.header, x0, y0 + view.header_y, ink, line_color, dark, page_index + 1)
    draw_items(d, view, view.footer, x0, y0 + view.footer_y, ink, line_color, dark, page_index + 1)
    draw_items(d, view, view.pages[page_index], x0, y0 + view.pad_t, ink, line_color, dark,
               page_index + 1, selected, room=height - view.pad_b)
    if view.doc.get("pageNumber"):
        text(d, (x0 + width / 2, y0 + height - view.pad_b * 1.6), str(page_index + 1), 9, sub, SERIF, "ms")


def draw_doc(d, view, box, dark, page_index=0, selected=None):
    x0, y0, width, room = box
    d.rectangle([P(x0), P(y0), P(x0 + width), P(y0 + room)], fill=(DARK_DESK if dark else DESK))
    # 이어지는 쪽까지 그려 스크롤한 화면처럼 보이게 합니다.
    offset = 0.0
    index = page_index
    while index < len(view.pages) and offset < room:
        draw_page_at(d, view, x0, y0 + offset, width, dark, index, selected)
        offset += view.height + 14
        index += 1


def draw_top_bar(d, view, dark, title, file_name, mode=False):
    ink = DARK_INK if dark else INK
    sub = DARK_SUB if dark else SUB
    width = view["width"]
    text(d, (18, 30), "←", 22, ink, SANS, "lm")
    text(d, (44, 18), title, 14, ink, SANS_BOLD, "la")
    text(d, (44, 40), file_name, 9.5, sub, SANS, "la")
    # 편집 / 읽기
    fill = (DARK_ACCENT_SOFT if dark else ACCENT_SOFT) if mode else (DARK_CARD if dark else CARD)
    stroke = (DARK_ACCENT if dark else ACCENT) if mode else (DARK_LINE if dark else LINE)
    rect(d, (width - 104, 14, width - 54, 44), 8, fill, stroke, 1)
    text(d, (width - 79, 29), "읽기" if mode else "편집", 12.5,
         (DARK_ACCENT if dark else ACCENT) if mode else ink, SANS, "mm")
    rect(d, (width - 50, 14, width - 6, 44), 8, DARK_CARD if dark else CARD,
         DARK_LINE if dark else LINE, 1)
    text(d, (width - 28, 29), "주간" if dark else "야간", 12.5, ink, SANS, "mm")


def chip(d, dark, x, y, w, h, label, active=False, ink=None):
    ink = ink if ink is not None else (DARK_INK if dark else INK)
    rect(d, (x, y, x + w, y + h), 8,
         (DARK_ACCENT_SOFT if dark else ACCENT_SOFT) if active else (DARK_CARD if dark else CARD),
         (DARK_ACCENT if dark else ACCENT) if active else (DARK_LINE if dark else LINE), 1)
    text(d, (x + w / 2, y + h / 2), label, 12,
         (DARK_ACCENT if dark else ACCENT) if active else ink, SANS, "mm")


def draw_read_bar(d, view, dark, active=1, fit="폭 맞춤", columns=1):
    """읽기 도구줄 — 작게/보통/크게 · 폭 맞춤/높이 맞춤 · 1쪽/2쪽 · 검색 · 복사 · PDF · HWPX.

    화면이 좁으면 도구줄은 가로로 밀려 보이고, 어떤 버튼도 잘리지 않습니다.
    """
    ink = DARK_INK if dark else INK
    width = view["width"]
    x = 10
    for index, label in enumerate(("작게", "보통", "크게")):
        if x + 48 > width - 6:
            return
        chip(d, dark, x, 52, 48, 32, label, index == active, ink)
        x += 54
    x += 8
    if x + 76 <= width - 6:
        chip(d, dark, x, 52, 76, 32, fit, fit != "폭 맞춤", ink)
        x += 82
    if x + 52 <= width - 6 and view.get("wide"):
        chip(d, dark, x, 52, 52, 32, "2쪽" if columns >= 2 else "1쪽", columns >= 2, ink)
        x += 58
    x += 8
    hidden = False
    for label, w in (("검색", 70), ("복사", 58), ("PDF로 저장", 88), ("HWPX로 저장", 96)):
        if x + w > width - 6:
            hidden = True
            break
        chip(d, dark, x, 52, w, 32, label, False, ink)
        x += w + 6
    if hidden and x + 26 <= width - 6:
        # 화면이 좁으면 이 줄은 가로로 밀려 보입니다 — 버튼이 잘리는 대신 말줄임만 남습니다.
        text(d, (x + 6, 68), "…", 14, ink, SANS, "lm")


def draw_edit_bar(d, view, dark, active=None):
    ink = DARK_INK if dark else INK
    width = view["width"]
    x = 8
    for label in ("B", "I", "U", "색", "가-", "가+", "양쪽", "+문단", "문단−", "실행취소"):
        w = 34
        if label in ("양쪽", "+문단", "문단−", "실행취소"):
            w = 52 if label == "실행취소" else 44
        if x + w > width - 6:
            break
        fill = (DARK_ACCENT_SOFT if dark else ACCENT_SOFT) if label == active else (DARK_CARD if dark else CARD)
        stroke = (DARK_ACCENT if dark else ACCENT) if label == active else (DARK_LINE if dark else LINE)
        rect(d, (x, 52, x + w, 84), 8, fill, stroke, 1)
        path = SERIF_BOLD if label == "B" else SERIF
        text(d, (x + w / 2, 68), label, 12.5, ink, path, "mm")
        x += w + 5


def draw_status(d, view, dark, status, page_label, y):
    ink_sub = DARK_SUB if dark else SUB
    text(d, (14, y), status, 11, ink_sub, SANS)
    text(d, (view["width"] - 14, y), page_label, 11, ink_sub, SANS, "ra")


def app_icon(size):
    """앱 아이콘 — tools/make_icon.py 가 그린 192px 벌을 씁니다."""
    path = os.path.join(HERE, "app", "res", "mipmap-xxxhdpi", "ic_launcher.png")
    if not os.path.exists(path):
        return None
    return Image.open(path).convert("RGBA").resize((int(size * K), int(size * K)), Image.LANCZOS)


def panel_home():
    img = Image.new("RGBA", (PANEL_W * K, PANEL_H * K), DESK + (255,))
    d = ImageDraw.Draw(img)
    d.rectangle([0, 0, P(PANEL_W), P(PANEL_H)], fill=DESK)
    icon = app_icon(46)
    if icon is not None:
        img.alpha_composite(icon, (P(20), P(22)))
        text(d, (74, 34), "HWP 뷰어", 27, INK, SERIF_BOLD)
        text(d, (74, 72), "한글 문서(.hwp · .hwpx)를 그대로 펼쳐 보고 고칩니다", 12.5, SUB, SANS)
    else:
        text(d, (22, 34), "HWP 뷰어", 27, INK, SERIF_BOLD)
        text(d, (22, 72), "한글 문서(.hwp · .hwpx)를 그대로 펼쳐 보고 고칩니다", 12.5, SUB, SANS)
    rect(d, (22, 104, PANEL_W * 0.58, 156), 12, ACCENT)
    text(d, ((22 + PANEL_W * 0.58) / 2, 130), "문서 열기", 15.5, (255, 255, 255), SANS_BOLD, "mm")
    rect(d, (PANEL_W * 0.60, 104, PANEL_W - 22, 156), 12, CARD, ACCENT, 1)
    text(d, ((PANEL_W * 0.60 + PANEL_W - 22) / 2, 130), "새 문서", 15.5, INK, SANS_BOLD, "mm")

    text(d, (24, 180), "최근 문서", 13, SUB, SANS)
    items = [("회칙(2027).hwpx", "12월 8일 06:12 · HWPX"),
             ("채용 공고문.hwp", "12월 8일 06:02 · HWP"),
             ("취업희망 신청서.hwp", "12월 7일 22:10 · HWP"),
             ("화성시 가족센터 공고.hwp", "12월 6일 20:15 · HWP")]
    y = 204
    for name, when in items:
        rect(d, (18, y, PANEL_W - 18, y + 58), 12, CARD, LINE, 1)
        text(d, (34, y + 14), name, 14, INK, SANS)
        text(d, (34, y + 35), when, 11, SUB, SANS)
        text(d, (PANEL_W - 40, y + 28), "×", 17, SUB, SANS, "mm")
        y += 66
    text(d, (PANEL_W / 2, PANEL_H - 24), "읽기 · 편집 · 서식 · HWPX 저장 — 인터넷 없이 기기 안에서",
         10.5, SUB, SANS, "mm")
    return img


def panel_document(data, page_index, title, file_name, status, page_label=None, dark=False, edit=False,
                   selected=None, active=None, footnote=None, font_scale=1.0,
                   fit="폭 맞춤", columns=1):
    view = {"width": PANEL_W, "height": PANEL_H}
    img = Image.new("RGBA", (PANEL_W * K, PANEL_H * K), (DARK_DESK if dark else DESK) + (255,))
    d = ImageDraw.Draw(img)
    d.rectangle([0, 0, P(PANEL_W), P(PANEL_H)], fill=(DARK_DESK if dark else DESK))
    top = 96
    footnote_h = 40 if footnote else 0
    status_y = PANEL_H - footnote_h - 22
    room = status_y - top - 10
    avail = PANEL_W - 20
    built = build_page(View(data, avail, avail * 100.0 / float(data.get("page", {}).get("w", 59528) or 59528), font_scale))
    if fit == "높이 맞춤":
        # 쪽 하나가 화면 높이에 통째로 들어오게 — 가로를 그 비율만큼 좁혀 가운데에 놓습니다.
        if built.height > room:
            narrow = room / (built.height / built.width)
            built = build_page(View(data, narrow, narrow * 100.0 / float(data.get("page", {}).get("w", 59528) or 59528), font_scale))
    if page_label is None:
        page_label = "%d / %d 쪽" % (page_index + 1, len(built.pages))
    x0 = 10 + max(0.0, (avail - built.width) / 2.0)
    d.rectangle([P(6), P(top - 6), P(PANEL_W - 6), P(top + room + 6)], fill=(DARK_DESK if dark else DESK))
    draw_page_at(d, built, x0, top, built.width, dark, page_index, selected)
    draw_top_bar(d, view, dark, title, file_name, mode=edit)
    if edit:
        draw_edit_bar(d, view, dark, active)
    else:
        draw_read_bar(d, view, dark, 0 if font_scale < 0.85 else 1, fit=fit, columns=columns)
    draw_status(d, view, dark, status, page_label, status_y)
    if footnote:
        rect(d, (14, PANEL_H - 40, PANEL_W - 14, PANEL_H - 10), 9,
             DARK_ACCENT_SOFT if dark else ACCENT_SOFT, DARK_ACCENT if dark else ACCENT, 1)
        text(d, (PANEL_W / 2, PANEL_H - 25), footnote, 11.5,
             DARK_ACCENT if dark else ACCENT, SANS, "mm")
    return img


def panel_spread(data, page_index, title, file_name, status, page_label, dark=False, font_scale=1.0):
    """폴드 펼친 화면 — 두 쪽을 나란히([반반 보기]), 도구줄은 하나도 잘리지 않습니다."""
    width, height = 1240, 820
    view = {"width": width, "height": height, "wide": True}
    img = Image.new("RGBA", (width * K, height * K), (DARK_DESK if dark else DESK) + (255,))
    d = ImageDraw.Draw(img)
    d.rectangle([0, 0, P(width), P(height)], fill=(DARK_DESK if dark else DESK))
    top = 96
    room = height - top - 40
    gutter = 14.0
    avail = width - 40.0
    column = (avail - gutter) / 2.0
    page_h = room - 10.0
    ratio = data.get("page", {}).get("h", 84188) / float(data.get("page", {}).get("w", 59528) or 59528)
    page_w = min(column, page_h / ratio)
    page_h = page_w * ratio
    built = build_page(View(data, page_w, page_w * 100.0 / float(data.get("page", {}).get("w", 59528) or 59528), font_scale))
    used = built.width * 2 + gutter
    left = (width - used) / 2.0
    d.rectangle([0, P(top), P(width), P(top + room)], fill=(DARK_DESK if dark else DESK))
    y0 = top + max(0.0, (room - page_h) / 2.0)
    for column_index in range(2):
        index = page_index + column_index
        if index >= len(built.pages):
            break
        draw_page_at(d, built, left + column_index * (built.width + gutter), y0,
                     built.width, dark, index)
    draw_top_bar(d, view, dark, title, file_name, mode=False)
    draw_read_bar(d, view, dark, 1, fit="높이 맞춤", columns=2)
    draw_status(d, view, dark, status, page_label, height - 20)
    return img


def panel_save(data, saved_bytes):
    """HWPX 로 저장 — 파일 이름을 넣고 저장한 뒤 결과를 보여 주는 화면."""
    img = Image.new("RGBA", (PANEL_W * K, PANEL_H * K), DESK + (255,))
    d = ImageDraw.Draw(img)
    d.rectangle([0, 0, P(PANEL_W), P(PANEL_H)], fill=DESK)
    view = {"width": PANEL_W, "height": PANEL_H}
    built = build_page(View(data, PANEL_W - 20, (PANEL_W - 20) * 100.0 / float(data.get("page", {}).get("w", 59528) or 59528)))
    draw_doc(d, built, (10, 96, PANEL_W - 20, PANEL_H - 132), False, page_index=0)
    draw_top_bar(d, view, False, data.get("title") or "회칙(2027)", "회칙(2027).hwpx", mode=True)
    draw_edit_bar(d, view, False, "HWPX저장")
    # 어두운 판(뒤 화면 가리기) — 알파를 섞어 반투명하게
    overlay = Image.new("RGBA", (PANEL_W * K, PANEL_H * K), (0, 0, 0, 110))
    img = Image.alpha_composite(img, overlay)
    d = ImageDraw.Draw(img)
    # 저장 대화상자
    rect(d, (30, 250, PANEL_W - 30, 470), 16, CARD, LINE, 1)
    text(d, (50, 274), "HWPX로 저장", 16, INK, SANS_BOLD)
    text(d, (50, 304), "저장할 곳과 이름", 11.5, SUB, SANS)
    rect(d, (50, 322, PANEL_W - 50, 360), 9, (250, 249, 245), LINE, 1)
    text(d, (64, 341), "회칙(2027).hwpx", 13.5, INK, SANS, "lm")
    text(d, (50, 372), "표준 HWPX(ZIP + XML) · 그림·표·서식 그대로", 10.5, SUB, SANS)
    rect(d, (PANEL_W - 172, 404, PANEL_W - 110, 436), 9, (244, 242, 237), LINE, 1)
    text(d, (PANEL_W - 141, 420), "취소", 13, INK, SANS, "mm")
    rect(d, (PANEL_W - 104, 404, PANEL_W - 50, 436), 9, ACCENT)
    text(d, (PANEL_W - 77, 420), "저장", 13, (255, 255, 255), SANS_BOLD, "mm")
    # 결과
    rect(d, (26, 520, PANEL_W - 26, 622), 12, CARD, ACCENT, 1)
    text(d, (44, 540), "HWPX 로 저장했어요", 14.5, ACCENT, SANS_BOLD)
    text(d, (44, 566), "회칙(2027).hwpx · %d KB" % max(1, saved_bytes // 1024), 12, INK, SANS)
    text(d, (44, 590), "mimetype + header.xml + section0.xml + BinData", 10.5, SUB, SANS)
    draw_status(d, view, False, "HWPX · 문단 %d개 · 표 %d개" % (
        data.get("stats", {}).get("paras", 0), data.get("stats", {}).get("tables", 0)), "1 / 1 쪽", PANEL_H - 20)
    return img


def panel_icon():
    """새 아이콘 — 크게 하나, 그리고 다섯 벌(mdpi~xxxhdpi)."""
    img = Image.new("RGBA", (PANEL_W * K, PANEL_H * K), DESK + (255,))
    d = ImageDraw.Draw(img)
    d.rectangle([0, 0, P(PANEL_W), P(PANEL_H)], fill=DESK)
    text(d, (22, 30), "새 아이콘", 22, INK, SERIF_BOLD)
    text(d, (22, 60), "파랑 바탕 · 접힌 종이 · ㅎ · HWP 띠", 12, SUB, SANS)

    big = app_icon(168)
    if big is not None:
        card = (PANEL_W - 220) / 2.0
        rect(d, (card, 96, card + 220, 330), 26, CARD, LINE, 1)
        img.alpha_composite(big, (P(card + 26), P(110)))

    text(d, (PANEL_W / 2, 356), "ic_launcher.png · 2048px 로 그려 LANCZOS 로 줄임", 10.5, SUB, SANS, "mm")
    y = 392
    x = 26
    for name, size in (("mdpi", 48), ("hdpi", 72), ("xhdpi", 96), ("xxhdpi", 144), ("xxxhdpi", 192)):
        path = os.path.join(HERE, "app", "res", "mipmap-" + name, "ic_launcher.png")
        if not os.path.exists(path):
            continue
        side = 54
        icon = Image.open(path).convert("RGBA").resize((P(side), P(side)), Image.LANCZOS)
        img.alpha_composite(icon, (P(x), P(y)))
        text(d, (x + side / 2, y + side + 14), "%dpx" % size, 10, SUB, SANS, "mm")
        text(d, (x + side / 2, y + side + 28), name, 9.5, SUB, SANS, "mm")
        x += side + 26
    text(d, (PANEL_W / 2, PANEL_H - 26), "같은 그림을 다섯 밀도로 — 어느 화면에서도 또렷합니다", 10.5, SUB, SANS, "mm")
    return img


def caption(img, title, note):
    out = Image.new("RGBA", (img.width, img.height + P(48)), (0, 0, 0, 0))
    out.paste(img, (0, 0))
    d = ImageDraw.Draw(out)
    text(d, (P(4), img.height / K + 8), title, 14, INK, SANS_BOLD)
    text(d, (P(4), img.height / K + 28), note, 11.5, SUB, SANS)
    return out


def main():
    rules = load_doc(os.path.join(HERE, "..", "..", "documents", "seosan-marathon-rules", "회칙(2027).hwp"))
    notice = load_doc(os.path.join(
        HERE, "..", "..", "downloads",
        "261202 [경인지역관내] 공무직(보험가입조사원 근로자정보입력원 시설방호원) 채용 공고문.hwp"))
    notice_stats = notice.get("stats", {})
    rules_stats = rules.get("stats", {})

    frames = [
        caption(panel_document(rules, 1, "회칙(2027)", "회칙(2027).hwp",
                               "HWP · 문단 %d개 · 그림 %d개" % (rules_stats.get("paras", 0),
                                                              rules_stats.get("images", 0)),
                               "2 / 7 쪽", fit="높이 맞춤",
                               footnote="높이 맞춤 — 한 쪽이 잘리지 않고 다 들어옴",
                               font_scale=0.95),
                "① 높이 맞춤 — 본문이 깨끗하게",
                "없던 취소선·밑줄이 그어지지 않음 · 원본 서식만 그대로"),
        caption(panel_spread(rules, 4, "회칙(2027)", "회칙(2027).hwp",
                             "HWP · 문단 %d개 · 그림 %d개" % (rules_stats.get("paras", 0),
                                                            rules_stats.get("images", 0)),
                             "5 · 6 / 7 쪽"),
                "② 폴드 반반 보기 — 두 쪽 나란히",
                "왼쪽·오른쪽 쪽을 함께 · 위 도구줄 잘림 없음(높이 맞춤 · 2쪽)"),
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
