# HWP 뷰어 v1.0.0

안드로이드 **한글 문서 뷰어** `com.hsh.hwpviewer`.
`.hwp`(HWP 5.0)와 `.hwpx`(HWPX)를 **인터넷 없이 기기 안에서** 열어, 종이처럼 펼쳐 읽습니다.
문서를 읽어 구조로 바꾸는 일은 전부 **순수 Rust 코어**가 맡고, 안드로이드는 그리고 만지는 일만 합니다.

```
 ┌──────────── Android (Java, Gradle 없이 aapt2 → javac → d8) ─────────────┐
 │ MainActivity   첫 화면 · 문서 열기(ACTION_OPEN_DOCUMENT) · 최근 문서      │
 │ ViewerActivity 검색 · 글자 크기 · 야간 모드 · 전체 복사 · PDF로 저장      │
 │ DocView        쪽들을 이어 그리는 화면 (종이·표·그림)                     │
 │ Layout         줄 나눔 · 쪽 나눔 (화면과 PDF 가 함께 쓰는 계산)           │
 │ PagePainter    쪽 하나를 그리는 코드 (화면·PDF 공용)                      │
 └───────────────────────────┬─────────────────────────────────────────────┘
                             │ JNI (JSON 하나 + 그림 바이트)
 ┌───────────────────────────▼─────────────────────────────────────────────┐
 │ rust/hwp-jni   Java_com_hsh_hwpviewer_HwpCore_native*                    │
 │ rust/hwp-core  .hwp  : OLE2(CFB) → DocInfo/BodyText 레코드 → 문단·표·그림 │
 │                .hwpx : ZIP → section*.xml → 문단·표·그림                 │
 │                직접 구현: FAT/MiniFAT, ZIP 중앙디렉토리, XML, BMP 디코더  │
 └─────────────────────────────────────────────────────────────────────────┘
```

## 되는 일

**열기** — 시스템 파일 선택기로 `.hwp` / `.hwpx` 를 고르거나, 파일 관리자에서 "HWP 뷰어로 열기".
최근 문서 8개를 기억하고 목록에서 바로 다시 엽니다(읽기 권한을 붙잡아 두어 앱을 다시 열어도 됩니다).
확장자가 아니라 **파일 앞머리**로 형식을 판단하므로 `.hwp` 로 저장된 HWPX 도 열립니다.

**읽기** — 흰 종이에 인쇄된 모양으로 문단을 흘려 그리고, 표는 **칸 병합(행·열)·셀 정렬**까지 살립니다.
쪽을 넘는 긴 표는 **행 단위로 다음 쪽에 이어** 그립니다. 내장 그림(BMP·PNG·JPG)도 제자리에 나옵니다.
문단 정렬(왼쪽·가운데·오른쪽·양쪽)과 글자 크기는 원본 값을 따릅니다.

**편의** — 글자 크기 `작게 / 보통 / 크게`, 야간(다크) 모드, 문서 안 말 찾기(강조 + `▲ ▼` 이동 + `6/23` 표시),
문서 전체 글 복사, **`PDF로 저장`**(A4, 글자가 진짜 글자로 들어가 복사·검색 가능).

## 형식별로 읽는 것

| | `.hwp` (HWP 5.0) | `.hwpx` (HWPX) |
|---|---|---|
| 그릇 | OLE2 복합문서 (512/4096 섹터, FAT·MiniFAT·DIFAT) | ZIP (중앙 디렉토리, stored/deflate) |
| 본문 | `BodyText/Section*` → deflate 해제 → 레코드 | `Contents/section*.xml` |
| 문단 | `PARA_HEADER`·`PARA_TEXT`(UTF-16LE) | `<hp:p>` · `<hp:run>` · `<hp:t>` |
| 제어문자 | 인라인/확장 컨트롤(아이디 2워드 + 8바이트) 건너뛰기, 탭은 공백 4칸 | `<hp:tab>` · `<hp:lineBreak>` |
| 표 | `CTRL 'tbl '` → `TABLE` → `LIST_HEADER`(행·열·병합·폭) | `<hp:tbl>` → `<hp:tc>` + `cellAddr`·`cellSpan` |
| 그림 | `SHAPE_COMPONENT_PICTURE` → `BinData/BIN%04d.*` (압축되면 해제) | `<hp:pic>` → `<hc:img binaryItemIDRef>` + `content.hpf` |
| 글자 모양 | `DocInfo` 의 `CHAR_SHAPE`(크기)·`PARA_SHAPE`(정렬) | `header.xml` 의 `charPr`(height·bold)·`paraPr`(align) |

HWPX 는 ZIP 안 XML 을, HWP 는 레코드 나무를 직접 따라갑니다. 두 형식 모두 **외부 라이브러리 없이**
직접 쓴 파서이고, 압축 해제만 `flate2`(순수 Rust 백엔드)를 씁니다.

## 경량

| | 크기 |
|---|---|
| Rust 코어 `libhwpviewer.so` (arm64-v8a 단독) | **535 KB** |
| APK 전체 | **333 KB** |

`opt-level="z"`, `lto=true`, `codegen-units=1`, `strip="symbols"`, `android:extractNativeLibs="true"`.

## 폴더

```
app/src/com/hsh/hwpviewer/   Java 화면·모델 (AndroidX 없음)
  MainActivity · ViewerActivity · DocView · Layout · PagePainter
  Doc · Json · Search · Hit · HwpCore · PdfExport · Store · Ui
app/res, app/AndroidManifest.xml, app/hwpviewer.keystore
rust/hwp-core/               파서 (lib.rs · hwp.rs · hwpx.rs · cfb.rs · zip.rs · xml.rs · bmp.rs)
rust/hwp-jni/                JNI 다리
rust/hwp-core/tests/         실제 문서 시험 15개
tools/jnitest/               JNI 경계 시험 (호스트 JVM + .so)
tools/unittest/              JSON·구조·배치·검색 시험 (순수 Java)
tools/preview.py             미리보기 4컷 (진짜 코어 결과로 그림)
tools/make_icon.py           런처 아이콘
tools/verify_all.sh          위 시험을 한 번에
samples/                     시험용 실제 문서 5개 (회칙·공고문·신청서)
build.sh                     aapt2 → javac → d8 → pack → zipalign → apksigner
```

## 빌드·검증

```sh
sh build.sh              # → dist/hwp-viewer-1.0.0.apk  (Rust + 앱 + 릴리스 서명)
sh build.sh --no-rust    # 앱만 다시
sh tools/verify_all.sh   # Rust 15 · JNI 18 · Java 38 · APK 확인
python3 tools/preview.py # → downloads/hwp-viewer-1.0.0-preview.png
```

서명: `app/hwpviewer.keystore` (alias `hwpviewer`), `versionCode 1`, `versionName 1.0.0`, minSdk 30 / targetSdk 34.

## 시험이 확인하는 것

- 실제 `회칙(2027)` 문서를 **hwp 와 hwpx 두 형식으로** 열어 본문이 95% 이상 같은지
- 공고문(표 31개)에서 `5×6` 표의 칸 27개·병합 셀·머리글 글자
- 신청서 `.hwp` 의 압축된 `BIN0001.bmp` → RGBA 변환, HWPX 내장 PNG
- 제어문자 정리(확장 컨트롤 건너뛰기, 탭·줄바꿈), 문단 정렬·글자 크기
- 손상·빈 파일·HTML·잘린 파일에서 **panic 없이** 한국어 안내
- 암호 문서 플래그 감지, 배포용 문서 안내
- 지면 배치: 줄 나눔, 쪽 넘김, 표 행 나눔, 글자 크기 변경 시 쪽 수 변화
- 검색: 위치·개수·이동 좌표

## 알려진 한계

- **편집은 하지 않습니다**(뷰어입니다). 글꼴·색·각주 모양·머리말/꼬리말은 원본 그대로 재현하지 않고,
  읽기에 필요한 만큼만(문단·표·그림·정렬·크기) 살립니다.
- 암호 문서와 배포용(보안) 문서는 열지 않고 안내만 합니다.
- HWP 3.x 이하, HML, ODT 는 지원하지 않습니다.
- `.hwp` 그림은 문서 안 `BinData` 순서와 그림 개체의 아이디로 짝을 맞춥니다(그림이 아주 많은 문서에서
  순서가 어긋날 수 있음).
- 스캔한 문서처럼 그림 안에 글자가 있는 경우 OCR 은 하지 않습니다.
