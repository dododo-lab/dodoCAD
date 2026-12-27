//! 표준 샘플 `Bracket_01`을 벡터 PDF로 내보낸다.
//!
//! `cargo run -p dodo-core --example export_pdf_preview -- docs/renders/Bracket_01.pdf`

use dodo_core::{pdf_io, sample};
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = PathBuf::from(std::env::args().nth(1).ok_or("출력 파일을 지정하세요")?);
    let (bytes, warnings) = pdf_io::export(&sample::bracket())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&path, &bytes)?;
    println!("{} ({} 바이트)", path.display(), bytes.len());
    for w in warnings {
        println!("경고: {w}");
    }
    Ok(())
}
