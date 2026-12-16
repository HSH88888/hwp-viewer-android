package com.hsh.hwpviewer;

import android.animation.Animator;
import android.animation.AnimatorListenerAdapter;
import android.animation.ValueAnimator;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.DialogInterface;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Bundle;
import android.text.Editable;
import android.text.InputType;
import android.text.TextWatcher;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.VelocityTracker;
import android.view.animation.DecelerateInterpolator;
import android.view.View;
import android.view.ViewGroup;
import android.view.inputmethod.InputMethodManager;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.HorizontalScrollView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.io.OutputStream;

/**
 * 문서를 펼쳐 보는 화면 — 읽기 · 편집 · 검색 · 글자 크기 · 야간 모드 · PDF · HWPX 저장.
 *
 * 편집은 전부 Rust 코어가 하고(문단 글 고치기 · 서식 · 문단 넣기/지우기 · 실행 취소),
 * 여기서는 무엇을 고를지(탭)와 어떤 서식을 누를지만 정합니다.
 */
public class ViewerActivity extends Activity {
    public static final String EXTRA_URI = "uri";
    public static final String EXTRA_NAME = "name";
    public static final String EXTRA_NEW = "new";

    private static final int REQUEST_PDF = 2101;
    private static final int REQUEST_SAVE = 2102;
    private static final int REQUEST_IMAGE = 2103;
    private static final float[] FONT_SCALES = {0.85f, 1.0f, 1.3f};
    private static final String[] FONT_LABELS = {"작게", "보통", "크게"};
    private static final String[] PALETTE = {
            "#000000", "#c0392b", "#1f6fd0", "#2e7d32", "#b8860b", "#7b3fa0", "#666666", "#ffffff"
    };

    private Doc doc;
    private DocView docView;
    private ScrollView scrollView;
    private LinearLayout root;
    private LinearLayout topBar;
    private TextView titleView;
    private TextView pageView;
    private TextView statusView;
    private LinearLayout searchBar;
    private EditText searchInput;
    private TextView hitLabel;
    private TextView darkButton;
    private TextView modeButton;
    private TextView fitButton;
    private TextView spreadButton;
    private TextView fileNameView;
    private HorizontalScrollView readBarScroll;
    private HorizontalScrollView editBarScroll;
    private LinearLayout editBar;
    private final TextView[] fontButtons = new TextView[3];
    private TextView boldButton;
    private TextView italicButton;
    private TextView underlineButton;
    private TextView strikeButton;
    private TextView supButton;
    private TextView subButton;
    private TextView fontButton;
    private TextView undoButton;
    private TextView redoButton;
    private TextView alignButton;
    private TextView lineSpacingButton;
    private boolean selectAll;

    private boolean dark;
    private boolean editMode;
    private int fontStep = 1;
    /** 0 = 폭 맞춤, 1 = 높이 맞춤 — 잘리지 않는 보기. */
    private int fitMode = DocView.FIT_WIDTH;
    /** 1 또는 2 — 폴드 펼친 화면에서는 두 쪽을 나란히. */
    private int columns = 1;
    /** 두 쪽 보기를 사용자가 직접 고르지 않았으면 화면 폭을 보고 자동으로 정합니다. */
    private boolean columnsAuto = true;
    private final java.util.List<Hit> hits = new java.util.ArrayList<>();
    private int hitIndex = -1;
    private String pendingPdfName = "문서";
    private String selectedPath = "";
    private String selectedText = "";
    private Uri sourceUri;

    // ── 좌우 드래그 쪽 넘기기 상태
    private float swipeDownX;
    private float swipeDownY;
    private long swipeDownAt;
    private boolean swipeTracking;
    private VelocityTracker swipeVelocity;
    // 드래그 따라오기 — 현재 쪽과 이웃 쪽을 스냅샷 두 장으로 겹쳐 손가락을 따라 움직입니다.
    private FrameLayout docFrame;
    private ImageView dragCurrentView;
    private ImageView dragNeighborView;
    private Bitmap dragCurrentBitmap;
    private Bitmap dragNeighborBitmap;
    private boolean dragActive;
    private boolean dragAnimating;
    /** 1 이면 다음 쪽(왼쪽으로 끌기), -1 이면 이전 쪽(오른쪽으로 끌기). */
    private int dragDirection;
    /** 넘길 대상 쪽. 첫 쪽/마지막 쪽 경계라 대상이 없으면 -1 (저항감만 주고 복귀). */
    private int dragTargetPage = -1;
    private int dragTargetY;
    private float dragOffset;
    private ValueAnimator dragAnimator;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        Ui.init(this);
        dark = Store.dark(this);
        fontStep = Store.fontStep(this);
        fitMode = Store.fitMode(this);
        columnsAuto = !Store.columnsPicked(this);
        columns = columnsAuto ? 1 : Store.columns(this);
        if (fontStep < 0 || fontStep >= FONT_SCALES.length) {
            fontStep = 1;
        }
        buildUi();
        if (columnsAuto) {
            columns = autoColumns();
            if (docView != null) {
                docView.columns = columns;
            }
            updateViewButtons();
        }
        applyCutoutInsets();
        if (getIntent() != null && getIntent().getBooleanExtra(EXTRA_NEW, false)) {
            startNewDocument();
            return;
        }
        Uri uri = null;
        if (getIntent() != null && getIntent().getData() != null) {
            uri = getIntent().getData();
        } else if (getIntent() != null && getIntent().getStringExtra(EXTRA_URI) != null) {
            uri = Uri.parse(getIntent().getStringExtra(EXTRA_URI));
        }
        if (uri == null) {
            showStatus("문서 주소가 없어요. 첫 화면에서 문서를 골라 주세요.", true);
            return;
        }
        sourceUri = uri;
        load(uri);
    }

    // ── 화면 구성

    private void buildUi() {
        root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(dark ? Ui.DARK_DESK : Ui.DESK);
        root.setFitsSystemWindows(true);

        topBar = new LinearLayout(this);
        topBar.setOrientation(LinearLayout.HORIZONTAL);
        topBar.setGravity(Gravity.CENTER_VERTICAL);
        topBar.setPadding(dp(6), dp(8), dp(10), dp(6));

        TextView back = iconButton("←", 22);
        back.setContentDescription("뒤로");
        back.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View view) {
                if (searchBar.getVisibility() == View.VISIBLE) {
                    closeSearch();
                } else {
                    finish();
                }
            }
        });
        topBar.addView(back, new LinearLayout.LayoutParams(dp(40), dp(40)));

        LinearLayout titles = new LinearLayout(this);
        titles.setOrientation(LinearLayout.VERTICAL);
        titles.setGravity(Gravity.CENTER_VERTICAL);
        titleView = Ui.label(this, "HWP 뷰어", 14.5f, dark ? Ui.DARK_INK : Ui.INK);
        titleView.setTypeface(Ui.serifBold);
        titleView.setSingleLine(true);
        titleView.setEllipsize(android.text.TextUtils.TruncateAt.END);
        titles.addView(titleView);
        fileNameView = Ui.label(this, "", 10.5f, dark ? Ui.DARK_SUB : Ui.SUB);
        fileNameView.setSingleLine(true);
        titles.addView(fileNameView);
        LinearLayout.LayoutParams titleParams = new LinearLayout.LayoutParams(0, dp(40), 1f);
        titleParams.leftMargin = dp(4);
        topBar.addView(titles, titleParams);

        modeButton = iconButton("편집", 12.5f);
        modeButton.setContentDescription("편집 모드");
        modeButton.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View view) {
                setEditMode(!editMode);
            }
        });
        topBar.addView(modeButton, new LinearLayout.LayoutParams(dp(50), dp(34)));

        darkButton = iconButton("야간", 12.5f);
        darkButton.setContentDescription("야간 모드");
        darkButton.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View view) {
                dark = !dark;
                Store.setDark(ViewerActivity.this, dark);
                applyTheme();
            }
        });
        LinearLayout.LayoutParams darkParams = new LinearLayout.LayoutParams(dp(46), dp(34));
        darkParams.leftMargin = dp(4);
        topBar.addView(darkButton, darkParams);
        root.addView(topBar, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(56)));

        // 읽기 도구줄
        readBarScroll = new HorizontalScrollView(this);
        readBarScroll.setHorizontalScrollBarEnabled(false);
        LinearLayout readBar = new LinearLayout(this);
        readBar.setOrientation(LinearLayout.HORIZONTAL);
        readBar.setGravity(Gravity.CENTER_VERTICAL);
        readBar.setPadding(dp(10), 0, dp(10), dp(4));

        for (int i = 0; i < FONT_SCALES.length; i++) {
            final int index = i;
            TextView button = pill(FONT_LABELS[i], 12f);
            button.setOnClickListener(new View.OnClickListener() {
                @Override
                public void onClick(View view) {
                    setFont(index);
                }
            });
            fontButtons[i] = button;
            LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(dp(48), dp(32));
            params.rightMargin = dp(6);
            readBar.addView(button, params);
        }
        readBar.addView(spacer(dp(8)));

        // 보기 방식 — 폭 맞춤/높이 맞춤, 1쪽/2쪽(폴드 펼친 화면)
        fitButton = pill("폭 맞춤", 12f);
        fitButton.setContentDescription("폭 맞춤과 높이 맞춤 바꾸기");
        fitButton.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View view) {
                toggleFit();
            }
        });
        LinearLayout.LayoutParams fitParams = new LinearLayout.LayoutParams(dp(76), dp(32));
        fitParams.rightMargin = dp(6);
        readBar.addView(fitButton, fitParams);

        spreadButton = pill("1쪽", 12f);
        spreadButton.setContentDescription("한 쪽 보기와 두 쪽 보기 바꾸기");
        spreadButton.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View view) {
                toggleSpread();
            }
        });
        LinearLayout.LayoutParams spreadParams = new LinearLayout.LayoutParams(dp(52), dp(32));
        spreadParams.rightMargin = dp(6);
        readBar.addView(spreadButton, spreadParams);

        readBar.addView(spacer(dp(10)));

        TextView find = pill("검색", 12f);
        find.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View view) {
                openSearch();
            }
        });
        LinearLayout.LayoutParams findParams = new LinearLayout.LayoutParams(dp(70), dp(32));
        findParams.rightMargin = dp(6);
        readBar.addView(find, findParams);

        TextView copy = pill("복사", 12f);
        copy.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View view) {
                copyAll();
            }
        });
        LinearLayout.LayoutParams copyParams = new LinearLayout.LayoutParams(dp(58), dp(32));
        copyParams.rightMargin = dp(6);
        readBar.addView(copy, copyParams);

        TextView pdf = pill("PDF로 저장", 12f);
        pdf.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View view) {
                exportPdf();
            }
        });
        LinearLayout.LayoutParams pdfParams = new LinearLayout.LayoutParams(dp(88), dp(32));
        pdfParams.rightMargin = dp(6);
        readBar.addView(pdf, pdfParams);

        TextView save = pill("HWPX로 저장", 12f);
        save.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View view) {
                saveHwpx();
            }
        });
        readBar.addView(save, new LinearLayout.LayoutParams(dp(96), dp(32)));

        readBarScroll.addView(readBar, new HorizontalScrollView.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, dp(46)));
        root.addView(readBarScroll, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(46)));

        // 편집 서식줄 — 리본형 가로 스크롤 도구 모음. 묶음마다 구분선을 둡니다.
        editBarScroll = new HorizontalScrollView(this);
        editBarScroll.setHorizontalScrollBarEnabled(false);
        editBar = new LinearLayout(this);
        editBar.setOrientation(LinearLayout.HORIZONTAL);
        editBar.setGravity(Gravity.CENTER_VERTICAL);
        editBar.setPadding(dp(10), 0, dp(10), dp(4));

        addEditButton("글 고치기", "고른 문단·칸의 글 고치기", new View.OnClickListener() {
            @Override public void onClick(View view) { editSelectedText(); }
        });
        undoButton = addEditButton("↩ 취소", "실행 취소", new View.OnClickListener() {
            @Override public void onClick(View view) { undo(); }
        });
        redoButton = addEditButton("↪ 다시", "다시 실행", new View.OnClickListener() {
            @Override public void onClick(View view) { redo(); }
        });
        editSeparator();
        addEditButton("복사", "고른 글 복사", new View.OnClickListener() {
            @Override public void onClick(View view) { copySelected(false); }
        });
        addEditButton("잘라내기", "고른 글 잘라내기", new View.OnClickListener() {
            @Override public void onClick(View view) { copySelected(true); }
        });
        addEditButton("붙여넣기", "복사한 글 붙여넣기", new View.OnClickListener() {
            @Override public void onClick(View view) { pasteClipboard(); }
        });
        addEditButton("전체 선택", "문서 전체 선택", new View.OnClickListener() {
            @Override public void onClick(View view) { selectEverything(); }
        });
        editSeparator();
        boldButton = addEditButton("B", "굵게", new View.OnClickListener() {
            @Override public void onClick(View view) { applyFormat("bold", ""); }
        });
        boldButton.setTypeface(Ui.serifBold);
        italicButton = addEditButton("I", "기울임", new View.OnClickListener() {
            @Override public void onClick(View view) { applyFormat("italic", ""); }
        });
        italicButton.setTypeface(Ui.serifItalic);
        underlineButton = addEditButton("U", "밑줄", new View.OnClickListener() {
            @Override public void onClick(View view) { applyFormat("underline", ""); }
        });
        strikeButton = addEditButton("S", "취소선", new View.OnClickListener() {
            @Override public void onClick(View view) { applyFormat("strike", ""); }
        });
        supButton = addEditButton("x²", "위첨자", new View.OnClickListener() {
            @Override public void onClick(View view) { applyFormat("superscript", ""); }
        });
        subButton = addEditButton("x₂", "아래첨자", new View.OnClickListener() {
            @Override public void onClick(View view) { applyFormat("subscript", ""); }
        });
        fontButton = addEditButton("명조", "명조/고딕 바꾸기", new View.OnClickListener() {
            @Override public void onClick(View view) { applyFormat("sans", ""); }
        });
        addEditButton("색", "글자 색", new View.OnClickListener() {
            @Override public void onClick(View view) { pickColor(); }
        });
        addEditButton("음영", "글자 배경색", new View.OnClickListener() {
            @Override public void onClick(View view) { pickShade(); }
        });
        addEditButton("가−", "글자 작게", new View.OnClickListener() {
            @Override public void onClick(View view) { stepFontSize(-1f); }
        });
        addEditButton("가+", "글자 크게", new View.OnClickListener() {
            @Override public void onClick(View view) { stepFontSize(1f); }
        });
        addEditButton("크기▾", "글자 크기 고르기", new View.OnClickListener() {
            @Override public void onClick(View view) { pickFontSize(); }
        });
        addEditButton("자간−", "자간 좁히기", new View.OnClickListener() {
            @Override public void onClick(View view) { applyFormat("spacingDelta", "-2"); }
        });
        addEditButton("자간+", "자간 넓히기", new View.OnClickListener() {
            @Override public void onClick(View view) { applyFormat("spacingDelta", "2"); }
        });
        addEditButton("장평−", "장평 줄이기", new View.OnClickListener() {
            @Override public void onClick(View view) { applyFormat("ratioDelta", "-5"); }
        });
        addEditButton("장평+", "장평 늘리기", new View.OnClickListener() {
            @Override public void onClick(View view) { applyFormat("ratioDelta", "5"); }
        });
        editSeparator();
        alignButton = addEditButton("정렬", "문단 정렬 바꾸기", new View.OnClickListener() {
            @Override public void onClick(View view) { cycleAlign(); }
        });
        lineSpacingButton = addEditButton("줄간격", "줄 간격 고르기", new View.OnClickListener() {
            @Override public void onClick(View view) { pickLineSpacing(); }
        });
        addEditButton("들여쓰기", "첫 줄 들여쓰기", new View.OnClickListener() {
            @Override public void onClick(View view) { applyFormat("indentDelta", "10"); }
        });
        addEditButton("내어쓰기", "첫 줄 내어쓰기", new View.OnClickListener() {
            @Override public void onClick(View view) { applyFormat("indentDelta", "-10"); }
        });
        addEditButton("왼쪽여백+", "문단 왼쪽 여백 늘리기", new View.OnClickListener() {
            @Override public void onClick(View view) { applyFormat("marginLeftDelta", "10"); }
        });
        addEditButton("앞간격+", "문단 앞 간격 늘리기", new View.OnClickListener() {
            @Override public void onClick(View view) { applyFormat("spaceBeforeDelta", "6"); }
        });
        addEditButton("뒤간격+", "문단 뒤 간격 늘리기", new View.OnClickListener() {
            @Override public void onClick(View view) { applyFormat("spaceAfterDelta", "6"); }
        });
        addEditButton("• 글머리", "글머리표 넣기/빼기", new View.OnClickListener() {
            @Override public void onClick(View view) { applyFormat("bullet", ""); }
        });
        addEditButton("1. 번호", "번호 매기기/빼기", new View.OnClickListener() {
            @Override public void onClick(View view) { applyFormat("number", ""); }
        });
        editSeparator();
        addEditButton("+문단", "문단 넣기", new View.OnClickListener() {
            @Override public void onClick(View view) { addParagraph(); }
        });
        addEditButton("문단−", "문단 지우기", new View.OnClickListener() {
            @Override public void onClick(View view) { deleteParagraph(); }
        });
        addEditButton("쪽 나누기", "이 문단 앞에서 쪽 나누기", new View.OnClickListener() {
            @Override public void onClick(View view) { applyFormat("pageBreak", ""); }
        });
        addEditButton("표 넣기", "표 삽입", new View.OnClickListener() {
            @Override public void onClick(View view) { pickInsertTable(); }
        });
        addEditButton("그림 넣기", "그림 삽입", new View.OnClickListener() {
            @Override public void onClick(View view) { pickInsertImage(); }
        });
        addEditButton("머리말", "머리말 고치기", new View.OnClickListener() {
            @Override public void onClick(View view) { promptHeaderFooter("header"); }
        });
        addEditButton("꼬리말", "꼬리말 고치기", new View.OnClickListener() {
            @Override public void onClick(View view) { promptHeaderFooter("footer"); }
        });
        editSeparator();
        addEditButton("표 작업▾", "행·열·병합·칸 서식", new View.OnClickListener() {
            @Override public void onClick(View view) { pickTableOp(); }
        });
        addEditButton("찾기·바꾸기", "문서 전체에서 찾아 바꾸기", new View.OnClickListener() {
            @Override public void onClick(View view) { promptReplace(); }
        });
        addEditButton("HWPX로 저장", "HWPX로 저장", new View.OnClickListener() {
            @Override public void onClick(View view) { saveHwpx(); }
        });

        editBarScroll.addView(editBar, new HorizontalScrollView.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, dp(46)));
        editBarScroll.setVisibility(View.GONE);
        root.addView(editBarScroll, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(46)));

        searchBar = buildSearchBar();
        searchBar.setVisibility(View.GONE);
        root.addView(searchBar, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(50)));

        scrollView = new ScrollView(this);
        scrollView.setFillViewport(true);
        scrollView.setBackgroundColor(dark ? Ui.DARK_DESK : Ui.DESK);
        docView = new DocView(this);
        docView.setDark(dark);
        docView.setFontScale(FONT_SCALES[fontStep]);
        docView.fitMode = fitMode;
        docView.columns = columns;
        docView.targetListener = new DocView.OnTargetListener() {
            @Override
            public void onTarget(Layout.Target target) {
                onTargetPicked(target);
            }
        };
        scrollView.addView(docView, new ScrollView.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        scrollView.addOnLayoutChangeListener(new View.OnLayoutChangeListener() {
            @Override
            public void onLayoutChange(View view, int left, int top, int right, int bottom,
                                       int oldLeft, int oldTop, int oldRight, int oldBottom) {
                docView.setViewportHeight(bottom - top);
            }
        });
        scrollView.setOnScrollChangeListener(new View.OnScrollChangeListener() {
            @Override
            public void onScrollChange(View view, int x, int y, int oldX, int oldY) {
                updatePageLabel();
            }
        });
        scrollView.setOnTouchListener(new View.OnTouchListener() {
            @Override
            public boolean onTouch(View view, MotionEvent event) {
                return onDocTouch(event);
            }
        });
        // 드래그 따라오기용 겹침 층 — 평소에는 숨겨 두고, 가로 드래그가 확정될 때만
        // 현재 쪽·이웃 쪽 스냅샷을 올려 손가락을 따라 움직입니다.
        docFrame = new FrameLayout(this);
        docFrame.setBackgroundColor(dark ? Ui.DARK_DESK : Ui.DESK);
        docFrame.addView(scrollView, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        dragNeighborView = new ImageView(this);
        dragNeighborView.setScaleType(ImageView.ScaleType.FIT_XY);
        dragNeighborView.setVisibility(View.GONE);
        docFrame.addView(dragNeighborView, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        dragCurrentView = new ImageView(this);
        dragCurrentView.setScaleType(ImageView.ScaleType.FIT_XY);
        dragCurrentView.setVisibility(View.GONE);
        if (android.os.Build.VERSION.SDK_INT >= 21) {
            dragCurrentView.setElevation(dp(6));
        }
        docFrame.addView(dragCurrentView, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        root.addView(docFrame, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));

        LinearLayout bottom = new LinearLayout(this);
        bottom.setOrientation(LinearLayout.HORIZONTAL);
        bottom.setGravity(Gravity.CENTER_VERTICAL);
        bottom.setPadding(dp(14), dp(4), dp(14), dp(8));
        statusView = Ui.label(this, "", 11f, dark ? Ui.DARK_SUB : Ui.SUB);
        statusView.setSingleLine(true);
        statusView.setEllipsize(android.text.TextUtils.TruncateAt.END);
        bottom.addView(statusView, new LinearLayout.LayoutParams(0, dp(24), 1f));
        pageView = Ui.label(this, "", 11f, dark ? Ui.DARK_SUB : Ui.SUB);
        pageView.setGravity(Gravity.CENTER_VERTICAL | Gravity.RIGHT);
        bottom.addView(pageView, new LinearLayout.LayoutParams(dp(96), dp(24)));
        root.addView(bottom, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(32)));

        setContentView(root);
        applyTheme();
    }

    /**
     * 폴드 펼친 화면처럼 화면을 가로로 꽉 채우는 기기에서는 위쪽 카메라 홈(cutout)이
     * 도구줄 끝을 덮습니다. 안전 영역만큼 안쪽으로 밀어 어떤 버튼도 잘리지 않게 합니다.
     */
    private void applyCutoutInsets() {
        if (android.os.Build.VERSION.SDK_INT < 28) {
            return;
        }
        getWindow().getDecorView().setOnApplyWindowInsetsListener(new View.OnApplyWindowInsetsListener() {
            @Override
            public android.view.WindowInsets onApplyWindowInsets(View view, android.view.WindowInsets insets) {
                android.view.DisplayCutout cutout = insets.getDisplayCutout();
                int left = cutout == null ? 0 : cutout.getSafeInsetLeft();
                int right = cutout == null ? 0 : cutout.getSafeInsetRight();
                if (topBar != null) {
                    topBar.setPadding(Math.max(dp(6), left + dp(6)), dp(8),
                            Math.max(dp(10), right + dp(10)), dp(6));
                }
                if (readBarScroll != null) {
                    readBarScroll.setPadding(left, 0, right, 0);
                    readBarScroll.setClipToPadding(false);
                }
                return insets;
            }
        });
    }

    private TextView formatButton(String text, String description, View.OnClickListener listener) {
        TextView view = Ui.label(this, text, 12.5f, dark ? Ui.DARK_INK : Ui.INK);
        view.setGravity(Gravity.CENTER);
        view.setTypeface(Ui.serif);
        view.setContentDescription(description);
        view.setBackground(Ui.box(dark ? Ui.DARK_CARD : Ui.CARD, dark ? Ui.DARK_LINE : Ui.LINE, 8, this));
        view.setOnClickListener(listener);
        return view;
    }

    private TextView addEditButton(String text, String description, View.OnClickListener listener) {
        TextView button = formatButton(text, description, listener);
        button.setPadding(dp(9), 0, dp(9), 0);
        editBar.addView(button, formatParams(6));
        return button;
    }

    private void editSeparator() {
        TextView separator = Ui.label(this, "│", 13f, dark ? Ui.DARK_SUB : Ui.SUB);
        separator.setGravity(Gravity.CENTER);
        separator.setTag("separator");
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(dp(14), dp(32));
        editBar.addView(separator, params);
    }

    private LinearLayout.LayoutParams formatParams(int rightMargin) {
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, dp(32));
        params.rightMargin = dp(rightMargin);
        params.leftMargin = dp(2);
        return params;
    }

    private LinearLayout buildSearchBar() {
        LinearLayout bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setPadding(dp(12), dp(6), dp(10), dp(6));

        searchInput = new EditText(this);
        searchInput.setHint("문서에서 찾을 말");
        searchInput.setSingleLine(true);
        searchInput.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f);
        searchInput.setBackground(Ui.box(dark ? Ui.DARK_CARD : Ui.CARD, dark ? Ui.DARK_LINE : Ui.LINE, 9, this));
        searchInput.setPadding(dp(10), dp(4), dp(10), dp(4));
        searchInput.setTextColor(dark ? Ui.DARK_INK : Ui.INK);
        searchInput.setHintTextColor(dark ? Ui.DARK_SUB : Ui.SUB);
        searchInput.addTextChangedListener(new TextWatcher() {
            @Override
            public void beforeTextChanged(CharSequence s, int start, int count, int after) {
            }

            @Override
            public void onTextChanged(CharSequence s, int start, int before, int count) {
                runSearch(s == null ? "" : s.toString());
            }

            @Override
            public void afterTextChanged(Editable s) {
            }
        });
        bar.addView(searchInput, new LinearLayout.LayoutParams(0, dp(34), 1f));

        hitLabel = Ui.label(this, "", 11f, dark ? Ui.DARK_SUB : Ui.SUB);
        hitLabel.setGravity(Gravity.CENTER);
        bar.addView(hitLabel, new LinearLayout.LayoutParams(dp(56), dp(34)));

        TextView up = iconButton("▲", 12);
        up.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View view) {
                step(-1);
            }
        });
        bar.addView(up, new LinearLayout.LayoutParams(dp(32), dp(34)));

        TextView down = iconButton("▼", 12);
        down.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View view) {
                step(1);
            }
        });
        bar.addView(down, new LinearLayout.LayoutParams(dp(32), dp(34)));

        TextView close = iconButton("×", 16);
        close.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View view) {
                closeSearch();
            }
        });
        bar.addView(close, new LinearLayout.LayoutParams(dp(32), dp(34)));
        return bar;
    }

    private TextView pill(String text, float size) {
        TextView view = Ui.label(this, text, size, dark ? Ui.DARK_INK : Ui.INK);
        view.setGravity(Gravity.CENTER);
        view.setBackground(Ui.box(dark ? Ui.DARK_CARD : Ui.CARD, dark ? Ui.DARK_LINE : Ui.LINE, 8, this));
        view.setTypeface(Ui.serif);
        return view;
    }

    private TextView iconButton(String text, float size) {
        TextView view = Ui.label(this, text, size, dark ? Ui.DARK_INK : Ui.INK);
        view.setGravity(Gravity.CENTER);
        return view;
    }

    private View spacer(int width) {
        View view = new View(this);
        view.setLayoutParams(new LinearLayout.LayoutParams(width, 1));
        return view;
    }

    private void applyTheme() {
        int desk = dark ? Ui.DARK_DESK : Ui.DESK;
        int ink = dark ? Ui.DARK_INK : Ui.INK;
        int sub = dark ? Ui.DARK_SUB : Ui.SUB;
        root.setBackgroundColor(desk);
        scrollView.setBackgroundColor(desk);
        if (docFrame != null) {
            docFrame.setBackgroundColor(desk);
        }
        titleView.setTextColor(ink);
        fileNameView.setTextColor(sub);
        statusView.setTextColor(sub);
        pageView.setTextColor(sub);
        darkButton.setText(dark ? "주간" : "야간");
        darkButton.setTextColor(ink);
        modeButton.setText(editMode ? "읽기" : "편집");
        modeButton.setTextColor(editMode ? (dark ? Ui.DARK_ACCENT : Ui.ACCENT) : ink);
        modeButton.setBackground(Ui.box(
                editMode ? (dark ? Ui.DARK_ACCENT_SOFT : Ui.ACCENT_SOFT) : (dark ? Ui.DARK_CARD : Ui.CARD),
                editMode ? (dark ? Ui.DARK_ACCENT : Ui.ACCENT) : (dark ? Ui.DARK_LINE : Ui.LINE), 8, this));
        if (hitLabel != null) {
            hitLabel.setTextColor(sub);
        }
        for (int i = 0; i < fontButtons.length; i++) {
            if (fontButtons[i] == null) {
                continue;
            }
            boolean active = i == fontStep;
            fontButtons[i].setTextColor(active ? (dark ? Ui.DARK_ACCENT : Ui.ACCENT) : ink);
            fontButtons[i].setBackground(Ui.box(
                    active ? (dark ? Ui.DARK_ACCENT_SOFT : Ui.ACCENT_SOFT) : (dark ? Ui.DARK_CARD : Ui.CARD),
                    active ? (dark ? Ui.DARK_ACCENT : Ui.ACCENT) : (dark ? Ui.DARK_LINE : Ui.LINE), 8, this));
        }
        restyleEditBar(ink);
        updateViewButtons();
        if (docView != null) {
            docView.setDark(dark);
        }
    }

    private void restyleEditBar(int ink) {
        if (editBar == null) {
            return;
        }
        for (int i = 0; i < editBar.getChildCount(); i++) {
            View child = editBar.getChildAt(i);
            if (child instanceof TextView && !"separator".equals(child.getTag())) {
                TextView view = (TextView) child;
                view.setTextColor(ink);
                view.setBackground(Ui.box(dark ? Ui.DARK_CARD : Ui.CARD,
                        dark ? Ui.DARK_LINE : Ui.LINE, 8, this));
            }
        }
        if (undoButton != null) {
            boolean canUndo = doc != null && doc.undo > 0;
            undoButton.setTextColor(canUndo ? ink : (dark ? Ui.DARK_SUB : Ui.SUB));
        }
        if (redoButton != null) {
            boolean canRedo = doc != null && doc.redo > 0;
            redoButton.setTextColor(canRedo ? ink : (dark ? Ui.DARK_SUB : Ui.SUB));
        }
        // 고른 문단의 현재 서식을 버튼에 표시합니다.
        Doc.Para para = (doc == null || selectedPath.isEmpty())
                ? null : findPara(doc.blocks, selectedPath);
        Doc.Style style = (para == null || para.runs.isEmpty()) ? null : para.runs.get(0).style;
        markToggle(boldButton, style != null && style.bold, ink);
        markToggle(italicButton, style != null && style.italic, ink);
        markToggle(underlineButton, style != null && style.underline, ink);
        markToggle(strikeButton, style != null && style.strike, ink);
        markToggle(supButton, style != null && style.superscript, ink);
        markToggle(subButton, style != null && style.subscript, ink);
        if (fontButton != null) {
            fontButton.setText(style != null && style.sans ? "고딕" : "명조");
        }
        if (alignButton != null) {
            alignButton.setText(para == null ? "정렬" : alignLabel(para.align));
        }
        if (lineSpacingButton != null) {
            lineSpacingButton.setText(para == null || para.lineFixed
                    ? "줄간격" : "줄 " + Math.round(para.lineSpacing) + "%");
        }
    }

    private void markToggle(TextView button, boolean active, int ink) {
        if (button == null) {
            return;
        }
        button.setTextColor(active ? (dark ? Ui.DARK_ACCENT : Ui.ACCENT) : ink);
        button.setBackground(Ui.box(
                active ? (dark ? Ui.DARK_ACCENT_SOFT : Ui.ACCENT_SOFT) : (dark ? Ui.DARK_CARD : Ui.CARD),
                active ? (dark ? Ui.DARK_ACCENT : Ui.ACCENT) : (dark ? Ui.DARK_LINE : Ui.LINE), 8, this));
    }

    // ── 문서 열기 · 새 문서

    private void showStatus(String message, boolean error) {
        statusView.setText(message);
        statusView.setTextColor(error ? 0xFFB4472F : (dark ? Ui.DARK_SUB : Ui.SUB));
        if (error) {
            Toast.makeText(this, message, Toast.LENGTH_LONG).show();
        }
    }

    private void startNewDocument() {
        showStatus("새 문서를 만드는 중…", false);
        new Thread(new Runnable() {
            @Override
            public void run() {
                final String json = HwpCore.nativeNew();
                runOnUiThread(new Runnable() {
                    @Override
                    public void run() {
                        onOpened(json, "새 문서.hwpx", null);
                        setEditMode(true);
                        showStatus("새 문서 — 빈 문단을 탭해 글을 넣으세요.", false);
                    }
                });
            }
        }, "hwp-new").start();
    }

    private void load(final Uri uri) {
        showStatus("문서를 읽는 중…", false);
        new Thread(new Runnable() {
            @Override
            public void run() {
                byte[] bytes;
                String name = queryName(uri);
                try {
                    bytes = readAll(uri);
                } catch (Exception error) {
                    fail("파일을 읽지 못했어요: " + error.getMessage());
                    return;
                }
                if (bytes == null || bytes.length == 0) {
                    fail("빈 파일이에요.");
                    return;
                }
                final String json = HwpCore.nativeOpen(bytes);
                final String label = name;
                runOnUiThread(new Runnable() {
                    @Override
                    public void run() {
                        onOpened(json, label, uri);
                    }
                });
            }
        }, "hwp-open").start();
    }

    private void fail(final String message) {
        runOnUiThread(new Runnable() {
            @Override
            public void run() {
                showStatus(message, true);
            }
        });
    }

    private void onOpened(String json, String name, Uri uri) {
        boolean ok;
        String error = "";
        try {
            ok = json != null && json.contains("\"ok\":true");
            if (!ok) {
                error = readError(json);
            }
        } catch (RuntimeException problem) {
            ok = false;
            error = "문서 구조를 읽지 못했어요.";
        }
        if (!ok) {
            showStatus(error.isEmpty() ? "문서를 열지 못했어요." : error, true);
            return;
        }
        try {
            doc = Doc.parse(json);
        } catch (RuntimeException problem) {
            showStatus("문서 구조를 읽지 못했어요.", true);
            return;
        }
        doc.fileName = name;
        String shown = name;
        if (doc.title != null && !doc.title.trim().isEmpty() && doc.title.trim().length() > 1) {
            shown = doc.title.trim();
        }
        titleView.setText(shown);
        fileNameView.setText(name);
        pendingPdfName = stripExtension(name);
        docView.editMode = editMode;
        docView.setDoc(doc);
        loadImages(doc);
        if (uri != null) {
            Store.remember(this, uri.toString(), name);
        }
        int paras = doc.blocks.size();
        String format = "hwpx".equals(doc.format) ? "HWPX" : "HWP";
        showStatus(format + " · 문단 " + paras + "개 · 그림 " + doc.images.size() + "개", false);
        updatePageLabel();
        restyleEditBar(dark ? Ui.DARK_INK : Ui.INK);
        scrollView.post(new Runnable() {
            @Override
            public void run() {
                scrollView.scrollTo(0, 0);
            }
        });
    }

    private String readError(String json) {
        if (json == null) {
            return "코어가 응답하지 않았어요.";
        }
        int at = json.indexOf("\"error\":\"");
        if (at < 0) {
            return "";
        }
        int start = at + 9;
        StringBuilder out = new StringBuilder();
        for (int i = start; i < json.length(); i++) {
            char c = json.charAt(i);
            if (c == '\\' && i + 1 < json.length()) {
                char next = json.charAt(++i);
                if (next == 'n') {
                    out.append('\n');
                } else if (next == 'u' && i + 4 < json.length()) {
                    out.append((char) Integer.parseInt(json.substring(i + 1, i + 5), 16));
                    i += 4;
                } else {
                    out.append(next);
                }
            } else if (c == '"') {
                break;
            } else {
                out.append(c);
            }
        }
        return out.toString();
    }

    private void loadImages(final Doc doc) {
        new Thread(new Runnable() {
            @Override
            public void run() {
                for (int i = 0; i < doc.images.size(); i++) {
                    Doc.ImageInfo info = doc.images.get(i);
                    byte[] bytes = HwpCore.nativeImage(doc.handle, info.id);
                    if (bytes == null || bytes.length == 0) {
                        continue;
                    }
                    final Bitmap bitmap = decode(info, bytes);
                    if (bitmap == null) {
                        continue;
                    }
                    final int index = i;
                    runOnUiThread(new Runnable() {
                        @Override
                        public void run() {
                            docView.bitmaps.put(index, bitmap);
                            docView.invalidate();
                        }
                    });
                }
            }
        }, "hwp-images").start();
    }

    private static Bitmap decode(Doc.ImageInfo info, byte[] bytes) {
        try {
            if ("rgba".equals(info.kind) && info.width > 0 && info.height > 0) {
                Bitmap bitmap = Bitmap.createBitmap(info.width, info.height, Bitmap.Config.ARGB_8888);
                java.nio.IntBuffer buffer = java.nio.ByteBuffer.wrap(bytes)
                        .order(java.nio.ByteOrder.LITTLE_ENDIAN).asIntBuffer();
                int[] pixels = new int[info.width * info.height];
                int count = Math.min(pixels.length, buffer.remaining());
                for (int i = 0; i < count; i++) {
                    int rgba = buffer.get(i);
                    int r = rgba & 0xFF;
                    int g = (rgba >> 8) & 0xFF;
                    int b = (rgba >> 16) & 0xFF;
                    int a = (rgba >> 24) & 0xFF;
                    pixels[i] = (a << 24) | (r << 16) | (g << 8) | b;
                }
                bitmap.copyPixelsFromBuffer(java.nio.IntBuffer.wrap(pixels));
                return bitmap;
            }
            return BitmapFactory.decodeByteArray(bytes, 0, bytes.length);
        } catch (Throwable problem) {
            return null;
        }
    }

    private byte[] readAll(Uri uri) throws Exception {
        InputStream input = getContentResolver().openInputStream(uri);
        if (input == null) {
            throw new IllegalStateException("열 수 없는 주소예요");
        }
        try {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] buffer = new byte[64 * 1024];
            int read;
            long total = 0;
            while ((read = input.read(buffer)) > 0) {
                total += read;
                if (total > 80L * 1024 * 1024) {
                    throw new IllegalStateException("문서가 너무 커요(80MB 초과)");
                }
                out.write(buffer, 0, read);
            }
            return out.toByteArray();
        } finally {
            input.close();
        }
    }

    private String queryName(Uri uri) {
        String fromExtra = getIntent() == null ? null : getIntent().getStringExtra(EXTRA_NAME);
        if (fromExtra != null && !fromExtra.isEmpty()) {
            return fromExtra;
        }
        String name = null;
        try {
            android.database.Cursor cursor = getContentResolver().query(uri, null, null, null, null);
            if (cursor != null) {
                try {
                    if (cursor.moveToFirst()) {
                        int index = cursor.getColumnIndex(android.provider.OpenableColumns.DISPLAY_NAME);
                        if (index >= 0) {
                            name = cursor.getString(index);
                        }
                    }
                } finally {
                    cursor.close();
                }
            }
        } catch (RuntimeException ignored) {
            name = null;
        }
        if (name == null || name.isEmpty()) {
            name = uri.getLastPathSegment();
        }
        return name == null ? "문서" : name;
    }

    private static String stripExtension(String name) {
        if (name == null || name.isEmpty()) {
            return "문서";
        }
        int dot = name.lastIndexOf('.');
        return dot > 0 ? name.substring(0, dot) : name;
    }

    // ── 편집 모드

    private void setEditMode(boolean on) {
        editMode = on;
        docView.editMode = on;
        docView.selected = null;
        readBarScroll.setVisibility(on ? View.GONE : View.VISIBLE);
        editBarScroll.setVisibility(on ? View.VISIBLE : View.GONE);
        if (!on) {
            selectedPath = "";
            selectedText = "";
            selectAll = false;
            docView.selectAll = false;
        }
        applyTheme();
        docView.invalidate();
        if (on) {
            showStatus("고칠 문단이나 표 칸을 탭하세요.", false);
        } else if (doc != null) {
            showStatus("읽기 모드", false);
        }
    }

    private void onTargetPicked(Layout.Target target) {
        boolean again = target.path.equals(selectedPath);
        selectedPath = target.path;
        selectedText = target.text;
        selectAll = false;
        docView.selectAll = false;
        docView.invalidate();
        restyleEditBar(dark ? Ui.DARK_INK : Ui.INK);
        if (again) {
            promptEdit(target);
            return;
        }
        String label = selectedText.length() > 24 ? selectedText.substring(0, 24) + "…" : selectedText;
        showStatus("선택: " + (label.isEmpty() ? "(빈 문단)" : label)
                + " · 다시 탭하면 글 고치기", false);
    }

    private void editSelectedText() {
        if (selectedPath.isEmpty()) {
            Toast.makeText(this, "먼저 문단이나 표 칸을 탭하세요.", Toast.LENGTH_SHORT).show();
            return;
        }
        Layout.Target target = new Layout.Target();
        target.path = selectedPath;
        target.text = selectedText;
        target.cell = isCellPath(selectedPath);
        promptEdit(target);
    }

    private static boolean isCellPath(String path) {
        int at = path.lastIndexOf(':');
        String last = at < 0 ? path : path.substring(at + 1);
        return last.startsWith("c");
    }

    private void promptEdit(final Layout.Target target) {
        final EditText input = new EditText(this);
        input.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_MULTI_LINE);
        input.setMinLines(3);
        input.setGravity(Gravity.TOP | Gravity.START);
        input.setText(target.text);
        input.setSelection(input.getText().length());
        input.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f);
        input.setPadding(dp(16), dp(12), dp(16), dp(12));
        input.setTextColor(dark ? Ui.DARK_INK : Ui.INK);
        input.setBackgroundColor(dark ? Ui.DARK_CARD : Color.WHITE);

        AlertDialog.Builder builder = new AlertDialog.Builder(this);
        builder.setTitle(target.cell ? "표 칸 고치기" : "문단 고치기");
        builder.setView(input);
        builder.setPositiveButton("저장", new DialogInterface.OnClickListener() {
            @Override
            public void onClick(DialogInterface dialog, int which) {
                commitText(target.path, input.getText().toString());
            }
        });
        builder.setNegativeButton("취소", null);
        builder.setNeutralButton("문단 지우기", new DialogInterface.OnClickListener() {
            @Override
            public void onClick(DialogInterface dialog, int which) {
                deleteParagraphAt(target.path);
            }
        });
        builder.show();
    }

    private void commitText(final String path, final String text) {
        new Thread(new Runnable() {
            @Override
            public void run() {
                final String json = HwpCore.nativeSetText(doc.handle, path, text);
                applyResult(json, "글을 고쳤어요.");
            }
        }, "hwp-edit").start();
    }

    private void applyFormat(final String field, final String value) {
        if (doc == null) {
            return;
        }
        if (selectedPath.isEmpty()) {
            Toast.makeText(this, "먼저 문단이나 표 칸을 탭하세요.", Toast.LENGTH_SHORT).show();
            return;
        }
        final int handle = doc.handle;
        final String path = selectedPath;
        new Thread(new Runnable() {
            @Override
            public void run() {
                final String json = HwpCore.nativeFormat(handle, path, field, value);
                applyResult(json, null);
            }
        }, "hwp-format").start();
    }

    private void stepFontSize(float delta) {
        if (doc == null) {
            return;
        }
        if (selectedPath.isEmpty()) {
            Toast.makeText(this, "먼저 문단이나 표 칸을 탭하세요.", Toast.LENGTH_SHORT).show();
            return;
        }
        float base = 11f;
        Doc.Para para = findPara(doc.blocks, selectedPath);
        if (para != null && para.size > 0) {
            base = para.size;
        }
        float next = Math.max(6f, Math.min(72f, base + delta));
        applyFormat("size", String.valueOf(next));
    }

    private void cycleAlign() {
        if (doc == null || selectedPath.isEmpty()) {
            Toast.makeText(this, "먼저 문단이나 표 칸을 탭하세요.", Toast.LENGTH_SHORT).show();
            return;
        }
        Doc.Para para = findPara(doc.blocks, selectedPath);
        String current = para == null ? "justify" : para.align;
        String next;
        switch (current) {
            case "left":
                next = "center";
                break;
            case "center":
                next = "right";
                break;
            case "right":
                next = "justify";
                break;
            default:
                next = "left";
                break;
        }
        alignButton.setText(alignLabel(next));
        applyFormat("align", next);
    }

    private static String alignLabel(String align) {
        switch (align) {
            case "left":
                return "왼쪽";
            case "center":
                return "가운데";
            case "right":
                return "오른쪽";
            default:
                return "양쪽";
        }
    }

    private void addParagraph() {
        if (doc == null) {
            return;
        }
        final String path = selectedPath;
        final int handle = doc.handle;
        new Thread(new Runnable() {
            @Override
            public void run() {
                final String json = HwpCore.nativeAddParagraph(handle, path);
                applyResult(json, "문단을 넣었어요.");
            }
        }, "hwp-add").start();
    }

    private void deleteParagraph() {
        if (selectedPath.isEmpty()) {
            Toast.makeText(this, "먼저 지울 문단을 탭하세요.", Toast.LENGTH_SHORT).show();
            return;
        }
        deleteParagraphAt(selectedPath);
    }

    private void deleteParagraphAt(final String path) {
        if (doc == null) {
            return;
        }
        final int handle = doc.handle;
        new Thread(new Runnable() {
            @Override
            public void run() {
                final String json = HwpCore.nativeDeleteParagraph(handle, path);
                applyResult(json, "문단을 지웠어요.");
            }
        }, "hwp-del").start();
    }

    private void undo() {
        if (doc == null) {
            return;
        }
        final int handle = doc.handle;
        new Thread(new Runnable() {
            @Override
            public void run() {
                final String json = HwpCore.nativeUndo(handle);
                applyResult(json, "되돌렸어요.");
            }
        }, "hwp-undo").start();
    }

    private void pickColor() {
        if (selectedPath.isEmpty()) {
            Toast.makeText(this, "먼저 문단이나 표 칸을 탭하세요.", Toast.LENGTH_SHORT).show();
            return;
        }
        final String[] names = {"검정", "빨강", "파랑", "초록", "황토", "보라", "회색", "흰색"};
        AlertDialog.Builder builder = new AlertDialog.Builder(this);
        builder.setTitle("글자 색");
        builder.setItems(names, new DialogInterface.OnClickListener() {
            @Override
            public void onClick(DialogInterface dialog, int which) {
                applyFormat("color", PALETTE[which]);
            }
        });
        builder.show();
    }


    private void redo() {
        if (doc == null) {
            return;
        }
        final int handle = doc.handle;
        new Thread(new Runnable() {
            @Override
            public void run() {
                final String json = HwpCore.nativeRedo(handle);
                applyResult(json, "다시 실행했어요.");
            }
        }, "hwp-redo").start();
    }

    /** Rust 코어 편집 연산(nativeOp)을 부릅니다. 판단·변경은 코어가 합니다. */
    private void runOp(final String op, final String a, final String b, final String message) {
        if (doc == null) {
            return;
        }
        final int handle = doc.handle;
        final String path = selectedPath;
        new Thread(new Runnable() {
            @Override
            public void run() {
                final String json = HwpCore.nativeOp(handle, op, path, a, b);
                applyResult(json, message);
            }
        }, "hwp-op").start();
    }

    private void copySelected(boolean cut) {
        if (doc == null) {
            return;
        }
        String text;
        if (selectAll) {
            text = doc.plainText();
        } else if (!selectedPath.isEmpty()) {
            Doc.Para para = findPara(doc.blocks, selectedPath);
            text = para != null ? para.text() : selectedText;
        } else {
            Toast.makeText(this, "먼저 문단이나 표 칸을 탭하세요.", Toast.LENGTH_SHORT).show();
            return;
        }
        ClipboardManager clipboard = (ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE);
        if (clipboard != null) {
            clipboard.setPrimaryClip(ClipData.newPlainText("HWP 뷰어", text));
        }
        if (cut && !selectAll && !selectedPath.isEmpty()) {
            commitText(selectedPath, "");
            showStatus("잘라냈어요.", false);
        } else {
            showStatus("복사했어요.", false);
        }
    }

    private void pasteClipboard() {
        if (doc == null) {
            return;
        }
        ClipboardManager clipboard = (ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE);
        CharSequence text = null;
        if (clipboard != null && clipboard.hasPrimaryClip()
                && clipboard.getPrimaryClip().getItemCount() > 0) {
            text = clipboard.getPrimaryClip().getItemAt(0).coerceToText(this);
        }
        if (text == null || text.toString().trim().isEmpty()) {
            Toast.makeText(this, "복사한 글이 없어요.", Toast.LENGTH_SHORT).show();
            return;
        }
        runOp("insertText", text.toString(), "", "붙여넣었어요.");
    }

    private void selectEverything() {
        selectAll = true;
        docView.selectAll = true;
        docView.invalidate();
        showStatus("문서 전체를 선택했어요. [복사]를 누르면 전체 글이 복사됩니다.", false);
    }

    private void pickShade() {
        if (selectedPath.isEmpty()) {
            Toast.makeText(this, "먼저 문단이나 표 칸을 탭하세요.", Toast.LENGTH_SHORT).show();
            return;
        }
        final String[] names = {"음영 없음", "노랑", "연두", "하늘", "분홍", "회색"};
        final String[] values = {"none", "#ffff00", "#c8f0c8", "#c8e0ff", "#ffd0e0", "#dddddd"};
        new AlertDialog.Builder(this)
                .setTitle("글자 배경색(음영)")
                .setItems(names, new DialogInterface.OnClickListener() {
                    @Override
                    public void onClick(DialogInterface dialog, int which) {
                        applyFormat("shade", values[which]);
                    }
                })
                .show();
    }

    private void pickFontSize() {
        if (selectedPath.isEmpty()) {
            Toast.makeText(this, "먼저 문단이나 표 칸을 탭하세요.", Toast.LENGTH_SHORT).show();
            return;
        }
        final String[] sizes = {"8", "9", "10", "11", "12", "14", "16", "18", "20", "24", "28", "32"};
        String[] labels = new String[sizes.length];
        for (int i = 0; i < sizes.length; i++) {
            labels[i] = sizes[i] + "pt";
        }
        new AlertDialog.Builder(this)
                .setTitle("글자 크기")
                .setItems(labels, new DialogInterface.OnClickListener() {
                    @Override
                    public void onClick(DialogInterface dialog, int which) {
                        applyFormat("size", sizes[which]);
                    }
                })
                .show();
    }

    private void pickLineSpacing() {
        if (selectedPath.isEmpty()) {
            Toast.makeText(this, "먼저 문단이나 표 칸을 탭하세요.", Toast.LENGTH_SHORT).show();
            return;
        }
        final String[] values = {"100", "120", "140", "160", "180", "200", "250", "300"};
        String[] labels = new String[values.length];
        for (int i = 0; i < values.length; i++) {
            labels[i] = values[i] + "%";
        }
        new AlertDialog.Builder(this)
                .setTitle("줄 간격")
                .setItems(labels, new DialogInterface.OnClickListener() {
                    @Override
                    public void onClick(DialogInterface dialog, int which) {
                        applyFormat("lineSpacing", values[which]);
                    }
                })
                .show();
    }

    private void pickInsertTable() {
        final String[][] sizes = {
                {"2", "2"}, {"2", "3"}, {"3", "3"}, {"3", "4"}, {"4", "4"}, {"5", "4"}, {"5", "5"}
        };
        String[] labels = new String[sizes.length];
        for (int i = 0; i < sizes.length; i++) {
            labels[i] = sizes[i][0] + "행 × " + sizes[i][1] + "열";
        }
        new AlertDialog.Builder(this)
                .setTitle("표 넣기 (고른 문단 뒤)")
                .setItems(labels, new DialogInterface.OnClickListener() {
                    @Override
                    public void onClick(DialogInterface dialog, int which) {
                        runOp("insertTable", sizes[which][0], sizes[which][1], "표를 넣었어요.");
                    }
                })
                .show();
    }

    private void pickInsertImage() {
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        intent.addCategory(Intent.CATEGORY_OPENABLE);
        intent.setType("image/*");
        try {
            startActivityForResult(intent, REQUEST_IMAGE);
        } catch (RuntimeException problem) {
            showStatus("그림을 고를 앱을 찾지 못했어요.", true);
        }
    }

    private void insertImageFrom(Uri uri) {
        if (doc == null || uri == null) {
            return;
        }
        final int handle = doc.handle;
        final String path = selectedPath;
        new Thread(new Runnable() {
            @Override
            public void run() {
                try {
                    InputStream input = getContentResolver().openInputStream(uri);
                    if (input == null) {
                        throw new java.io.IOException("그림을 열지 못했어요.");
                    }
                    ByteArrayOutputStream buffer = new ByteArrayOutputStream();
                    byte[] chunk = new byte[16384];
                    int read;
                    while ((read = input.read(chunk)) > 0) {
                        buffer.write(chunk, 0, read);
                        if (buffer.size() > 20 * 1024 * 1024) {
                            throw new java.io.IOException("그림이 너무 커요(20MB 이하).");
                        }
                    }
                    input.close();
                    final String json = HwpCore.nativeInsertImage(handle, path, buffer.toByteArray());
                    applyResult(json, "그림을 넣었어요.");
                } catch (final Exception problem) {
                    runOnUiThread(new Runnable() {
                        @Override
                        public void run() {
                            showStatus("그림을 넣지 못했어요: " + problem.getMessage(), true);
                        }
                    });
                }
            }
        }, "hwp-image").start();
    }

    private void promptHeaderFooter(final String which) {
        if (doc == null) {
            return;
        }
        java.util.List<Doc.Block> blocks = "header".equals(which) ? doc.header : doc.footer;
        String current = "";
        if (!blocks.isEmpty() && blocks.get(0) instanceof Doc.Para) {
            current = ((Doc.Para) blocks.get(0)).text().replace('#', ' ').trim();
        }
        final EditText input = new EditText(this);
        input.setSingleLine(true);
        input.setText(current);
        input.setHint("예: - {쪽} -   ({쪽} 자리에 쪽 번호)");
        input.setPadding(dp(16), dp(12), dp(16), dp(12));
        new AlertDialog.Builder(this)
                .setTitle("header".equals(which) ? "머리말" : "꼬리말")
                .setMessage("빈 칸으로 저장하면 지워집니다. {쪽} 이라고 쓰면 자동 쪽 번호가 들어갑니다.")
                .setView(input)
                .setPositiveButton("저장", new DialogInterface.OnClickListener() {
                    @Override
                    public void onClick(DialogInterface dialog, int whichButton) {
                        runOp("headerFooter", which, input.getText().toString(),
                                "header".equals(which) ? "머리말을 바꿨어요." : "꼬리말을 바꿨어요.");
                    }
                })
                .setNegativeButton("취소", null)
                .show();
    }

    private void pickTableOp() {
        if (selectedPath.isEmpty() || !selectedPath.contains(":c")) {
            Toast.makeText(this, "먼저 표 칸을 탭하세요.", Toast.LENGTH_SHORT).show();
            return;
        }
        final String[] labels = {
                "아래에 행 넣기", "위에 행 넣기", "이 행 지우기",
                "오른쪽에 열 넣기", "왼쪽에 열 넣기", "이 열 지우기",
                "오른쪽 칸과 병합", "아래 칸과 병합", "칸 나누기",
                "칸 배경색", "칸 테두리 켜기/끄기", "칸 세로 정렬 바꾸기"
        };
        final String[] ops = {
                "addRowBelow", "addRowAbove", "deleteRow",
                "addColRight", "addColLeft", "deleteCol",
                "mergeRight", "mergeDown", "splitCell",
                "cellFill", "cellBorder", "cellValign"
        };
        new AlertDialog.Builder(this)
                .setTitle("표 작업")
                .setItems(labels, new DialogInterface.OnClickListener() {
                    @Override
                    public void onClick(DialogInterface dialog, int which) {
                        if ("cellFill".equals(ops[which])) {
                            pickCellFill();
                        } else {
                            runOp("tableOp", ops[which], "", labels[which] + " 완료");
                        }
                    }
                })
                .show();
    }

    private void pickCellFill() {
        final String[] names = {"배경 없음", "연회색", "연노랑", "연하늘", "연분홍", "연두"};
        final String[] values = {"none", "#eeeeee", "#fff2cc", "#ddebf7", "#fce4ec", "#e2efda"};
        new AlertDialog.Builder(this)
                .setTitle("칸 배경색")
                .setItems(names, new DialogInterface.OnClickListener() {
                    @Override
                    public void onClick(DialogInterface dialog, int which) {
                        runOp("tableOp", "cellFill", values[which], "칸 배경색을 바꿨어요.");
                    }
                })
                .show();
    }

    private void promptReplace() {
        LinearLayout form = new LinearLayout(this);
        form.setOrientation(LinearLayout.VERTICAL);
        form.setPadding(dp(16), dp(8), dp(16), dp(4));
        final EditText find = new EditText(this);
        find.setSingleLine(true);
        find.setHint("찾을 말");
        form.addView(find);
        final EditText replace = new EditText(this);
        replace.setSingleLine(true);
        replace.setHint("바꿀 말");
        form.addView(replace);
        new AlertDialog.Builder(this)
                .setTitle("찾기·바꾸기 (문서 전체)")
                .setView(form)
                .setPositiveButton("모두 바꾸기", new DialogInterface.OnClickListener() {
                    @Override
                    public void onClick(DialogInterface dialog, int which) {
                        String from = find.getText().toString();
                        if (from.isEmpty()) {
                            Toast.makeText(ViewerActivity.this, "찾을 말을 넣어 주세요.",
                                    Toast.LENGTH_SHORT).show();
                            return;
                        }
                        runOp("replaceAll", from, replace.getText().toString(), "바꿨어요.");
                    }
                })
                .setNegativeButton("취소", null)
                .show();
    }

    /** 코어가 돌려준 JSON 으로 화면을 다시 그립니다. */
    private void applyResult(final String json, final String message) {
        runOnUiThread(new Runnable() {
            @Override
            public void run() {
                boolean ok = json != null && json.contains("\"ok\":true");
                if (!ok) {
                    String error = readError(json);
                    showStatus(error.isEmpty() ? "고치지 못했어요." : error, true);
                    return;
                }
                Doc next;
                try {
                    next = Doc.parse(json);
                } catch (RuntimeException problem) {
                    showStatus("고친 문서를 읽지 못했어요.", true);
                    return;
                }
                next.fileName = doc.fileName;
                next.title = doc.title;
                doc = next;
                docView.refresh(doc);
                // 고른 자리를 그대로 표시해 서식을 이어서 바꿀 수 있게 합니다.
                if (!selectedPath.isEmpty()) {
                    Layout.Target target = new Layout.Target();
                    target.path = selectedPath;
                    target.cell = isCellPath(selectedPath);
                    docView.selected = target;
                    Doc.Para para = findPara(doc.blocks, selectedPath);
                    if (para != null) {
                        selectedText = para.text();
                    }
                }
                restyleEditBar(dark ? Ui.DARK_INK : Ui.INK);
                updatePageLabel();
                if (message != null && doc.count >= 0) {
                    showStatus(message + " (" + doc.count + "곳)", false);
                } else if (message != null) {
                    showStatus(message, false);
                } else {
                    showStatus("고쳤어요 · 되돌리기 " + doc.undo + "단계", false);
                }
            }
        });
    }

    private static Doc.Para findPara(java.util.List<Doc.Block> blocks, String path) {
        String[] parts = path.split(":");
        java.util.List<Doc.Block> level = blocks;
        for (int i = 0; i < parts.length; i++) {
            String part = parts[i];
            if (part.startsWith("c")) {
                continue;
            }
            if (!part.startsWith("b")) {
                return null;
            }
            int index;
            try {
                index = Integer.parseInt(part.substring(1));
            } catch (NumberFormatException error) {
                return null;
            }
            if (index < 0 || index >= level.size()) {
                return null;
            }
            Doc.Block block = level.get(index);
            if (i == parts.length - 1) {
                return block instanceof Doc.Para ? (Doc.Para) block : null;
            }
            if (block instanceof Doc.Table) {
                Doc.Table table = (Doc.Table) block;
                String cellPart = parts[++i];
                String[] rc = cellPart.substring(1).split(",");
                int row = parseIntOr(rc[0], 0);
                int col = rc.length > 1 ? parseIntOr(rc[1], 0) : 0;
                Doc.Cell cell = table.cell(row, col);
                if (cell == null) {
                    return null;
                }
                level = cell.blocks;
            } else if (block instanceof Doc.Frame) {
                level = ((Doc.Frame) block).blocks;
            } else {
                return null;
            }
        }
        return null;
    }

    private static int parseIntOr(String value, int fallback) {
        try {
            return Integer.parseInt(value.trim());
        } catch (NumberFormatException error) {
            return fallback;
        }
    }

    // ── 글자 크기 · 야간

    private void setFont(int step) {
        if (step < 0 || step >= FONT_SCALES.length) {
            return;
        }
        fontStep = step;
        Store.setFontStep(this, step);
        docView.setFontScale(FONT_SCALES[step]);
        applyTheme();
        rebuildHits();
        updatePageLabel();
    }

    /** 폭 맞춤 ↔ 높이 맞춤. */
    private void toggleFit() {
        fitMode = fitMode == DocView.FIT_HEIGHT ? DocView.FIT_WIDTH : DocView.FIT_HEIGHT;
        Store.setFitMode(this, fitMode);
        if (docView != null) {
            docView.setFitMode(fitMode);
        }
        updateViewButtons();
        updatePageLabel();
        if (fitMode == DocView.FIT_HEIGHT) {
            Toast.makeText(this, "높이 맞춤 — 한 쪽이 화면에 통째로 들어옵니다.", Toast.LENGTH_SHORT).show();
        }
    }

    /** 1쪽 ↔ 2쪽. */
    private void toggleSpread() {
        columns = columns >= 2 ? 1 : 2;
        columnsAuto = false;
        Store.setColumns(this, columns);
        Store.setColumnsPicked(this, true);
        if (docView != null) {
            docView.setColumns(columns);
        }
        updateViewButtons();
        updatePageLabel();
    }

    /** 넓은 화면(폴드 펼친 화면)이면 두 쪽을 기본으로. */
    private int autoColumns() {
        android.util.DisplayMetrics metrics = getResources().getDisplayMetrics();
        return DocView.fitsTwoPages(metrics.widthPixels, metrics.density) ? 2 : 1;
    }

    private void updateViewButtons() {
        if (fitButton == null || spreadButton == null) {
            return;
        }
        int ink = dark ? Ui.DARK_INK : Ui.INK;
        styleToggle(fitButton, fitMode == DocView.FIT_HEIGHT,
                fitMode == DocView.FIT_HEIGHT ? "높이 맞춤" : "폭 맞춤", ink);
        boolean wide = DocView.fitsTwoPages(
                getResources().getDisplayMetrics().widthPixels,
                getResources().getDisplayMetrics().density);
        spreadButton.setVisibility(wide ? View.VISIBLE : View.GONE);
        styleToggle(spreadButton, columns >= 2, columns >= 2 ? "2쪽" : "1쪽", ink);
    }

    private void styleToggle(TextView view, boolean active, String label, int ink) {
        view.setText(label);
        view.setTextColor(active ? (dark ? Ui.DARK_ACCENT : Ui.ACCENT) : ink);
        view.setBackground(Ui.box(
                active ? (dark ? Ui.DARK_ACCENT_SOFT : Ui.ACCENT_SOFT) : (dark ? Ui.DARK_CARD : Ui.CARD),
                active ? (dark ? Ui.DARK_ACCENT : Ui.ACCENT) : (dark ? Ui.DARK_LINE : Ui.LINE), 8, this));
    }

    @Override
    public void onConfigurationChanged(Configuration newConfig) {
        super.onConfigurationChanged(newConfig);
        // 접었다 펴면 화면 폭이 달라집니다 — 사용자가 직접 고르지 않았으면 두 쪽 여부를 다시 정합니다.
        if (columnsAuto) {
            int next = autoColumns();
            if (next != columns) {
                columns = next;
                if (docView != null) {
                    docView.setColumns(columns);
                }
            }
        }
        updateViewButtons();
        updatePageLabel();
    }


    // ── 좌우 드래그 · 가장자리 탭으로 쪽 넘기기
    //
    // 읽기 모드에서만 동작합니다(편집 모드에서는 탭으로 문단·칸을 고르므로 넘기지 않음).
    // 손가락을 누른 채 가로로 끌면 현재 쪽이 손가락을 따라 밀려나고 이웃 쪽이
    // 반대편에서 따라 들어옵니다. 세로 이동은 기존 세로 스크롤 그대로이며,
    // 가로 이동이 세로 이동보다 확실히 클 때만(18dp 이상, 세로의 1.8배 초과)
    // 드래그 넘김으로 확정해 세로 스크롤을 방해하지 않습니다. 두 손가락은 제외합니다.
    // 손을 떼면 끌린 정도(화면 너비의 약 28%)나 속도를 보고 넘김을 마저
    // 애니메이션하거나 원래 쪽으로 되돌립니다. 좌우 가장자리(44dp) 탭도 같은
    // 방향으로 넘깁니다(읽기 모드 탭은 원래 아무 동작이 없어 충돌이 없습니다).
    // 드래그 중에는 전체를 다시 배치하지 않고, 확정 순간 찍은 현재 쪽·이웃 쪽
    // 스냅샷 두 장만 오프셋으로 움직입니다.
    private boolean onDocTouch(MotionEvent event) {
        if (dragAnimating) {
            // 넘김/복귀 애니메이션이 끝날 때까지 입력을 먹어 상태가 꼬이지 않게 합니다.
            return true;
        }
        if (editMode || doc == null || docView == null || docView.layout == null
                || docView.layout.pages.size() <= 1) {
            swipeTracking = false;
            if (dragActive) {
                endDrag(false);
            }
            return false;
        }
        switch (event.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                swipeDownX = event.getX();
                swipeDownY = event.getY();
                swipeDownAt = event.getEventTime();
                swipeTracking = true;
                if (swipeVelocity == null) {
                    swipeVelocity = VelocityTracker.obtain();
                } else {
                    swipeVelocity.clear();
                }
                swipeVelocity.addMovement(event);
                return false;
            case MotionEvent.ACTION_POINTER_DOWN:
                // 두 손가락이면 드래그 넘김으로 보지 않습니다.
                swipeTracking = false;
                if (dragActive) {
                    settleDrag(false);
                }
                return dragActive;
            case MotionEvent.ACTION_MOVE: {
                if (swipeVelocity != null) {
                    swipeVelocity.addMovement(event);
                }
                if (!swipeTracking && !dragActive) {
                    return false;
                }
                float dx = event.getX() - swipeDownX;
                float dy = event.getY() - swipeDownY;
                if (dragActive) {
                    // 방향을 반대로 크게 바꾸면 이웃 쪽을 반대쪽으로 다시 잡습니다.
                    if (Math.signum(dx) != 0 && Math.signum(dx) == dragDirection
                            && Math.abs(dx) > dp(24)) {
                        endDrag(false);
                        startDrag(dx < 0 ? 1 : -1);
                    }
                    updateDragOffset(dx);
                    return true;
                }
                // 가로가 확실히 우세할 때만 드래그 넘김으로 확정합니다.
                // 그 전에는 false 를 돌려 세로 스크롤이 그대로 동작합니다.
                if (Math.abs(dx) >= dp(18) && Math.abs(dx) > Math.abs(dy) * 1.8f) {
                    startDrag(dx < 0 ? 1 : -1);
                    updateDragOffset(dx);
                    return true;
                }
                return false;
            }
            case MotionEvent.ACTION_UP: {
                float dx = event.getX() - swipeDownX;
                float dy = event.getY() - swipeDownY;
                long held = event.getEventTime() - swipeDownAt;
                boolean tracking = swipeTracking;
                swipeTracking = false;
                float velocityX = 0f;
                if (swipeVelocity != null) {
                    swipeVelocity.addMovement(event);
                    swipeVelocity.computeCurrentVelocity(1000);
                    velocityX = swipeVelocity.getXVelocity();
                }
                if (dragActive) {
                    updateDragOffset(dx);
                    int width = Math.max(1, scrollView.getWidth());
                    // 끌린 방향 속도가 빠르거나 너비의 약 28% 이상 끌었으면 넘깁니다.
                    float toward = -dragDirection * velocityX;
                    boolean complete = dragTargetPage >= 0
                            && (Math.abs(dragOffset) > width * 0.28f || toward > dp(500));
                    settleDrag(complete);
                    return true;
                }
                if (!tracking) {
                    return false;
                }
                // 빠른 가로 튕김 — 드래그로 확정되기 전에 손을 떼도 방향이 확실하면 넘깁니다.
                if (held <= 300 && Math.abs(dx) >= dp(32)
                        && Math.abs(dx) > Math.abs(dy) * 2f) {
                    turnPage(dx < 0 ? 1 : -1);
                    return true;
                }
                // 가장자리 탭
                if (held <= 300 && Math.abs(dx) <= dp(10) && Math.abs(dy) <= dp(10)) {
                    float x = event.getX();
                    int width = scrollView.getWidth();
                    if (x <= dp(44)) {
                        turnPage(-1);
                        return true;
                    }
                    if (x >= width - dp(44)) {
                        turnPage(1);
                        return true;
                    }
                }
                return false;
            }
            case MotionEvent.ACTION_CANCEL:
                swipeTracking = false;
                if (dragActive) {
                    settleDrag(false);
                    return true;
                }
                return false;
            default:
                return false;
        }
    }

    /** direction 쪽으로 넘길 대상 쪽. 경계라 없으면 -1. 두 쪽 보기에서는 두 쪽 단위입니다. */
    private int dragTargetFor(int direction) {
        int pages = docView.layout.pages.size();
        int step = columns >= 2 ? 2 : 1;
        int current = currentPage();
        if (direction > 0) {
            int target = current + step;
            return target < pages ? target : -1;
        }
        int top = pageScrollY(current);
        if (scrollView.getScrollY() > top + scrollView.getHeight() / 4) {
            // 쪽 중간을 보고 있을 때 이전 쪽으로 끌면 먼저 지금 쪽 맨 위로 갑니다.
            return current;
        }
        int target = current - step;
        return target >= 0 ? target : -1;
    }

    /** 지금 화면(또는 targetY 위치)에 보이는 모습을 비트맵 한 장으로 찍습니다. */
    private Bitmap snapshotAt(int scrollY) {
        int width = Math.max(1, scrollView.getWidth());
        int height = Math.max(1, scrollView.getHeight());
        Bitmap bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888);
        Canvas canvas = new Canvas(bitmap);
        canvas.drawColor(dark ? Ui.DARK_DESK : Ui.DESK);
        canvas.translate(0, -scrollY);
        docView.draw(canvas);
        return bitmap;
    }

    private void startDrag(int direction) {
        docView.animate().cancel();
        docView.setTranslationX(0f);
        docView.setAlpha(1f);
        dragDirection = direction;
        dragTargetPage = dragTargetFor(direction);
        dragTargetY = dragTargetPage >= 0 ? pageScrollY(dragTargetPage) : scrollView.getScrollY();
        dragCurrentBitmap = snapshotAt(scrollView.getScrollY());
        dragNeighborBitmap = dragTargetPage >= 0 ? snapshotAt(dragTargetY) : null;
        dragCurrentView.setImageBitmap(dragCurrentBitmap);
        dragNeighborView.setImageBitmap(dragNeighborBitmap);
        dragCurrentView.setVisibility(View.VISIBLE);
        dragNeighborView.setVisibility(dragNeighborBitmap != null ? View.VISIBLE : View.GONE);
        dragActive = true;
        dragOffset = 0f;
        applyDragOffset();
    }

    private void updateDragOffset(float dx) {
        // 확정 문턱(18dp)만큼 빼서 쪽이 갑자기 튀지 않게 합니다.
        float offset = dx - Math.signum(dx) * Math.min(dp(12), Math.abs(dx));
        int width = Math.max(1, scrollView.getWidth());
        if (dragTargetPage < 0) {
            // 첫 쪽/마지막 쪽 경계 — 덜 따라오는 저항감을 주고 손을 떼면 복귀합니다.
            offset = Math.max(-dp(90), Math.min(dp(90), offset * 0.35f));
        } else {
            offset = Math.max(-width, Math.min(width, offset));
        }
        dragOffset = offset;
        applyDragOffset();
    }

    private void applyDragOffset() {
        int width = Math.max(1, scrollView.getWidth());
        dragCurrentView.setTranslationX(dragOffset);
        dragNeighborView.setTranslationX(dragDirection * width + dragOffset);
    }

    /** 손을 뗀 뒤 넘김 완료 또는 원래 쪽 복귀를 애니메이션합니다. */
    private void settleDrag(final boolean complete) {
        if (!dragActive) {
            return;
        }
        int width = Math.max(1, scrollView.getWidth());
        final float from = dragOffset;
        final float to = complete ? -dragDirection * width : 0f;
        dragAnimating = true;
        dragAnimator = ValueAnimator.ofFloat(from, to);
        dragAnimator.setDuration(complete ? 220 : 180);
        dragAnimator.setInterpolator(new DecelerateInterpolator());
        dragAnimator.addUpdateListener(new ValueAnimator.AnimatorUpdateListener() {
            @Override
            public void onAnimationUpdate(ValueAnimator animation) {
                dragOffset = (Float) animation.getAnimatedValue();
                applyDragOffset();
            }
        });
        dragAnimator.addListener(new AnimatorListenerAdapter() {
            @Override
            public void onAnimationEnd(Animator animation) {
                dragAnimating = false;
                dragAnimator = null;
                endDrag(complete);
            }
        });
        dragAnimator.start();
    }

    /** 겹침 층을 치우고, 넘김이 완료됐으면 대상 쪽으로 스크롤합니다. */
    private void endDrag(boolean complete) {
        if (complete && dragTargetPage >= 0) {
            scrollView.scrollTo(0, dragTargetY);
        }
        dragActive = false;
        dragOffset = 0f;
        dragCurrentView.setVisibility(View.GONE);
        dragNeighborView.setVisibility(View.GONE);
        dragCurrentView.setImageBitmap(null);
        dragNeighborView.setImageBitmap(null);
        if (dragCurrentBitmap != null) {
            dragCurrentBitmap.recycle();
            dragCurrentBitmap = null;
        }
        if (dragNeighborBitmap != null) {
            dragNeighborBitmap.recycle();
            dragNeighborBitmap = null;
        }
        updatePageLabel();
    }

    /** 지금 보고 있는 쪽(0부터). 쪽수 표시와 같은 기준입니다. */
    private int currentPage() {
        int y = scrollView.getScrollY() + scrollView.getHeight() / 3;
        return docView.layout.pageOf(y);
    }

    /** 쪽 위쪽이 화면 맨 위에 오도록 하는 스크롤 y. */
    private int pageScrollY(int page) {
        Layout.Page target = docView.layout.pages.get(page);
        int y = (int) (dp(10) + target.top) - dp(6);
        int max = Math.max(0, docView.getHeight() - scrollView.getHeight());
        return Math.max(0, Math.min(max, y));
    }

    /**
     * direction 이 1 이면 다음 쪽, -1 이면 이전 쪽으로 넘깁니다(가장자리 탭·빠른 튕김용).
     * 두 쪽 보기에서는 한 번에 두 쪽씩 움직입니다.
     */
    private void turnPage(int direction) {
        int target = dragTargetFor(direction);
        if (target < 0) {
            return;
        }
        final int y = pageScrollY(target);
        // 새 쪽이 옆에서 밀려 들어오는 느낌으로 살짝 옆에서 시작해 제자리로 옵니다.
        docView.animate().cancel();
        scrollView.scrollTo(0, y);
        docView.setTranslationX(direction * dp(56));
        docView.setAlpha(0.55f);
        docView.animate().translationX(0f).alpha(1f).setDuration(220).start();
        updatePageLabel();
    }

    private void updatePageLabel() {
        if (doc == null || docView == null || docView.layout == null) {
            pageView.setText("");
            return;
        }
        int pages = docView.layout.pages.size();
        if (pages == 0) {
            pageView.setText("");
            return;
        }
        int y = scrollView.getScrollY() + scrollView.getHeight() / 3;
        int page = docView.layout.pageOf(y);
        if (columns >= 2 && page + 1 < pages) {
            pageView.setText((page + 1) + "·" + (page + 2) + " / " + pages + " 쪽");
        } else {
            pageView.setText((page + 1) + " / " + pages + " 쪽");
        }
    }

    // ── 검색

    private void openSearch() {
        if (editMode) {
            setEditMode(false);
        }
        searchBar.setVisibility(View.VISIBLE);
        searchInput.requestFocus();
        InputShow();
    }

    private void InputShow() {
        searchInput.post(new Runnable() {
            @Override
            public void run() {
                InputMethodManager manager =
                        (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
                if (manager != null) {
                    manager.showSoftInput(searchInput, InputMethodManager.SHOW_IMPLICIT);
                }
            }
        });
    }

    private void closeSearch() {
        searchBar.setVisibility(View.GONE);
        searchInput.setText("");
        hits.clear();
        docView.hits.clear();
        docView.currentHit = -1;
        hitIndex = -1;
        docView.invalidate();
        InputMethodManager manager =
                (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
        if (manager != null) {
            manager.hideSoftInputFromWindow(searchInput.getWindowToken(), 0);
        }
    }

    private void runSearch(String query) {
        rebuild(query);
        if (hits.isEmpty()) {
            hitLabel.setText(query.trim().isEmpty() ? "" : "없음");
            return;
        }
        jumpTo(0);
    }

    private void rebuild(String query) {
        hits.clear();
        if (doc != null) {
            hits.addAll(Search.find(doc, query));
        }
        docView.hits.clear();
        docView.hits.addAll(hits);
        docView.currentHit = -1;
        docView.invalidate();
    }

    private void rebuildHits() {
        if (searchInput != null && searchBar.getVisibility() == View.VISIBLE) {
            String query = searchInput.getText().toString();
            rebuild(query);
            hitIndex = -1;
            if (!hits.isEmpty()) {
                jumpTo(0);
            }
        }
    }

    private void step(int delta) {
        if (hits.isEmpty()) {
            return;
        }
        int next = hitIndex + delta;
        if (next < 0) {
            next = hits.size() - 1;
        }
        if (next >= hits.size()) {
            next = 0;
        }
        jumpTo(next);
    }

    private void jumpTo(int index) {
        if (index < 0 || index >= hits.size()) {
            return;
        }
        hitIndex = index;
        docView.currentHit = index;
        docView.invalidate();
        hitLabel.setText((index + 1) + "/" + hits.size());
        Hit hit = hits.get(index);
        float y = docView.yOf(hit.path, hit.start);
        if (y >= 0) {
            final int target = Math.max(0, (int) (y - scrollView.getHeight() * 0.32f));
            scrollView.post(new Runnable() {
                @Override
                public void run() {
                    scrollView.smoothScrollTo(0, target);
                }
            });
        }
    }

    // ── 복사 · PDF · HWPX 저장

    private void copyAll() {
        if (doc == null) {
            return;
        }
        String text = doc.plainText();
        if (text.trim().isEmpty()) {
            Toast.makeText(this, "복사할 글이 없어요.", Toast.LENGTH_SHORT).show();
            return;
        }
        ClipboardManager manager = (ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE);
        if (manager != null) {
            manager.setPrimaryClip(ClipData.newPlainText("HWP 문서", text));
            Toast.makeText(this, "문서 전체 글을 복사했어요.", Toast.LENGTH_SHORT).show();
        }
    }

    private void exportPdf() {
        if (doc == null) {
            return;
        }
        Intent intent = new Intent(Intent.ACTION_CREATE_DOCUMENT);
        intent.addCategory(Intent.CATEGORY_OPENABLE);
        intent.setType("application/pdf");
        intent.putExtra(Intent.EXTRA_TITLE, pendingPdfName + ".pdf");
        try {
            startActivityForResult(intent, REQUEST_PDF);
        } catch (RuntimeException error) {
            Toast.makeText(this, "저장할 곳을 열지 못했어요.", Toast.LENGTH_SHORT).show();
        }
    }

    private void saveHwpx() {
        if (doc == null) {
            return;
        }
        Intent intent = new Intent(Intent.ACTION_CREATE_DOCUMENT);
        intent.addCategory(Intent.CATEGORY_OPENABLE);
        intent.setType("application/octet-stream");
        intent.putExtra(Intent.EXTRA_TITLE, stripExtension(doc.fileName) + ".hwpx");
        try {
            startActivityForResult(intent, REQUEST_SAVE);
        } catch (RuntimeException error) {
            Toast.makeText(this, "저장할 곳을 열지 못했어요.", Toast.LENGTH_SHORT).show();
        }
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (resultCode != RESULT_OK || data == null || data.getData() == null) {
            return;
        }
        final Uri target = data.getData();
        if (requestCode == REQUEST_IMAGE) {
            insertImageFrom(target);
        } else if (requestCode == REQUEST_PDF) {
            Toast.makeText(this, "PDF 를 만드는 중…", Toast.LENGTH_SHORT).show();
            new Thread(new Runnable() {
                @Override
                public void run() {
                    String message;
                    try {
                        OutputStream out = getContentResolver().openOutputStream(target);
                        if (out == null) {
                            throw new IllegalStateException("저장할 곳을 열 수 없어요");
                        }
                        PdfExport.Result result;
                        try {
                            result = PdfExport.write(ViewerActivity.this, doc, docView.bitmaps, out);
                        } finally {
                            out.close();
                        }
                        message = result.message;
                    } catch (Exception error) {
                        message = "PDF 저장에 실패했어요: " + error.getMessage();
                    }
                    final String text = message;
                    runOnUiThread(new Runnable() {
                        @Override
                        public void run() {
                            Toast.makeText(ViewerActivity.this, text, Toast.LENGTH_LONG).show();
                            showStatus(text, false);
                        }
                    });
                }
            }, "hwp-pdf").start();
        } else if (requestCode == REQUEST_SAVE) {
            final int handle = doc.handle;
            Toast.makeText(this, "HWPX 를 저장하는 중…", Toast.LENGTH_SHORT).show();
            new Thread(new Runnable() {
                @Override
                public void run() {
                    final byte[] bytes = HwpCore.nativeSave(handle);
                    String message;
                    if (bytes == null || bytes.length == 0) {
                        String reason = HwpCore.nativeSaveError(handle);
                        message = "HWPX 저장에 실패했어요" + (reason == null || reason.isEmpty() ? "." : ": " + reason);
                    } else {
                        try {
                            OutputStream out = getContentResolver().openOutputStream(target);
                            if (out == null) {
                                throw new IllegalStateException("저장할 곳을 열 수 없어요");
                            }
                            try {
                                out.write(bytes);
                            } finally {
                                out.close();
                            }
                            message = "HWPX 로 저장했어요 (" + (bytes.length / 1024) + " KB)";
                        } catch (Exception error) {
                            message = "저장에 실패했어요: " + error.getMessage();
                        }
                    }
                    final String text = message;
                    runOnUiThread(new Runnable() {
                        @Override
                        public void run() {
                            Toast.makeText(ViewerActivity.this, text, Toast.LENGTH_LONG).show();
                            showStatus(text, false);
                        }
                    });
                }
            }, "hwp-save").start();
        }
    }

    @Override
    public void onBackPressed() {
        if (searchBar != null && searchBar.getVisibility() == View.VISIBLE) {
            closeSearch();
            return;
        }
        if (editMode) {
            setEditMode(false);
            return;
        }
        super.onBackPressed();
    }

    @Override
    protected void onDestroy() {
        if (dragAnimator != null) {
            dragAnimator.cancel();
            dragAnimator = null;
        }
        dragAnimating = false;
        if (dragActive) {
            endDrag(false);
        }
        if (swipeVelocity != null) {
            swipeVelocity.recycle();
            swipeVelocity = null;
        }
        if (doc != null && doc.handle != 0) {
            try {
                HwpCore.nativeClose(doc.handle);
            } catch (Throwable ignored) {
                // 라이브러리가 없으면 넘어갑니다.
            }
            doc.handle = 0;
        }
        super.onDestroy();
    }

    private int dp(float value) {
        return Ui.dp(this, value);
    }
}
