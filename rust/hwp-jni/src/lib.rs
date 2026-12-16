//! JNI 다리 — `com.hsh.hwpviewer.HwpCore` 의 native 메서드를 hwp-core 에 연결합니다.
//!
//! 문서 한 개를 열면 코어가 메모리에 들고 있다가 번호(handle)를 돌려줍니다.
//! 그림은 그 번호로 다시 물어봅니다(수 MB 를 JSON 에 담지 않으려고).
//!
//! 모든 호출은 JSON 문자열을 돌려줘요.
//!   성공: `{"ok":true,"handle":1,...}`   실패: `{"ok":false,"error":"..."}`
//!
//! 편집은 부를 때마다 문서를 복사해 두고(실행 취소), 고친 문서 전체를 JSON 으로 돌려줍니다.

use hwp_core::edit;
use hwp_core::hwpx_write;
use hwp_core::{Doc, ImageKind};
use jni::objects::{JByteArray, JClass, JString};
use jni::sys::{jbyteArray, jint, jstring};
use jni::JNIEnv;
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Mutex, OnceLock};

const MAX_UNDO: usize = 40;

struct Slot {
    doc: Doc,
    /// 고치기 전 문서들 (뒤로 갈수록 최근).
    history: Vec<Doc>,
    /// 실행 취소로 물러난 문서들 (다시 실행용).
    future: Vec<Doc>,
    /// 처음 연 파일 바이트(.hwpx 면 미리보기 같은 항목을 살립니다).
    original: Option<Vec<u8>>,
}

impl Slot {
    fn new(doc: Doc, original: Option<Vec<u8>>) -> Slot {
        Slot { doc, history: Vec::new(), future: Vec::new(), original }
    }

    fn snapshot(&mut self) {
        self.history.push(self.doc.clone());
        if self.history.len() > MAX_UNDO {
            self.history.remove(0);
        }
    }

    fn undo(&mut self) -> bool {
        match self.history.pop() {
            Some(doc) => {
                let current = std::mem::replace(&mut self.doc, doc);
                self.future.push(current);
                true
            }
            None => false,
        }
    }

    fn redo(&mut self) -> bool {
        match self.future.pop() {
            Some(doc) => {
                let current = std::mem::replace(&mut self.doc, doc);
                self.history.push(current);
                true
            }
            None => false,
        }
    }
}

struct Store {
    docs: HashMap<i32, Slot>,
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

/// 문서 JSON 에 handle 과 실행 취소/다시 실행 가능 횟수를 끼워 넣습니다.
fn with_handle(json: String, handle: i32, undo: usize, redo: usize) -> String {
    let head = "{\"ok\":true,";
    if json.starts_with(head) {
        let mut out = String::with_capacity(json.len() + 48);
        out.push_str(head);
        out.push_str(&format!("\"handle\":{handle},\"undo\":{undo},\"redo\":{redo},"));
        out.push_str(&json[head.len()..]);
        out
    } else {
        json
    }
}

fn register(slot: Slot) -> (i32, String) {
    let mut guard = match store().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let handle = guard.next;
    guard.next = guard.next.wrapping_add(1).max(1);
    guard.docs.insert(handle, slot);
    // 오래된 문서는 정리합니다(최근 4개만 유지).
    let mut handles: Vec<i32> = guard.docs.keys().copied().collect();
    handles.sort_unstable();
    while handles.len() > 4 {
        let oldest = handles.remove(0);
        guard.docs.remove(&oldest);
    }
    (handle, String::new())
}

fn lock_slot<T>(handle: i32, work: impl FnOnce(&mut Slot) -> T) -> Option<T> {
    let mut guard = match store().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.docs.get_mut(&handle).map(work)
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
            let json = doc.to_json();
            let (handle, _) = register(Slot::new(doc, Some(bytes)));
            with_handle(json, handle, 0, 0)
        }
        Err(error) => fail(&error.message),
    });
    to_jstring(&mut env, result)
}

/// 새 빈 문서를 만듭니다(A4 · 빈 문단 하나).
#[no_mangle]
pub extern "system" fn Java_com_hsh_hwpviewer_HwpCore_nativeNew<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jstring {
    let result = guard(|| {
        let doc = Doc::new_empty();
        let json = doc.to_json();
        let (handle, _) = register(Slot::new(doc, None));
        with_handle(json, handle, 0, 0)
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
    let found = lock_slot(handle, |slot| slot.doc.image(&id).cloned()).flatten();
    let image = match found {
        Some(image) => image,
        None => return std::ptr::null_mut(),
    };
    match env.byte_array_from_slice(&image.data) {
        Ok(array) => array.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// 그림의 종류·크기만 JSON 으로.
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
        let found = lock_slot(handle, |slot| {
            slot.doc
                .image(&id)
                .map(|image| (image.kind, image.w, image.h))
        })
        .flatten();
        match found {
            Some((kind, w, h)) => format!(
                "{{\"ok\":true,\"kind\":\"{}\",\"w\":{},\"h\":{}}}",
                match kind {
                    ImageKind::Png => "png",
                    ImageKind::Jpeg => "jpg",
                    ImageKind::Gif => "gif",
                    ImageKind::Rgba => "rgba",
                },
                w,
                h
            ),
            None => fail("그림을 찾지 못했어요."),
        }
    });
    to_jstring(&mut env, text)
}

fn get_string(env: &mut JNIEnv, value: &JString) -> String {
    env.get_string(value)
        .map(|text| text.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn after_edit(handle: i32, work: impl FnOnce(&mut Doc) -> hwp_core::Result<()>) -> String {
    after_edit_count(handle, move |doc| work(doc).map(|()| None))
}

/// 편집 결과에 개수(바꾼 개수 등)를 함께 실을 수 있는 판.
fn after_edit_count(
    handle: i32,
    work: impl FnOnce(&mut Doc) -> hwp_core::Result<Option<usize>>,
) -> String {
    guard(|| {
        let result = lock_slot(handle, |slot| {
            let before = slot.doc.clone();
            match work(&mut slot.doc) {
                Ok(count) => {
                    slot.history.push(before);
                    if slot.history.len() > MAX_UNDO {
                        slot.history.remove(0);
                    }
                    slot.future.clear();
                    (slot.doc.to_json(), slot.history.len(), count, None)
                }
                Err(error) => {
                    slot.doc = before;
                    (String::new(), slot.history.len(), None, Some(error.message))
                }
            }
        });
        match result {
            Some((json, undo, count, None)) => {
                let mut out = with_handle(json, handle, undo, 0);
                if let Some(count) = count {
                    let head = "{\"ok\":true,";
                    if out.starts_with(head) {
                        out = format!("{head}\"count\":{count},{}", &out[head.len()..]);
                    }
                }
                out
            }
            Some((_, _, _, Some(message))) => fail(&message),
            None => fail("문서를 찾지 못했어요. 다시 열어 주세요."),
        }
    })
}

/// 문단(또는 표 칸)의 글을 바꿉니다.
#[no_mangle]
pub extern "system" fn Java_com_hsh_hwpviewer_HwpCore_nativeSetText<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    handle: jint,
    path: JString<'local>,
    text: JString<'local>,
) -> jstring {
    let path = get_string(&mut env, &path);
    let text = get_string(&mut env, &text);
    let json = after_edit(handle, move |doc| edit::set_text(doc, &path, &text));
    to_jstring(&mut env, json)
}

/// 서식을 바꿉니다 — bold · italic · underline · strike · color · size · align · sans · shade · lineSpacing.
#[no_mangle]
pub extern "system" fn Java_com_hsh_hwpviewer_HwpCore_nativeFormat<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    handle: jint,
    path: JString<'local>,
    field: JString<'local>,
    value: JString<'local>,
) -> jstring {
    let path = get_string(&mut env, &path);
    let field = get_string(&mut env, &field);
    let value = get_string(&mut env, &value);
    let json = after_edit(handle, move |doc| edit::format(doc, &path, &field, &value));
    to_jstring(&mut env, json)
}

/// 문단 뒤에 빈 문단을 넣습니다. `path` 가 비면 문서 끝에 붙입니다.
#[no_mangle]
pub extern "system" fn Java_com_hsh_hwpviewer_HwpCore_nativeAddParagraph<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    handle: jint,
    path: JString<'local>,
) -> jstring {
    let path = get_string(&mut env, &path);
    let json = after_edit(handle, move |doc| edit::add_paragraph(doc, &path));
    to_jstring(&mut env, json)
}

/// 문단을 지웁니다.
#[no_mangle]
pub extern "system" fn Java_com_hsh_hwpviewer_HwpCore_nativeDeleteParagraph<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    handle: jint,
    path: JString<'local>,
) -> jstring {
    let path = get_string(&mut env, &path);
    let json = after_edit(handle, move |doc| edit::delete_paragraph(doc, &path));
    to_jstring(&mut env, json)
}

/// 실행 취소 — 고치기 전 문서로 되돌립니다.
#[no_mangle]
pub extern "system" fn Java_com_hsh_hwpviewer_HwpCore_nativeUndo<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    handle: jint,
) -> jstring {
    let json = guard(|| {
        let result = lock_slot(handle, |slot| {
            if slot.undo() {
                Some((slot.doc.to_json(), slot.history.len(), slot.future.len()))
            } else {
                None
            }
        });
        match result {
            Some(Some((json, undo, redo))) => with_handle(json, handle, undo, redo),
            Some(None) => fail("되돌릴 편집이 없어요."),
            None => fail("문서를 찾지 못했어요. 다시 열어 주세요."),
        }
    });
    to_jstring(&mut env, json)
}


/// 다시 실행 — 실행 취소로 물러난 편집을 다시 적용합니다.
#[no_mangle]
pub extern "system" fn Java_com_hsh_hwpviewer_HwpCore_nativeRedo<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    handle: jint,
) -> jstring {
    let json = guard(|| {
        let result = lock_slot(handle, |slot| {
            if slot.redo() {
                Some((slot.doc.to_json(), slot.history.len(), slot.future.len()))
            } else {
                None
            }
        });
        match result {
            Some(Some((json, undo, redo))) => with_handle(json, handle, undo, redo),
            Some(None) => fail("다시 실행할 편집이 없어요."),
            None => fail("문서를 찾지 못했어요. 다시 열어 주세요."),
        }
    });
    to_jstring(&mut env, json)
}

/// 편집 연산 모음 — op 에 따라 Rust 코어의 편집 기능을 부릅니다.
/// replaceAll(a=찾을 말, b=바꿀 말) · insertTable(a=행, b=열) ·
/// tableOp(a=작업, b=값) · headerFooter(a=header/footer, b=글) ·
/// insertText(a=붙여넣을 글)
#[no_mangle]
pub extern "system" fn Java_com_hsh_hwpviewer_HwpCore_nativeOp<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    handle: jint,
    op: JString<'local>,
    path: JString<'local>,
    a: JString<'local>,
    b: JString<'local>,
) -> jstring {
    let op = get_string(&mut env, &op);
    let path = get_string(&mut env, &path);
    let a = get_string(&mut env, &a);
    let b = get_string(&mut env, &b);
    let json = after_edit_count(handle, move |doc| match op.as_str() {
        "replaceAll" => edit::replace_all(doc, &a, &b).map(Some),
        "insertTable" => {
            let rows = a.trim().parse::<usize>().unwrap_or(2);
            let cols = b.trim().parse::<usize>().unwrap_or(2);
            edit::insert_table(doc, &path, rows, cols).map(|()| None)
        }
        "tableOp" => edit::table_op(doc, &path, &a, &b).map(|()| None),
        "headerFooter" => edit::set_header_footer(doc, &a, &b).map(|()| None),
        "insertText" => edit::insert_text(doc, &path, &a).map(|()| None),
        other => Err(hwp_core::Error::new(format!("모르는 편집 연산이에요: {other}"))),
    });
    to_jstring(&mut env, json)
}

/// 그림 파일 바이트를 넣어 고른 문단 뒤에 둡니다.
#[no_mangle]
pub extern "system" fn Java_com_hsh_hwpviewer_HwpCore_nativeInsertImage<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    handle: jint,
    path: JString<'local>,
    data: JByteArray<'local>,
) -> jstring {
    let path = get_string(&mut env, &path);
    let bytes = match env.convert_byte_array(&data) {
        Ok(value) => value,
        Err(_) => return to_jstring(&mut env, fail("그림 파일을 읽지 못했어요.")),
    };
    let json = after_edit(handle, move |doc| edit::insert_image(doc, &path, &bytes));
    to_jstring(&mut env, json)
}

/// 지금 문서를 표준 `.hwpx` 바이트로 만듭니다.
#[no_mangle]
pub extern "system" fn Java_com_hsh_hwpviewer_HwpCore_nativeSave<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    handle: jint,
) -> jbyteArray {
    let bytes = lock_slot(handle, |slot| {
        hwpx_write::write(&slot.doc, slot.original.as_deref()).ok()
    })
    .flatten();
    match bytes {
        Some(data) => match env.byte_array_from_slice(&data) {
            Ok(array) => array.into_raw(),
            Err(_) => std::ptr::null_mut(),
        },
        None => std::ptr::null_mut(),
    }
}

/// 저장이 실패했을 때 이유를 알려 줍니다.
#[no_mangle]
pub extern "system" fn Java_com_hsh_hwpviewer_HwpCore_nativeSaveError<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    handle: jint,
) -> jstring {
    let text = lock_slot(handle, |slot| match hwpx_write::write(&slot.doc, slot.original.as_deref()) {
        Ok(_) => String::new(),
        Err(error) => error.message,
    })
    .unwrap_or_else(|| "문서를 찾지 못했어요.".to_string());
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
