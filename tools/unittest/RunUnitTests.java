import java.util.ArrayList;
import java.util.List;
import java.util.Map;

import com.hsh.hwpviewer.Doc;
import com.hsh.hwpviewer.Json;
import com.hsh.hwpviewer.Layout;
import com.hsh.hwpviewer.Hit;
import com.hsh.hwpviewer.Search;

/**
 * 순수 Java 계산 시험 — JSON 읽기, 문서 구조, 지면 배치, 말 찾기.
 *
 * 안드로이드에 기대지 않는 부분이라 PC JVM 에서 그대로 돌립니다.
 */
public class RunUnitTests {
    static int failures = 0;

    static void check(String label, boolean ok, String detail) {
        System.out.println((ok ? "PASS " : "FAIL ") + label + (detail == null || detail.isEmpty() ? "" : " :: " + detail));
        if (!ok) {
            failures++;
        }
    }

    /** 글자 하나 폭을 size 의 절반으로 보는 재기 도구(시험용). */
    static final class FakeMetrics implements Layout.Metrics {
        @Override
        public float width(String text, float size, boolean bold) {
            return text == null ? 0f : text.length() * size * 0.5f;
        }
    }

    public static void main(String[] args) {
        jsonTests();
        docTests();
        layoutTests();
        searchTests();
        System.out.println(failures == 0 ? "모두 통과" : ("실패 " + failures + "건"));
        if (failures > 0) {
            System.exit(1);
        }
    }

    static void jsonTests() {
        Map<String, Object> root = Json.object("{\"a\": 1, \"b\": [true, null, \"x\\ny\"], \"c\": {\"d\": 2.5}}");
        check("json number", Json.integer(root, "a", 0) == 1, "");
        List<Object> b = Json.array(root, "b");
        check("json array", b.size() == 3 && Boolean.TRUE.equals(b.get(0)) && b.get(1) == null, "");
        check("json escape", "x\ny".equals(b.get(2)), String.valueOf(b.get(2)));
        @SuppressWarnings("unchecked")
        Map<String, Object> c = (Map<String, Object>) root.get("c");
        check("json nested", c != null && ((Number) c.get("d")).doubleValue() == 2.5, "");
        check("json unicode", "회칙".equals(Json.string(Json.object("{\"t\":\"\\ud68c\\uce59\"}"), "t", "")), "이스케이프");
        boolean threw = false;
        try {
            Json.parse("{");
        } catch (RuntimeException error) {
            threw = true;
        }
        check("json broken throws", threw, "");
    }

    static String sampleJson() {
        return "{\"ok\":true,\"handle\":7,\"format\":\"hwp\",\"version\":\"5.1.0.0\","
                + "\"title\":\"회칙\",\"images\":[{\"id\":\"bin1\",\"kind\":\"rgba\",\"w\":2,\"h\":2,\"bytes\":16}],"
                + "\"blocks\":["
                + "{\"type\":\"p\",\"align\":\"center\",\"runs\":[{\"t\":\"회칙\",\"size\":26.0,\"bold\":true}]},"
                + "{\"type\":\"table\",\"rows\":2,\"cols\":2,\"cells\":["
                + "{\"r\":0,\"c\":0,\"rs\":1,\"cs\":2,\"w\":1000,\"blocks\":[{\"type\":\"p\",\"align\":\"left\",\"runs\":[{\"t\":\"제목\",\"size\":11.0,\"bold\":false}]}]},"
                + "{\"r\":1,\"c\":0,\"rs\":1,\"cs\":1,\"w\":500,\"blocks\":[{\"type\":\"p\",\"align\":\"left\",\"runs\":[{\"t\":\"가\",\"size\":11.0,\"bold\":false}]}]},"
                + "{\"r\":1,\"c\":1,\"rs\":1,\"cs\":1,\"w\":500,\"blocks\":[{\"type\":\"p\",\"align\":\"left\",\"runs\":[{\"t\":\"나\",\"size\":11.0,\"bold\":false}]}]}"
                + "]},"
                + "{\"type\":\"image\",\"index\":0,\"w\":7200,\"h\":7200}"
                + "]}";
    }

    static void docTests() {
        Doc doc = Doc.parse(sampleJson());
        check("doc handle", doc.handle == 7, String.valueOf(doc.handle));
        check("doc title", "회칙".equals(doc.title), doc.title);
        check("doc blocks", doc.blocks.size() == 3, String.valueOf(doc.blocks.size()));
        Doc.Para para = (Doc.Para) doc.blocks.get(0);
        check("doc align", "center".equals(para.align), para.align);
        check("doc run", para.runs.size() == 1 && para.runs.get(0).bold && para.runs.get(0).size == 26f, "");
        Doc.Table table = (Doc.Table) doc.blocks.get(1);
        check("doc table size", table.rows == 2 && table.cols == 2, table.rows + "x" + table.cols);
        check("doc table cells", table.cells.size() == 3, String.valueOf(table.cells.size()));
        Doc.Cell merged = table.cells.get(0);
        check("doc merge", merged.colSpan == 2 && merged.rowSpan == 1, "");
        check("doc cell text", "제목".equals(merged.text()), merged.text());
        check("doc image", doc.blocks.get(2) instanceof Doc.Picture, "");
        check("doc plain text", doc.plainText().contains("회칙") && doc.plainText().contains("나"), "");
        // 문단 번호는 문서 전체에서 겹치지 않아야 합니다.
        java.util.Set<Integer> indexes = new java.util.HashSet<>();
        boolean unique = true;
        for (Doc.Block block : doc.blocks) {
            if (block instanceof Doc.Para) {
                unique &= indexes.add(block.index);
            }
        }
        for (Doc.Cell cell : table.cells) {
            for (Doc.Block block : cell.blocks) {
                if (block instanceof Doc.Para) {
                    unique &= indexes.add(block.index);
                }
            }
        }
        check("doc unique indexes", unique, String.valueOf(indexes.size()));
    }

    static void layoutTests() {
        Doc doc = Doc.parse(sampleJson());
        Layout layout = new Layout(doc, new FakeMetrics());
        layout.pageWidth = 200f;
        layout.pageHeight = 260f;
        layout.padding = 10f;
        layout.unitPerPt = 1f;
        layout.fontScale = 1f;
        layout.build();
        check("layout pages", layout.pages.size() >= 1, String.valueOf(layout.pages.size()));
        check("layout width", Math.abs(layout.contentWidth() - 180f) < 0.01f, String.valueOf(layout.contentWidth()));

        // 표는 칸 순서대로, 병합 칸은 두 칸 폭을 차지
        Layout.TableBox tableBox = null;
        for (Layout.Page page : layout.pages) {
            for (Layout.Box box : page.boxes) {
                if (box instanceof Layout.TableBox) {
                    tableBox = (Layout.TableBox) box;
                }
            }
        }
        check("layout table", tableBox != null, "표 상자를 찾음");
        if (tableBox != null) {
            check("layout table width", Math.abs(tableBox.width - 180f) < 0.01f, String.valueOf(tableBox.width));
            check("layout cells", tableBox.cells.size() == 3, String.valueOf(tableBox.cells.size()));
            check("layout merged width", Math.abs(tableBox.cells.get(0).width - 180f) < 1f,
                    String.valueOf(tableBox.cells.get(0).width));
            check("layout row height", tableBox.cells.get(1).y <= tableBox.cells.get(0).height + 0.5f,
                    tableBox.cells.get(1).y + " vs " + tableBox.cells.get(0).height);
        }

        // 긴 문단은 여러 줄이 되고, 쪽을 넘으면 다음 쪽으로
        Doc longDoc = Doc.parse("{\"ok\":true,\"handle\":1,\"format\":\"hwp\",\"blocks\":["
                + "{\"type\":\"p\",\"align\":\"justify\",\"runs\":[{\"t\":\""
                + repeat("가나다라마바사아자차카타파하", 40)
                + "\",\"size\":10.0,\"bold\":false}]}]}");
        Layout wide = new Layout(longDoc, new FakeMetrics());
        wide.pageWidth = 200f;
        wide.pageHeight = 200f;
        wide.padding = 10f;
        wide.unitPerPt = 1f;
        wide.build();
        int lines = 0;
        for (Layout.Page page : wide.pages) {
            for (Layout.Box box : page.boxes) {
                if (box instanceof Layout.LineBox) {
                    lines++;
                }
            }
        }
        check("layout wraps", lines > 3, lines + "줄");
        check("layout pages grow", wide.pages.size() > 1, wide.pages.size() + "쪽");
        int overflow = 0;
        for (Layout.Page page : wide.pages) {
            for (Layout.Box box : page.boxes) {
                if (box.y + box.height > page.height + 0.5f) {
                    overflow++;
                }
            }
        }
        check("layout fits page", overflow == 0, overflow + "건 넘침");

        // 빈 문단도 한 줄을 차지합니다
        Doc emptyDoc = Doc.parse("{\"ok\":true,\"handle\":1,\"format\":\"hwp\",\"blocks\":["
                + "{\"type\":\"p\",\"align\":\"left\",\"runs\":[]},"
                + "{\"type\":\"p\",\"align\":\"left\",\"runs\":[{\"t\":\"끝\",\"size\":10.0,\"bold\":false}]}]}");
        Layout blank = new Layout(emptyDoc, new FakeMetrics());
        blank.pageWidth = 200f;
        blank.pageHeight = 300f;
        blank.build();
        List<Layout.Line> all = new ArrayList<>();
        for (Layout.Page page : blank.pages) {
            for (Layout.Box box : page.boxes) {
                if (box instanceof Layout.LineBox) {
                    all.add(((Layout.LineBox) box).line);
                }
            }
        }
        check("layout empty paragraph", all.size() == 2, String.valueOf(all.size()));
        check("layout text present", all.size() > 1 && all.get(1).text().contains("끝"), "");

        // 글자 크기를 키우면 줄 수가 늘어납니다
        Layout bigger = new Layout(longDoc, new FakeMetrics());
        bigger.pageWidth = 200f;
        bigger.pageHeight = 200f;
        bigger.padding = 10f;
        bigger.unitPerPt = 1f;
        bigger.fontScale = 1.25f;
        bigger.build();
        int biggerLines = 0;
        for (Layout.Page page : bigger.pages) {
            for (Layout.Box box : page.boxes) {
                if (box instanceof Layout.LineBox) {
                    biggerLines++;
                }
            }
        }
        check("layout font scale", biggerLines > lines, biggerLines + " > " + lines);
    }

    static void searchTests() {
        Doc doc = Doc.parse(sampleJson());
        List<Hit> hits = Search.find(doc, "나");
        check("search hit", hits.size() == 1, String.valueOf(hits.size()));
        check("search offset", hits.get(0).start == 0 && hits.get(0).end == 1, hits.get(0).start + ".." + hits.get(0).end);
        check("search none", Search.find(doc, "없는말").isEmpty(), "");
        check("search empty", Search.find(doc, " ").isEmpty(), "");
        List<Hit> many = Search.find(doc, "회");
        check("search many", many.size() == 1, String.valueOf(many.size()));

        // 찾은 자리로 이동할 y 를 알 수 있어야 합니다
        Layout layout = new Layout(doc, new FakeMetrics());
        layout.pageWidth = 200f;
        layout.pageHeight = 260f;
        layout.padding = 10f;
        layout.build();
        float y = layout.yFor(many.get(0).block, many.get(0).start);
        check("search jump y", y >= 0, String.valueOf(y));
        int page = layout.pageOf(Math.max(0, y));
        check("search jump page", page == 0, String.valueOf(page));
    }

    static String repeat(String text, int count) {
        StringBuilder out = new StringBuilder();
        for (int i = 0; i < count; i++) {
            out.append(text);
        }
        return out.toString();
    }
}
