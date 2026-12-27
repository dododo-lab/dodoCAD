//! 앱에 넣는 새 도면과 표준 샘플 문서를 만든다.
//!
//! `cargo run -p dodo-core --example export_assets -- android/app/src/main/assets`

use dodo_core::{Document, json_io, sample};
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = PathBuf::from(std::env::args().nth(1).ok_or("출력 폴더를 지정하세요")?);
    std::fs::create_dir_all(&dir)?;
    for (name, doc) in [("new.dodo.json", Document::new("새 도면")), ("Bracket_01.dodo.json", sample::bracket())] {
        std::fs::write(dir.join(name), json_io::save(&doc)?)?;
        println!("{}", dir.join(name).display());
    }
    Ok(())
}
