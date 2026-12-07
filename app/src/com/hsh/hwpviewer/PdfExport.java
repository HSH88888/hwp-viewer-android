package com.hsh.hwpviewer;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.pdf.PdfDocument;

import java.io.OutputStream;
import java.util.HashMap;
import java.util.Map;

/**
 * `PDF로 저장` — 화면과 같은 배치(Layout)를 A4 쪽에 그대로 그립니다.
 *
 * 글자는 PDF 안에 진짜 글자로 들어가서, 받은 사람이 복사·검색도 할 수 있습니다.
 */
public final class PdfExport {
    public static final float A4_WIDTH = 595f;
    public static final float A4_HEIGHT = 842f;
    private static final float MARGIN = 46f;

    public static final class Result {
        public int pages;
        public String message;
    }

    private PdfExport() {
    }

    public static Result write(Context context, Doc doc, Map<Integer, Bitmap> bitmaps,
                               OutputStream stream) throws Exception {
        Layout layout = new Layout(doc, new Ui.PaintMetrics());
        layout.pageWidth = A4_WIDTH;
        layout.padding = MARGIN;
        layout.pageHeight = A4_HEIGHT - MARGIN * 2f;
        layout.unitPerPt = 1f;
        layout.fontScale = 1f;
        layout.build();

        PagePainter.Theme theme = new PagePainter.Theme();
        theme.paper = Color.WHITE;
        theme.ink = Color.BLACK;
        theme.sub = 0xFF666666;
        theme.line = 0xFF444444;

        PdfDocument pdf = new PdfDocument();
        Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        Map<Integer, Bitmap> images = bitmaps == null ? new HashMap<>() : bitmaps;
        try {
            for (int i = 0; i < layout.pages.size(); i++) {
                PdfDocument.PageInfo info = new PdfDocument.PageInfo.Builder(
                        (int) A4_WIDTH, (int) A4_HEIGHT, i + 1).create();
                PdfDocument.Page page = pdf.startPage(info);
                Canvas canvas = page.getCanvas();
                canvas.drawColor(Color.WHITE);
                PagePainter.drawPage(canvas, layout, layout.pages.get(i), 0f, MARGIN,
                        theme, paint, doc, images, new java.util.ArrayList<>(), -1);
                pdf.finishPage(page);
            }
            pdf.writeTo(stream);
        } finally {
            pdf.close();
        }
        Result result = new Result();
        result.pages = layout.pages.size();
        result.message = layout.pages.size() + "쪽 PDF 로 저장했어요.";
        return result;
    }
}
