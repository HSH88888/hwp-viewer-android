# HWP 뷰어 · 에디터 v1.1.3

안드로이드 **한글 문서 뷰어 + 에디터** `com.hsh.hwpviewer`.
`.hwp`(HWP 5.0)와 `.hwpx`(HWPX)를 **인터넷 없이 기기 안에서** 열어 종이처럼 펼쳐 읽고,
문단·표 칸의 글과 서식을 고쳐 **표준 `.hwpx` 로 다시 저장**합니다.
문서를 읽고, 고치고, 저장하는 일은 전부 **순수 Rust 코어**가 맡고, 안드로이드는 그리고 만지는 일만 합니다.

```
 ┌──────────── Android (Java, Gradle 없이 aapt2 → javac → d8) ─────────────┐
 │ MainActivity   첫 화면 · 문서 열기(ACTION_OPEN_DOCUMENT) · 새 문서 · 최근  │
 │ ViewerActivity 읽기/편집 · 검색 · 글자 크기 · 야간 · PDF · HWPX 저장        │
 │ DocView        쪽들을 이어 그리는 화면 (탭 → 문단·표 칸 고르기)             │
 │ Layout         줄 나눔 · 쪽 나눔 · 표(열 폭·여백·세로 정렬) · 머리말/꼬리말  │
 │ PagePainter    쪽 하나를 그리는 코드 (화면·PDF 공용, 서식 전부)             │
 └───────────────────────────┬─────────────────────────────────────────────┘
                             │ JNI (JSON 하나 + 그림 바이트 + .hwpx 바이트)
 ┌───────────────────────────▼─────────────────────────────────────────────┐
 │ rust/hwp-jni   Java_com_hsh_hwpviewer_HwpCore_native*                    │
 │ rust/hwp-core  .hwp  : OLE2(CFB) → DocInfo(글자·문단·테두리·글꼴) → 본문    │
 │                .hwpx : ZIP → header.xml(모양표) + section*.xml            │
 │                edit  : 문단/칸 글 고치기 · 서식 · 문단 넣기/지우기          │
 │                write : 표준 .hwpx(ZIP + OWPML XML) 쓰기                    │
 │                직접 구현: FAT/MiniFAT, ZIP 읽기·쓰기, XML, BMP, CRC32       │
 └─────────────────────────────────────────────────────────────────────────┘
```

## v1.1.3 에서 고친 것

**취소선·밑줄이 모든 줄에 그어지던 문제**
- 글자 모양(`CHAR_SHAPE`) 속성 비트를 스펙(표 35)대로 `style::CharAttr` 한 곳에서 풉니다 —
  밑줄은 **bit 2~3(종류)**, 취소선은 **bit 18~20** 이 0 이 아닐 때만 그립니다.
  외곽선(8~10)·그림자(11~12)·양각/음각(13·14)·첨자(15·16)를 밑줄·취소선으로 잘못 읽지 않습니다.
- 레코드가 짧아 속성 자리를 읽을 수 없으면 서식을 만들지 않고, 글자 크기는 50~409600(0.5~4096pt)일 때만 받습니다.
- 문단의 글자 모양 경계를 `map`(제어문자 지도)으로 정확히 찾습니다. 글자 밖을 가리키는 위치는 **버리고**,
  제어문자 자리에서 바뀌면 다음 글자부터 적용합니다 — 모양 하나가 문단 끝까지 번지던 문제.
- 글자 모양 표에 없는 아이디가 와도 문서 첫 모양으로 튀지 않고 **그 문단의 기본 모양**을 잇습니다.

**문단 여백·내어쓰기**
- 문단 왼쪽 여백(`marginLeft`)을 줄의 시작 자리에 반영하고, 음수 들여쓰기는 **내어쓰기**로 그립니다
  (①·1.·2. 처럼 번호 뒤 본문이 줄 맞춰 서는 모양).

**`[폭 맞춤]` · `[높이 맞춤]`**
- `[폭 맞춤]`: 쪽 가로가 화면 가로에 꼭 맞습니다(지금까지의 기본).
- `[높이 맞춤]`: 쪽 하나가 화면 높이에 통째로 들어옵니다 — 위아래로 잘리지 않습니다.
  `Layout.pageSize()` 하나가 두 모드의 쪽 크기를 정하고, 화면·시험이 같은 함수를 씁니다.
- 글자 크기(작게/보통/크게)와 함께 쓸 수 있고, 보기 방식은 기기에 남습니다.

**폴드 펼친 화면 `[반반(2쪽) 보기]`**
- 넓은 화면(폭 560dp 이상)에서는 두 쪽을 왼쪽·오른쪽에 나란히 놓고, `[1쪽]/[2쪽]` 버튼으로 바꿉니다.
  사용자가 직접 고르기 전에는 화면 폭을 보고 자동으로 정합니다(접었다 펴면 다시 판단).
- `Layout.arrangeColumns()` 가 쪽 자리만 다시 잡습니다 — 탭 위치도 쪽마다 왼쪽 자리를 빼고 계산합니다.

**위 도구줄이 잘리던 문제**
- 폴드 펼친 화면의 카메라 홈(cutout)만큼 도구줄을 안쪽으로 밀어 `작게`·`편집`·`야간`이 잘리지 않습니다.
- 읽기 도구줄은 가로로 밀려 보이고, 버튼이 잘리는 대신 말줄임으로 남습니다.

## v1.1.2 에서 고친 것

한글 뷰어(47262·47264)와 v1.1.1 화면(47266·47268)을 나란히 놓고 잡은 세 가지입니다.

**머리말이 본문을 덮던 문제**
- 본문은 쪽 위(`padTop`)가 아니라 **0** 에서 그려지고 있었습니다 — 머리말 띠 자리에 표지와 본문 첫 줄이 올라탔습니다.
- 이제 본문은 `bodyTop`(머리말 높이 + 여백) 아래에서 시작하고, 화면·PDF·탭 위치·검색 이동이 모두 같은 기준을 씁니다.
- 머리말 띠의 회색 배경도 원본대로 나옵니다(아래 항목).

**표지 쪽 나눔**
- `PARA_HEADER` 의 12번째 바이트(단 나누기 종류)를 읽어 **쪽 나누기(0x04)** 를 살렸습니다(`"pb": true`). HWPX 는 `pageBreak="1"`.
- 회칙(2027).hwp 는 `< 제1장  총 칙 >` 등 5개 문단에 쪽 나누기가 걸려 있어, 표지는 1쪽에만 남고 제1장은 2쪽부터 시작합니다.

**표 칸 배경 — 테두리/배경 아이디가 1부터 시작**
- `LIST_HEADER` 의 `borderFillId` 는 **1부터** 세는데 0부터 세고 있어 모든 칸이 한 칸씩 밀려 있었습니다.
  (그래서 `회칙` 칸은 채우기 없는 흰 칸인데도 회색 `#808080` 으로 칠해졌고, 머리말 띠는 회색을 잃었습니다.)
- 이제 표지 칸은 **흰 바탕 + 검은 글자**, 머리말·꼬리말 띠는 회색에 검은 글자 — 인쇄본과 같습니다.
- 채우기 종류는 0번 비트(단색)만 봅니다. `fillType == 0`(채우기 없음)이면 배경을 칠하지 않습니다.

## v1.1.1 에서 고친 것

**파랑 `ㅎ HWP` 아이콘 (1안)**
- 2048px 로 크게 그려 LANCZOS 로 줄인 다섯 벌(mdpi 48 ~ xxxhdpi 192).
- `#1976D2` 둥근 바탕 · 접힌 종이(`#BBDEFB`) · 파란 `ㅎ` · `#0D47A1` 띠에 흰 `HWP`.
- `tools/make_icon.py` 하나로 다시 그립니다.

**양쪽 정렬 — 한글처럼**
- 줄을 넘겨 이어지는 줄만 빈칸을 늘려 폭을 채우고, **문단의 마지막 줄과 한 줄짜리 문단은 왼쪽**에 둡니다.
  (`1. 각종 마라톤대회 참가` 처럼 짧은 줄이 좌우로 찢어지던 문제)
- 빈칸이 없는 줄은 늘리지 않고, 한 칸이 지나치게 벌어지면 거기서 멈춥니다.

**본문 글자 크기와 줄 간격**
- 글자 조각이 문서의 pt 값을 그대로 들고 화면에 그려져 **본문이 작고 낱말 사이가 벌어지던 문제**를 고쳤습니다
  — 이제 화면 배율(`unitPerPt`)을 곱한 px 로 재고 그립니다.
- HWP 5.0 `PARA_SHAPE` 의 줄 간격은 **24번 자리(UINT32) 값 하나**만 봅니다.
  (다른 자리를 함께 읽어 회칙의 170% 를 300% 로 부풀리던 문제) 600 이하면 %, 그보다 크면 HWPUNIT 고정값입니다.
- 고정값 줄 간격(`FIXED`)도 지원하고, `.hwpx` 로 저장할 때 그대로 씁니다.

**표 칸 배경과 글자 대비**
- `BORDER_FILL` 을 제대로 읽습니다 — 테두리 하나가 6바이트(종류·굵기·색)씩 이어지고, 채우기는 그 뒤 32바이트 자리.
  (테두리 색이 `#010100` 같은 값으로 어긋나던 문제)
- 진한 칸 배경 위의 어두운 글자는 종이색 글자로 바꿔 읽히게 합니다(야간 모드 포함).

## v1.1.0 에서 늘어난 것

**읽기 — 원본 서식을 그대로**
- 용지 크기·상하좌우 여백(`pagePr`/`PAGE_DEF`), 가로/세로, 제본 여백
- 문단: 정렬(양쪽·왼쪽·가운데·오른쪽), 들여쓰기·좌우 여백, 문단 위/아래 간격, **줄 간격(%)**
- 글자: 크기(pt), **굵게·기울임·밑줄·취소선**, **글자 색(RGB)**, **음영 색**, 명조/고딕 계열
- 표: **칸 배경색(음영)**, **테두리 종류·굵기·색(방향별)**, **칸 안쪽 여백**, **세로 정렬**,
  병합(`colSpan`/`rowSpan`), **열 폭 비율**, 칸 사이 여백
- **머리말·꼬리말**, **쪽 번호**(자동 번호), **글상자 안 글**, 내장 그림(원본 크기·위치)

**편집 — Rust 가 문서를 고칩니다**
- 문단 추가·수정·삭제, **표 칸 글자 직접 수정**
- 글자 크기/굵게/기울임/밑줄/취소선/색/음영/글꼴 계열, 문단 정렬
- 실행 취소(문서 스냅샷 40단계)

**저장 — 표준 `.hwpx`**
- `mimetype`(비압축 첫 항목) + `version.xml` + `settings.xml` + `META-INF/*` +
  `Contents/content.hpf` + `Contents/header.xml`(글자·문단·테두리 모양표) +
  `Contents/section0.xml` + `BinData/*`
- 원본이 `.hwpx` 면 우리가 다시 쓰지 않는 항목(미리보기 등)은 그대로 옮깁니다.
- 구형 `.hwp` 를 고쳐도 표준 `.hwpx` 로 저장하고, **새 빈 문서**(A4)도 만들 수 있습니다.

**화면**
- `[읽기 / 편집]` 전환, `[새 문서]`
- 편집 모드에서 문단·표 칸을 **탭** → 글 고치기, 하단 서식 바
  `[B] [I] [U] [색] [가-] [가+] [정렬] [+문단] [문단−] [실행취소]`
- `[HWPX로 저장]`, `[PDF로 저장]`, `[검색]`, `[야간]`, 글자 크기 3단계
- v1.0.0 에서 긴 표가 쪽을 넘길 때 맨 아랫줄 글자가 겹치던 문제를 고쳤습니다
  (칸 높이 = 글 줄 높이 + 안쪽 여백, 그리고 칸 사각형 안으로 그리기를 자름).

## 형식별로 읽는 것

| | `.hwp` (HWP 5.0) | `.hwpx` (HWPX) |
|---|---|---|
| 그릇 | OLE2 복합문서 (512/4096 섹터, FAT·MiniFAT·DIFAT) | ZIP (중앙 디렉토리, stored/deflate) |
| 본문 | `BodyText/Section*` → deflate → 레코드 | `Contents/section*.xml` |
| 문단 | `PARA_HEADER`(모양 ID)·`PARA_TEXT`(UTF-16LE) | `<hp:p paraPrIDRef>` · `<hp:run charPrIDRef>` |
| 글자 모양 | `CHAR_SHAPE` 72바이트(속성 비트·색·음영·글꼴 ID) | `<hh:charPr>`(height·bold·italic·underline·strikeout·textColor·shadeColor·fontRef) |
| 문단 모양 | `PARA_SHAPE`(정렬·여백·들여쓰기·위아래·줄 간격) | `<hh:paraPr>`(align·margin·lineSpacing) |
| 테두리/배경 | `BORDER_FILL`(방향별 종류·굵기·색 + 단색 채우기) | `<hh:borderFill>` + `<hc:winBrush faceColor>` |
| 표 | `CTRL 'tbl '` → `TABLE` → `LIST_HEADER`(셀 주소·병합·폭·여백·테두리 ID·세로 정렬) | `<hp:tbl>` → `<hp:tc>`(cellAddr·cellSpan·cellSz·cellMargin·subList vertAlign) |
| 그림 | `SHAPE_COMPONENT_PICTURE` → `BinData/BIN%04d.*` | `<hp:pic>` → `<hc:img binaryItemIDRef>` + `content.hpf` |
| 머리말/꼬리말 | `CTRL 'head'/'foot'` → 문단 리스트 | `<hp:header>`/`<hp:footer>` → `subList` |
| 글상자 | `CTRL 'gso '` 아래 문단 | `<hp:drawText>` → `subList` |
| 쪽 번호 | `CTRL 'pgnp'` | `<hp:autoNum numType="PAGE">` |
| 용지 | `PAGE_DEF`(40바이트) | `<hp:pagePr>` + `<hp:margin>` |

HWPX 는 ZIP 안 XML 을, HWP 는 레코드 나무를 직접 따라갑니다. 두 형식 모두 **외부 라이브러리 없이**
직접 쓴 파서이고, 압축만 `flate2`(순수 Rust 백엔드)를 씁니다.

## 폴더

```
app/src/com/hsh/hwpviewer/   Java 화면·모델 (AndroidX 없음)
  MainActivity · ViewerActivity · DocView · Layout · PagePainter
  Doc · Json · Search · Hit · HwpCore · PdfExport · Store · Ui
app/res, app/AndroidManifest.xml, app/hwpviewer.keystore
rust/hwp-core/src/           파서·편집·저장
  lib.rs(구조·JSON) · hwp.rs · hwpx.rs · edit.rs · hwpx_write.rs
  style.rs(색·선·글꼴) · zipwrite.rs(ZIP 쓰기) · cfb.rs · zip.rs · xml.rs · bmp.rs
rust/hwp-jni/src/lib.rs      JNI 다리 (열기·그림·편집·실행취소·저장)
rust/hwp-core/tests/         실제 문서 시험 29개
tools/jnitest/               JNI 경계 시험 38개 (호스트 JVM + .so)
tools/unittest/              JSON·구조·서식·배치·정렬·탭·검색 시험 86개 (순수 Java)
tools/preview.py             미리보기 4컷 (진짜 코어 결과로 그림)
tools/pack_apk.py            APK 묶기 (resources.arsc 는 ZIP_STORED 유지)
tools/verify_all.sh          위 시험을 한 번에
samples/                     시험용 실제 문서 5개 (회칙·공고문·신청서)
build.sh                     aapt2 → javac → d8 → pack → zipalign → apksigner
```

## 빌드·검증

```sh
sh build.sh              # → dist/hwp-viewer-1.1.3.apk  (Rust + 앱 + 릴리스 서명)
sh build.sh --no-rust    # 앱만 다시
sh tools/verify_all.sh   # Rust 34 · JNI 35 · Java 86 · APK 확인
python3 tools/preview.py # → downloads/hwp-viewer-1.1.3-preview.png
```

서명: `app/hwpviewer.keystore` (alias `hwpviewer`), `versionCode 4`, `versionName 1.1.3`,
minSdk 30 / targetSdk 34, `arm64-v8a`.
APK 는 `resources.arsc` 를 **비압축(ZIP_STORED)** 으로 넣고 `zipalign -f 4` 하므로 Android 11+ 에 설치됩니다.

| | 크기 |
|---|---|
| Rust 코어 `libhwpviewer.so` (arm64-v8a) | **632 KB** (647,600 bytes) |
| APK 전체 | **409 KB** |
| `classes.dex` | 94 KB |

## 시험이 확인하는 것

- 회칙(2027)을 **hwp·hwpx 두 형식으로** 열어 본문이 95% 이상 같은지, 용지(A4)·여백·줄 간격
- 글자 서식: 크기 여러 가지, 색, 굵게, 밑줄, 음영, 명조/고딕 구분
- 표 서식: 칸 여백·테두리(방향별)·배경색·세로 정렬·병합·열 폭
- 머리말/꼬리말 글과 쪽 번호 자리
- 그림: 압축된 `BIN0001.bmp` → RGBA, HWPX 내장 PNG, BMP 인코더(저장용) 왕복
- 제어문자 정리, 손상·빈 파일·HTML·잘린 파일에서 **panic 없이** 한국어 안내
- 암호 문서 플래그 감지, 배포용 문서 안내
- 지면 배치: 줄 나눔, 쪽 넘김, 표 행 나눔, 줄 간격이 쪽 수를 바꾸는지, 칸 높이가 글자를 담는지
- 탭 위치: 문단·표 칸을 정확히 집는지, 그 길(`b1:c0,0`)로 글을 찾는지
- **편집 → `.hwpx` 저장 → 다시 열기**: 고친 글·굵게·색·크기·정렬이 살아 있고 표·칸 수가 그대로인지
- `.hwp` → `.hwpx` 변환 저장 후 본문 95% 유지, 새 빈 문서 왕복

## 알려진 한계

- 암호 문서와 배포용(보안) 문서는 열지 않고 안내만 합니다.
- HWP 3.x 이하, HML, ODT 는 지원하지 않습니다.
- 각주·미주·수식·차트·OLE 개체는 글자만 남기고 모양은 그리지 않습니다.
- 저장할 때 **글상자는 안의 문단으로 펼쳐** 씁니다(글은 잃지 않지만 상자 모양은 사라집니다).
- 여러 구역(섹션)이 있는 문서는 첫 구역의 용지 설정으로 한 파일에 모아 씁니다.
- `.hwp` 그림은 문서 안 `BinData` 순서와 그림 개체의 아이디로 짝을 맞춥니다(그림이 아주 많은 문서에서
  순서가 어긋날 수 있음). 스캔 문서의 글자는 OCR 하지 않습니다.
- 편집은 글자·문단 서식까지입니다. 표를 새로 만들거나 칸을 합치고 나누는 일은 하지 않습니다.
