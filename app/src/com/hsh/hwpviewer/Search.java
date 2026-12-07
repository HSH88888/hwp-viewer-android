package com.hsh.hwpviewer;

import java.util.ArrayList;
import java.util.List;

/**
 * 문서 안에서 말 찾기 — 본문·표 칸·글상자·머리말·꼬리말의 글을 모두 훑습니다.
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
        collect(doc.header, query, hits);
        collect(doc.footer, query, hits);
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
                    hits.add(new Hit(para.path, at, at + query.length()));
                    from = at + Math.max(1, query.length());
                    if (hits.size() >= LIMIT) {
                        return;
                    }
                }
            } else if (block instanceof Doc.Table) {
                for (Doc.Cell cell : ((Doc.Table) block).cells) {
                    collect(cell.blocks, query, hits);
                }
                for (Doc.Cell cell : ((Doc.Table) block).cells) {
                    // 칸 전체 글에서도 찾습니다(문단이 여러 개인 칸).
                    String text = cell.text();
                    int at = text.indexOf(query);
                    if (at >= 0 && !cell.blocks.isEmpty()) {
                        Doc.Block first = cell.blocks.get(0);
                        if (first instanceof Doc.Para) {
                            String firstText = ((Doc.Para) first).text();
                            if (at < firstText.length()) {
                                boolean exists = false;
                                for (Hit hit : hits) {
                                    if (hit.path.equals(((Doc.Para) first).path) && hit.start == at) {
                                        exists = true;
                                        break;
                                    }
                                }
                                if (!exists) {
                                    hits.add(new Hit(((Doc.Para) first).path, at, at + query.length()));
                                }
                            }
                        }
                    }
                }
            } else if (block instanceof Doc.Frame) {
                collect(((Doc.Frame) block).blocks, query, hits);
            }
        }
    }
}
