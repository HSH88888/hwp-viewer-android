package com.hsh.hwpviewer;

/** 검색 결과 하나 — 어느 문단(길)의 몇 번째 글자부터 몇 번째까지. */
public final class Hit {
    public final String path;
    public final int start;
    public final int end;

    public Hit(String path, int start, int end) {
        this.path = path;
        this.start = start;
        this.end = end;
    }
}
