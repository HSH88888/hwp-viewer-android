package com.hsh.hwpviewer;

import android.content.Context;
import android.content.pm.PackageInfo;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.IOException;
import java.net.HttpURLConnection;
import java.net.SocketTimeoutException;
import java.net.URL;
import java.net.UnknownHostException;

/**
 * 업데이트 확인 — 공개 저장소 HSH88888/update-list 의 versions.json 을 받아
 * 이 앱("hwp-viewer") 항목의 version_code·latest_version 과 지금 버전을 견줍니다.
 * mytape-player 의 UpdateRepo 와 같은 방식입니다.
 *
 * 인터넷으로 받기·읽기만 하고, 화면은 부르는 쪽(MainActivity)이 맡습니다.
 * fetch() 는 작업 스레드에서 부르세요 — UI 스레드에서 부르면 안 됩니다.
 */
public final class UpdateCheck {
    /** 공개 업데이트 목록 (앱들이 같이 보는 주소) */
    public static final String VERSIONS =
            "https://raw.githubusercontent.com/HSH88888/update-list/main/versions.json";
    /** versions.json 안에서 이 앱을 부르는 이름 */
    public static final String KEY = "hwp-viewer";

    /** update-list 가 알려 준 이 앱의 최신 판 */
    public static final class Latest {
        public final String version;
        public final int versionCode;
        public final String apkUrl;
        public final String releaseUrl;
        public final String notes;

        Latest(String version, int versionCode, String apkUrl, String releaseUrl, String notes) {
            this.version = version;
            this.versionCode = versionCode;
            this.apkUrl = apkUrl;
            this.releaseUrl = releaseUrl;
            this.notes = notes;
        }
    }

    private UpdateCheck() {
    }

    /** 지금 앱 버전 이름 — PackageManager 에서 읽습니다 (박아 두지 않습니다) */
    public static String versionName(Context context) {
        try {
            PackageInfo info = context.getPackageManager()
                    .getPackageInfo(context.getPackageName(), 0);
            return info.versionName == null ? "" : info.versionName.trim();
        } catch (Exception ignored) {
            return "";
        }
    }

    /** 지금 앱 versionCode */
    public static int versionCode(Context context) {
        try {
            PackageInfo info = context.getPackageManager()
                    .getPackageInfo(context.getPackageName(), 0);
            return info.versionCode;
        } catch (Exception ignored) {
            return 0;
        }
    }

    /** versions.json 을 받아 이 앱 항목을 읽습니다 — 인터넷·형식이 틀리면 예외 */
    public static Latest fetch() throws Exception {
        HttpURLConnection conn = (HttpURLConnection) new URL(VERSIONS).openConnection();
        conn.setConnectTimeout(8000);
        conn.setReadTimeout(12000);
        conn.setInstanceFollowRedirects(true);
        conn.setRequestProperty("Accept", "application/json");
        conn.setRequestProperty("User-Agent", "HwpViewer");
        try {
            int code = conn.getResponseCode();
            if (code < 200 || code > 299) {
                throw new IOException("HTTP " + code);
            }
            java.io.InputStream in = conn.getInputStream();
            java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
            byte[] buf = new byte[8192];
            int n;
            while ((n = in.read(buf)) > 0) {
                out.write(buf, 0, n);
            }
            return parse(new String(out.toByteArray(), "UTF-8"));
        } finally {
            conn.disconnect();
        }
    }

    /** versions.json → 이 앱의 최신 판. apps 배열에서 id 가 같은 항목을 찾습니다. */
    static Latest parse(String text) throws Exception {
        JSONObject root = new JSONObject(text);
        JSONArray apps = root.optJSONArray("apps");
        JSONObject row = null;
        if (apps != null) {
            for (int i = 0; i < apps.length(); i++) {
                JSONObject item = apps.optJSONObject(i);
                if (item != null && KEY.equalsIgnoreCase(item.optString("id", ""))) {
                    row = item;
                    break;
                }
            }
        }
        if (row == null) {
            row = root.optJSONObject(KEY);
        }
        if (row == null) {
            throw new IllegalStateException("업데이트 목록에 " + KEY + " 항목이 없어요");
        }
        String version = row.optString("latest_version", row.optString("version", "")).trim();
        if (version.startsWith("v") || version.startsWith("V")) {
            version = version.substring(1);
        }
        if (version.isEmpty()) {
            throw new IllegalStateException("업데이트 목록의 버전이 비어 있어요");
        }
        return new Latest(
                version,
                row.optInt("version_code", 0),
                row.optString("apk_url", ""),
                row.optString("release_url", ""),
                row.optString("notes", "").replace("\\n", " ").trim());
    }

    /** 최신 판이 지금보다 새것인가 — versionCode 를 먼저 보고, 없으면 버전 이름을 견줍니다 */
    public static boolean isNewer(Latest latest, int currentCode, String currentName) {
        if (latest.versionCode > 0 && currentCode > 0) {
            return latest.versionCode > currentCode;
        }
        return compare(latest.version, currentName) > 0;
    }

    /** 두 버전을 견준 값 — 왼쪽이 새로우면 +, 같으면 0, 옛것이면 - */
    static int compare(String a, String b) {
        int[] x = parts(a);
        int[] y = parts(b);
        int len = Math.max(x.length, y.length);
        for (int i = 0; i < len; i++) {
            int p = i < x.length ? x[i] : 0;
            int q = i < y.length ? y[i] : 0;
            if (p != q) {
                return p < q ? -1 : 1;
            }
        }
        return 0;
    }

    private static int[] parts(String version) {
        String v = version == null ? "" : version.trim();
        if (v.startsWith("v") || v.startsWith("V")) {
            v = v.substring(1);
        }
        String[] split = v.split("[.\\-_+]");
        int[] out = new int[split.length];
        for (int i = 0; i < split.length; i++) {
            String digits = "";
            for (int j = 0; j < split[i].length(); j++) {
                char c = split[i].charAt(j);
                if (!Character.isDigit(c)) {
                    break;
                }
                digits += c;
            }
            try {
                out[i] = digits.isEmpty() ? 0 : Integer.parseInt(digits);
            } catch (NumberFormatException ignored) {
                out[i] = 0;
            }
        }
        return out;
    }

    /** 확인하지 못한 까닭을 사용자가 읽을 말로 */
    public static String reason(Throwable error) {
        if (error instanceof UnknownHostException) {
            return "인터넷에 연결되어 있지 않은 것 같아요";
        }
        if (error instanceof SocketTimeoutException) {
            return "서버 응답이 늦어요 (시간 초과)";
        }
        if (error instanceof IOException) {
            String msg = error.getMessage();
            if (msg != null && msg.startsWith("HTTP")) {
                return "업데이트 목록을 받지 못했어요 (" + msg + ")";
            }
            return "인터넷 연결을 확인해 주세요";
        }
        String msg = error.getMessage();
        return msg == null || msg.isEmpty() ? "알 수 없는 이유" : msg;
    }
}
