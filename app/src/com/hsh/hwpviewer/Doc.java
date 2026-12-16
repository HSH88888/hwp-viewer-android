package com.hsh.hwpviewer;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/**
 * 문서 구조 — 코어(Rust)가 뽑아 준 JSON 을 화면이 쓰는 모양으로 담습니다.
 *
 * 문단(글자 조각들 + 글자/문단 모양) · 표(칸·병합·배경·테두리) · 그림 · 글상자 네 가지가 있고,
 * 용지 설정과 머리말/꼬리말도 함께 담습니다. 블록마다 `path` 가 붙어 편집할 때 그 길로 고칩니다.
 */
public final class Doc {
    public String fileName = "";
    public String format = "";
    public String version = "";
    public String title = "";
    public int handle;
    public int undo;
    public int redo;
    public int count = -1;
    public boolean pageNumber;
    public final Page page = new Page();
    public final List<Block> blocks = new ArrayList<>();
    public final List<Block> header = new ArrayList<>();
    public final List<Block> footer = new ArrayList<>();
    public final List<ImageInfo> images = new ArrayList<>();

    public static final class ImageInfo {
        public String id = "";
        public String kind = "";
        public int width;
        public int height;
    }

    /** 용지 설정 (HWPUNIT = 1/7200 인치). */
    public static final class Page {
        public int w = 59528;
        public int h = 84188;
        public int left = 4960;
        public int right = 4960;
        public int top = 5952;
        public int bottom = 2267;
        public int header = 5952;
        public int footer = 2267;
        public int gutter;
        public boolean landscape;
    }

    /** 글자 모양. */
    public static final class Style {
        public float size = 10f;
        public boolean bold;
        public boolean italic;
        public boolean underline;
        public boolean strike;
        public boolean sans;
        /** 자간 %(음수면 좁아짐) · 장평 %(100이 기본). */
        public float spacing;
        public float ratio = 100f;
        public boolean superscript;
        public boolean subscript;
        public boolean pageNum;
        public int color = 0xFF000000;
        public Integer shade;
    }

    public static final class Run {
        public String text = "";
        public Style style = new Style();
    }

    public abstract static class Block {
        public String path = "";
    }

    public static final class Para extends Block {
        public String align = "justify";
        public float indent;
        public float marginLeft;
        public float marginRight;
        public float spaceBefore;
        public float spaceAfter;
        public float lineSpacing = 160f;
        /** 줄 간격이 고정값(HWPUNIT)인지 — 그러면 `lineSpacing` 이 HWPUNIT 값입니다. */
        public boolean lineFixed;
        /** 이 문단 앞에서 쪽을 나뉩니다(한글의 `쪽 나누기`). */
        public boolean pageBreak;
        public float size = 10f;
        public final List<Run> runs = new ArrayList<>();

        public String text() {
            StringBuilder out = new StringBuilder();
            for (Run run : runs) {
                if (run.style.pageNum) {
                    out.append('#');
                } else {
                    out.append(run.text);
                }
            }
            return out.toString();
        }
    }

    public static final class Border {
        public int kind;
        public float width = 0.12f;
        public int color = 0xFF000000;

        public boolean shown() {
            return kind != 0 && width > 0f;
        }
    }

    public static final class CellStyle {
        public Integer fill;
        public String valign = "top";
        public final float[] padding = {141f, 141f, 0f, 0f};
        public final Border[] borders = {new Border(), new Border(), new Border(), new Border()};
    }

    public static final class Cell {
        public String path = "";
        public int row;
        public int col;
        public int rowSpan = 1;
        public int colSpan = 1;
        public int width;
        public int height;
        public boolean header;
        public CellStyle style = new CellStyle();
        public final List<Block> blocks = new ArrayList<>();

        public String text() {
            StringBuilder out = new StringBuilder();
            for (Block block : blocks) {
                if (block instanceof Para) {
                    if (out.length() > 0) {
                        out.append('\n');
                    }
                    out.append(((Para) block).text());
                }
            }
            return out.toString();
        }
    }

    public static final class Table extends Block {
        public int rows;
        public int cols;
        public float spacing;
        public final List<Integer> colWidths = new ArrayList<>();
        public final List<Cell> cells = new ArrayList<>();

        /** (행, 열) → 칸. 병합으로 덮인 자리는 null. */
        public Cell[][] grid() {
            int r = Math.max(rows, 1);
            int c = Math.max(cols, 1);
            Cell[][] grid = new Cell[r][c];
            for (Cell cell : cells) {
                if (cell.row >= 0 && cell.row < r && cell.col >= 0 && cell.col < c) {
                    grid[cell.row][cell.col] = cell;
                }
            }
            return grid;
        }

        public Cell cell(int row, int col) {
            for (Cell cell : cells) {
                if (cell.row == row && cell.col == col) {
                    return cell;
                }
            }
            return null;
        }
    }

    public static final class Picture extends Block {
        public int imageIndex;
        public int width;  // HWPUNIT
        public int height; // HWPUNIT
    }

    /** 글상자. */
    public static final class Frame extends Block {
        public int width;
        public int height;
        public final List<Block> blocks = new ArrayList<>();
    }

    public static Doc parse(String json) {
        Map<String, Object> root = Json.object(json);
        Doc doc = new Doc();
        doc.handle = Json.integer(root, "handle", 0);
        doc.undo = Json.integer(root, "undo", 0);
        doc.redo = Json.integer(root, "redo", 0);
        doc.count = Json.integer(root, "count", -1);
        doc.format = Json.string(root, "format", "");
        doc.version = Json.string(root, "version", "");
        doc.title = Json.string(root, "title", "");
        doc.pageNumber = Json.bool(root, "pageNumber", false);
        Object pageValue = root.get("page");
        if (pageValue instanceof Map) {
            @SuppressWarnings("unchecked")
            Map<String, Object> map = (Map<String, Object>) pageValue;
            doc.page.w = Json.integer(map, "w", 59528);
            doc.page.h = Json.integer(map, "h", 84188);
            doc.page.left = Json.integer(map, "left", 4960);
            doc.page.right = Json.integer(map, "right", 4960);
            doc.page.top = Json.integer(map, "top", 5952);
            doc.page.bottom = Json.integer(map, "bottom", 2267);
            doc.page.header = Json.integer(map, "header", 5952);
            doc.page.footer = Json.integer(map, "footer", 2267);
            doc.page.gutter = Json.integer(map, "gutter", 0);
            doc.page.landscape = Json.bool(map, "landscape", false);
        }
        for (Object item : Json.array(root, "images")) {
            if (!(item instanceof Map)) {
                continue;
            }
            @SuppressWarnings("unchecked")
            Map<String, Object> map = (Map<String, Object>) item;
            ImageInfo info = new ImageInfo();
            info.id = Json.string(map, "id", "");
            info.kind = Json.string(map, "kind", "");
            info.width = Json.integer(map, "w", 0);
            info.height = Json.integer(map, "h", 0);
            doc.images.add(info);
        }
        doc.blocks.addAll(readBlocks(Json.array(root, "blocks")));
        doc.header.addAll(readBlocks(Json.array(root, "header")));
        doc.footer.addAll(readBlocks(Json.array(root, "footer")));
        return doc;
    }

    public static List<Block> readBlocks(List<Object> items) {
        List<Block> out = new ArrayList<>();
        for (Object item : items) {
            if (!(item instanceof Map)) {
                continue;
            }
            @SuppressWarnings("unchecked")
            Map<String, Object> map = (Map<String, Object>) item;
            String type = Json.string(map, "type", "");
            if ("p".equals(type)) {
                Para para = new Para();
                para.path = Json.string(map, "path", "");
                para.align = Json.string(map, "align", "justify");
                para.indent = number(map, "indent", 0f);
                para.marginLeft = number(map, "ml", 0f);
                para.marginRight = number(map, "mr", 0f);
                para.spaceBefore = number(map, "sb", 0f);
                para.spaceAfter = number(map, "sa", 0f);
                para.lineSpacing = number(map, "ls", 160f);
                para.lineFixed = Json.bool(map, "lsf", false);
                para.pageBreak = Json.bool(map, "pb", false);
                if (!para.lineFixed && para.lineSpacing < 50f) {
                    para.lineSpacing = 50f;
                }
                para.size = number(map, "size", 10f);
                for (Object runItem : Json.array(map, "runs")) {
                    if (!(runItem instanceof Map)) {
                        continue;
                    }
                    @SuppressWarnings("unchecked")
                    Map<String, Object> runMap = (Map<String, Object>) runItem;
                    Run run = new Run();
                    run.text = Json.string(runMap, "t", "");
                    run.style.size = number(runMap, "size", 10f);
                    if (run.style.size <= 0f || run.style.size > 200f) {
                        run.style.size = 10f;
                    }
                    run.style.bold = Json.bool(runMap, "bold", false);
                    run.style.italic = Json.bool(runMap, "italic", false);
                    run.style.underline = Json.bool(runMap, "under", false);
                    run.style.strike = Json.bool(runMap, "strike", false);
                    run.style.sans = Json.bool(runMap, "sans", false);
                    run.style.spacing = Math.max(-50f, Math.min(50f, number(runMap, "sp", 0f)));
                    float ratio = number(runMap, "ratio", 100f);
                    run.style.ratio = ratio >= 50f && ratio <= 200f ? ratio : 100f;
                    run.style.superscript = Json.bool(runMap, "sup", false);
                    run.style.subscript = Json.bool(runMap, "sub", false);
                    run.style.pageNum = Json.bool(runMap, "pg", false);
                    run.style.color = color(Json.string(runMap, "color", "#000000"), 0xFF000000);
                    String shade = Json.string(runMap, "shade", "");
                    run.style.shade = shade.isEmpty() ? null : color(shade, 0);
                    para.runs.add(run);
                }
                out.add(para);
            } else if ("table".equals(type)) {
                Table table = new Table();
                table.path = Json.string(map, "path", "");
                table.rows = Json.integer(map, "rows", 0);
                table.cols = Json.integer(map, "cols", 0);
                table.spacing = number(map, "spacing", 0f);
                for (Object width : Json.array(map, "colw")) {
                    table.colWidths.add(width instanceof Number ? ((Number) width).intValue() : 0);
                }
                for (Object cellItem : Json.array(map, "cells")) {
                    if (!(cellItem instanceof Map)) {
                        continue;
                    }
                    @SuppressWarnings("unchecked")
                    Map<String, Object> cellMap = (Map<String, Object>) cellItem;
                    Cell cell = new Cell();
                    cell.path = Json.string(cellMap, "path", "");
                    cell.row = Json.integer(cellMap, "r", 0);
                    cell.col = Json.integer(cellMap, "c", 0);
                    cell.rowSpan = Math.max(1, Json.integer(cellMap, "rs", 1));
                    cell.colSpan = Math.max(1, Json.integer(cellMap, "cs", 1));
                    cell.width = Json.integer(cellMap, "w", 0);
                    cell.height = Json.integer(cellMap, "h", 0);
                    cell.header = Json.bool(cellMap, "header", false);
                    Object styleValue = cellMap.get("style");
                    if (styleValue instanceof Map) {
                        @SuppressWarnings("unchecked")
                        Map<String, Object> styleMap = (Map<String, Object>) styleValue;
                        String fill = Json.string(styleMap, "fill", "");
                        if (!fill.isEmpty() && !"null".equals(fill)) {
                            cell.style.fill = color(fill, 0xFFFFFFFF);
                        }
                        cell.style.valign = Json.string(styleMap, "valign", "top");
                        List<Object> pad = Json.array(styleMap, "pad");
                        for (int i = 0; i < pad.size() && i < 4; i++) {
                            Object value = pad.get(i);
                            cell.style.padding[i] = value instanceof Number ? ((Number) value).floatValue() : 0f;
                        }
                        List<Object> borders = Json.array(styleMap, "borders");
                        for (int i = 0; i < borders.size() && i < 4; i++) {
                            Object value = borders.get(i);
                            if (!(value instanceof Map)) {
                                continue;
                            }
                            @SuppressWarnings("unchecked")
                            Map<String, Object> borderMap = (Map<String, Object>) value;
                            Border border = cell.style.borders[i];
                            border.kind = Json.integer(borderMap, "k", 0);
                            border.width = number(borderMap, "w", 0.12f);
                            border.color = color(Json.string(borderMap, "c", "#000000"), 0xFF000000);
                        }
                    }
                    cell.blocks.addAll(readBlocks(Json.array(cellMap, "blocks")));
                    table.cells.add(cell);
                }
                if (table.rows <= 0 || table.cols <= 0) {
                    int rows = 1;
                    int cols = 1;
                    for (Cell cell : table.cells) {
                        rows = Math.max(rows, cell.row + 1);
                        cols = Math.max(cols, cell.col + 1);
                    }
                    table.rows = rows;
                    table.cols = cols;
                }
                out.add(table);
            } else if ("image".equals(type)) {
                Picture picture = new Picture();
                picture.path = Json.string(map, "path", "");
                picture.imageIndex = Json.integer(map, "index", 0);
                picture.width = Json.integer(map, "w", 0);
                picture.height = Json.integer(map, "h", 0);
                out.add(picture);
            } else if ("frame".equals(type)) {
                Frame frame = new Frame();
                frame.path = Json.string(map, "path", "");
                frame.width = Json.integer(map, "w", 0);
                frame.height = Json.integer(map, "h", 0);
                frame.blocks.addAll(readBlocks(Json.array(map, "blocks")));
                out.add(frame);
            }
        }
        return out;
    }

    private static float number(Map<String, Object> map, String key, float fallback) {
        Object value = map.get(key);
        return value instanceof Number ? ((Number) value).floatValue() : fallback;
    }

    /** "#rrggbb" → ARGB. */
    public static int color(String value, int fallback) {
        if (value == null) {
            return fallback;
        }
        String text = value.trim();
        if (text.startsWith("#")) {
            text = text.substring(1);
        }
        if (text.length() != 6) {
            return fallback;
        }
        try {
            return 0xFF000000 | Integer.parseInt(text, 16);
        } catch (NumberFormatException error) {
            return fallback;
        }
    }

    /** 지면 순서대로 읽은 전체 글 — 복사·검색에 씁니다. */
    public String plainText() {
        StringBuilder out = new StringBuilder();
        appendText(blocks, out);
        return out.toString();
    }

    private static void appendText(List<Block> blocks, StringBuilder out) {
        for (Block block : blocks) {
            if (block instanceof Para) {
                out.append(((Para) block).text()).append('\n');
            } else if (block instanceof Table) {
                for (Cell cell : ((Table) block).cells) {
                    appendText(cell.blocks, out);
                }
            } else if (block instanceof Frame) {
                appendText(((Frame) block).blocks, out);
            }
        }
    }

    public int countBlocks() {
        return blocks.size();
    }
}
