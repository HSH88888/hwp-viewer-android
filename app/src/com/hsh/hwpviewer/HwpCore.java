package com.hsh.hwpviewer;

/**
 * Rust 코어(`libhwpviewer.so`)를 부르는 다리.
 *
 * 모든 호출은 JSON 문자열을 돌려줘요.
 *   성공: {"ok":true,"handle":1,"blocks":[...]}
 *   실패: {"ok":false,"error":"..."}
 * 문서를 읽는 일은 전부 Rust 가 하고, 여기서는 바이트만 넘깁니다.
 */
public final class HwpCore {
    static {
        System.loadLibrary("hwpviewer");
    }

    private HwpCore() {
    }

    /** 문서를 열고 구조를 JSON 으로 받습니다(handle 로 그림을 다시 물어봅니다). */
    public static native String nativeOpen(byte[] data);

    /** 그림 하나의 바이트. PNG·JPEG 는 그대로, BMP 는 RGBA 로 풀린 상태입니다. */
    public static native byte[] nativeImage(int handle, String id);

    /** 그림의 종류·크기(그리기 전 확인용). */
    public static native String nativeImageInfo(int handle, String id);

    /** 다 쓴 문서를 놓아 줍니다. */
    public static native void nativeClose(int handle);
}
