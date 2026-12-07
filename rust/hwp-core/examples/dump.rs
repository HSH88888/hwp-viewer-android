//! 문서 하나를 읽어 글·구조를 확인하는 손잡이 (시험·검증용).
//!
//! ```sh
//! cargo run --example dump -- ../../samples/rules.hwp          # 본문 글
//! cargo run --example dump -- ../../samples/rules.hwp --json    # 구조 JSON
//! ```

fn main() {
    let mut args = std::env::args().skip(1);
    let path = match args.next() {
        Some(value) => value,
        None => {
            eprintln!("사용법: dump <문서> [--json] [--stats]");
            std::process::exit(2);
        }
    };
    let flags: Vec<String> = args.collect();
    let data = match std::fs::read(&path) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("읽기 실패: {error}");
            std::process::exit(2);
        }
    };
    match hwp_core::open(&data) {
        Ok(doc) => {
            if flags.iter().any(|f| f == "--json") {
                println!("{}", doc.to_json());
                return;
            }
            if flags.iter().any(|f| f == "--stats") {
                let (paras, tables, images) = doc.stats();
                println!(
                    "format={} version={} title={:?} paras={} tables={} images={}",
                    doc.format, doc.version, doc.title, paras, tables, images
                );
                for image in &doc.images {
                    println!("  image {} {}x{} {:?} {} bytes", image.id, image.w, image.h, image.kind, image.data.len());
                }
                return;
            }
            print!("{}", doc.plain_text());
        }
        Err(error) => {
            eprintln!("실패: {}", error.message);
            std::process::exit(1);
        }
    }
}
