package com.hsh.hwpviewer;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ContentResolver;
import android.content.DialogInterface;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.text.TextUtils;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.HorizontalScrollView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.List;
import java.util.Locale;

/**
 * 첫 화면 — 문서 고르기와 최근에 연 문서.
 */
public class MainActivity extends Activity {
    private static final int REQUEST_OPEN = 1001;
    private static final String[] MIME_TYPES = {
            "application/x-hwp",
            "application/haansofthwp",
            "application/hwp",
            "application/hwp+zip",
            "application/vnd.hancom.hwp",
            "application/vnd.hancom.hwpx",
            "application/zip",
            "application/octet-stream"
    };

    private LinearLayout recentBox;
    private TextView emptyView;
    private boolean dark;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        Ui.init(this);
        dark = Store.dark(this);
        buildUi();
        if (getIntent() != null && getIntent().getData() != null) {
            openDocument(getIntent().getData(), null);
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        refreshRecents();
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        if (intent != null && intent.getData() != null) {
            openDocument(intent.getData(), null);
        }
    }

    private void buildUi() {
        int desk = dark ? Ui.DARK_DESK : Ui.DESK;
        int ink = dark ? Ui.DARK_INK : Ui.INK;
        int sub = dark ? Ui.DARK_SUB : Ui.SUB;

        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(desk);
        root.setFitsSystemWindows(true);

        LinearLayout header = new LinearLayout(this);
        header.setOrientation(LinearLayout.VERTICAL);
        header.setPadding(dp(22), dp(26), dp(22), dp(10));

        TextView title = Ui.label(this, "HWP 뷰어", 27f, ink);
        title.setTypeface(Ui.serifBold);
        header.addView(title);

        TextView subtitle = Ui.label(this, "한글 문서(.hwp · .hwpx)를 그대로 펼쳐 보고 고칩니다", 13f, sub);
        subtitle.setPadding(0, dp(6), 0, 0);
        header.addView(subtitle);
        root.addView(header);

        LinearLayout openRow = new LinearLayout(this);
        openRow.setOrientation(LinearLayout.HORIZONTAL);
        openRow.setPadding(dp(22), dp(10), dp(22), dp(12));
        TextView open = Ui.label(this, "문서 열기", 15.5f, dark ? 0xFF10221B : 0xFFFFFFFF);
        open.setGravity(Gravity.CENTER);
        open.setTypeface(Ui.serifBold);
        open.setBackground(Ui.box(dark ? Ui.DARK_ACCENT : Ui.ACCENT, 0, 12, this));
        open.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View view) {
                pickDocument();
            }
        });
        LinearLayout.LayoutParams openParams = new LinearLayout.LayoutParams(0, dp(52), 1.35f);
        openParams.rightMargin = dp(8);
        openRow.addView(open, openParams);

        TextView blank = Ui.label(this, "새 문서", 15.5f, ink);
        blank.setGravity(Gravity.CENTER);
        blank.setTypeface(Ui.serifBold);
        blank.setBackground(Ui.box(dark ? Ui.DARK_CARD : Ui.CARD,
                dark ? Ui.DARK_ACCENT : Ui.ACCENT, 12, this));
        blank.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View view) {
                startNewDocument();
            }
        });
        openRow.addView(blank, new LinearLayout.LayoutParams(0, dp(52), 1f));
        root.addView(openRow);

        TextView recentTitle = Ui.label(this, "최근 문서", 13f, sub);
        recentTitle.setPadding(dp(24), dp(6), dp(24), dp(6));
        root.addView(recentTitle);

        ScrollView scroll = new ScrollView(this);
        recentBox = new LinearLayout(this);
        recentBox.setOrientation(LinearLayout.VERTICAL);
        recentBox.setPadding(dp(18), dp(2), dp(18), dp(18));
        scroll.addView(recentBox);
        root.addView(scroll, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));

        emptyView = Ui.label(this, "아직 연 문서가 없어요.\n위의 [문서 열기]로 .hwp 나 .hwpx 를 골라 주세요.", 12.5f, sub);
        emptyView.setGravity(Gravity.CENTER);
        emptyView.setPadding(dp(24), dp(30), dp(24), dp(20));
        recentBox.addView(emptyView);

        TextView footer = Ui.label(this, "읽기 · 편집 · 서식 · HWPX 저장 — 문서 작업은 기기 안에서", 11f, sub);
        footer.setGravity(Gravity.CENTER);
        footer.setPadding(dp(18), dp(6), dp(18), dp(4));
        root.addView(footer);

        // 지금 버전 + [업데이트 확인] — update-list 의 versions.json 과 견줍니다.
        LinearLayout versionRow = new LinearLayout(this);
        versionRow.setOrientation(LinearLayout.HORIZONTAL);
        versionRow.setGravity(Gravity.CENTER);
        versionRow.setPadding(dp(18), dp(2), dp(18), dp(14));
        String now = UpdateCheck.versionName(this);
        TextView versionLabel = Ui.label(this,
                "버전 " + (now.isEmpty() ? "?" : now), 11.5f, sub);
        versionRow.addView(versionLabel);
        final TextView checkButton = Ui.label(this, "업데이트 확인", 12f,
                dark ? Ui.DARK_ACCENT : Ui.ACCENT);
        checkButton.setGravity(Gravity.CENTER);
        checkButton.setTypeface(Ui.serifBold);
        checkButton.setBackground(Ui.box(dark ? Ui.DARK_CARD : Ui.CARD,
                dark ? Ui.DARK_ACCENT : Ui.ACCENT, 10, this));
        checkButton.setPadding(dp(14), dp(6), dp(14), dp(6));
        checkButton.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View view) {
                checkUpdate(checkButton);
            }
        });
        LinearLayout.LayoutParams checkParams = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        checkParams.leftMargin = dp(10);
        versionRow.addView(checkButton, checkParams);
        root.addView(versionRow);

        setContentView(root);
    }

    private void refreshRecents() {
        if (recentBox == null) {
            return;
        }
        int ink = dark ? Ui.DARK_INK : Ui.INK;
        int sub = dark ? Ui.DARK_SUB : Ui.SUB;
        List<Store.Recent> items = Store.recents(this);
        recentBox.removeAllViews();
        if (items.isEmpty()) {
            recentBox.addView(emptyView);
            return;
        }
        SimpleDateFormat format = new SimpleDateFormat("M월 d일 HH:mm", Locale.KOREA);
        for (final Store.Recent recent : items) {
            LinearLayout card = new LinearLayout(this);
            card.setOrientation(LinearLayout.HORIZONTAL);
            card.setGravity(Gravity.CENTER_VERTICAL);
            card.setBackground(Ui.box(dark ? Ui.DARK_CARD : Ui.CARD,
                    dark ? Ui.DARK_LINE : Ui.LINE, 12, this));
            card.setPadding(dp(14), dp(10), dp(10), dp(10));

            LinearLayout texts = new LinearLayout(this);
            texts.setOrientation(LinearLayout.VERTICAL);
            TextView name = Ui.label(this, recent.name, 14f, ink);
            name.setSingleLine(true);
            name.setEllipsize(TextUtils.TruncateAt.MIDDLE);
            texts.addView(name);
            String when = recent.openedAt > 0 ? format.format(new Date(recent.openedAt)) : "";
            TextView meta = Ui.label(this, when, 11f, sub);
            texts.addView(meta);
            card.addView(texts, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

            TextView remove = Ui.label(this, "×", 17f, sub);
            remove.setGravity(Gravity.CENTER);
            remove.setOnClickListener(new View.OnClickListener() {
                @Override
                public void onClick(View view) {
                    confirmForget(recent);
                }
            });
            card.addView(remove, new LinearLayout.LayoutParams(dp(36), dp(36)));

            card.setOnClickListener(new View.OnClickListener() {
                @Override
                public void onClick(View view) {
                    openDocument(Uri.parse(recent.uri), recent.name);
                }
            });

            LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            params.bottomMargin = dp(8);
            recentBox.addView(card, params);
        }
    }

    private void confirmForget(final Store.Recent recent) {
        AlertDialog.Builder builder = new AlertDialog.Builder(this);
        builder.setTitle("최근 문서에서 지울까요?");
        builder.setMessage(recent.name + "\n\n파일 자체는 지우지 않고 목록에서만 뺍니다.");
        builder.setPositiveButton("지우기", new DialogInterface.OnClickListener() {
            @Override
            public void onClick(DialogInterface dialog, int which) {
                Store.forget(MainActivity.this, recent.uri);
                refreshRecents();
            }
        });
        builder.setNegativeButton("그대로", null);
        builder.show();
    }

    private void pickDocument() {
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        intent.addCategory(Intent.CATEGORY_OPENABLE);
        intent.setType("*/*");
        intent.putExtra(Intent.EXTRA_MIME_TYPES, MIME_TYPES);
        intent.addFlags(Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
        try {
            startActivityForResult(intent, REQUEST_OPEN);
        } catch (RuntimeException error) {
            TextView message = new TextView(this);
            message.setText("파일 선택기를 열지 못했어요.");
            new AlertDialog.Builder(this).setMessage("파일 선택기를 열지 못했어요.").setPositiveButton("확인", null).show();
            message.setPadding(dp(20), dp(20), dp(20), dp(20));
        }
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode != REQUEST_OPEN || resultCode != RESULT_OK || data == null || data.getData() == null) {
            return;
        }
        Uri uri = data.getData();
        // 앱을 다시 열어도 같은 파일을 읽을 수 있도록 권한을 붙잡아 둡니다.
        try {
            int flags = data.getFlags()
                    & (Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
            if (flags == 0) {
                flags = Intent.FLAG_GRANT_READ_URI_PERMISSION;
            }
            ContentResolver resolver = getContentResolver();
            resolver.takePersistableUriPermission(uri, flags);
        } catch (RuntimeException ignored) {
            // 붙잡을 수 없는 주소(예: 임시 파일)는 그냥 넘어갑니다.
        }
        openDocument(uri, null);
    }

    private void startNewDocument() {
        Intent intent = new Intent(this, ViewerActivity.class);
        intent.putExtra(ViewerActivity.EXTRA_NEW, true);
        try {
            startActivity(intent);
        } catch (RuntimeException error) {
            new AlertDialog.Builder(this)
                    .setMessage("새 문서를 열지 못했어요: " + error.getMessage())
                    .setPositiveButton("확인", null)
                    .show();
        }
    }

    private void openDocument(Uri uri, String name) {
        Intent intent = new Intent(this, ViewerActivity.class);
        intent.setData(uri);
        if (name != null) {
            intent.putExtra(ViewerActivity.EXTRA_NAME, name);
        }
        try {
            startActivity(intent);
        } catch (RuntimeException error) {
            new AlertDialog.Builder(this)
                    .setMessage("문서 화면을 열지 못했어요: " + error.getMessage())
                    .setPositiveButton("확인", null)
                    .show();
        }
    }

    /** [업데이트 확인] — 뒤 스레드에서 versions.json 을 받아 지금 버전과 견줍니다. */
    private void checkUpdate(final TextView button) {
        button.setEnabled(false);
        button.setText("확인 중…");
        new Thread(new Runnable() {
            @Override
            public void run() {
                UpdateCheck.Latest latest = null;
                Throwable failure = null;
                try {
                    latest = UpdateCheck.fetch();
                } catch (Throwable error) {
                    failure = error;
                }
                final UpdateCheck.Latest result = latest;
                final Throwable failed = failure;
                runOnUiThread(new Runnable() {
                    @Override
                    public void run() {
                        button.setEnabled(true);
                        button.setText("업데이트 확인");
                        if (isFinishing() || isDestroyed()) {
                            return;
                        }
                        if (failed != null) {
                            new AlertDialog.Builder(MainActivity.this)
                                    .setTitle("업데이트 확인")
                                    .setMessage("확인하지 못했어요.\n" + UpdateCheck.reason(failed))
                                    .setPositiveButton("확인", null)
                                    .show();
                            return;
                        }
                        String now = UpdateCheck.versionName(MainActivity.this);
                        int nowCode = UpdateCheck.versionCode(MainActivity.this);
                        if (UpdateCheck.isNewer(result, nowCode, now)) {
                            StringBuilder message = new StringBuilder();
                            message.append("새 버전 ").append(result.version)
                                    .append(" 이 나왔어요. (지금 ").append(now).append(")");
                            if (!result.notes.isEmpty()) {
                                message.append("\n\n").append(result.notes);
                            }
                            AlertDialog.Builder builder = new AlertDialog.Builder(MainActivity.this)
                                    .setTitle("업데이트 확인")
                                    .setMessage(message.toString())
                                    .setNegativeButton("닫기", null);
                            final String url = !result.apkUrl.isEmpty()
                                    ? result.apkUrl : result.releaseUrl;
                            if (!url.isEmpty()) {
                                builder.setPositiveButton("다운로드",
                                        new DialogInterface.OnClickListener() {
                                            @Override
                                            public void onClick(DialogInterface dialog, int which) {
                                                try {
                                                    startActivity(new Intent(
                                                            Intent.ACTION_VIEW, Uri.parse(url)));
                                                } catch (RuntimeException ignored) {
                                                    // 열 앱이 없으면 그냥 둡니다.
                                                }
                                            }
                                        });
                            }
                            builder.show();
                        } else {
                            new AlertDialog.Builder(MainActivity.this)
                                    .setTitle("업데이트 확인")
                                    .setMessage("최신 버전입니다. (버전 " + now + ")")
                                    .setPositiveButton("확인", null)
                                    .show();
                        }
                    }
                });
            }
        }).start();
    }

    private int dp(float value) {
        return Ui.dp(this, value);
    }
}
