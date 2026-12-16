package com.hsh.hwpviewer;

/**
 * Rust 코어(`libhwpviewer.so`)를 부르는 다리.
 *
 * 모든 호출은 JSON 문자열을 돌려줘요.
 *   성공: {"ok":true,"handle":1,"blocks":[...]}
 *   실패: {"ok":false,"error":"..."}
 * 문서를 읽고·고치고·저장하는 일은 전부 Rust 가 하고, 여기서는 바이트만 넘깁니다.
 */
public final class HwpCore {
    static {
        System.loadLibrary("hwpviewer");
    }

    private HwpCore() {
    }

    /** 문서를 열고 구조를 JSON 으로 받습니다(handle 로 그림을 다시 물어봅니다). */
    public static native String nativeOpen(byte[] data);

    /** 새 빈 문서(A4)를 만듭니다. */
    public static native String nativeNew();

    /** 그림 하나의 바이트. PNG·JPEG 는 그대로, BMP 는 RGBA 로 풀린 상태입니다. */
    public static native byte[] nativeImage(int handle, String id);

    /** 그림의 종류·크기(그리기 전 확인용). */
    public static native String nativeImageInfo(int handle, String id);

    /** 문단(또는 표 칸)의 글을 바꾸고 고친 문서 전체를 돌려줍니다. */
    public static native String nativeSetText(int handle, String path, String text);

    /**
     * 서식을 바꿉니다 — bold · italic · underline · strike · color · size · align · sans · shade · lineSpacing ·
     * superscript · subscript · spacingDelta · ratioDelta · indentDelta · marginLeftDelta ·
     * spaceBeforeDelta · spaceAfterDelta · pageBreak · bullet · number.
     * 값이 빈 참/거짓 항목은 지금 상태를 뒤집습니다.
     */
    public static native String nativeFormat(int handle, String path, String field, String value);

    /** 문단 뒤에 빈 문단을 넣습니다(빈 path 면 문서 끝). */
    public static native String nativeAddParagraph(int handle, String path);

    /** 문단을 지웁니다. */
    public static native String nativeDeleteParagraph(int handle, String path);

    /** 실행 취소 — 고치기 전 문서로 되돌립니다. */
    public static native String nativeUndo(int handle);

    /** 다시 실행 — 실행 취소로 물러난 편집을 다시 적용합니다. */
    public static native String nativeRedo(int handle);

    /**
     * 편집 연산 모음 — replaceAll(a=찾을 말, b=바꿀 말) · insertTable(a=행, b=열) ·
     * tableOp(a=작업, b=값) · headerFooter(a=header/footer, b=글) · insertText(a=글).
     * 판단과 문서 변경은 전부 Rust 코어가 합니다.
     */
    public static native String nativeOp(int handle, String op, String path, String a, String b);

    /** 그림 파일 바이트(PNG·JPEG·GIF)를 넣어 고른 문단 뒤에 둡니다. */
    public static native String nativeInsertImage(int handle, String path, byte[] data);

    /** 지금 문서를 표준 `.hwpx` 바이트로. */
    public static native byte[] nativeSave(int handle);

    /** 저장이 실패했다면 그 이유. */
    public static native String nativeSaveError(int handle);

    /** 다 쓴 문서를 놓아 줍니다. */
    public static native void nativeClose(int handle);
}
