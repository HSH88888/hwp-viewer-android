package com.hsh.hwpviewer;

import android.content.Context;
import android.graphics.Paint;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.util.TypedValue;
import android.view.Gravity;
import android.widget.LinearLayout;
import android.widget.TextView;

/**
 * HWP 뷰어의 색·치수·글꼴·버튼 모양 — 한 곳에 모았습니다.
 *
 * 종이에 인쇄한 한글 문서를 펼쳐 놓은 느낌: 따뜻한 미색 책상, 흰 종이, 먹빛 글자,
 * 강조색은 먹빛 초록 하나만 씁니다. 명조(바탕)와 고딕(돋움)을 따로 그립니다.
 */
public final class Ui {
    private Ui() {
    }

    public static final int DESK = 0xFFEFEAE0;
    public static final int PAPER = 0xFFFFFDF8;
    public static final int CARD = 0xFFFFFFFF;
    public static final int INK = 0xFF23211E;
    public static final int SUB = 0xFF8B8377;
    public static final int LINE = 0xFFDCD5C6;
    public static final int ACCENT = 0xFF2E5C4B;
    public static final int ACCENT_SOFT = 0xFFE6EDE7;
    public static final int HILITE = 0xFFFFE26A;

    public static final int DARK_DESK = 0xFF0E0F10;
    public static final int DARK_PAPER = 0xFF1A1B1D;
    public static final int DARK_CARD = 0xFF212326;
    public static final int DARK_INK = 0xFFE9E4D8;
    public static final int DARK_SUB = 0xFF8E8C84;
    public static final int DARK_LINE = 0xFF33363A;
    public static final int DARK_ACCENT = 0xFF7FB79F;
    public static final int DARK_ACCENT_SOFT = 0xFF23302B;

    public static Typeface serif;
    public static Typeface serifBold;
    public static Typeface serifItalic;
    public static Typeface serifBoldItalic;
    public static Typeface sans;
    public static Typeface sansBold;
    public static Typeface sansItalic;
    public static Typeface sansBoldItalic;
    public static float density = 1f;

    public static void init(Context context) {
        if (serif == null) {
            serif = Typeface.create("serif", Typeface.NORMAL);
            serifBold = Typeface.create("serif", Typeface.BOLD);
            serifItalic = Typeface.create("serif", Typeface.ITALIC);
            serifBoldItalic = Typeface.create("serif", Typeface.BOLD_ITALIC);
            sans = Typeface.create("sans-serif", Typeface.NORMAL);
            sansBold = Typeface.create("sans-serif", Typeface.BOLD);
            sansItalic = Typeface.create("sans-serif", Typeface.ITALIC);
            sansBoldItalic = Typeface.create("sans-serif", Typeface.BOLD_ITALIC);
        }
        density = context.getResources().getDisplayMetrics().density;
    }

    public static int dp(Context context, float value) {
        return (int) TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, value,
                context.getResources().getDisplayMetrics());
    }

    /** Paint 로 글자 n개 폭을 잽니다(하이라이트 위치 계산용). */
    public static float measure(Paint paint, String text, int count) {
        if (count <= 0) {
            return 0f;
        }
        int limit = Math.min(count, text.length());
        return paint.measureText(text, 0, limit);
    }

    public static GradientDrawable box(int fill, int stroke, float radiusDp, Context context) {
        GradientDrawable drawable = new GradientDrawable();
        drawable.setColor(fill);
        if (stroke != 0) {
            drawable.setStroke(Math.max(1, dp(context, 1)), stroke);
        }
        drawable.setCornerRadius(dp(context, radiusDp));
        return drawable;
    }

    public static TextView label(Context context, String text, float sizeSp, int color) {
        TextView view = new TextView(context);
        view.setText(text);
        view.setTextSize(TypedValue.COMPLEX_UNIT_SP, sizeSp);
        view.setTextColor(color);
        view.setGravity(Gravity.CENTER_VERTICAL);
        return view;
    }

    public static LinearLayout.LayoutParams lp(int width, int height, float weight) {
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(width, height);
        params.weight = weight;
        return params;
    }

    /** 화면용 글자 폭 재기 (Layout.Metrics). */
    public static final class PaintMetrics implements Layout.Metrics {
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);

        @Override
        public float width(String text, float size, boolean bold, boolean italic, boolean gothic) {
            if (text == null || text.isEmpty()) {
                return 0f;
            }
            paint.setTextSize(Math.max(4f, size));
            paint.setTypeface(PageFont.of(gothic, bold, italic));
            return paint.measureText(text);
        }
    }

    /** 글꼴 고르기 — 그리는 쪽과 재는 쪽이 같은 규칙을 씁니다. */
    public static final class PageFont {
        private PageFont() {
        }

        public static Typeface of(boolean gothic, boolean bold, boolean italic) {
            Typeface face = gothic ? sans : serif;
            if (bold && italic) {
                face = gothic ? sansBoldItalic : serifBoldItalic;
            } else if (bold) {
                face = gothic ? sansBold : serifBold;
            } else if (italic) {
                face = gothic ? sansItalic : serifItalic;
            }
            return face;
        }
    }
}
