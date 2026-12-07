package com.hsh.hwpviewer;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.view.View;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * 종이를 펼쳐 놓은 화면 — 쪽들을 위에서 아래로 이어 그립니다.
 */
public final class DocView extends View {
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final PagePainter.Theme theme = new PagePainter.Theme();

    public Doc doc;
    public Layout layout;
    public boolean dark;
    public float fontScale = 1f;
    public final Map<Integer, Bitmap> bitmaps = new HashMap<>();
    public final List<Hit> hits = new ArrayList<>();
    public int currentHit = -1;

    private final float margin;
    private int builtWidth;
    private float builtScale;
    private boolean builtDark;

    public DocView(Context context) {
        super(context);
        margin = Ui.dp(context, 10);
        setBackgroundColor(Ui.DESK);
        layout = new Layout(null, new Ui.PaintMetrics());
    }

    public void setDoc(Doc doc) {
        this.doc = doc;
        this.builtWidth = 0;
        rebuild();
    }

    private void rebuild() {
        if (doc == null || getWidth() == 0) {
            return;
        }
        int width = getWidth() - (int) (margin * 2);
        if (width <= 100) {
            width = getWidth();
        }
        layout = new Layout(doc, new Ui.PaintMetrics());
        layout.pageWidth = width;
        layout.pageHeight = width * 1.414f;
        layout.padding = Math.max(14f, width * 0.055f);
        layout.fontScale = fontScale;
        layout.unitPerPt = densityScale() * 1.35f;
        layout.build();
        builtWidth = width;
        builtScale = fontScale;
        builtDark = dark;
        requestLayout();
        invalidate();
    }

    private float densityScale() {
        return getResources().getDisplayMetrics().density * 0.92f;
    }

    public void setFontScale(float scale) {
        this.fontScale = scale;
        rebuild();
    }

    public void setDark(boolean dark) {
        this.dark = dark;
        setBackgroundColor(dark ? Ui.DARK_DESK : Ui.DESK);
        rebuild();
    }

    @Override
    protected void onMeasure(int widthMeasureSpec, int heightMeasureSpec) {
        int width = MeasureSpec.getSize(widthMeasureSpec);
        if (doc == null) {
            setMeasuredDimension(width, MeasureSpec.getSize(heightMeasureSpec));
            return;
        }
        int inner = width - (int) (margin * 2);
        if (inner != builtWidth || Math.abs(fontScale - builtScale) > 0.001f || dark != builtDark) {
            layout = new Layout(doc, new Ui.PaintMetrics());
            layout.pageWidth = Math.max(100, inner);
            layout.pageHeight = layout.pageWidth * 1.414f;
            layout.padding = Math.max(14f, layout.pageWidth * 0.055f);
            layout.fontScale = fontScale;
            layout.unitPerPt = densityScale() * 1.35f;
            layout.build();
            builtWidth = inner;
            builtScale = fontScale;
            builtDark = dark;
        }
        int height = (int) (layout.totalHeight() + margin * 2 + 30f);
        setMeasuredDimension(width, height);
    }

    @Override
    protected void onDraw(Canvas canvas) {
        super.onDraw(canvas);
        if (doc == null || layout == null) {
            return;
        }
        theme.dark = dark;
        theme.paper = dark ? Ui.DARK_PAPER : Ui.PAPER;
        theme.ink = dark ? Ui.DARK_INK : Ui.INK;
        theme.sub = dark ? Ui.DARK_SUB : Ui.SUB;
        theme.line = dark ? Ui.DARK_LINE : Ui.LINE;
        theme.accent = dark ? Ui.DARK_ACCENT : Ui.ACCENT;
        theme.highlight = dark ? 0xFF6B5A20 : Ui.HILITE;

        paint.setAntiAlias(true);
        float top = margin;
        for (int i = 0; i < layout.pages.size(); i++) {
            Layout.Page page = layout.pages.get(i);
            float y = top + page.top;
            // 종이 그림자
            paint.setColor(dark ? 0x66000000 : 0x22000000);
            canvas.drawRect(margin + 2f, y + 3f, margin + layout.pageWidth + 2f,
                    y + layout.pageHeight + 3f, paint);
            PagePainter.drawPage(canvas, layout, page, margin, y, theme, paint, doc, bitmaps, hits, currentHit);
            // 쪽 번호
            if (layout.pages.size() > 1) {
                paint.setStyle(Paint.Style.FILL);
                paint.setColor(theme.sub);
                paint.setTextSize(Ui.dp(getContext(), 9));
                paint.setTypeface(Ui.serif);
                String number = String.valueOf(i + 1);
                float width = paint.measureText(number);
                canvas.drawText(number, margin + (layout.pageWidth - width) / 2f,
                        y + layout.pageHeight - Utils(8f), paint);
            }
        }
    }

    private float Utils(float dp) {
        return Ui.dp(getContext(), dp);
    }

    /** 문서 안 위치의 화면 y. */
    public float yOf(int blockIndex, int offset) {
        float y = layout.yFor(blockIndex, offset);
        return y < 0 ? -1 : y + margin;
    }

    public int hitCount() {
        return hits.size();
    }
}
