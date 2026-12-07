package com.hsh.hwpviewer;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.view.MotionEvent;
import android.view.View;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * 종이를 펼쳐 놓은 화면 — 쪽들을 위에서 아래로 이어 그립니다.
 *
 * 편집 모드에서는 문단이나 표 칸을 탭해 고를 수 있습니다(`OnTargetListener`).
 */
public final class DocView extends View {
    public interface OnTargetListener {
        void onTarget(Layout.Target target);
    }

    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final PagePainter.Theme theme = new PagePainter.Theme();

    public Doc doc;
    public Layout layout;
    public boolean dark;
    public boolean editMode;
    public float fontScale = 1f;
    public final Map<Integer, Bitmap> bitmaps = new HashMap<>();
    public final List<Hit> hits = new ArrayList<>();
    public int currentHit = -1;
    public Layout.Target selected;
    public OnTargetListener targetListener;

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
        this.selected = null;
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
        layout = buildLayout(doc, width);
        builtWidth = width;
        builtScale = fontScale;
        builtDark = dark;
        requestLayout();
        invalidate();
    }

    /** 문서의 용지 설정대로 배치를 만듭니다. */
    public Layout buildLayout(Doc doc, int width) {
        Layout next = new Layout(doc, new Ui.PaintMetrics());
        next.pageWidth = Math.max(120, width);
        float ratio = doc.page.w > 0 ? doc.page.h / (float) doc.page.w : 1.414f;
        next.pageHeight = next.pageWidth * Math.max(0.4f, Math.min(2.5f, ratio));
        float scale = next.pageWidth / Math.max(1f, doc.page.w);
        next.padLeft = clamp(doc.page.left * scale, 6f, next.pageWidth * 0.22f);
        next.padRight = clamp(doc.page.right * scale, 6f, next.pageWidth * 0.22f);
        next.padTop = clamp(doc.page.top * scale, 6f, next.pageHeight * 0.22f);
        next.padBottom = clamp(doc.page.bottom * scale, 6f, next.pageHeight * 0.22f);
        next.fontScale = fontScale;
        // 글자 크기는 화면 폭에 맞춘 상대값 — 종이 한 장이 화면에 들어오도록.
        next.unitPerPt = next.pageWidth / 420f * 1.45f * fontScale;
        next.borderUnit = 1f;
        next.build();
        return next;
    }

    private static float clamp(float value, float low, float high) {
        return Math.max(low, Math.min(high, value));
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

    /** 편집하고 나서 문서를 다시 그립니다. */
    public void refresh(Doc doc) {
        this.doc = doc;
        this.builtWidth = 0;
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
            layout = buildLayout(doc, Math.max(100, inner));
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
            paint.setStyle(Paint.Style.FILL);
            paint.setColor(dark ? 0x66000000 : 0x22000000);
            canvas.drawRect(margin + 2f, y + 3f, margin + layout.pageWidth + 2f,
                    y + layout.pageHeight + 3f, paint);
            PagePainter.drawPage(canvas, layout, page, margin, y, theme, paint, doc, bitmaps, hits,
                    currentHit, editMode ? selected : null, i);
        }
    }

    private float downX;
    private float downY;
    private boolean moved;

    @Override
    public boolean onTouchEvent(MotionEvent event) {
        if (!editMode || doc == null || layout == null) {
            return super.onTouchEvent(event);
        }
        switch (event.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                downX = event.getX();
                downY = event.getY();
                moved = false;
                return true;
            case MotionEvent.ACTION_MOVE:
                if (Math.abs(event.getX() - downX) > Ui.dp(getContext(), 8)
                        || Math.abs(event.getY() - downY) > Ui.dp(getContext(), 8)) {
                    moved = true;
                }
                return true;
            case MotionEvent.ACTION_UP:
                if (!moved) {
                    float x = event.getX() - margin;
                    float y = event.getY() - margin;
                    Layout.Target target = layout.targetAt(x, y);
                    if (target != null) {
                        selected = target;
                        invalidate();
                        if (targetListener != null) {
                            targetListener.onTarget(target);
                        }
                    }
                }
                return true;
            default:
                return true;
        }
    }

    /** 문서 안 위치의 화면 y. */
    public float yOf(String path, int offset) {
        float y = layout.yFor(path, offset);
        return y < 0 ? -1 : y + margin;
    }

    public int hitCount() {
        return hits.size();
    }
}
