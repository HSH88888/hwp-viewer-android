package com.hsh.hwpviewer;

import java.util.ArrayList;
import java.util.List;

/**
 * 지면 배치 — 문단을 줄로 나누고, 표·그림을 쪽에 앉힙니다.
 *
 * 화면(`DocView`)과 PDF 내보내기가 **같은 배치**를 씁니다. 그래서 화면에서 본 그대로
 * PDF 가 나옵니다. 안드로이드에 기대지 않는 순수 계산이라 PC 에서 단위 시험으로 확인합니다.
 */
public final class Layout {
    /** 글자 폭을 재는 도구(화면은 Paint, 시험은 근사값). */
    public interface Metrics {
        float width(String text, float size, boolean bold);
    }

    public static final class Seg {
        public final String text;
        public final float size;
        public final boolean bold;
        public final float width;

        Seg(String text, float size, boolean bold, float width) {
            this.text = text;
            this.size = size;
            this.bold = bold;
            this.width = width;
        }
    }

    public static final class Line {
        public final List<Seg> segs = new ArrayList<>();
        public float width;
        public float height;
        public int block = -1;   // 문단 블록 번호(표 안 문단은 -1)
        public String align = "left";
        public int start;        // 문단 글자에서 시작 위치
        public int end;          // 끝 위치(포함하지 않음)
        public float x;
        public float y;          // 쪽 안에서의 위치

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
    }

    public static final class ImageBox extends Box {
        public Doc.Picture picture;
    }

    public static final class Page {
        public final List<Box> boxes = new ArrayList<>();
        /** 쪽 위쪽이 문서 전체에서 놓이는 y (화면 그리기용). */
        public float top;
        public float height;
    }

    // ── 설정
    public float pageWidth = 360f;
    public float pageHeight = 510f;
    public float padding = 18f;
    /** 문서 1pt 를 배치 단위(px)로 바꾸는 값. */
    public float unitPerPt = 1.4f;
    public float fontScale = 1f;

    private final Metrics metrics;
    public final List<Page> pages = new ArrayList<>();
    private final Doc doc;

    public Layout(Doc doc, Metrics metrics) {
        this.doc = doc;
        this.metrics = metrics;
    }

    public float contentWidth() {
        return Math.max(40f, pageWidth - padding * 2f);
    }

    /** 문서를 쪽들로 나눕니다. */
    public void build() {
        pages.clear();
        Page page = new Page();
        page.height = pageHeight;
        float y = 0f;
        for (Doc.Block block : doc.blocks) {
            if (block instanceof Doc.Para) {
                List<Line> lines = wrapParagraph((Doc.Para) block, block.index, contentWidth());
                for (Line line : lines) {
                    if (y + line.height > pageHeight && y > 0f) {
                        page = addPage(page);
                        y = 0f;
                    }
                    line.x = padding;
                    line.y = y;
                    LineBox box = new LineBox(line);
                    box.x = padding;
                    box.y = y;
                    box.width = contentWidth();
                    box.height = line.height;
                    page.boxes.add(box);
                    y += line.height;
                }
                y += Math.max(2f, 3.2f * unitPerPt);
            } else if (block instanceof Doc.Table) {
                TableBox table = layoutTable((Doc.Table) block, contentWidth());
                if (table != null) {
                    int row = 0;
                    while (row < table.rows) {
                        float room = pageHeight - y;
                        float need = table.rowHeights[row];
                        if (need > room && y > 0f) {
                            page = addPage(page);
                            y = 0f;
                            room = pageHeight;
                        }
                        int end = row;
                        float used = 0f;
                        while (end < table.rows && used + table.rowHeights[end] <= room) {
                            used += table.rowHeights[end];
                            end++;
                        }
                        if (end == row) {
                            // 한 줄도 안 들어가면 그대로 놓습니다(무한 반복 방지).
                            end = row + 1;
                        }
                        TableBox part = table.slice(row, end);
                        part.x = padding;
                        part.y = y;
                        page.boxes.add(part);
                        y += part.height;
                        row = end;
                        if (row < table.rows) {
                            page = addPage(page);
                            y = 0f;
                        }
                    }
                    y += 6f * unitPerPt;
                }
            } else if (block instanceof Doc.Picture) {
                ImageBox image = layoutImage((Doc.Picture) block, contentWidth());
                if (image != null) {
                    if (y + image.height > pageHeight && y > 0f) {
                        page = addPage(page);
                        y = 0f;
                    }
                    image.x = padding + (contentWidth() - image.width) / 2f;
                    image.y = y;
                    page.boxes.add(image);
                    y += image.height + 6f * unitPerPt;
                }
            }
            if (y > pageHeight) {
                page = addPage(page);
                y = 0f;
            }
        }
        if (!page.boxes.isEmpty() || pages.isEmpty()) {
            addPage(page);
        }
        float top = 0f;
        for (Page item : pages) {
            item.top = top;
            top += item.height + 14f;
        }
    }

    private Page addPage(Page page) {
        pages.add(page);
        Page next = new Page();
        next.height = pageHeight;
        return next;
    }

    public float totalHeight() {
        if (pages.isEmpty()) {
            return pageHeight;
        }
        Page last = pages.get(pages.size() - 1);
        return last.top + last.height;
    }

    // ── 문단 → 줄

    public List<Line> wrapParagraph(Doc.Para para, int blockIndex, float width) {
        List<Line> out = new ArrayList<>();
        Line current = new Line();
        current.block = blockIndex;
        current.align = para.align;
        boolean any = false;
        int runStart = 0;
        float widthLimit = Math.max(24f, width);

        for (Doc.Run run : para.runs) {
            String text = run.text;
            float size = run.size * unitPerPt * fontScale;
            String[] parts = text.split("\n", -1);
            int partStart = runStart;
            for (int part = 0; part < parts.length; part++) {
                if (part > 0) {
                    // 문단 안 강제 줄바꿈 — 앞 조각 길이 + 줄바꿈 1글자만큼 나아갑니다.
                    partStart += parts[part - 1].length() + 1;
                    if (!current.segs.isEmpty()) {
                        out.add(current);
                        current = new Line();
                        current.block = blockIndex;
                        current.align = para.align;
                        current.start = partStart;
                    }
                }
                String piece = parts[part];
                int i = 0;
                while (i < piece.length()) {
                    int breakAt = nextBreak(piece, i);
                    String token = piece.substring(i, breakAt);
                    float tokenWidth = metrics.width(token, size, run.bold);
                    if (!current.segs.isEmpty() && current.width + tokenWidth > widthLimit) {
                        out.add(current);
                        current = new Line();
                        current.block = blockIndex;
                        current.align = para.align;
                        current.start = partStart + i;
                    }
                    if (tokenWidth > widthLimit && current.segs.isEmpty()) {
                        // 한 단어가 한 줄보다 길면 글자 단위로 자릅니다.
                        int taken = 0;
                        for (int k = 0; k < token.length(); k++) {
                            float pieceWidth = metrics.width(token.substring(taken, k + 1), size, run.bold);
                            if (pieceWidth > widthLimit && taken < k) {
                                appendSeg(current, token.substring(taken, k), size, run.bold);
                                out.add(current);
                                current = new Line();
                                current.block = blockIndex;
                                current.align = para.align;
                                current.start = partStart + i + k;
                                taken = k;
                            }
                        }
                        if (taken < token.length()) {
                            appendSeg(current, token.substring(taken), size, run.bold);
                        }
                    } else {
                        appendSeg(current, token, size, run.bold);
                    }
                    any = true;
                    i = breakAt;
                }
            }
            runStart += text.length();
        }

        if (!current.segs.isEmpty() || !any) {
            if (!any && current.height <= 0f) {
                current.height = lineHeight(para.size * unitPerPt * fontScale);
            }
            out.add(current);
        }
        for (Line line : out) {
            line.end = line.start + line.text().length();
        }
        return out;
    }

    private static int nextBreak(String text, int from) {
        int i = from;
        // 앞쪽 공백은 붙여 둡니다(들여쓰기 살리기).
        while (i < text.length() && text.charAt(i) == ' ') {
            i++;
            if (i - from > 0 && text.charAt(i - 1) != ' ') {
                break;
            }
        }
        while (i < text.length() && text.charAt(i) != ' ') {
            i++;
        }
        // 단어 뒤 공백 한 칸까지 포함
        while (i < text.length() && text.charAt(i) == ' ') {
            i++;
        }
        if (i == from) {
            i = Math.min(text.length(), from + 1);
        }
        return i;
    }

    private void appendSeg(Line line, String text, float size, boolean bold) {
        if (text.isEmpty()) {
            return;
        }
        float width = metrics.width(text, size, bold);
        line.segs.add(new Seg(text, size, bold, width));
        line.width += width;
        line.height = Math.max(line.height, lineHeight(size));
    }

    private float lineHeight(float size) {
        return Math.max(10f, size * 1.62f);
    }

    // ── 표

    public TableBox layoutTable(Doc.Table table, float available) {
        if (table.cells.isEmpty()) {
            return null;
        }
        int cols = Math.max(table.cols, 1);
        int rows = Math.max(table.rows, 1);
        float[] widths = new float[cols];
        for (Doc.Cell cell : table.cells) {
            if (cell.col >= cols) {
                continue;
            }
            float share = cell.width > 0 ? cell.width / (float) cell.colSpan : 0f;
            widths[cell.col] = Math.max(widths[cell.col], share);
        }
        float total = 0f;
        int missing = 0;
        for (int c = 0; c < cols; c++) {
            total += widths[c];
            if (widths[c] <= 0f) {
                missing++;
            }
        }
        float average = total > 0 ? total / Math.max(1, cols - missing) : 0f;
        for (int c = 0; c < cols; c++) {
            if (widths[c] <= 0f) {
                widths[c] = average > 0 ? average : 1f;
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
            float width = Math.max(8f, right - left - 8f * unitPerPt * 0.5f);
            List<Line> lines = new ArrayList<>();
            String align = "left";
            for (Doc.Block block : cell.blocks) {
                if (block instanceof Doc.Para) {
                    Doc.Para para = (Doc.Para) block;
                    if (lines.isEmpty()) {
                        align = para.align;
                    }
                    lines.addAll(wrapParagraph(para, para.index, width));
                } else if (block instanceof Doc.Table) {
                    // 표 안의 표는 테두리 없이 글자만 이어 넣습니다(내용이 사라지지 않게).
                    flattenTable((Doc.Table) block, width, lines);
                }
            }
            float height = 0f;
            for (Line line : lines) {
                height += line.height;
            }
            CellBox cellBox = new CellBox();
            cellBox.cell = cell;
            cellBox.x = left;
            cellBox.width = right - left;
            cellBox.lines.addAll(lines);
            cellBox.align = align;
            cellBox.height = height + 7f * unitPerPt;
            cellBoxes.add(cellBox);
            int span = Math.max(1, cell.rowSpan);
            float share = cellBox.height / span;
            for (int r = cell.row; r < Math.min(rows, cell.row + span); r++) {
                rowHeights[r] = Math.max(rowHeights[r], share);
            }
        }
        for (int r = 0; r < rows; r++) {
            if (rowHeights[r] <= 0f) {
                rowHeights[r] = lineHeight(10f * unitPerPt);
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
                    out.addAll(wrapParagraph((Doc.Para) block, ((Doc.Para) block).index, width));
                } else if (block instanceof Doc.Table) {
                    flattenTable((Doc.Table) block, width, out);
                }
            }
        }
    }

    // ── 그림

    public ImageBox layoutImage(Doc.Picture picture, float available) {
        if (picture.imageIndex < 0 || picture.imageIndex >= doc.images.size()) {
            return null;
        }
        Doc.ImageInfo info = doc.images.get(picture.imageIndex);
        float width;
        float height;
        if (picture.width > 0 && picture.height > 0) {
            width = picture.width / 7200f * 72f * unitPerPt * fontScale;
            height = picture.height / 7200f * 72f * unitPerPt * fontScale;
        } else if (info.width > 0 && info.height > 0) {
            width = info.width * 0.75f * unitPerPt;
            height = info.height * 0.75f * unitPerPt;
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
        if (height > pageHeight * 0.7f) {
            float ratio = (pageHeight * 0.7f) / height;
            height = pageHeight * 0.7f;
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

    /** 문서 안 위치(블록·글자)의 화면 y. 검색 결과로 이동할 때 씁니다. */
    public float yFor(int blockIndex, int offset) {
        for (Page page : pages) {
            for (Box box : page.boxes) {
                if (box instanceof LineBox) {
                    Line line = ((LineBox) box).line;
                    if (line.block == blockIndex && offset >= line.start && offset <= line.end) {
                        return page.top + box.y;
                    }
                } else if (box instanceof TableBox) {
                    TableBox table = (TableBox) box;
                    for (CellBox cell : table.cells) {
                        float y = table.y + cell.y;
                        for (Line line : cell.lines) {
                            if (line.block == blockIndex && offset >= line.start && offset <= line.end) {
                                return page.top + y;
                            }
                            y += line.height;
                        }
                    }
                }
            }
        }
        return -1f;
    }

    public Line lineFor(int blockIndex, int offset) {
        for (Page page : pages) {
            for (Box box : page.boxes) {
                if (box instanceof LineBox) {
                    Line line = ((LineBox) box).line;
                    if (line.block == blockIndex && offset >= line.start && offset <= line.end) {
                        return line;
                    }
                }
            }
        }
        return null;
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
