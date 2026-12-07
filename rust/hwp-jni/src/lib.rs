//! JNI 다리 — `com.hsh.hwpviewer.HwpCore` 의 native 메서드를 hwp-core 에 연결합니다.
//!
//! 문서 한 개를 열면 코어가 메모리에 들고 있다가 번호(handle)를 돌려줍니다.
//! 그림은 그 번호로 다시 물어봅니다(수 MB 를 JSON 에 담지 않으려고).
//!
//! 모든 호출은 JSON 문자열을 돌려줘요.
//!   성공: `{"ok":true,"handle":1,...}`   실패: `{"ok":false,"error":"..."}`

use hwp_core::{Doc, ImageKind};
use jni::objects::{JByteArray, JClass, JString};
use jni::sys::{jbyteArray, jint, jstring};
use jni::JNIEnv;
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Mutex, OnceLock};

struct Store {
    docs: HashMap<i32, Doc>,
    next: i32,
}

fn store() -> &'static Mutex<Store> {
    static STORE: OnceLock<Mutex<Store>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(Store { docs: HashMap::new(), next: 1 }))
}

fn fail(message: &str) -> String {
    format!("{{\"ok\":false,\"error\":\"{}\"}}", escape(message))
}

fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    hwp_core::push_escaped(&mut out, value);
    out
}

fn to_jstring(env: &mut JNIEnv, text: String) -> jstring {
    match env.new_string(text) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

fn guard(work: impl FnOnce() -> String) -> String {
    match catch_unwind(AssertUnwindSafe(work)) {
        Ok(value) => value,
        Err(_) => fail("문서를 읽다가 예상치 못한 문제가 생겼어요. 파일이 손상되었을 수 있어요."),
    }
}

/// 문서를 엽니다. `{"ok":true,"handle":1,"format":"hwp",...,"blocks":[...]}`
#[no_mangle]
pub extern "system" fn Java_com_hsh_hwpviewer_HwpCore_nativeOpen<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    data: JByteArray<'local>,
) -> jstring {
    let bytes = match env.convert_byte_array(&data) {
        Ok(value) => value,
        Err(_) => return to_jstring(&mut env, fail("파일을 읽지 못했어요.")),
    };
    let result = guard(|| match hwp_core::open(&bytes) {
        Ok(doc) => {
            let mut json = doc.to_json();
            let handle = {
                let mut guard = match store().lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                let handle = guard.next;
                guard.next = guard.next.wrapping_add(1).max(1);
                guard.docs.insert(handle, doc);
                // 오래된 문서는 정리합니다(최근 4개만 유지).
                let mut handles: Vec<i32> = guard.docs.keys().copied().collect();
                handles.sort_unstable();
                while handles.len() > 4 {
                    let oldest = handles.remove(0);
                    guard.docs.remove(&oldest);
                }
                handle
            };
            // `{"ok":true,` 바로 뒤에 handle 을 끼워 넣습니다.
            json.insert_str("{\"ok\":true,".len(), &format!("\"handle\":{handle},"));
            json
        }
        Err(error) => fail(&error.message),
    });
    to_jstring(&mut env, result)
}

/// 그림 하나를 바이트로. PNG/JPEG 는 그대로, BMP 는 RGBA 로 풀린 상태입니다.
#[no_mangle]
pub extern "system" fn Java_com_hsh_hwpviewer_HwpCore_nativeImage<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    handle: jint,
    id: JString<'local>,
) -> jbyteArray {
    let id: String = match env.get_string(&id) {
        Ok(value) => value.to_string_lossy().into_owned(),
        Err(_) => return std::ptr::null_mut(),
    };
    let found = {
        let guard = match store().lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard
            .docs
            .get(&handle)
            .and_then(|doc| doc.image(&id).cloned())
    };
    let image = match found {
        Some(image) => image,
        None => return std::ptr::null_mut(),
    };
    let _ = image.kind;
    match env.byte_array_from_slice(&image.data) {
        Ok(array) => array.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// 그림의 종류·크기만 JSON 으로(그리기 전에 알아 두면 편합니다).
#[no_mangle]
pub extern "system" fn Java_com_hsh_hwpviewer_HwpCore_nativeImageInfo<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    handle: jint,
    id: JString<'local>,
) -> jstring {
    let id: String = env
        .get_string(&id)
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    let text = guard(|| {
        let guard = match store().lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        match guard.docs.get(&handle).and_then(|doc| doc.image(&id)) {
            Some(image) => format!(
                "{{\"ok\":true,\"kind\":\"{}\",\"w\":{},\"h\":{}}}",
                match image.kind {
                    ImageKind::Png => "png",
                    ImageKind::Jpeg => "jpg",
                    ImageKind::Gif => "gif",
                    ImageKind::Rgba => "rgba",
                },
                image.w,
                image.h
            ),
            None => fail("그림을 찾지 못했어요."),
        }
    });
    to_jstring(&mut env, text)
}

/// 다 쓴 문서를 놓아 줍니다.
#[no_mangle]
pub extern "system" fn Java_com_hsh_hwpviewer_HwpCore_nativeClose<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
    handle: jint,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let mut guard = match store().lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.docs.remove(&handle);
    }));
}

/// 호스트 시험에서도 같은 경로를 쓰도록 남겨 두는 순수 함수들.
pub fn open_bytes(data: &[u8]) -> String {
    match hwp_core::open(data) {
        Ok(doc) => doc.to_json(),
        Err(error) => fail(&error.message),
    }
}

pub fn text_of(data: &[u8]) -> Option<String> {
    hwp_core::open(data).ok().map(|doc| doc.plain_text())
}
