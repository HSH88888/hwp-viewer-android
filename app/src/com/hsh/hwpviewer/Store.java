package com.hsh.hwpviewer;

import android.content.Context;
import android.content.SharedPreferences;

import java.util.ArrayList;
import java.util.List;

/**
 * 최근에 연 문서와 읽기 설정(다크 모드·글자 크기)을 기기에 남깁니다.
 *
 * 파일은 복사해 두지 않고 주소(URI)만 기억하고, 열 때 다시 읽습니다.
 */
public final class Store {
    private static final String NAME = "hwpviewer";
    private static final int MAX_RECENT = 8;

    public static final class Recent {
        public String uri = "";
        public String name = "";
        public long openedAt;
    }

    private Store() {
    }

    private static SharedPreferences prefs(Context context) {
        return context.getSharedPreferences(NAME, Context.MODE_PRIVATE);
    }

    public static List<Recent> recents(Context context) {
        List<Recent> out = new ArrayList<>();
        String raw = prefs(context).getString("recent", "");
        if (raw == null || raw.isEmpty()) {
            return out;
        }
        String[] rows = raw.split("\n");
        for (String row : rows) {
            String[] parts = row.split("\t", 3);
            if (parts.length < 3) {
                continue;
            }
            Recent recent = new Recent();
            recent.uri = parts[0];
            recent.name = parts[1];
            try {
                recent.openedAt = Long.parseLong(parts[2]);
            } catch (NumberFormatException ignored) {
                recent.openedAt = 0L;
            }
            out.add(recent);
        }
        return out;
    }

    public static void remember(Context context, String uri, String name) {
        List<Recent> items = recents(context);
        removeUri(items, uri);
        Recent recent = new Recent();
        recent.uri = uri;
        recent.name = name;
        recent.openedAt = System.currentTimeMillis();
        items.add(0, recent);
        while (items.size() > MAX_RECENT) {
            items.remove(items.size() - 1);
        }
        save(context, items);
    }

    public static void forget(Context context, String uri) {
        List<Recent> items = recents(context);
        removeUri(items, uri);
        save(context, items);
    }

    private static void removeUri(List<Recent> items, String uri) {
        for (int i = items.size() - 1; i >= 0; i--) {
            if (items.get(i).uri.equals(uri)) {
                items.remove(i);
            }
        }
    }

    private static void save(Context context, List<Recent> items) {
        StringBuilder out = new StringBuilder();
        for (Recent item : items) {
            if (out.length() > 0) {
                out.append('\n');
            }
            out.append(item.uri.replace("\t", " "))
                    .append('\t')
                    .append(item.name.replace("\t", " "))
                    .append('\t')
                    .append(item.openedAt);
        }
        prefs(context).edit().putString("recent", out.toString()).apply();
    }

    public static boolean dark(Context context) {
        return prefs(context).getBoolean("dark", false);
    }

    public static void setDark(Context context, boolean dark) {
        prefs(context).edit().putBoolean("dark", dark).apply();
    }

    /** 보기 방식 — 0 폭 맞춤, 1 높이 맞춤. */
    public static int fitMode(Context context) {
        return prefs(context).getInt("fitMode", 0);
    }

    public static void setFitMode(Context context, int mode) {
        prefs(context).edit().putInt("fitMode", mode).apply();
    }

    /** 한 번에 보여 줄 쪽 수 — 1 또는 2. */
    public static int columns(Context context) {
        return prefs(context).getInt("columns", 1) >= 2 ? 2 : 1;
    }

    public static void setColumns(Context context, int columns) {
        prefs(context).edit().putInt("columns", columns >= 2 ? 2 : 1).apply();
    }

    /** 사용자가 직접 1쪽/2쪽을 골랐는가 — 고르기 전에는 화면 폭을 보고 자동으로 정합니다. */
    public static boolean columnsPicked(Context context) {
        return prefs(context).getBoolean("columnsPicked", false);
    }

    public static void setColumnsPicked(Context context, boolean picked) {
        prefs(context).edit().putBoolean("columnsPicked", picked).apply();
    }

    public static int fontStep(Context context) {
        return prefs(context).getInt("fontStep", 1);
    }

    public static void setFontStep(Context context, int step) {
        prefs(context).edit().putInt("fontStep", step).apply();
    }

    public static String lastName(Context context) {
        List<Recent> items = recents(context);
        return items.isEmpty() ? "" : items.get(0).name;
    }
}
