package com.hsh.hwpviewer;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Color;
import android.graphics.Typeface;
import android.net.Uri;
import android.os.Bundle;
import android.text.Editable;
import android.text.TextWatcher;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowManager;
import android.widget.EditText;
import android.widget.HorizontalScrollView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.List;

/**
 * 문서를 펼쳐 보는 화면 — 검색 · 글자 크기 · 야간 모드 · 복사 · PDF 저장.
 */
public class ViewerActivity extends Activity {
    public static final String EXTRA_URI = "uri";
    public static final String EXTRA_NAME = "name";
    private static final int REQUEST_PDF = 2101;
    private static final float[] FONT_SCALES = {0.85f, 1.0f, 1.24f};
    private static final String[] FONT_LABELS = {"작게", "보통", "크게"};

    private Doc doc;
    private DocView docView;
    private ScrollView scrollView;
    private LinearLayout root;
    private TextView titleView;
    private TextView pageView;
    private TextView statusView;
    private LinearLayout searchBar;
    private EditText searchInput;
    private TextView hitLabel;
    private LinearLayout topBar;
    private TextView darkButton;
    private TextView[] fontButtons = new TextView[3];

    private boolean dark;
    private int fontStep = 1;
    private final List<Hit> hits = new ArrayList<>();
    private int hitIndex = -1;
    private String pendingPdfName = "문서";

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        Ui.init(this);
        dark = Store.dark(this);
        fontStep = Store.fontStep(this);
        if (fontStep < 0 || fontStep >= FONT_SCALES.length) {
            fontStep = 1;
        }
        buildUi();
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

        titleView = Ui.label(this, "HWP 뷰어", 15.5f, dark ? Ui.DARK_INK : Ui.INK);
        titleView.setTypeface(Ui.serifBold);
        titleView.setSingleLine(true);
        titleView.setEllipsize(android.text.TextUtils.TruncateAt.END);
        LinearLayout.LayoutParams titleParams = new LinearLayout.LayoutParams(0, dp(40), 1f);
        titleParams.leftMargin = dp(4);
        topBar.addView(titleView, titleParams);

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
        topBar.addView(darkButton, new LinearLayout.LayoutParams(dp(46), dp(34)));
        root.addView(topBar, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(54)));

        root.addView(buildActionBar(), new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(46)));

        searchBar = buildSearchBar();
        searchBar.setVisibility(View.GONE);
        root.addView(searchBar, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(50)));

        scrollView = new ScrollView(this);
        scrollView.setFillViewport(true);
        scrollView.setBackgroundColor(dark ? Ui.DARK_DESK : Ui.DESK);
        docView = new DocView(this);
        docView.setDark(dark);
        docView.setFontScale(FONT_SCALES[fontStep]);
        scrollView.addView(docView, new ScrollView.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        scrollView.setOnScrollChangeListener(new View.OnScrollChangeListener() {
            @Override
            public void onScrollChange(View view, int x, int y, int oldX, int oldY) {
                updatePageLabel();
            }
        });
        root.addView(scrollView, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));

        LinearLayout bottom = new LinearLayout(this);
        bottom.setOrientation(LinearLayout.HORIZONTAL);
        bottom.setGravity(Gravity.CENTER_VERTICAL);
        bottom.setPadding(dp(14), dp(4), dp(14), dp(8));
        statusView = Ui.label(this, "", 11f, dark ? Ui.DARK_SUB : Ui.SUB);
        bottom.addView(statusView, new LinearLayout.LayoutParams(0, dp(24), 1f));
        pageView = Ui.label(this, "", 11f, dark ? Ui.DARK_SUB : Ui.SUB);
        pageView.setGravity(Gravity.CENTER_VERTICAL | Gravity.RIGHT);
        bottom.addView(pageView, new LinearLayout.LayoutParams(dp(90), dp(24)));
        root.addView(bottom, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(32)));

        setContentView(root);
        applyTheme();
    }

    private LinearLayout buildActionBar() {
        HorizontalScrollView scroll = new HorizontalScrollView(this);
        scroll.setHorizontalScrollBarEnabled(false);
        LinearLayout bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setPadding(dp(10), 0, dp(10), dp(4));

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
            bar.addView(button, params);
        }
        bar.addView(spacer(dp(10)));

        TextView find = pill("검색", 12f);
        find.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View view) {
                openSearch();
            }
        });
        LinearLayout.LayoutParams findParams = new LinearLayout.LayoutParams(dp(74), dp(32));
        findParams.rightMargin = dp(6);
        bar.addView(find, findParams);

        TextView copy = pill("복사", 12f);
        copy.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View view) {
                copyAll();
            }
        });
        LinearLayout.LayoutParams copyParams = new LinearLayout.LayoutParams(dp(58), dp(32));
        copyParams.rightMargin = dp(6);
        bar.addView(copy, copyParams);

        TextView pdf = pill("PDF로 저장", 12f);
        pdf.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View view) {
                exportPdf();
            }
        });
        bar.addView(pdf, new LinearLayout.LayoutParams(dp(88), dp(32)));

        scroll.addView(bar, new HorizontalScrollView.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, dp(46)));
        LinearLayout wrapper = new LinearLayout(this);
        wrapper.setOrientation(LinearLayout.VERTICAL);
        wrapper.addView(scroll);
        return wrapper;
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
        titleView.setTextColor(ink);
        statusView.setTextColor(sub);
        pageView.setTextColor(sub);
        darkButton.setText(dark ? "주간" : "야간");
        darkButton.setTextColor(ink);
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
        if (docView != null) {
            docView.setDark(dark);
        }
    }

    // ── 문서 열기

    private void showStatus(String message, boolean error) {
        statusView.setText(message);
        statusView.setTextColor(error ? 0xFFB4472F : (dark ? Ui.DARK_SUB : Ui.SUB));
        if (error) {
            Toast.makeText(this, message, Toast.LENGTH_LONG).show();
        }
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
        pendingPdfName = stripExtension(name);
        docView.setDoc(doc);
        loadImages(doc);
        Store.remember(this, uri.toString(), name);
        int paras = doc.blocks.size();
        String format = "hwpx".equals(doc.format) ? "HWPX" : "HWP";
        showStatus(format + " · 문단 " + paras + "개 · 그림 " + doc.images.size() + "개", false);
        updatePageLabel();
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
        int y = scrollView.getScrollY() + scrollView.getHeight() / 2;
        int page = docView.layout.pageOf(y);
        pageView.setText((page + 1) + " / " + pages + " 쪽");
    }

    // ── 검색

    private void openSearch() {
        searchBar.setVisibility(View.VISIBLE);
        searchInput.requestFocus();
        InputShow();
    }

    private void InputShow() {
        searchInput.post(new Runnable() {
            @Override
            public void run() {
                android.view.inputmethod.InputMethodManager manager =
                        (android.view.inputmethod.InputMethodManager)
                                getSystemService(Context.INPUT_METHOD_SERVICE);
                if (manager != null) {
                    manager.showSoftInput(searchInput, android.view.inputmethod.InputMethodManager.SHOW_IMPLICIT);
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
        android.view.inputmethod.InputMethodManager manager =
                (android.view.inputmethod.InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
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
        float y = docView.yOf(hit.block, hit.start);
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

    // ── 복사 · PDF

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

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode != REQUEST_PDF || resultCode != RESULT_OK || data == null || data.getData() == null) {
            return;
        }
        final Uri target = data.getData();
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
    }

    @Override
    public void onBackPressed() {
        if (searchBar != null && searchBar.getVisibility() == View.VISIBLE) {
            closeSearch();
            return;
        }
        super.onBackPressed();
    }

    @Override
    protected void onDestroy() {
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

    @Override
    public void onConfigurationChanged(Configuration newConfig) {
        super.onConfigurationChanged(newConfig);
        applyTheme();
    }

    private int dp(float value) {
        return Ui.dp(this, value);
    }
}
