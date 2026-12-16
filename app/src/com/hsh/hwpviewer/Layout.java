package com.hsh.hwpviewer;

import java.util.ArrayList;
import java.util.List;

/**
 * 지면 배치 — 문단을 줄로 나누고, 표·그림·머리말·꼬리말을 쪽에 앉힙니다.
 *
 * 화면(`DocView`)과 PDF 내보내기가 **같은 배치**를 씁니다. 그래서 화면에서 본 그대로
 * PDF 가 나옵니다. 안드로이드에 기대지 않는 순수 계산이라 PC 에서 단위 시험으로 확인합니다.
 *
 * 용지·여백은 문서의 HWPUNIT 값을 화면 폭에 맞춰 줄여 쓰고, 글자는 읽기 좋도록
 * `unitPerPt`(1pt 를 몇 px 로 그릴지)로 따로 키웁니다.
 */
public final class Layout {
    /** 글자 폭을 재는 도구(화면은 Paint, 시험은 근사값). */
    public interface Metrics {
        float width(String text, float size, boolean bold, boolean italic, boolean sans);
    }

    /** 글자 조각 하나 — 모양을 그대로 들고 다닙니다. */
    public static final class Seg {
        public final String text;
        /** 화면에서 그릴 글자 크기(px). 문서의 pt 값이 아닙니다. */
        public final float size;
        public final boolean bold;
        public final boolean italic;
        public final boolean underline;
        public final boolean strike;
        public final boolean sans;
        public final float spacing;
        public final float ratio;
        public final boolean superscript;
        public final boolean subscript;
        public final boolean pageNum;
        public final int color;
        public final Integer shade;
        public float width;

        Seg(String text, Doc.Style style, float size, float width) {
            this.text = text;
            this.size = size;
            this.bold = style.bold;
            this.italic = style.italic;
            this.underline = style.underline;
            this.strike = style.strike;
            this.sans = style.sans;
            this.spacing = style.spacing;
            this.ratio = style.ratio;
            this.superscript = style.superscript;
            this.subscript = style.subscript;
            this.pageNum = style.pageNum;
            this.color = style.color;
            this.shade = style.shade;
            this.width = width;
        }

        /** 글자 안 빈칸 수 — 양쪽 정렬에서 이만큼 넓어집니다. */
        int spaces() {
            int count = 0;
            for (int i = 0; i < text.length(); i++) {
                if (text.charAt(i) == ' ') {
                    count++;
                }
            }
            return count;
        }
    }

    public static final class Line {
        public final List<Seg> segs = new ArrayList<>();
        public float width;
        public float height;
        /** 문단의 길(`b3`, `b5:c0,0:b1`). */
        public String path = "";
        public String align = "left";
        public int start;   // 문단 글자에서 시작 위치
        public int end;     // 끝 위치(포함하지 않음)
        public float x;
        public float y;     // 쪽 안에서의 위치
        public float indent;

        public String text() {
            StringBuilder out = new StringBuilder();
            for (Seg seg : segs) {
                out.append(seg.text);
            }
            return out.toString();
        }
    }

    public abstract static class Box {
        public float x;
        public float y;
        public float width;
        public float height;
    }

    public static final class LineBox extends Box {
        public final Line line;

        LineBox(Line line) {
            this.line = line;
        }
    }

    public static final class TableBox extends Box {
        public Doc.Table table;
        public final List<CellBox> cells = new ArrayList<>();
        public float[] rowY = new float[]{0f, 0f};
        public float[] rowHeights = new float[1];
        public int rows = 1;

        /** 표를 행 범위로 잘라 냅니다(쪽을 넘길 때). */
        public TableBox slice(int fromRow, int toRow) {
            TableBox part = new TableBox();
            part.table = table;
            part.rows = Math.max(0, toRow - fromRow);
            part.rowHeights = new float[part.rows];
            part.rowY = new float[part.rows + 1];
            float offset = rowY[fromRow];
            for (int i = 0; i < part.rows; i++) {
                part.rowHeights[i] = rowHeights[fromRow + i];
                part.rowY[i] = rowY[fromRow + i] - offset;
            }
            part.rowY[part.rows] = rowY[toRow] - offset;
            part.width = width;
            part.height = part.rowY[part.rows];
            for (CellBox cell : cells) {
                int row = cell.cell.row;
                if (row < fromRow || row >= toRow) {
                    continue;
                }
                CellBox copy = new CellBox();
                copy.cell = cell.cell;
                copy.x = cell.x;
                copy.y = cell.y - offset;
                copy.width = cell.width;
                copy.height = cell.height;
                copy.align = cell.align;
                copy.padTop = cell.padTop;
                copy.padBottom = cell.padBottom;
                copy.padLeft = cell.padLeft;
                copy.padRight = cell.padRight;
                copy.lines.addAll(cell.lines);
                part.cells.add(copy);
            }
            return part;
        }
    }

    public static final class CellBox {
        public Doc.Cell cell;
        public float x;
        public float y;
        public float width;
        public float height;
        public final List<Line> lines = new ArrayList<>();
        public String align = "left";
        public float padTop;
        public float padBottom;
        public float padLeft;
        public float padRight;
    }

    public static final class ImageBox extends Box {
        public Doc.Picture picture;
    }

    public static final class FrameBox extends Box {
        public Doc.Frame frame;
        public final List<Line> lines = new ArrayList<>();
    }

    public static final class Page {
        public final List<Box> boxes = new ArrayList<>();
        /** 쪽 위쪽이 문서 전체에서 놓이는 y (화면 그리기용). */
        public float top;
        /** 쪽 왼쪽이 문서 전체에서 놓이는 x — 두 쪽 보기에서 오른쪽 쪽이 씁니다. */
        public float left;
        public float width;
        public float height;
    }

    /** 문단을 탭했을 때 고를 대상. */
    public static final class Target {
        public String path = "";
        public String text = "";
        public boolean cell;
        public float left;
        public float top;
        public float right;
        public float bottom;
    }

    // ── 설정
    public float pageWidth = 360f;
    public float pageHeight = 510f;
    public float padLeft = 18f;
    public float padRight = 18f;
    public float padTop = 18f;
    public float padBottom = 14f;
    /** 문서 1pt 를 그리는 px. */
    public float unitPerPt = 3f;
    public float fontScale = 1f;
    public float borderUnit = 1f;

    private final Metrics metrics;
    public final List<Page> pages = new ArrayList<>();
    public final List<Box> headerBoxes = new ArrayList<>();
    public final List<Box> footerBoxes = new ArrayList<>();
    public float headerHeight;
    public float footerHeight;
    /** 본문이 시작하는 쪽 위에서의 y — 머리말이 앉을 자리를 비워 둡니다. */
    public float bodyTop;
    private final Doc doc;

    public Layout(Doc doc, Metrics metrics) {
        this.doc = doc;
        this.metrics = metrics;
    }

    public float contentWidth() {
        return Math.max(40f, pageWidth - padLeft - padRight);
    }

    /** 본문이 들어가는 높이. */
    public float contentHeight() {
        return Math.max(60f, pageHeight - padTop - padBottom);
    }

    /** HWPUNIT 를 글자 크기 기준 px 로. */
    public float hwp(float value) {
        return value / 100f * unitPerPt * fontScale;
    }

    /** 문서를 쪽들로 나눕니다. */
    public void build() {
        pages.clear();
        headerBoxes.clear();
        footerBoxes.clear();
        headerHeight = 0f;
        footerHeight = 0f;
        if (doc == null) {
            return;
        }
        // 머리말·꼬리말 배치
        if (!doc.header.isEmpty()) {
            List<Box> boxes = layoutBlocks(doc.header, contentWidth());
            float y = 0f;
            for (Box box : boxes) {
                box.x += padLeft;
                box.y = y;
                y += box.height;
            }
            headerBoxes.addAll(boxes);
            headerHeight = y;
        }
        if (!doc.footer.isEmpty()) {
            List<Box> boxes = layoutBlocks(doc.footer, contentWidth());
            float y = 0f;
            for (Box box : boxes) {
                box.x += padLeft;
                box.y = y;
                y += box.height;
            }
            footerBoxes.addAll(boxes);
            footerHeight = y;
        }
        // 머리말·꼬리말이 본문을 덮지 않도록 본문 시작/끝을 밀어 둡니다.
        if (headerHeight > 0f) {
            padTop = Math.max(padTop, headerHeight + 14f);
        }
        if (footerHeight > 0f) {
            padBottom = Math.max(padBottom, footerHeight + 14f);
        }
        bodyTop = padTop;

        Page page = new Page();
        page.width = pageWidth;
        page.height = pageHeight;
        float y = 0f;
        float bodyHeight = contentHeight();
        for (Doc.Block block : doc.blocks) {
            if (block instanceof Doc.Para) {
                Doc.Para para = (Doc.Para) block;
                // 문서가 `쪽 나누기` 를 걸어 둔 문단은 새 쪽에서 시작합니다.
                if (para.pageBreak && (!page.boxes.isEmpty() || y > 0f)) {
                    page = addPage(page);
                    y = 0f;
                }
                float before = hwp(para.spaceBefore);
                if (before > 0f && y > 0f) {
                    y += before;
                }
                List<Line> lines = wrapParagraph(para, contentWidth());
                float leftMargin = Math.max(0f, hwp(para.marginLeft));
                for (Line line : lines) {
                    if (y + line.height > bodyHeight && y > 0f) {
                        page = addPage(page);
                        y = 0f;
                    }
                    // 문단 왼쪽 여백 + 첫 줄 들여쓰기(음수면 내어쓰기).
                    float lineLeft = padLeft + leftMargin + line.indent;
                    if (lineLeft < padLeft) {
                        lineLeft = padLeft;
                    }
                    line.x = lineLeft;
                    line.y = y;
                    LineBox box = new LineBox(line);
                    box.x = lineLeft;
                    box.y = y;
                    box.width = padLeft + contentWidth() - lineLeft;
                    box.height = line.height;
                    page.boxes.add(box);
                    y += line.height;
                }
                y += hwp(para.spaceAfter);
            } else if (block instanceof Doc.Table) {
                TableBox table = layoutTable((Doc.Table) block, contentWidth());
                if (table != null) {
                    if (table.height <= bodyHeight) {
                        table.x = padLeft;
                    }
                    int row = 0;
                    while (row < table.rows) {
                        float room = bodyHeight - y;
                        if (table.rowHeights[row] > room && y > 0f) {
                            page = addPage(page);
                            y = 0f;
                            room = bodyHeight;
                        }
                        int end = row;
                        float used = 0f;
                        while (end < table.rows && used + table.rowHeights[end] <= room) {
                            used += table.rowHeights[end];
                            end++;
                        }
                        if (end == row) {
                            end = row + 1; // 한 줄도 안 들어가면 그대로 놓습니다.
                        }
                        TableBox part = table.slice(row, end);
                        part.x = padLeft;
                        part.y = y;
                        page.boxes.add(part);
                        y += part.height;
                        row = end;
                        if (row < table.rows) {
                            page = addPage(page);
                            y = 0f;
                        }
                    }
                    y += hwp(200);
                }
            } else if (block instanceof Doc.Picture) {
                ImageBox image = layoutImage((Doc.Picture) block, contentWidth());
                if (image != null) {
                    if (y + image.height > bodyHeight && y > 0f) {
                        page = addPage(page);
                        y = 0f;
                    }
                    image.x = padLeft + (contentWidth() - image.width) / 2f;
                    image.y = y;
                    page.boxes.add(image);
                    y += image.height + hwp(200);
                }
            } else if (block instanceof Doc.Frame) {
                FrameBox frame = layoutFrame((Doc.Frame) block, contentWidth());
                if (frame != null) {
                    if (y + frame.height > bodyHeight && y > 0f) {
                        page = addPage(page);
                        y = 0f;
                    }
                    frame.x = padLeft;
                    frame.y = y;
                    page.boxes.add(frame);
                    y += frame.height + hwp(200);
                }
            }
            if (y > bodyHeight) {
                page = addPage(page);
                y = 0f;
            }
        }
        if (!page.boxes.isEmpty() || pages.isEmpty()) {
            addPage(page);
        }
        arrangeColumns(1, 0f);
    }

    /**
     * 보기 방식에 따른 쪽 크기 — `[폭 맞춤]` 은 쪽 가로를 화면 가로에, `[높이 맞춤]` 은
     * 쪽 하나가 화면 높이에 통째로 들어오게 맞춥니다. `[2쪽]` 이면 쪽 폭을 반으로 나눕니다.
     *
     * @return {쪽 폭, 쪽 높이}
     */
    public static float[] pageSize(float availableWidth, float ratio, int columns, float gutter,
                                   float viewportHeight, boolean fitHeight) {
        int cols = Math.max(1, Math.min(2, columns));
        float width = Math.max(120f, availableWidth);
        float column = cols == 2 ? (width - gutter) / 2f : width;
        column = Math.max(120f, column);
        float pageW = column;
        float pageH = pageW * ratio;
        if (fitHeight && viewportHeight > 0f) {
            float room = Math.max(80f, viewportHeight);
            float byHeight = room / ratio;
            if (byHeight < pageW) {
                pageW = byHeight;
                pageH = room;
            }
        }
        return new float[]{Math.max(120f, pageW), Math.max(80f, pageH)};
    }

    /**
     * 쪽들을 화면에 늘어놓습니다.
     *
     * `columns = 1` 이면 위에서 아래로 한 줄로, `2` 면 폴드 펼친 화면처럼 왼쪽·오른쪽에
     * 나란히 놓습니다. 쪽 폭·높이는 그대로이고 자리(top·left)만 잡습니다.
     */
    public void arrangeColumns(int columns, float gutter) {
        int cols = Math.max(1, Math.min(2, columns));
        if (cols == 1) {
            float top = 0f;
            for (Page page : pages) {
                page.left = 0f;
                page.top = top;
                top += page.height + PAGE_GAP;
            }
            return;
        }
        float rowHeight = pageHeight + PAGE_GAP;
        for (int i = 0; i < pages.size(); i++) {
            Page page = pages.get(i);
            page.left = (i % cols) * (pageWidth + gutter);
            page.top = (i / cols) * rowHeight;
        }
    }

    /** 두 쪽 보기에서 두 쪽을 담는 폭. */
    public float rowWidth(int columns, float gutter) {
        int cols = Math.max(1, Math.min(2, columns));
        return pageWidth * cols + gutter * (cols - 1);
    }

    public static final float PAGE_GAP = 14f;

    private Page addPage(Page page) {
        if (page.width <= 0f) {
            page.width = pageWidth;
        }
        pages.add(page);
        Page next = new Page();
        next.width = pageWidth;
        next.height = pageHeight;
        return next;
    }

    public float totalHeight() {
        if (pages.isEmpty()) {
            return pageHeight;
        }
        float bottom = 0f;
        for (Page page : pages) {
            bottom = Math.max(bottom, page.top + page.height);
        }
        return bottom;
    }

    /** 머리말이 놓이는 y (쪽 위에서). */
    public float headerY() {
        return Math.max(2f, padTop - headerHeight - 6f);
    }

    /** 꼬리말이 놓이는 y (쪽 위에서). 종이 밖으로 나가지 않게 붙입니다. */
    public float footerY() {
        float preferred = pageHeight - padBottom + 4f;
        float limit = pageHeight - footerHeight - 2f;
        return Math.max(padTop, Math.min(preferred, limit));
    }

    // ── 블록 목록(머리말·꼬리말·글상자) → 상자

    private List<Box> layoutBlocks(List<Doc.Block> blocks, float width) {
        List<Box> out = new ArrayList<>();
        float y = 0f;
        for (Doc.Block block : blocks) {
            if (block instanceof Doc.Para) {
                Doc.Para para = (Doc.Para) block;
                y += hwp(para.spaceBefore);
                for (Line line : wrapParagraph(para, width)) {
                    line.x = line.indent;
                    line.y = y;
                    LineBox box = new LineBox(line);
                    box.x = line.indent;
                    box.y = y;
                    box.width = width - line.indent;
                    box.height = line.height;
                    out.add(box);
                    y += line.height;
                }
                y += hwp(para.spaceAfter);
            } else if (block instanceof Doc.Table) {
                TableBox table = layoutTable((Doc.Table) block, width);
                if (table != null) {
                    table.x = 0f;
                    table.y = y;
                    out.add(table);
                    y += table.height + hwp(120);
                }
            } else if (block instanceof Doc.Picture) {
                ImageBox image = layoutImage((Doc.Picture) block, width);
                if (image != null) {
                    image.x = (width - image.width) / 2f;
                    image.y = y;
                    out.add(image);
                    y += image.height;
                }
            } else if (block instanceof Doc.Frame) {
                FrameBox frame = layoutFrame((Doc.Frame) block, width);
                if (frame != null) {
                    frame.x = 0f;
                    frame.y = y;
                    out.add(frame);
                    y += frame.height;
                }
            }
        }
        return out;
    }

    // ── 문단 → 줄

    public List<Line> wrapParagraph(Doc.Para para, float width) {
        float spacing = para.lineSpacing;
        float fixedHeight = para.lineFixed ? hwp(para.lineSpacing) : 0f;
        List<Line> out = new ArrayList<>();
        Line current = new Line();
        current.path = para.path;
        current.align = para.align;
        boolean any = false;
        int runStart = 0;
        float indent = hwp(para.indent);
        float available = Math.max(24f, width - Math.max(0f, hwp(para.marginLeft)) - Math.max(0f, hwp(para.marginRight)));
        // 첫 줄은 들여쓰기만큼 좁아지고(양수), 내어쓰기(음수)면 그만큼 넓어집니다.
        // 예전에는 첫 줄도 같은 폭으로 재서 들여쓰기 문단의 첫 줄이 원본보다 길었습니다.
        float firstLimit = Math.max(24f, available - indent);
        boolean firstLine = true;

        for (Doc.Run run : para.runs) {
            String text = run.text;
            float size = run.style.size * unitPerPt * fontScale;
            String[] parts = text.split("\n", -1);
            int partStart = runStart;
            for (int part = 0; part < parts.length; part++) {
                if (part > 0) {
                    partStart += parts[part - 1].length() + 1;
                    if (!current.segs.isEmpty()) {
                        out.add(current);
                        current = new Line();
                        current.path = para.path;
                        current.align = para.align;
                        current.start = partStart;
                        firstLine = false;
                    }
                }
                String piece = parts[part];
                int i = 0;
                while (i < piece.length()) {
                    float widthLimit = firstLine ? firstLimit : available;
                    int breakAt = nextBreak(piece, i);
                    String token = piece.substring(i, breakAt);
                    float tokenWidth = segWidth(token, run.style, size);
                    if (!current.segs.isEmpty() && current.width + tokenWidth > widthLimit) {
                        out.add(current);
                        current = new Line();
                        current.path = para.path;
                        current.align = para.align;
                        current.start = partStart + i;
                        firstLine = false;
                    }
                    if (tokenWidth > widthLimit && current.segs.isEmpty()) {
                        // 한 단어가 한 줄보다 길면 글자 단위로 자릅니다.
                        int taken = 0;
                        for (int k = 0; k < token.length(); k++) {
                            float pieceWidth = segWidth(token.substring(taken, k + 1), run.style, size);
                            if (pieceWidth > widthLimit && taken < k) {
                                appendSeg(current, token.substring(taken, k), run.style, size, spacing, fixedHeight);
                                out.add(current);
                                current = new Line();
                                current.path = para.path;
                                current.align = para.align;
                                current.start = partStart + i + k;
                                firstLine = false;
                                taken = k;
                            }
                        }
                        if (taken < token.length()) {
                            appendSeg(current, token.substring(taken), run.style, size, spacing, fixedHeight);
                        }
                    } else {
                        appendSeg(current, token, run.style, size, spacing, fixedHeight);
                    }
                    any = true;
                    i = breakAt;
                }
            }
            runStart += text.length();
        }

        if (!current.segs.isEmpty() || !any) {
            if (!any && current.height <= 0f) {
                current.height = lineHeight(para.size * unitPerPt * fontScale, para.lineSpacing, fixedHeight);
            }
            out.add(current);
        }
        // 들여쓰기는 첫 줄에만 붙입니다. 음수면 내어쓰기 — 왼쪽 여백만큼만 나갑니다.
        if (!out.isEmpty()) {
            float first = indent;
            if (first < 0f) {
                first = Math.max(first, -Math.max(0f, hwp(para.marginLeft)));
            }
            out.get(0).indent = first;
        }
        for (Line line : out) {
            line.end = line.start + line.text().length();
        }
        justify(out, available);
        return out;
    }

    /**
     * 양쪽 정렬 — 한글처럼 **줄을 넘겨 이어지는 줄만** 폭을 채우고,
     * 문단의 마지막 줄과 한 줄짜리 문단은 왼쪽에 그대로 둡니다.
     * 남는 폭은 낱말 사이 빈칸에 고르게 나눠 넣습니다.
     */
    private void justify(List<Line> lines, float available) {
        int count = lines.size();
        for (int i = 0; i < count - 1; i++) {
            Line line = lines.get(i);
            if (!"justify".equals(line.align)) {
                continue;
            }
            float target = Math.max(24f, available - Math.max(0f, line.indent));
            float extra = target - line.width;
            if (extra <= 0.5f) {
                continue;
            }
            int gaps = 0;
            for (Seg seg : line.segs) {
                gaps += seg.spaces();
            }
            if (gaps == 0) {
                continue;
            }
            // 한 칸이 지나치게 벌어지면 거기서 멈춥니다.
            float add = Math.min(extra / gaps, Math.max(2f, line.height * 0.75f));
            for (Seg seg : line.segs) {
                int own = seg.spaces();
                if (own > 0) {
                    seg.width += add * own;
                }
            }
            line.width += add * gaps;
        }
    }

    private static int nextBreak(String text, int from) {
        int i = from;
        while (i < text.length() && text.charAt(i) == ' ') {
            i++;
            if (i - from > 0 && text.charAt(i - 1) != ' ') {
                break;
            }
        }
        while (i < text.length() && text.charAt(i) != ' ') {
            i++;
        }
        while (i < text.length() && text.charAt(i) == ' ') {
            i++;
        }
        if (i == from) {
            i = Math.min(text.length(), from + 1);
        }
        return i;
    }

    /** 자간·장평·첨자를 반영한 글자 폭. 재는 쪽과 그리는 쪽(PagePainter)이 같은 규칙을 씁니다. */
    private float segWidth(String text, Doc.Style style, float size) {
        float drawSize = (style.superscript || style.subscript) ? size * 0.7f : size;
        float width = metrics.width(text, drawSize, style.bold, style.italic, style.sans);
        width *= style.ratio / 100f;
        // 자간은 글자마다 크기 대비 %만큼 벌어집니다(마지막 글자 뒤는 빼지 않는 근사).
        width += drawSize * style.spacing / 100f * text.length();
        return Math.max(0f, width);
    }

    private void appendSeg(Line line, String text, Doc.Style style, float size, float spacing,
                           float fixedHeight) {
        if (text.isEmpty()) {
            return;
        }
        float width = segWidth(text, style, size);
        line.segs.add(new Seg(text, style, size, width));
        line.width += width;
        line.height = Math.max(line.height, lineHeight(size, spacing, fixedHeight));
    }

    private float lineHeight(float sizePx, float spacingPercent, float fixedPx) {
        if (fixedPx > 0f) {
            return Math.max(sizePx * 1.08f, fixedPx);
        }
        float spacing = spacingPercent <= 0f ? 160f : spacingPercent;
        return Math.max(sizePx * 1.08f, sizePx * spacing / 100f);
    }

    /** 줄 간격 % 만 쓰는 자리(표 칸 등)의 높이. */
    private float lineHeight(float sizePx, float spacingPercent) {
        return lineHeight(sizePx, spacingPercent, 0f);
    }

    /**
     * 바탕색 위에서 읽히는 글자색 — 진한 칸 배경에 검은 글자가 겹치면 안 보이므로
     * 배경이 어두울 때는 종이색 글자로 바꿉니다(한글도 그렇게 보여 줍니다).
     * 회색 띠(#808080) 위의 검은 글자는 원본에서도 그대로 읽히므로 바꾸지 않습니다.
     */
    public static int inkOnFill(int ink, int fill) {
        int fillBright = brightness(fill);
        if (fillBright >= 110) {
            return ink;
        }
        if (brightness(ink) >= 150) {
            return ink;
        }
        return 0xFFF6F5F0;
    }

    /** 0=검정, 255=흰색. */
    public static int brightness(int color) {
        int r = (color >> 16) & 0xFF;
        int g = (color >> 8) & 0xFF;
        int b = color & 0xFF;
        return (r * 299 + g * 587 + b * 114) / 1000;
    }

    // ── 표

    public TableBox layoutTable(Doc.Table table, float available) {
        if (table.cells.isEmpty()) {
            return null;
        }
        int cols = Math.max(table.cols, 1);
        int rows = Math.max(table.rows, 1);
        float[] widths = new float[cols];
        // 1) 원본 열 폭(HWPUNIT)
        for (int c = 0; c < cols && c < table.colWidths.size(); c++) {
            Integer value = table.colWidths.get(c);
            if (value != null && value > 0) {
                widths[c] = value;
            }
        }
        // 2) 없으면 칸 폭에서
        for (int c = 0; c < cols; c++) {
            if (widths[c] > 0f) {
                continue;
            }
            for (Doc.Cell cell : table.cells) {
                if (cell.col <= c && c < cell.col + cell.colSpan && cell.width > 0) {
                    widths[c] = Math.max(widths[c], cell.width / (float) Math.max(1, cell.colSpan));
                }
            }
        }
        float total = 0f;
        int missing = 0;
        for (int c = 0; c < cols; c++) {
            total += widths[c];
            if (widths[c] <= 0f) {
                missing++;
            }
        }
        float average = total > 0 ? total / Math.max(1, cols - missing) : 1000f;
        for (int c = 0; c < cols; c++) {
            if (widths[c] <= 0f) {
                widths[c] = average;
            }
        }
        total = 0f;
        for (float w : widths) {
            total += w;
        }
        float scale = total > 0 ? available / total : 0f;
        TableBox box = new TableBox();
        box.table = table;
        box.width = available;
        float[] colX = new float[cols + 1];
        float x = 0f;
        for (int c = 0; c < cols; c++) {
            float w = widths[c] * scale;
            colX[c] = x;
            widths[c] = w;
            x += w;
        }
        colX[cols] = x;

        // 칸마다 줄을 만들어 높이를 잽니다.
        float[] rowHeights = new float[rows];
        List<CellBox> cellBoxes = new ArrayList<>();
        for (Doc.Cell cell : table.cells) {
            if (cell.row >= rows || cell.col >= cols) {
                continue;
            }
            float left = colX[cell.col];
            int lastCol = Math.min(cols, cell.col + cell.colSpan) - 1;
            float right = colX[lastCol + 1];
            CellBox cellBox = new CellBox();
            cellBox.cell = cell;
            cellBox.x = left;
            cellBox.width = Math.max(8f, right - left);
            cellBox.padLeft = hwp(cell.style.padding[0]);
            cellBox.padRight = hwp(cell.style.padding[1]);
            cellBox.padTop = hwp(cell.style.padding[2]);
            cellBox.padBottom = hwp(cell.style.padding[3]);
            float inner = Math.max(10f, cellBox.width - cellBox.padLeft - cellBox.padRight);
            String align = "left";
            for (Doc.Block block : cell.blocks) {
                if (block instanceof Doc.Para) {
                    Doc.Para para = (Doc.Para) block;
                    if (cellBox.lines.isEmpty()) {
                        align = para.align;
                    }
                    cellBox.lines.addAll(wrapParagraph(para, inner));
                } else if (block instanceof Doc.Table) {
                    // 표 안의 표는 글자만 이어 넣습니다(내용이 사라지지 않게).
                    flattenTable((Doc.Table) block, inner, cellBox.lines);
                }
            }
            float height = cellBox.padTop + cellBox.padBottom;
            for (Line line : cellBox.lines) {
                height += line.height;
            }
            if (height <= cellBox.padTop + cellBox.padBottom) {
                height += lineHeight(10f * unitPerPt * fontScale, 160f);
            }
            // 칸 높이는 문서가 정한 최소 높이(HWPUNIT)를 밑돌지 않습니다 — 신청서처럼
            // 빈 칸 높이가 정해진 표가 글자 높이만으로 납작해지던 문제.
            if (cell.height > 0) {
                height = Math.max(height, hwp(cell.height));
            }
            cellBox.align = align;
            cellBox.height = height;
            cellBoxes.add(cellBox);
            int span = Math.max(1, cell.rowSpan);
            float share = height / span;
            for (int r = cell.row; r < Math.min(rows, cell.row + span); r++) {
                rowHeights[r] = Math.max(rowHeights[r], share);
            }
        }
        for (int r = 0; r < rows; r++) {
            if (rowHeights[r] <= 0f) {
                rowHeights[r] = lineHeight(10f * unitPerPt * fontScale, 160f);
            }
        }
        float[] rowY = new float[rows + 1];
        float y = 0f;
        for (int r = 0; r < rows; r++) {
            rowY[r] = y;
            y += rowHeights[r];
        }
        rowY[rows] = y;
        box.height = y;
        box.rows = rows;
        box.rowY = rowY;
        box.rowHeights = rowHeights;

        for (CellBox cellBox : cellBoxes) {
            int row = cellBox.cell.row;
            int lastRow = Math.min(rows, row + Math.max(1, cellBox.cell.rowSpan)) - 1;
            cellBox.y = rowY[row];
            cellBox.height = Math.max(cellBox.height, rowY[lastRow + 1] - rowY[row]);
            box.cells.add(cellBox);
        }
        return box;
    }

    private void flattenTable(Doc.Table table, float width, List<Line> out) {
        for (Doc.Cell cell : table.cells) {
            for (Doc.Block block : cell.blocks) {
                if (block instanceof Doc.Para) {
                    out.addAll(wrapParagraph((Doc.Para) block, width));
                } else if (block instanceof Doc.Table) {
                    flattenTable((Doc.Table) block, width, out);
                }
            }
        }
    }

    // ── 그림 · 글상자

    public ImageBox layoutImage(Doc.Picture picture, float available) {
        if (picture.imageIndex < 0 || picture.imageIndex >= doc.images.size()) {
            return null;
        }
        Doc.ImageInfo info = doc.images.get(picture.imageIndex);
        float width;
        float height;
        if (picture.width > 0 && picture.height > 0) {
            float scale = contentWidth() / Math.max(1f, doc.page.w - doc.page.left - doc.page.right);
            width = picture.width * scale;
            height = picture.height * scale;
        } else if (info.width > 0 && info.height > 0) {
            width = info.width * unitPerPt * 0.35f;
            height = info.height * unitPerPt * 0.35f;
        } else {
            width = available * 0.6f;
            height = width * 0.6f;
        }
        float limit = available;
        if (width > limit) {
            float ratio = limit / width;
            width = limit;
            height = height * ratio;
        }
        if (height > contentHeight() * 0.8f) {
            float ratio = (contentHeight() * 0.8f) / height;
            height = contentHeight() * 0.8f;
            width = width * ratio;
        }
        if (width < 12f || height < 12f) {
            width = Math.max(width, 12f);
            height = Math.max(height, 12f);
        }
        ImageBox box = new ImageBox();
        box.picture = picture;
        box.width = width;
        box.height = height;
        return box;
    }

    public FrameBox layoutFrame(Doc.Frame frame, float available) {
        float boxWidth = frame.width > 0 ? Math.min(available, frame.width / 7200f * 72f * unitPerPt) : available * 0.9f;
        float inner = Math.max(20f, boxWidth - hwp(400));
        FrameBox box = new FrameBox();
        box.frame = frame;
        box.width = boxWidth;
        float y = hwp(200);
        for (Doc.Block block : frame.blocks) {
            if (block instanceof Doc.Para) {
                for (Line line : wrapParagraph((Doc.Para) block, inner)) {
                    line.x = hwp(200);
                    line.y = y;
                    box.lines.add(line);
                    y += line.height;
                }
            }
        }
        box.height = Math.max(y + hwp(200), lineHeight(10f * unitPerPt * fontScale, 160f));
        return box;
    }

    // ── 위치 찾기

    /** 문서 안 위치(문단 길·글자)의 화면 y. 검색 결과로 이동할 때 씁니다. */
    public float yFor(String path, int offset) {
        for (Page page : pages) {
            for (Box box : page.boxes) {
                if (box instanceof LineBox) {
                    Line line = ((LineBox) box).line;
                    if (line.path.equals(path) && offset >= line.start && offset <= line.end) {
                        return page.top + bodyTop + box.y;
                    }
                } else if (box instanceof TableBox) {
                    TableBox table = (TableBox) box;
                    for (CellBox cell : table.cells) {
                        float y = table.y + cell.y + cell.padTop;
                        for (Line line : cell.lines) {
                            if (line.path.equals(path) && offset >= line.start && offset <= line.end) {
                                return page.top + bodyTop + y;
                            }
                            y += line.height;
                        }
                    }
                } else if (box instanceof FrameBox) {
                    FrameBox frame = (FrameBox) box;
                    float y = frame.y;
                    for (Line line : frame.lines) {
                        if (line.path.equals(path) && offset >= line.start && offset <= line.end) {
                            return page.top + bodyTop + y;
                        }
                        y += line.height;
                    }
                }
            }
        }
        return -1f;
    }

    /**
     * 쪽 좌표(x, y)에 있는 문단이나 표 칸을 찾습니다 — 탭해서 고칠 대상.
     * x, y 는 쪽의 왼쪽 위를 0 으로 한 좌표입니다.
     */
    public Target targetAt(float x, float y) {
        for (Page page : pages) {
            if (y < page.top || y > page.top + page.height) {
                continue;
            }
            // 두 쪽 보기에서는 쪽마다 왼쪽 자리가 달라집니다.
            float localX = x - page.left;
            if (localX < 0f || localX > page.width) {
                continue;
            }
            float localY = y - page.top - bodyTop;
            for (Box box : page.boxes) {
                if (box instanceof LineBox) {
                    Line line = ((LineBox) box).line;
                    if (localY >= box.y && localY <= box.y + Math.max(box.height, 12f)) {
                        Target target = new Target();
                        target.path = line.path;
                        target.left = box.x;
                        target.top = page.top + bodyTop + box.y;
                        target.right = box.x + Math.max(box.width, line.width);
                        target.bottom = page.top + bodyTop + box.y + box.height;
                        target.text = pathText(line.path);
                        return target;
                    }
                } else if (box instanceof TableBox) {
                    TableBox table = (TableBox) box;
                    if (localX < table.x || localX > table.x + table.width) {
                        continue;
                    }
                    if (localY < table.y || localY > table.y + table.height) {
                        continue;
                    }
                    for (CellBox cell : table.cells) {
                        float cellLeft = table.x + cell.x;
                        float cellTop = table.y + cell.y;
                        if (localX >= cellLeft && localX <= cellLeft + cell.width
                                && localY >= cellTop && localY <= cellTop + cell.height) {
                            Target target = new Target();
                            target.path = cell.cell.path;
                            target.cell = true;
                            target.left = cellLeft;
                            target.top = page.top + bodyTop + cellTop;
                            target.right = cellLeft + cell.width;
                            target.bottom = page.top + bodyTop + cellTop + cell.height;
                            target.text = cell.cell.text();
                            return target;
                        }
                    }
                } else if (box instanceof FrameBox) {
                    FrameBox frame = (FrameBox) box;
                    if (localY >= frame.y && localY <= frame.y + frame.height) {
                        for (Line line : frame.lines) {
                            if (localY >= frame.y + line.y && localY <= frame.y + line.y + line.height) {
                                Target target = new Target();
                                target.path = line.path;
                                target.text = pathText(line.path);
                                target.left = box.x;
                                target.top = page.top + bodyTop + frame.y + line.y;
                                target.right = box.x + box.width;
                                target.bottom = page.top + bodyTop + frame.y + line.y + line.height;
                                return target;
                            }
                        }
                    }
                }
            }
            // 문단 사이 빈 곳을 눌러도 가까운 문단을 고릅니다.
            if (localY < page.height) {
                for (Box box : page.boxes) {
                    if (box instanceof LineBox) {
                        Line line = ((LineBox) box).line;
                        if (localY <= box.y) {
                            Target target = new Target();
                            target.path = line.path;
                            target.text = pathText(line.path);
                            target.left = box.x;
                            target.top = page.top + bodyTop + box.y;
                            target.right = box.x + Math.max(box.width, line.width);
                            target.bottom = page.top + bodyTop + box.y + box.height;
                            return target;
                        }
                    }
                }
            }
        }
        return null;
    }

    /** 길로 문단 글을 찾습니다. */
    public String pathText(String path) {
        if (doc == null || path == null || path.isEmpty()) {
            return "";
        }
        String[] parts = path.split(":");
        List<Doc.Block> blocks = doc.blocks;
        Doc.Cell cell = null;
        for (int i = 0; i < parts.length; i++) {
            String part = parts[i];
            if (part.startsWith("b")) {
                int index = parseInt(part.substring(1));
                if (index < 0 || index >= blocks.size()) {
                    return cell == null ? "" : cell.text();
                }
                Doc.Block block = blocks.get(index);
                if (i == parts.length - 1) {
                    if (block instanceof Doc.Para) {
                        return ((Doc.Para) block).text();
                    }
                    if (block instanceof Doc.Table) {
                        return "";
                    }
                }
                if (block instanceof Doc.Table && i + 1 < parts.length && parts[i + 1].startsWith("c")) {
                    String[] rc = parts[i + 1].substring(1).split(",");
                    int row = parseInt(rc[0]);
                    int col = rc.length > 1 ? parseInt(rc[1]) : 0;
                    cell = ((Doc.Table) block).cell(row, col);
                    if (cell == null) {
                        return "";
                    }
                    if (i + 1 == parts.length - 1) {
                        return cell.text();
                    }
                    blocks = cell.blocks;
                    i++;
                } else if (block instanceof Doc.Frame) {
                    blocks = ((Doc.Frame) block).blocks;
                }
            }
        }
        return cell == null ? "" : cell.text();
    }

    private static int parseInt(String value) {
        try {
            return Integer.parseInt(value.trim());
        } catch (NumberFormatException error) {
            return -1;
        }
    }

    public int pageOf(float y) {
        for (int i = 0; i < pages.size(); i++) {
            Page page = pages.get(i);
            if (y >= page.top && y <= page.top + page.height) {
                return i;
            }
        }
        return pages.isEmpty() ? 0 : pages.size() - 1;
    }
}
