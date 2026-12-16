package com.hsh.hwpviewer;

import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.Typeface;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/**
 * 쪽 하나를 그립니다 — 화면과 PDF 가 똑같이 씁니다.
 *
 * 글자 색·굵기·기울임·밑줄·취소선·음영, 명조/고딕, 표 칸 배경·테두리(방향별 굵기·색),
 * 세로 정렬, 머리말·꼬리말, 쪽 번호까지 원본 서식 그대로 그립니다.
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
        drawPage(canvas, layout, page, dx, dy, theme, paint, doc, bitmaps, hits, currentHit, null, -1);
    }

    public static void drawPage(Canvas canvas, Layout layout, Layout.Page page, float dx, float dy,
                                Theme theme, Paint paint, Doc doc, Map<Integer, Bitmap> bitmaps,
                                List<Hit> hits, int currentHit, Layout.Target selected, int pageIndex) {
        RectF paper = new RectF(dx, dy, dx + layout.pageWidth, dy + layout.pageHeight);
        paint.setStyle(Paint.Style.FILL);
        paint.setColor(theme.paper);
        canvas.drawRect(paper, paint);

        canvas.save();
        canvas.clipRect(paper);
        // 머리말 · 꼬리말
        float headerY = dy + layout.headerY();
        for (Layout.Box box : layout.headerBoxes) {
            drawBox(canvas, layout, box, dx, headerY, 0f, theme, paint, doc, bitmaps, hits, currentHit, selected);
        }
        float footerY = dy + layout.footerY();
        for (Layout.Box box : layout.footerBoxes) {
            drawBox(canvas, layout, box, dx, footerY, 0f, theme, paint, doc, bitmaps, hits, currentHit, selected);
        }
        // 본문 — 머리말이 앉을 자리(`bodyTop`) 아래부터 그립니다.
        float bodyY = dy + layout.bodyTop;
        for (Layout.Box box : page.boxes) {
            drawBox(canvas, layout, box, dx, bodyY, 0f, theme, paint, doc, bitmaps, hits, currentHit, selected);
        }
        canvas.restore();

        // 쪽 번호 (문서가 쪽 번호를 쓰는 경우)
        if (doc != null && doc.pageNumber) {
            paint.setStyle(Paint.Style.FILL);
            paint.setColor(theme.sub);
            paint.setTextSize(sizeOf(9f, layout));
            paint.setTypeface(Ui.serif);
            String number = String.valueOf(pageIndex + 1);
            float width = paint.measureText(number);
            canvas.drawText(number, dx + (layout.pageWidth - width) / 2f,
                    dy + layout.pageHeight - layout.padBottom * 0.4f, paint);
        }

        // 종이 테두리
        paint.setStyle(Paint.Style.STROKE);
        paint.setStrokeWidth(1f);
        paint.setColor(theme.line);
        canvas.drawRect(paper, paint);
        paint.setStyle(Paint.Style.FILL);
    }

    private static float sizeOf(float pt, Layout layout) {
        return Math.max(6f, pt * layout.unitPerPt * layout.fontScale);
    }

    private static void drawBox(Canvas canvas, Layout layout, Layout.Box box, float dx, float dy,
                                float offsetY, Theme theme, Paint paint, Doc doc,
                                Map<Integer, Bitmap> bitmaps, List<Hit> hits, int currentHit,
                                Layout.Target selected) {
        if (box instanceof Layout.LineBox) {
            Layout.Line line = ((Layout.LineBox) box).line;
            float x = dx + box.x + alignOffset(line, box.width);
            float y = dy + offsetY + box.y;
            drawLine(canvas, layout, line, x, y, box.width, theme, paint, hits, currentHit, selected, 0);
        } else if (box instanceof Layout.TableBox) {
            drawTable(canvas, layout, (Layout.TableBox) box, dx, dy + offsetY, theme, paint, hits, currentHit, selected);
        } else if (box instanceof Layout.ImageBox) {
            drawImage(canvas, (Layout.ImageBox) box, dx, dy + offsetY, theme, paint, doc, bitmaps);
        } else if (box instanceof Layout.FrameBox) {
            drawFrame(canvas, layout, (Layout.FrameBox) box, dx, dy + offsetY, theme, paint, hits,
                    currentHit, selected);
        }
    }

    private static float alignOffset(Layout.Line line, float width) {
        float available = Math.max(0f, width - line.indent);
        if ("center".equals(line.align)) {
            return Math.max(0f, (available - line.width) / 2f);
        }
        if ("right".equals(line.align)) {
            return Math.max(0f, available - line.width);
        }
        return 0f;
    }

    private static void drawLine(Canvas canvas, Layout layout, Layout.Line line, float x, float y,
                                 float width, Theme theme, Paint paint, List<Hit> hits, int currentHit,
                                 Layout.Target selected, int backdrop) {
        float cursor = x;
        int offset = line.start;
        boolean marked = selected != null && selected.path != null
                && selected.path.equals(line.path) && selected.cell == false;
        for (Layout.Seg seg : line.segs) {
            float size = Math.max(6f, seg.size);
            boolean script = seg.superscript || seg.subscript;
            float drawSize = script ? size * 0.7f : size;
            paint.setTextSize(drawSize);
            paint.setTypeface(typeface(seg));
            paint.setColor(inkColor(seg.color, theme, backdrop));
            // 자간·장평은 Layout.segWidth 와 같은 규칙으로 그립니다.
            paint.setLetterSpacing(seg.spacing / 100f);
            paint.setTextScaleX(seg.ratio / 100f);
            float baseline = y + size * 1.02f
                    + (seg.superscript ? -size * 0.35f : seg.subscript ? size * 0.18f : 0f);

            if (seg.pageNum) {
                cursor += seg.width;
                offset += seg.text.length();
                continue;
            }

            // 음영(글자 배경)
            if (seg.shade != null) {
                paint.setStyle(Paint.Style.FILL);
                paint.setColor(shadeColor(seg.shade, theme));
                canvas.drawRect(cursor, y + 1f, cursor + seg.width, y + line.height - 1f, paint);
                paint.setColor(inkColor(seg.color, theme, backdrop));
            }

            // 검색 하이라이트
            int segStart = offset;
            int segEnd = offset + seg.text.length();
            for (int i = 0; i < hits.size(); i++) {
                Hit hit = hits.get(i);
                if (!hit.path.equals(line.path)) {
                    continue;
                }
                int from = Math.max(hit.start, segStart);
                int to = Math.min(hit.end, segEnd);
                if (from >= to) {
                    continue;
                }
                float x1 = cursor + Ui.measure(paint, seg.text, from - segStart);
                float x2 = cursor + Ui.measure(paint, seg.text, to - segStart);
                paint.setStyle(Paint.Style.FILL);
                paint.setColor(i == currentHit ? 0xFFFFC24A : theme.highlight);
                canvas.drawRect(x1, y + 1f, x2, y + line.height - 1f, paint);
                paint.setColor(inkColor(seg.color, theme, backdrop));
            }

            canvas.drawText(seg.text, cursor, baseline, paint);

            // 밑줄 · 취소선
            if (seg.underline || seg.strike) {
                paint.setStyle(Paint.Style.STROKE);
                paint.setStrokeWidth(Math.max(1f, size * 0.05f));
                paint.setColor(inkColor(seg.color, theme, backdrop));
                if (seg.underline) {
                    float at = baseline + size * 0.14f;
                    canvas.drawLine(cursor, at, cursor + seg.width, at, paint);
                }
                if (seg.strike) {
                    float at = baseline - size * 0.30f;
                    canvas.drawLine(cursor, at, cursor + seg.width, at, paint);
                }
                paint.setStyle(Paint.Style.FILL);
            }
            cursor += seg.width;
            offset = segEnd;
        }
        paint.setLetterSpacing(0f);
        paint.setTextScaleX(1f);
        if (marked) {
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(Math.max(1f, 1.4f * Ui.density));
            paint.setColor(theme.accent);
            float right = x + Math.max(line.width, 6f);
            canvas.drawRoundRect(new RectF(x - 2f, y - 1f, right + 2f, y + line.height),
                    2f * Ui.density, 2f * Ui.density, paint);
            paint.setStyle(Paint.Style.FILL);
        }
    }

    private static Typeface typeface(Layout.Seg seg) {
        if (seg.sans) {
            return seg.bold && seg.italic ? Ui.sansBoldItalic
                    : seg.bold ? Ui.sansBold
                    : seg.italic ? Ui.sansItalic : Ui.sans;
        }
        return seg.bold && seg.italic ? Ui.serifBoldItalic
                : seg.bold ? Ui.serifBold
                : seg.italic ? Ui.serifItalic : Ui.serif;
    }

    /** 칸 배경(backdrop)이 있으면 그 위에서 읽히는 색으로 바꿉니다. */
    private static int inkColor(int color, Theme theme, int backdrop) {
        int ink = inkColor(color, theme);
        if (backdrop == 0) {
            return ink;
        }
        return Layout.inkOnFill(ink, backdrop);
    }

    private static int inkColor(int color, Theme theme) {
        int rgb = color & 0x00FFFFFF;
        if (theme.dark) {
            // 야간 모드 — 아주 어두운 색은 종이색으로 바꿔 읽히게 합니다.
            int r = (rgb >> 16) & 0xFF;
            int g = (rgb >> 8) & 0xFF;
            int b = rgb & 0xFF;
            int bright = (r * 299 + g * 587 + b * 114) / 1000;
            if (bright < 60) {
                return theme.ink;
            }
            return 0xFF000000 | Math.min(255, r + 60) << 16 | Math.min(255, g + 60) << 8 | Math.min(255, b + 60);
        }
        return 0xFF000000 | rgb;
    }

    private static int shadeColor(Integer shade, Theme theme) {
        if (shade == null) {
            return 0;
        }
        int rgb = shade & 0x00FFFFFF;
        if (theme.dark) {
            int r = (rgb >> 16) & 0xFF;
            int g = (rgb >> 8) & 0xFF;
            int b = rgb & 0xFF;
            int bright = (r * 299 + g * 587 + b * 114) / 1000;
            if (bright > 200) {
                return 0xFF2A2C2E;
            }
            return 0xFF000000 | rgb;
        }
        return 0xFF000000 | rgb;
    }

    private static int cellBackground(int fill, Theme theme) {
        if (theme.dark) {
            int r = (fill >> 16) & 0xFF;
            int g = (fill >> 8) & 0xFF;
            int b = fill & 0xFF;
            int bright = (r * 299 + g * 587 + b * 114) / 1000;
            if (bright > 200) {
                return 0xFF232528;
            }
            // 어두운 종이 위에서도 원래 색이 보이도록 조금 밝힙니다.
            return 0xFF000000 | (Math.min(255, r + 20) << 16) | (Math.min(255, g + 20) << 8) | Math.min(255, b + 20);
        }
        return 0xFF000000 | (fill & 0x00FFFFFF);
    }

    private static void drawTable(Canvas canvas, Layout layout, Layout.TableBox table, float dx, float dy,
                                  Theme theme, Paint paint, List<Hit> hits, int currentHit,
                                  Layout.Target selected) {
        float left = dx + table.x;
        float top = dy + table.y;

        for (Layout.CellBox cell : table.cells) {
            Doc.CellStyle style = cell.cell.style;
            float x = left + cell.x;
            float y = top + cell.y;
            RectF rect = new RectF(x, y, x + cell.width, y + cell.height);

            // 배경(음영)
            if (style.fill != null) {
                paint.setStyle(Paint.Style.FILL);
                paint.setColor(cellBackground(style.fill, theme));
                canvas.drawRect(rect, paint);
            }

            // 테두리 (방향별 굵기·색·모양)
            for (int side = 0; side < 4; side++) {
                Doc.Border border = style.borders[side];
                if (!border.shown()) {
                    continue;
                }
                paint.setStyle(Paint.Style.STROKE);
                paint.setStrokeWidth(borderPx(layout, border.width));
                paint.setColor(borderColor(border.color, theme));
                float inset = paint.getStrokeWidth() / 2f;
                switch (side) {
                    case 0:
                        canvas.drawLine(rect.left + inset, rect.top, rect.left + inset, rect.bottom, paint);
                        break;
                    case 1:
                        canvas.drawLine(rect.right - inset, rect.top, rect.right - inset, rect.bottom, paint);
                        break;
                    case 2:
                        canvas.drawLine(rect.left, rect.top + inset, rect.right, rect.top + inset, paint);
                        break;
                    default:
                        canvas.drawLine(rect.left, rect.bottom - inset, rect.right, rect.bottom - inset, paint);
                        break;
                }
                paint.setStyle(Paint.Style.FILL);
            }

            // 글자 — 칸 밖으로 넘치지 않게 자릅니다.
            boolean selectedCell = selected != null && selected.cell
                    && selected.path != null && selected.path.equals(cell.cell.path);
            if (selectedCell) {
                paint.setStyle(Paint.Style.FILL);
                paint.setColor(theme.dark ? 0x33A7D3C0 : 0x222E5C4B);
                canvas.drawRect(rect, paint);
            }

            canvas.save();
            canvas.clipRect(rect);
            float inner = Math.max(4f, cell.width - cell.padLeft - cell.padRight);
            float total = 0f;
            for (Layout.Line line : cell.lines) {
                total += line.height;
            }
            float available = Math.max(0f, cell.height - cell.padTop - cell.padBottom);
            float lineY = y + cell.padTop;
            if ("center".equals(style.valign)) {
                lineY = y + cell.padTop + Math.max(0f, (available - total) / 2f);
            } else if ("bottom".equals(style.valign)) {
                lineY = y + cell.padTop + Math.max(0f, available - total);
            }
            int backdrop = style.fill != null ? cellBackground(style.fill, theme) : 0;
            for (Layout.Line line : cell.lines) {
                float offset = 0f;
                if ("center".equals(line.align)) {
                    offset = Math.max(0f, (inner - line.width) / 2f);
                } else if ("right".equals(line.align)) {
                    offset = Math.max(0f, inner - line.width);
                }
                drawLine(canvas, layout, line, x + cell.padLeft + offset, lineY, inner, theme, paint, hits,
                        currentHit, null, backdrop);
                lineY += line.height;
            }
            canvas.restore();

            if (selectedCell) {
                paint.setStyle(Paint.Style.STROKE);
                paint.setStrokeWidth(Math.max(1.5f, 2f * Ui.density));
                paint.setColor(theme.accent);
                canvas.drawRect(rect, paint);
                paint.setStyle(Paint.Style.FILL);
            }
        }
    }

    private static float borderPx(Layout layout, float widthMm) {
        // 1mm ≈ 2.83pt
        return Math.max(1f, widthMm * 2.83f * layout.unitPerPt * 0.55f);
    }

    private static int borderColor(int color, Theme theme) {
        int rgb = color & 0x00FFFFFF;
        if (theme.dark) {
            int r = (rgb >> 16) & 0xFF;
            int g = (rgb >> 8) & 0xFF;
            int b = rgb & 0xFF;
            int bright = (r * 299 + g * 587 + b * 114) / 1000;
            if (bright < 70) {
                return theme.line;
            }
            return 0xFF000000 | rgb;
        }
        return 0xFF000000 | rgb;
    }

    private static void drawFrame(Canvas canvas, Layout layout, Layout.FrameBox box, float dx, float dy,
                                  Theme theme, Paint paint, List<Hit> hits, int currentHit,
                                  Layout.Target selected) {
        float x = dx + box.x;
        float y = dy + box.y;
        RectF rect = new RectF(x, y, x + box.width, y + box.height);
        paint.setStyle(Paint.Style.STROKE);
        paint.setStrokeWidth(Math.max(1f, 0.6f * layout.unitPerPt));
        paint.setColor(theme.line);
        canvas.drawRect(rect, paint);
        paint.setStyle(Paint.Style.FILL);
        canvas.save();
        canvas.clipRect(rect);
        for (Layout.Line line : box.lines) {
            drawLine(canvas, layout, line, x + line.x, y + line.y, box.width, theme, paint, hits,
                    currentHit, selected, 0);
        }
        canvas.restore();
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
        paint.setTextSize(Math.max(9f, 11f * Ui.density));
        paint.setTypeface(Ui.serif);
        canvas.drawText("그림", x + 6f, y + 18f, paint);
    }

    /** PDF 처럼 머리말·꼬리말 없이 쪽만 그릴 때 쓰는 빈 목록. */
    public static List<Hit> noHits() {
        return new ArrayList<>();
    }
}
