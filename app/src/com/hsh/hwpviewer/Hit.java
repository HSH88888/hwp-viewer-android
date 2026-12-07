package com.hsh.hwpviewer;

/** 검색 결과 하나 — 어느 문단의 몇 번째 글자부터 몇 번째까지. */
public final class Hit {
    public final int block;
    public final int start;
    public final int end;

    public Hit(int block, int start, int end) {
        this.block = block;
        this.start = start;
        this.end = end;
    }
}
