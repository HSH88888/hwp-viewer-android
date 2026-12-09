import java.util.ArrayList;
import java.util.List;
import java.util.Map;

import com.hsh.hwpviewer.Doc;
import com.hsh.hwpviewer.Json;
import com.hsh.hwpviewer.Layout;
import com.hsh.hwpviewer.Hit;
import com.hsh.hwpviewer.Search;

/**
 * 순수 Java 계산 시험 — JSON 읽기, 문서 구조·서식, 지면 배치, 탭 위치, 말 찾기.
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
        public float width(String text, float size, boolean bold, boolean italic, boolean sans) {
            return text == null ? 0f : text.length() * size * 0.5f;
        }
    }

    public static void main(String[] args) {
        jsonTests();
        docTests();
        layoutTests();
        justifyTests();
        styleTests();
        pageSizeTests();
        spreadTests();
        paragraphMarginTests();
        hitTests();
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
        return "{\"ok\":true,\"handle\":7,\"undo\":2,\"format\":\"hwp\",\"version\":\"5.1.0.0\","
                + "\"title\":\"회칙\","
                + "\"page\":{\"w\":59528,\"h\":84188,\"left\":4960,\"right\":4960,\"top\":5952,\"bottom\":2267,\"header\":5952,\"footer\":2267,\"gutter\":0,\"landscape\":false},"
                + "\"pageNumber\":true,"
                + "\"images\":[{\"id\":\"bin1\",\"kind\":\"rgba\",\"w\":2,\"h\":2,\"bytes\":16}],"
                + "\"header\":[{\"type\":\"p\",\"path\":\"b0\",\"align\":\"center\",\"ls\":160,\"size\":9,"
                + "\"runs\":[{\"t\":\"머리말\",\"size\":9,\"bold\":false,\"color\":\"#000000\",\"pg\":false}]}],"
                + "\"footer\":[{\"type\":\"p\",\"path\":\"b0\",\"align\":\"center\",\"ls\":160,\"size\":9,"
                + "\"runs\":[{\"t\":\"\",\"size\":9,\"bold\":false,\"color\":\"#000000\",\"pg\":true}]}],"
                + "\"blocks\":["
                + "{\"type\":\"p\",\"path\":\"b0\",\"align\":\"center\",\"ls\":170,\"size\":26,"
                + "\"runs\":[{\"t\":\"회칙\",\"size\":26,\"bold\":true,\"italic\":false,\"under\":false,\"strike\":false,\"color\":\"#c0392b\",\"sans\":true,\"pg\":false}]},"
                + "{\"type\":\"table\",\"path\":\"b1\",\"rows\":2,\"cols\":2,\"spacing\":0,\"colw\":[1000,1000],\"cells\":["
                + "{\"path\":\"b1:c0,0\",\"r\":0,\"c\":0,\"rs\":1,\"cs\":2,\"w\":2000,\"h\":400,"
                + "\"style\":{\"fill\":\"#eeeeee\",\"valign\":\"center\",\"pad\":[200,200,100,100],"
                + "\"borders\":[{\"k\":1,\"w\":0.12,\"c\":\"#000000\"},{\"k\":1,\"w\":0.12,\"c\":\"#000000\"},{\"k\":1,\"w\":0.12,\"c\":\"#000000\"},{\"k\":0,\"w\":0.12,\"c\":\"#000000\"}]},"
                + "\"blocks\":[{\"type\":\"p\",\"path\":\"b1:c0,0:b0\",\"align\":\"left\",\"ls\":160,\"size\":11,"
                + "\"runs\":[{\"t\":\"제목\",\"size\":11,\"bold\":false,\"italic\":false,\"under\":true,\"strike\":false,\"color\":\"#000000\",\"sans\":false,\"pg\":false}]}]},"
                + "{\"path\":\"b1:c1,0\",\"r\":1,\"c\":0,\"rs\":1,\"cs\":1,\"w\":1000,\"blocks\":[{\"type\":\"p\",\"path\":\"b1:c1,0:b0\",\"align\":\"left\",\"ls\":160,\"size\":11,\"runs\":[{\"t\":\"가\",\"size\":11,\"bold\":false,\"color\":\"#000000\",\"pg\":false}]}]},"
                + "{\"path\":\"b1:c1,1\",\"r\":1,\"c\":1,\"rs\":1,\"cs\":1,\"w\":1000,\"blocks\":[{\"type\":\"p\",\"path\":\"b1:c1,1:b0\",\"align\":\"left\",\"ls\":160,\"size\":11,\"runs\":[{\"t\":\"나\",\"size\":11,\"bold\":false,\"color\":\"#000000\",\"pg\":false}]}]}"
                + "]},"
                + "{\"type\":\"image\",\"path\":\"b2\",\"index\":0,\"w\":7200,\"h\":7200}"
                + "]}";
    }

    static void docTests() {
        Doc doc = Doc.parse(sampleJson());
        check("doc handle", doc.handle == 7, String.valueOf(doc.handle));
        check("doc undo", doc.undo == 2, String.valueOf(doc.undo));
        check("doc title", "회칙".equals(doc.title), doc.title);
        check("doc blocks", doc.blocks.size() == 3, String.valueOf(doc.blocks.size()));
        Doc.Para para = (Doc.Para) doc.blocks.get(0);
        check("doc align", "center".equals(para.align), para.align);
        check("doc line spacing", Math.abs(para.lineSpacing - 170f) < 0.01f, String.valueOf(para.lineSpacing));
        Doc.Run run = para.runs.get(0);
        check("doc run style", run.style.bold && run.style.size == 26f, "");
        check("doc run color", (run.style.color & 0xFFFFFF) == 0xC0392B, Integer.toHexString(run.style.color));
        check("doc run font family", run.style.sans, "고딕");
        check("doc page", doc.page.w == 59528 && doc.page.left == 4960, doc.page.w + "/" + doc.page.left);
        check("doc page number", doc.pageNumber, "");
        check("doc header", doc.header.size() == 1, String.valueOf(doc.header.size()));
        check("doc footer", doc.footer.size() == 1, String.valueOf(doc.footer.size()));

        Doc.Table table = (Doc.Table) doc.blocks.get(1);
        check("doc table size", table.rows == 2 && table.cols == 2, table.rows + "x" + table.cols);
        check("doc table cells", table.cells.size() == 3, String.valueOf(table.cells.size()));
        check("doc col widths", table.colWidths.size() == 2 && table.colWidths.get(0) == 1000, "" + table.colWidths);
        Doc.Cell merged = table.cells.get(0);
        check("doc merge", merged.colSpan == 2 && merged.rowSpan == 1, "");
        check("doc cell text", "제목".equals(merged.text()), merged.text());
        check("doc cell fill", merged.style.fill != null && (merged.style.fill & 0xFFFFFF) == 0xEEEEEE, "");
        check("doc cell valign", "center".equals(merged.style.valign), merged.style.valign);
        check("doc cell padding", Math.abs(merged.style.padding[0] - 200f) < 0.01f, String.valueOf(merged.style.padding[0]));
        check("doc cell border", merged.style.borders[0].shown() && !merged.style.borders[3].shown(), "");
        check("doc cell para path", "b1:c0,0:b0".equals(((Doc.Para) merged.blocks.get(0)).path), "");
        check("doc run underline", ((Doc.Para) merged.blocks.get(0)).runs.get(0).style.underline, "");
        check("doc image", doc.blocks.get(2) instanceof Doc.Picture, "");
        check("doc plain text", doc.plainText().contains("회칙") && doc.plainText().contains("나"), "");
        check("doc cell lookup", table.cell(1, 1) != null && "나".equals(table.cell(1, 1).text()), "");
    }

    static Layout buildLayout(Doc doc, float width, float height) {
        Layout layout = new Layout(doc, new FakeMetrics());
        layout.pageWidth = width;
        layout.pageHeight = height;
        layout.padLeft = 12f;
        layout.padRight = 12f;
        layout.padTop = 16f;
        layout.padBottom = 12f;
        layout.unitPerPt = 1f;
        layout.fontScale = 1f;
        layout.build();
        return layout;
    }

    static void layoutTests() {
        Doc doc = Doc.parse(sampleJson());
        Layout layout = buildLayout(doc, 200f, 260f);
        check("layout pages", layout.pages.size() >= 1, String.valueOf(layout.pages.size()));
        check("layout width", Math.abs(layout.contentWidth() - 176f) < 0.01f, String.valueOf(layout.contentWidth()));
        check("layout header boxes", !layout.headerBoxes.isEmpty(), "");
        check("layout footer boxes", !layout.footerBoxes.isEmpty(), "");
        check("layout header inside page", layout.headerY() >= 0f
                && layout.headerY() + layout.headerHeight <= layout.padTop + 20f,
                layout.headerY() + " + " + layout.headerHeight);
        // 머리말이 앉을 자리를 본문에 비워 두어야 합니다 — 본문 첫 줄이 머리말을 덮지 않게.
        check("layout body below header", layout.bodyTop >= layout.headerHeight
                && layout.headerY() + layout.headerHeight <= layout.bodyTop + 0.5f,
                "bodyTop=" + layout.bodyTop + " headerY=" + layout.headerY() + " h=" + layout.headerHeight);
        boolean aboveBody = false;
        for (Layout.Page page : layout.pages) {
            for (Layout.Box box : page.boxes) {
                aboveBody |= box.y < 0f;
            }
        }
        check("layout no box above body", !aboveBody, "");
        check("layout footer inside page", layout.footerY() + layout.footerHeight <= layout.pageHeight + 1f,
                String.valueOf(layout.footerY() + layout.footerHeight));

        // 표 — 열 폭 비율, 병합 폭, 칸 여백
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
            check("layout table width", Math.abs(tableBox.width - 176f) < 0.01f, String.valueOf(tableBox.width));
            check("layout cells", tableBox.cells.size() == 3, String.valueOf(tableBox.cells.size()));
            Layout.CellBox first = tableBox.cells.get(0);
            check("layout merged width", Math.abs(first.width - 176f) < 1f, String.valueOf(first.width));
            check("layout cell padding", first.padLeft > 0f && first.padTop > 0f,
                    first.padLeft + "/" + first.padTop);
            // 칸 높이에 안쪽 여백이 들어가야 글자가 맨 아랫줄에서 겹치지 않습니다.
            float lineSum = 0f;
            for (Layout.Line line : first.lines) {
                lineSum += line.height;
            }
            check("layout cell fits text", first.height >= lineSum + first.padTop + first.padBottom - 0.5f,
                    first.height + " vs " + (lineSum + first.padTop + first.padBottom));
            check("layout cell para path", "b1:c0,0:b0".equals(first.lines.get(0).path), first.lines.get(0).path);
        }

        // 긴 문단은 여러 줄, 쪽을 넘으면 다음 쪽으로
        Doc longDoc = Doc.parse("{\"ok\":true,\"handle\":1,\"format\":\"hwp\",\"blocks\":["
                + "{\"type\":\"p\",\"path\":\"b0\",\"align\":\"justify\",\"ls\":160,\"runs\":[{\"t\":\""
                + repeat("가나다라마바사아자차카타파하", 40)
                + "\",\"size\":10.0,\"bold\":false}]}]}");
        Layout wide = buildLayout(longDoc, 200f, 200f);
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

        // 빈 문단도 한 줄
        Doc emptyDoc = Doc.parse("{\"ok\":true,\"handle\":1,\"format\":\"hwp\",\"blocks\":["
                + "{\"type\":\"p\",\"path\":\"b0\",\"align\":\"left\",\"ls\":160,\"runs\":[]},"
                + "{\"type\":\"p\",\"path\":\"b1\",\"align\":\"left\",\"ls\":160,\"runs\":[{\"t\":\"끝\",\"size\":10.0,\"bold\":false}]}]}");
        Layout blank = buildLayout(emptyDoc, 200f, 300f);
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

        // `쪽 나누기` 가 걸린 문단은 새 쪽에서 시작합니다(표지 다음 장).
        Doc breakDoc = Doc.parse("{\"ok\":true,\"handle\":1,\"format\":\"hwp\",\"blocks\":["
                + "{\"type\":\"p\",\"path\":\"b0\",\"align\":\"center\",\"ls\":170,\"size\":11,"
                + "\"runs\":[{\"t\":\"표지\",\"size\":11,\"bold\":false}]},"
                + "{\"type\":\"p\",\"path\":\"b1\",\"align\":\"center\",\"ls\":170,\"size\":17,\"pb\":true,"
                + "\"runs\":[{\"t\":\"< 제1장 총 칙 >\",\"size\":17,\"bold\":false}]}]}");
        Layout breakLayout = buildLayout(breakDoc, 200f, 260f);
        check("page break splits pages", breakLayout.pages.size() == 2,
                String.valueOf(breakLayout.pages.size()));
        boolean coverOnly = breakLayout.pages.get(0).boxes.size() == 1;
        check("page break keeps cover alone", coverOnly,
                String.valueOf(breakLayout.pages.get(0).boxes.size()));
        boolean chapterFirst = false;
        if (breakLayout.pages.size() == 2) {
            Layout.Page second = breakLayout.pages.get(1);
            chapterFirst = !second.boxes.isEmpty() && second.boxes.get(0) instanceof Layout.LineBox
                    && "b1".equals(((Layout.LineBox) second.boxes.get(0)).line.path);
        }
        check("page break starts chapter", chapterFirst, "");
        // 첫 문단에 걸린 쪽 나누기는 빈 쪽을 만들지 않습니다.
        Doc firstBreak = Doc.parse("{\"ok\":true,\"blocks\":[{\"type\":\"p\",\"path\":\"b0\",\"pb\":true,"
                + "\"size\":11,\"runs\":[{\"t\":\"첫 문단\",\"size\":11}]}]}");
        check("page break first page kept", buildLayout(firstBreak, 200f, 260f).pages.size() == 1, "");

        // 채우기 없는 칸(fill 없음)은 배경을 칠하지 않습니다 — 종이색 그대로.
        Doc plainDoc = Doc.parse("{\"ok\":true,\"blocks\":[{\"type\":\"table\",\"path\":\"b0\",\"rows\":1,"
                + "\"cols\":1,\"colw\":[1000],\"cells\":[{\"path\":\"b0:c0,0\",\"r\":0,\"c\":0,\"rs\":1,\"cs\":1,"
                + "\"w\":1000,\"style\":{\"fill\":null,\"valign\":\"top\",\"pad\":[0,0,0,0],"
                + "\"borders\":[{\"k\":1,\"w\":0.1,\"c\":\"#000000\"}]},"
                + "\"blocks\":[{\"type\":\"p\",\"path\":\"b0:c0,0:b0\",\"size\":11,\"runs\":[{\"t\":\"회칙\",\"size\":11}]}]}]}]}");
        Layout plainLayout = buildLayout(plainDoc, 200f, 260f);
        Layout.CellBox plainCell = null;
        for (Layout.Page page : plainLayout.pages) {
            for (Layout.Box box : page.boxes) {
                if (box instanceof Layout.TableBox) {
                    plainCell = ((Layout.TableBox) box).cells.get(0);
                }
            }
        }
        check("cell without fill stays empty", plainCell != null && plainCell.cell.style.fill == null, "");

        // 글자 크기를 키우면 줄 수가 늘어납니다
        Layout bigger = buildLayout(longDoc, 200f, 200f);
        bigger.fontScale = 1.3f;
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

        // 줄 간격을 늘리면 쪽 수가 늘어납니다
        Doc tight = Doc.parse(longDocJson(100));
        Doc loose = Doc.parse(longDocJson(220));
        Layout tightLayout = buildLayout(tight, 200f, 200f);
        Layout looseLayout = buildLayout(loose, 200f, 200f);
        float tightSum = 0f;
        float looseSum = 0f;
        for (Layout.Page page : tightLayout.pages) {
            for (Layout.Box box : page.boxes) {
                if (box instanceof Layout.LineBox) {
                    tightSum += box.height;
                }
            }
        }
        for (Layout.Page page : looseLayout.pages) {
            for (Layout.Box box : page.boxes) {
                if (box instanceof Layout.LineBox) {
                    looseSum += box.height;
                }
            }
        }
        check("layout line spacing", looseSum > tightSum * 1.5f, looseSum + " > " + tightSum);
        float tightHeight = 0f;
        float looseHeight = 0f;
        for (Layout.Page page : tightLayout.pages) {
            for (Layout.Box box : page.boxes) {
                if (box instanceof Layout.LineBox) {
                    tightHeight = Math.max(tightHeight, ((Layout.LineBox) box).line.height);
                }
            }
        }
        for (Layout.Page page : looseLayout.pages) {
            for (Layout.Box box : page.boxes) {
                if (box instanceof Layout.LineBox) {
                    looseHeight = Math.max(looseHeight, ((Layout.LineBox) box).line.height);
                }
            }
        }
        check("layout line height ratio", looseHeight > tightHeight * 1.5f,
                looseHeight + " vs " + tightHeight);
    }

    static String longDocJson(int spacing) {
        return "{\"ok\":true,\"handle\":1,\"format\":\"hwp\",\"blocks\":["
                + "{\"type\":\"p\",\"path\":\"b0\",\"align\":\"justify\",\"ls\":" + spacing + ",\"runs\":[{\"t\":\""
                + repeat("가나다라마바사아자차카타파하", 12)
                + "\",\"size\":10.0,\"bold\":false}]}]}";
    }

    /** 양쪽 정렬·줄 간격·글자 크기 — 한글처럼 보이게 고친 규칙. */
    static void justifyTests() {
        String body = "본회는 서산천수만마라톤동호회라 칭하며 영문으로 Seasan Chunsuman Marathon Club 이라 하고 "
                + "마라톤을 통하여 건강한 삶을 추구하며 회원 상호간의 친목과 화합을 도모한다";
        Doc doc = Doc.parse(justifyJson(body, 170, false));
        Layout layout = buildLayout(doc, 200f, 400f);
        Doc.Para para = (Doc.Para) doc.blocks.get(0);
        List<Layout.Line> lines = layout.wrapParagraph(para, layout.contentWidth());
        check("justify wrapped", lines.size() >= 3, String.valueOf(lines.size()));
        boolean filled = true;
        for (int i = 0; i < lines.size() - 1; i++) {
            filled &= Math.abs(lines.get(i).width - layout.contentWidth()) < 1f;
        }
        check("justify fills wrapped lines", filled, lines.isEmpty() ? "" : lines.get(0).width + "");
        check("justify leaves last line", lines.get(lines.size() - 1).width < layout.contentWidth() - 2f,
                String.valueOf(lines.get(lines.size() - 1).width));

        // 한 줄짜리 문단은 늘리지 않습니다.
        Doc shortDoc = Doc.parse(justifyJson("1. 각종 마라톤대회 참가", 170, false));
        Layout shortLayout = buildLayout(shortDoc, 200f, 400f);
        Doc.Para shortPara = (Doc.Para) shortDoc.blocks.get(0);
        List<Layout.Line> shortLines = shortLayout.wrapParagraph(shortPara, shortLayout.contentWidth());
        check("justify single line kept", shortLines.size() == 1
                && shortLines.get(0).width < shortLayout.contentWidth() - 2f,
                String.valueOf(shortLines.get(0).width));

        // 글자 크기는 화면 px 로 — pt(11)가 아니라 11 * unitPerPt.
        Layout tall = new Layout(doc, new FakeMetrics());
        tall.unitPerPt = 2f;
        tall.fontScale = 1f;
        List<Layout.Line> tallLines = tall.wrapParagraph(para, 400f);
        check("seg size in px", Math.abs(tallLines.get(0).segs.get(0).size - 22f) < 0.01f,
                String.valueOf(tallLines.get(0).segs.get(0).size));

        // 줄 높이 = 글자 크기 × 줄 간격 %.
        check("line height percent", Math.abs(lines.get(0).height - 11f * 1.7f) < 0.01f,
                String.valueOf(lines.get(0).height));
        // 고정값(HWPUNIT)은 그 값을 그대로 씁니다(12pt = 1200).
        Doc fixedDoc = Doc.parse(justifyJson("고정 줄 간격", 1200, true));
        Layout fixedLayout = buildLayout(fixedDoc, 200f, 400f);
        List<Layout.Line> fixedLines = fixedLayout.wrapParagraph((Doc.Para) fixedDoc.blocks.get(0),
                fixedLayout.contentWidth());
        check("line height fixed", Math.abs(fixedLines.get(0).height - 12f) < 0.01f,
                String.valueOf(fixedLines.get(0).height));

        // 진한 칸 배경 위 글자는 밝게 바꿉니다.
        check("ink on dark fill", Layout.inkOnFill(0xFF000000, 0xFF404040) == 0xFFF6F5F0,
                Integer.toHexString(Layout.inkOnFill(0xFF000000, 0xFF404040)));
        // 회색 띠(#808080) 위 글자는 한글도 검게 그립니다.
        check("ink on gray band", Layout.inkOnFill(0xFF000000, 0xFF808080) == 0xFF000000,
                Integer.toHexString(Layout.inkOnFill(0xFF000000, 0xFF808080)));
        check("ink on light fill", Layout.inkOnFill(0xFF000000, 0xFFFFFFFF) == 0xFF000000, "");
        check("ink already light", Layout.inkOnFill(0xFFFFFFFF, 0xFF202020) == 0xFFFFFFFF, "");
    }

    static String justifyJson(String text, int spacing, boolean fixed) {
        return "{\"ok\":true,\"blocks\":[{\"type\":\"p\",\"path\":\"b0\",\"align\":\"justify\",\"ls\":"
                + spacing + (fixed ? ",\"lsf\":true" : "") + ",\"size\":11,\"runs\":[{\"t\":\"" + text
                + "\",\"size\":11,\"bold\":false,\"italic\":false,\"under\":false,\"strike\":false,"
                + "\"color\":\"#000000\",\"sans\":false,\"pg\":false}]}]}";
    }

    /** `[폭 맞춤]` · `[높이 맞춤]` 쪽 크기 계산 (DocView.buildLayout 과 같은 규칙). */
    static void pageSizeTests() {
        float ratio = 84188f / 59528f; // A4
        // 폭 맞춤 — 쪽 가로가 화면 가로와 같고, 세로는 비율대로.
        float[] fitWidth = Layout.pageSize(400f, ratio, 1, 8f, 900f, false);
        check("fit width fills screen", Math.abs(fitWidth[0] - 400f) < 0.01f, String.valueOf(fitWidth[0]));
        check("fit width keeps ratio", Math.abs(fitWidth[1] - 400f * ratio) < 0.5f, String.valueOf(fitWidth[1]));

        // 높이 맞춤 — 쪽 높이가 화면 높이와 같고, 가로도 그 비율만큼 좁아져 잘리지 않습니다.
        float[] fitHeight = Layout.pageSize(600f, ratio, 1, 8f, 800f, true);
        check("fit height fills screen", Math.abs(fitHeight[1] - 800f) < 0.01f, String.valueOf(fitHeight[1]));
        check("fit height narrows width", fitHeight[0] <= 600f
                && Math.abs(fitHeight[0] - 800f / ratio) < 0.5f, String.valueOf(fitHeight[0]));
        check("fit height keeps ratio", Math.abs(fitHeight[1] / fitHeight[0] - ratio) < 0.01f,
                (fitHeight[1] / fitHeight[0]) + " vs " + ratio);

        // 두 쪽 — 쪽 폭이 (화면 폭 - 사이틈) / 2, 높이도 그만큼 작아집니다.
        float[] spread = Layout.pageSize(800f, ratio, 2, 10f, 0f, false);
        check("spread halves width", Math.abs(spread[0] - 395f) < 0.01f, String.valueOf(spread[0]));
        check("spread page narrower than screen", spread[0] < 800f, "");
        // 높이 맞춤 + 두 쪽 — 두 쪽 모두 화면 높이 안에 들어옵니다.
        float[] spreadFit = Layout.pageSize(1000f, ratio, 2, 10f, 700f, true);
        check("spread fit height bound", spreadFit[1] <= 700f + 0.01f, String.valueOf(spreadFit[1]));
        check("spread fit fits twice", (spreadFit[0] * 2 + 10f) <= 1000f + 0.01f, String.valueOf(spreadFit[0]));
    }

    /** 두 쪽 보기 배치 — 왼쪽·오른쪽 나란히, 다음 줄은 아래로. */
    static void spreadTests() {
        StringBuilder json = new StringBuilder("{\"ok\":true,\"handle\":1,\"format\":\"hwp\",\"blocks\":[");
        for (int i = 0; i < 40; i++) {
            if (i > 0) {
                json.append(',');
            }
            json.append("{\"type\":\"p\",\"path\":\"b").append(i)
                    .append("\",\"align\":\"left\",\"ls\":160,\"runs\":[{\"t\":\"문단 ")
                    .append(i).append(" 가나다\",\"size\":10.0,\"bold\":false}]}");
        }
        json.append("]}");
        Doc doc = Doc.parse(json.toString());
        Layout layout = buildLayout(doc, 200f, 140f);
        int pages = layout.pages.size();
        check("spread has pages", pages >= 2, String.valueOf(pages));
        layout.arrangeColumns(2, 10f);
        Layout.Page left = layout.pages.get(0);
        Layout.Page right = layout.pages.get(1);
        check("spread left at zero", Math.abs(left.left) < 0.01f, String.valueOf(left.left));
        check("spread right beside", Math.abs(right.left - (layout.pageWidth + 10f)) < 0.01f,
                String.valueOf(right.left));
        check("spread same row", Math.abs(left.top - right.top) < 0.01f, left.top + "/" + right.top);
        check("spread row width", Math.abs(layout.rowWidth(2, 10f) - (layout.pageWidth * 2 + 10f)) < 0.01f,
                String.valueOf(layout.rowWidth(2, 10f)));
        if (pages >= 3) {
            Layout.Page third = layout.pages.get(2);
            check("spread third wraps", Math.abs(third.left) < 0.01f, String.valueOf(third.left));
            check("spread third below", third.top > left.top + layout.pageHeight - 1f, String.valueOf(third.top));
        }
        // 오른쪽 쪽을 탭하면 오른쪽 쪽 문단이 잡혀야 합니다(왼쪽 쪽 좌표로는 잡히지 않음).
        Layout.Target onRight = layout.targetAt(right.left + layout.padLeft + 2f,
                right.top + layout.bodyTop + 2f);
        Layout.Target onLeft = layout.targetAt(layout.padLeft + 2f,
                left.top + layout.bodyTop + 2f);
        check("spread hit right page", onRight != null, "오른쪽 쪽 탭");
        check("spread hit left page", onLeft != null, "왼쪽 쪽 탭");
        check("spread hit different paragraphs", onRight != null && onLeft != null
                && !onRight.path.equals(onLeft.path), onRight == null ? "" : onRight.path + " / " + onLeft.path);
        int overflow = 0;
        for (Layout.Page item : layout.pages) {
            for (Layout.Box box : item.boxes) {
                if (box.x + box.width > item.width + 0.5f) {
                    overflow++;
                }
            }
        }
        check("spread boxes inside page", overflow == 0, overflow + "건");
        // 다시 한 쪽으로 — 원래대로 위에서 아래로 쌓입니다.
        layout.arrangeColumns(1, 10f);
        check("single column stacked", layout.pages.get(1).top >= layout.pages.get(0).top + layout.pageHeight,
                String.valueOf(layout.pages.get(1).top));
        check("single column no left", Math.abs(layout.pages.get(1).left) < 0.01f, "");
    }

    /** 문단 왼쪽 여백과 첫 줄 들여쓰기(음수는 내어쓰기). */
    static void paragraphMarginTests() {
        Doc doc = Doc.parse("{\"ok\":true,\"handle\":1,\"format\":\"hwp\",\"page\":{\"w\":59528,\"h\":84188,\"left\":0,\"right\":0,\"top\":0,\"bottom\":0},\"blocks\":["
                + "{\"type\":\"p\",\"path\":\"b0\",\"align\":\"left\",\"ls\":160,\"ml\":1000,\"indent\":-1000,"
                + "\"runs\":[{\"t\":\"\u2460 \uBCF8 \uD2B9\uC218\uC870\uAC74\uC758 \uB0B4\uC6A9\uC740 \uAE38\uACE0 \uB2E4\uC74C \uC904\uC774 \uB4E4\uC5B4\uAC04\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\uB2E4\",\"size\":10.0,\"bold\":false}]}]}");
        Layout layout = buildLayout(doc, 240f, 400f);
        List<Layout.Line> lines = new ArrayList<>();
        for (Layout.Page page : layout.pages) {
            for (Layout.Box box : page.boxes) {
                if (box instanceof Layout.LineBox) {
                    lines.add(((Layout.LineBox) box).line);
                }
            }
        }
        check("margin wraps", lines.size() > 1, String.valueOf(lines.size()));
        // 내어쓰기 — 첫 줄은 왼쪽 여백에서 밖으로 나가고(페이지 여백까지만), 이어지는 줄은 여백에 섭니다.
        check("margin left applied", lines.size() > 1 && lines.get(1).x > layout.padLeft + 1f,
                lines.size() > 1 ? String.valueOf(lines.get(1).x) : "");
        check("margin hanging first line", lines.get(0).x <= layout.padLeft + 0.5f,
                String.valueOf(lines.get(0).x));
        check("margin stays inside page", lines.get(0).x >= layout.padLeft - 0.5f, "");
    }

    static void styleTests() {
        Doc doc = Doc.parse(sampleJson());
        Layout layout = buildLayout(doc, 200f, 400f);
        // 첫 줄 조각은 문서의 글자 모양을 그대로 들고 있어야 합니다.
        Layout.LineBox firstLine = null;
        for (Layout.Page page : layout.pages) {
            for (Layout.Box box : page.boxes) {
                if (box instanceof Layout.LineBox) {
                    firstLine = (Layout.LineBox) box;
                    break;
                }
            }
            if (firstLine != null) {
                break;
            }
        }
        check("style line found", firstLine != null, "");
        if (firstLine != null) {
            Layout.Seg seg = firstLine.line.segs.get(0);
            check("style bold", seg.bold, "");
            check("style color", (seg.color & 0xFFFFFF) == 0xC0392B, Integer.toHexString(seg.color));
            check("style sans", seg.sans, "");
            check("style size", Math.abs(seg.size - 26f) < 0.01f, String.valueOf(seg.size));
        }
        // 표 칸의 밑줄 글자도 살아 있어야 합니다.
        boolean underline = false;
        for (Layout.Page page : layout.pages) {
            for (Layout.Box box : page.boxes) {
                if (box instanceof Layout.TableBox) {
                    for (Layout.CellBox cell : ((Layout.TableBox) box).cells) {
                        for (Layout.Line line : cell.lines) {
                            for (Layout.Seg seg : line.segs) {
                                underline |= seg.underline;
                            }
                        }
                    }
                }
            }
        }
        check("style underline in cell", underline, "");
    }

    static void hitTests() {
        Doc doc = Doc.parse(sampleJson());
        Layout layout = buildLayout(doc, 200f, 400f);
        // 첫 문단의 첫 줄을 탭하면 그 문단 길이 나옵니다.
        Layout.Target target = layout.targetAt(20f, layout.padTop + 2f);
        check("hit paragraph", target != null && "b0".equals(target.path),
                target == null ? "없음" : target.path);
        check("hit paragraph text", target != null && target.text.contains("회칙"),
                target == null ? "" : target.text);

        // 표가 있는 쪽을 찾아 칸을 탭합니다.
        Layout.TableBox table = null;
        float pageTop = 0f;
        for (Layout.Page page : layout.pages) {
            for (Layout.Box box : page.boxes) {
                if (box instanceof Layout.TableBox) {
                    table = (Layout.TableBox) box;
                    pageTop = page.top;
                }
            }
        }
        check("hit table exists", table != null, "");
        if (table != null) {
            Layout.Target cell = layout.targetAt(table.x + table.width / 2f,
                    pageTop + table.y + table.height - 2f);
            check("hit cell", cell != null && cell.cell, cell == null ? "없음" : cell.path);
            if (cell != null) {
                check("hit cell path", cell.path.startsWith("b1:c"), cell.path);
            }
        }
        check("hit nothing", layout.targetAt(-50f, -50f) == null, "");
        check("path text", layout.pathText("b1:c1,1:b0").equals("나"), layout.pathText("b1:c1,1:b0"));
        check("path text cell", layout.pathText("b1:c0,0").contains("제목"), layout.pathText("b1:c0,0"));
    }

    static void searchTests() {
        Doc doc = Doc.parse(sampleJson());
        List<Hit> hits = Search.find(doc, "나");
        check("search hit", hits.size() == 1, String.valueOf(hits.size()));
        check("search offset", hits.get(0).start == 0 && hits.get(0).end == 1, hits.get(0).start + ".." + hits.get(0).end);
        check("search path", hits.get(0).path.startsWith("b1:c1,1"), hits.get(0).path);
        check("search none", Search.find(doc, "없는말").isEmpty(), "");
        check("search empty", Search.find(doc, " ").isEmpty(), "");
        check("search header", Search.find(doc, "머리말").size() == 1, String.valueOf(Search.find(doc, "머리말").size()));

        Layout layout = buildLayout(doc, 200f, 400f);
        float y = layout.yFor(hits.get(0).path, hits.get(0).start);
        check("search jump y", y >= 0, String.valueOf(y));
        int page = layout.pageOf(Math.max(0, y));
        check("search jump page", page >= 0, String.valueOf(page));
    }

    static String repeat(String text, int count) {
        StringBuilder out = new StringBuilder();
        for (int i = 0; i < count; i++) {
            out.append(text);
        }
        return out.toString();
    }
}
