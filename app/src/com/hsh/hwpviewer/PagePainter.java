package com.hsh.hwpviewer;

import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.graphics.Bitmap;

import java.util.List;
import java.util.Map;

/**
 * 쪽 하나를 그립니다 — 화면과 PDF 가 똑같이 씁니다.
 */
public final class PagePainter {
    public static final class Theme {
        public int paper = 0xFFFFFDF8;
        public int ink = 0xFF23211E;
        public int sub = 0xFF8B8377;
        public int line = 0xFFD9D2C2;
        public int accent = 0xFF2E5C4B;
        public int highlight = 0xFFFFE26A;
        public int cellFill = 0x00000000;
        public boolean dark;
    }

    private PagePainter() {
    }

    public static void drawPage(Canvas canvas, Layout layout, Layout.Page page, float dx, float dy,
                                Theme theme, Paint paint, Doc doc, Map<Integer, Bitmap> bitmaps,
                                List<Hit> hits, int currentHit) {
        RectF paper = new RectF(dx, dy, dx + layout.pageWidth, dy + layout.pageHeight);
        paint.setStyle(Paint.Style.FILL);
        paint.setColor(theme.paper);
        canvas.drawRect(paper, paint);

        canvas.save();
        canvas.clipRect(paper);
        for (Layout.Box box : page.boxes) {
            if (box instanceof Layout.LineBox) {
                Layout.Line line = ((Layout.LineBox) box).line;
                drawLine(canvas, line,
                        dx + layout.padding + offsetFor(line, layout.contentWidth()),
                        dy + box.y,
                        layout.contentWidth(), theme, paint, hits, currentHit, line.block);
            } else if (box instanceof Layout.TableBox) {
                drawTable(canvas, (Layout.TableBox) box, dx, dy, theme, paint, hits, currentHit);
            } else if (box instanceof Layout.ImageBox) {
                drawImage(canvas, (Layout.ImageBox) box, dx, dy, theme, paint, doc, bitmaps);
            }
        }
        canvas.restore();

        // 종이 테두리
        paint.setStyle(Paint.Style.STROKE);
        paint.setStrokeWidth(1f);
        paint.setColor(theme.line);
        canvas.drawRect(paper, paint);
    }

    private static float offsetFor(Layout.Line line, float width) {
        if ("center".equals(line.align)) {
            return Math.max(0f, (width - line.width) / 2f);
        }
        if ("right".equals(line.align)) {
            return Math.max(0f, width - line.width);
        }
        return 0f;
    }

    private static void drawLine(Canvas canvas, Layout.Line line, float x, float y, float width,
                                 Theme theme, Paint paint, List<Hit> hits, int currentHit, int block) {
        float cursor = x;
        int offset = line.start;
        for (Layout.Seg seg : line.segs) {
            paint.setTextSize(seg.size);
            paint.setTypeface(seg.bold ? Ui.serifBold : Ui.serif);
            paint.setColor(theme.ink);
            float baseline = y + seg.size * 1.2f;

            // 검색 하이라이트
            int segStart = offset;
            int segEnd = offset + seg.text.length();
            for (int i = 0; i < hits.size(); i++) {
                Hit hit = hits.get(i);
                if (hit.block != block) {
                    continue;
                }
                int from = Math.max(hit.start, segStart);
                int to = Math.min(hit.end, segEnd);
                if (from >= to) {
                    continue;
                }
                float x1 = cursor + Ui.measure(paint, seg.text, from - segStart);
                float x2 = cursor + Ui.measure(paint, seg.text, to - segStart);
                paint.setColor(i == currentHit ? 0xFFFFC24A : theme.highlight);
                canvas.drawRect(x1, y + 1f, x2, y + line.height - 1f, paint);
                paint.setColor(theme.ink);
            }

            canvas.drawText(seg.text, cursor, baseline, paint);
            cursor += seg.width;
            offset = segEnd;
        }
    }

    private static void drawTable(Canvas canvas, Layout.TableBox table, float dx, float dy,
                                  Theme theme, Paint paint, List<Hit> hits, int currentHit) {
        float left = dx + table.x;
        float top = dy + table.y;
        paint.setStyle(Paint.Style.FILL);
        paint.setColor(theme.dark ? 0xFF202124 : Color.WHITE);
        canvas.drawRect(left, top, left + table.width, top + table.height, paint);

        paint.setStyle(Paint.Style.STROKE);
        paint.setStrokeWidth(1f);
        paint.setColor(theme.line);
        canvas.drawRect(left, top, left + table.width, top + table.height, paint);

        for (Layout.CellBox cell : table.cells) {
            float x = left + cell.x;
            float y = top + cell.y;
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(1f);
            paint.setColor(theme.line);
            canvas.drawRect(x, y, x + cell.width, y + cell.height, paint);

            float inner = 4f * Ui.density;
            float lineY = y + 4f * Ui.density;
            for (Layout.Line line : cell.lines) {
                float offset = 0f;
                if ("center".equals(cell.align)) {
                    offset = Math.max(0f, (cell.width - inner * 2 - line.width) / 2f);
                } else if ("right".equals(cell.align)) {
                    offset = Math.max(0f, cell.width - inner * 2 - line.width);
                }
                drawLine(canvas, line, x + inner + offset, lineY, cell.width - inner * 2,
                        theme, paint, hits, currentHit, line.block);
                lineY += line.height;
            }
        }
        paint.setStyle(Paint.Style.FILL);
    }

    private static void drawImage(Canvas canvas, Layout.ImageBox box, float dx, float dy,
                                  Theme theme, Paint paint, Doc doc, Map<Integer, Bitmap> bitmaps) {
        Bitmap bitmap = bitmaps == null ? null : bitmaps.get(box.picture.imageIndex);
        float x = dx + box.x;
        float y = dy + box.y;
        if (bitmap != null) {
            RectF target = new RectF(x, y, x + box.width, y + box.height);
            canvas.drawBitmap(bitmap, null, target, paint);
            return;
        }
        paint.setStyle(Paint.Style.STROKE);
        paint.setStrokeWidth(1f);
        paint.setColor(theme.line);
        canvas.drawRect(x, y, x + box.width, y + box.height, paint);
        paint.setStyle(Paint.Style.FILL);
        paint.setColor(theme.sub);
        paint.setTextSize(11f * Ui.density);
        canvas.drawText("그림", x + 6f, y + 18f, paint);
    }
}
