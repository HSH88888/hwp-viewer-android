package com.hsh.hwpviewer;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/**
 * 문서 구조 — 코어(Rust)가 뽑아 준 JSON 을 화면이 쓰는 모양으로 담습니다.
 *
 * 문단(글자 조각들) · 표(칸·병합) · 그림 세 가지만 있습니다.
 */
public final class Doc {
    public String fileName = "";
    public String format = "";
    public String version = "";
    public String title = "";
    public int handle;
    public final List<Block> blocks = new ArrayList<>();
    public final List<ImageInfo> images = new ArrayList<>();

    public static final class ImageInfo {
        public String id = "";
        public String kind = "";
        public int width;
        public int height;
    }

    public static final class Run {
        public String text = "";
        public float size = 10f;
        public boolean bold;
    }

    public abstract static class Block {
        public int index;
    }

    public static final class Para extends Block {
        public String align = "justify";
        public final List<Run> runs = new ArrayList<>();
        public float size = 10f;

        public String text() {
            StringBuilder out = new StringBuilder();
            for (Run run : runs) {
                out.append(run.text);
            }
            return out.toString();
        }
    }

    public static final class Cell {
        public int row;
        public int col;
        public int rowSpan = 1;
        public int colSpan = 1;
        public int width; // HWPUNIT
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
    }

    public static final class Picture extends Block {
        public int imageIndex;
        public int width;  // HWPUNIT
        public int height; // HWPUNIT
    }

    public static Doc parse(String json) {
        Map<String, Object> root = Json.object(json);
        Doc doc = new Doc();
        doc.handle = Json.integer(root, "handle", 0);
        doc.format = Json.string(root, "format", "");
        doc.version = Json.string(root, "version", "");
        doc.title = Json.string(root, "title", "");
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
        readBlocks(Json.array(root, "blocks"), doc.blocks, new int[]{0});
        return doc;
    }

    private static void readBlocks(List<Object> items, List<Block> out, int[] counter) {
        for (Object item : items) {
            if (!(item instanceof Map)) {
                continue;
            }
            @SuppressWarnings("unchecked")
            Map<String, Object> map = (Map<String, Object>) item;
            String type = Json.string(map, "type", "");
            if ("p".equals(type)) {
                Para para = new Para();
                para.index = counter[0]++;
                para.align = Json.string(map, "align", "justify");
                for (Object runItem : Json.array(map, "runs")) {
                    if (!(runItem instanceof Map)) {
                        continue;
                    }
                    @SuppressWarnings("unchecked")
                    Map<String, Object> runMap = (Map<String, Object>) runItem;
                    Run run = new Run();
                    run.text = Json.string(runMap, "t", "");
                    Object size = runMap.get("size");
                    run.size = size instanceof Number ? ((Number) size).floatValue() : 10f;
                    run.bold = Json.bool(runMap, "bold", false);
                    if (run.size <= 0f || run.size > 200f) {
                        run.size = 10f;
                    }
                    para.runs.add(run);
                    if (run.size > para.size) {
                        para.size = run.size;
                    }
                }
                out.add(para);
            } else if ("table".equals(type)) {
                Table table = new Table();
                table.index = out.size();
                table.rows = Json.integer(map, "rows", 0);
                table.cols = Json.integer(map, "cols", 0);
                for (Object cellItem : Json.array(map, "cells")) {
                    if (!(cellItem instanceof Map)) {
                        continue;
                    }
                    @SuppressWarnings("unchecked")
                    Map<String, Object> cellMap = (Map<String, Object>) cellItem;
                    Cell cell = new Cell();
                    cell.row = Json.integer(cellMap, "r", 0);
                    cell.col = Json.integer(cellMap, "c", 0);
                    cell.rowSpan = Math.max(1, Json.integer(cellMap, "rs", 1));
                    cell.colSpan = Math.max(1, Json.integer(cellMap, "cs", 1));
                    cell.width = Json.integer(cellMap, "w", 0);
                    readBlocks(Json.array(cellMap, "blocks"), cell.blocks, counter);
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
                picture.index = out.size();
                picture.imageIndex = Json.integer(map, "index", 0);
                picture.width = Json.integer(map, "w", 0);
                picture.height = Json.integer(map, "h", 0);
                out.add(picture);
            }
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
                Table table = (Table) block;
                for (Cell cell : table.cells) {
                    appendText(cell.blocks, out);
                }
            }
        }
    }

    public int countBlocks() {
        return blocks.size();
    }
}
