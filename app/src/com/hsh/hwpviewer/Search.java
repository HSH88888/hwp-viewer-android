package com.hsh.hwpviewer;

import java.util.ArrayList;
import java.util.List;

/**
 * 문서 안에서 말 찾기 — 본문 문단과 표 칸 안의 글 모두 훑습니다.
 */
public final class Search {
    private static final int LIMIT = 2000;

    private Search() {
    }

    public static List<Hit> find(Doc doc, String query) {
        List<Hit> hits = new ArrayList<>();
        if (doc == null || query == null || query.trim().isEmpty()) {
            return hits;
        }
        collect(doc.blocks, query, hits);
        return hits;
    }

    private static void collect(List<Doc.Block> blocks, String query, List<Hit> hits) {
        for (Doc.Block block : blocks) {
            if (hits.size() >= LIMIT) {
                return;
            }
            if (block instanceof Doc.Para) {
                Doc.Para para = (Doc.Para) block;
                String text = para.text();
                int from = 0;
                while (true) {
                    int at = text.indexOf(query, from);
                    if (at < 0) {
                        break;
                    }
                    hits.add(new Hit(para.index, at, at + query.length()));
                    from = at + Math.max(1, query.length());
                    if (hits.size() >= LIMIT) {
                        return;
                    }
                }
            } else if (block instanceof Doc.Table) {
                for (Doc.Cell cell : ((Doc.Table) block).cells) {
                    collect(cell.blocks, query, hits);
                }
            }
        }
    }
}
