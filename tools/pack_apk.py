#!/usr/bin/env python3
"""aapt2 가 만든 기본 APK 에 classes.dex 와 Rust 라이브러리를 넣는다.

사용법: pack_apk.py <base.apk> <classes.dex> <libhwpviewer.so> <out.apk>
"""
import sys
import zipfile

STAMP = (2026, 12, 8, 1, 0, 0)


def main():
    if len(sys.argv) != 5:
        print("사용법: pack_apk.py <base.apk> <classes.dex> <lib.so> <out.apk>")
        return 2
    base, dex, so, out = sys.argv[1:]
    src = zipfile.ZipFile(base)
    dst = zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED)
    for info in src.infolist():
        data = src.read(info.filename)
        entry = zipfile.ZipInfo(info.filename, date_time=STAMP)
        entry.compress_type = (
            zipfile.ZIP_STORED if info.filename == "resources.arsc" else zipfile.ZIP_DEFLATED
        )
        dst.writestr(entry, data)
    src.close()

    entry = zipfile.ZipInfo("classes.dex", date_time=STAMP)
    entry.compress_type = zipfile.ZIP_DEFLATED
    with open(dex, "rb") as handle:
        dst.writestr(entry, handle.read())

    entry = zipfile.ZipInfo("lib/arm64-v8a/libhwpviewer.so", date_time=STAMP)
    entry.compress_type = zipfile.ZIP_DEFLATED
    with open(so, "rb") as handle:
        dst.writestr(entry, handle.read())

    dst.close()
    print("packed", out, "from", base)
    return 0


if __name__ == "__main__":
    sys.exit(main())
