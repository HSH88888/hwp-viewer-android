package com.hsh.hwpviewer;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Rect;
import android.view.MotionEvent;
import android.view.View;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * 종이를 펼쳐 놓은 화면 — 쪽들을 위에서 아래로 이어 그립니다.
 *
 * 보기 방식이 세 가지입니다.
 * - `[폭 맞춤]`: 쪽의 가로가 화면 가로에 꼭 맞습니다(세로로는 이어서 스크롤).
 * - `[높이 맞춤]`: 쪽 하나가 화면 높이에 통째로 들어옵니다 — 위아래로 잘리지 않습니다.
 * - `[2쪽]`: 폴드 펼친 화면처럼 넓으면 왼쪽·오른쪽에 두 쪽을 나란히 놓습니다.
 *
 * 편집 모드에서는 문단이나 표 칸을 탭해 고를 수 있습니다(`OnTargetListener`).
 */
public final class DocView extends View {
    public interface OnTargetListener {
        void onTarget(Layout.Target target);
    }

    /** 쪽 가로를 화면 가로에 맞춤. */
    public static final int FIT_WIDTH = 0;
    /** 쪽 하나를 화면 높이에 맞춤 — 잘리지 않는 보기. */
    public static final int FIT_HEIGHT = 1;

    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final PagePainter.Theme theme = new PagePainter.Theme();

    public Doc doc;
    public Layout layout;
    public boolean dark;
    public boolean editMode;
    public float fontScale = 1f;
    /** 보기 방식 — `FIT_WIDTH` · `FIT_HEIGHT`. */
    public int fitMode = FIT_WIDTH;
    /** 한 번에 보여 줄 쪽 수 — 1 또는 2. */
    public int columns = 1;
    public final Map<Integer, Bitmap> bitmaps = new HashMap<>();
    public final List<Hit> hits = new ArrayList<>();
    public int currentHit = -1;
    public Layout.Target selected;
    /** 전체 선택 표시 — 모든 쪽에 선택 색을 덧씌웁니다. */
    public boolean selectAll;
    public OnTargetListener targetListener;

    private final float margin;
    private final float gutter;
    private int builtWidth;
    private float builtScale;
    private boolean builtDark;
    private int builtFit = -1;
    private int builtColumns = -1;
    private int viewportHeight;

    public DocView(Context context) {
        super(context);
        margin = Ui.dp(context, 10);
        gutter = Ui.dp(context, 8);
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
        builtFit = fitMode;
        builtColumns = columns;
        requestLayout();
        invalidate();
    }

    /** 화면에 들어오는 높이 — `[높이 맞춤]` 이 쪽 크기를 여기에 맞춥니다. */
    public void setViewportHeight(int height) {
        if (height <= 0 || height == viewportHeight) {
            return;
        }
        viewportHeight = height;
        if (fitMode == FIT_HEIGHT) {
            rebuild();
        }
    }

    public void setFitMode(int mode) {
        int next = mode == FIT_HEIGHT ? FIT_HEIGHT : FIT_WIDTH;
        if (next == fitMode) {
            return;
        }
        fitMode = next;
        rebuild();
    }

    public void setColumns(int count) {
        int next = count >= 2 ? 2 : 1;
        if (next == columns) {
            return;
        }
        columns = next;
        rebuild();
    }

    /**
     * 이 폭에서 두 쪽을 나란히 놓을 만한가. 폴드 펼친 화면처럼 넓을 때만 참입니다.
     */
    public static boolean fitsTwoPages(int widthPx, float density) {
        return widthPx / Math.max(1f, density) >= 560f;
    }

    /** 문서의 용지 설정대로 배치를 만듭니다. */
    public Layout buildLayout(Doc doc, int width) {
        Layout next = new Layout(doc, new Ui.PaintMetrics());
        int cols = columns >= 2 ? 2 : 1;
        float available = Math.max(120f, width);
        float ratio = doc.page.w > 0 ? doc.page.h / (float) doc.page.w : 1.414f;
        ratio = Math.max(0.4f, Math.min(2.5f, ratio));
        float roomHeight = fitMode == FIT_HEIGHT ? Math.max(80f, viewportHeight - margin * 2f) : 0f;
        float[] size = Layout.pageSize(available, ratio, cols, gutter, roomHeight,
                fitMode == FIT_HEIGHT);
        next.pageWidth = size[0];
        next.pageHeight = size[1];
        float scale = next.pageWidth / Math.max(1f, doc.page.w);
        next.padLeft = clamp(doc.page.left * scale, 6f, next.pageWidth * 0.22f);
        next.padRight = clamp(doc.page.right * scale, 6f, next.pageWidth * 0.22f);
        next.padTop = clamp(doc.page.top * scale, 6f, next.pageHeight * 0.22f);
        next.padBottom = clamp(doc.page.bottom * scale, 6f, next.pageHeight * 0.22f);
        next.fontScale = fontScale;
        // 1pt 가 몇 px 인지는 용지 폭에서 그대로 나옵니다 — 용지 폭(HWPUNIT/100 = pt)을
        // 화면 쪽 폭(px)에 맞춘 값이라야 글자·여백·줄 나눔이 원본 종이와 같은 비율이 됩니다.
        // (예전 pageWidth/420*1.45 는 A4 기준 글자를 약 2.05배로 키워 쪽 나눔이 완전히 달랐고,
        //  fontScale 을 여기서 또 곱해 Layout 쪽 곱셈과 겹쳐 제곱으로 적용됐습니다.)
        next.unitPerPt = next.pageWidth * 100f / Math.max(1f, doc.page.w);
        next.borderUnit = 1f;
        next.build();
        next.arrangeColumns(cols, gutter);
        // 한 쪽만 있어도, 두 쪽이 화면 가운데에 오도록 가운데를 맞춥니다.
        float used = next.rowWidth(cols, gutter);
        float offset = Math.max(0f, (available - used) / 2f);
        for (Layout.Page page : next.pages) {
            page.left += offset;
        }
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
        if (inner != builtWidth || Math.abs(fontScale - builtScale) > 0.001f || dark != builtDark
                || fitMode != builtFit || columns != builtColumns) {
            layout = buildLayout(doc, Math.max(100, inner));
            builtWidth = inner;
            builtScale = fontScale;
            builtDark = dark;
            builtFit = fitMode;
            builtColumns = columns;
        }
        int height = (int) (layout.totalHeight() + margin * 2 + 20f);
        if (fitMode == FIT_HEIGHT && viewportHeight > 0) {
            // 화면 높이에 맞춘 쪽은 세로 스크롤 없이 한 쪽씩 — 넘치는 만큼만 스크롤합니다.
            height = Math.max(viewportHeight, height);
        }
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
        // 화면(또는 스냅샷) 범위 밖의 쪽은 그리지 않습니다 — 쪽이 많은 문서에서
        // 스크롤·드래그 스냅샷이 가벼워집니다.
        Rect clip = canvas.getClipBounds();
        for (int i = 0; i < layout.pages.size(); i++) {
            Layout.Page page = layout.pages.get(i);
            float x = margin + page.left;
            float y = margin + page.top;
            if (y + page.height < clip.top || y > clip.bottom
                    || x + page.width < clip.left || x > clip.right) {
                continue;
            }
            // 종이 그림자
            paint.setStyle(Paint.Style.FILL);
            paint.setColor(dark ? 0x66000000 : 0x22000000);
            canvas.drawRect(x + 2f, y + 3f, x + page.width + 2f, y + page.height + 3f, paint);
            PagePainter.drawPage(canvas, layout, page, x, y, theme, paint, doc, bitmaps, hits,
                    currentHit, editMode ? selected : null, i);
            if (editMode && selectAll) {
                paint.setStyle(Paint.Style.FILL);
                paint.setColor(dark ? 0x334A7FB5 : 0x332F6FED);
                canvas.drawRect(x, y, x + page.width, y + page.height, paint);
                paint.setStyle(Paint.Style.STROKE);
                paint.setStrokeWidth(Math.max(1f, 1.4f * Ui.density));
                paint.setColor(theme.accent);
                canvas.drawRect(x, y, x + page.width, y + page.height, paint);
                paint.setStyle(Paint.Style.FILL);
            }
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
