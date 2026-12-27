//! 표준 샘플을 고정 시점으로 렌더해 PNG로 저장한다.
//!
//! `cargo run -p dodo-render --example render_previews -- docs/renders`

use dodo_render::GpuOptions;
use dodo_render::offscreen::Offscreen;
use dodo_render::preview::Preview;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "docs/renders".into()));
    std::fs::create_dir_all(&dir)?;
    let mut target = Offscreen::new(GpuOptions { msaa: false })?;
    let info = target.renderer.gpu.adapter.get_info();
    println!(
        "어댑터 {} ({:?}), 색상 {:?}, 깊이 {:?}, {}x",
        info.name,
        info.backend,
        target.renderer.format(),
        target.renderer.depth_format(),
        target.renderer.samples()
    );
    let preview = Preview::default();
    for (name, image) in
        [("preview_2d.png", preview.render_2d(&mut target)?), ("preview_3d.png", preview.render_3d(&mut target)?)]
    {
        let path = dir.join(name);
        image::save_buffer(&path, &image.rgba, image.width, image.height, image::ColorType::Rgba8)?;
        println!("{} ({}×{})", path.display(), image.width, image.height);
    }
    Ok(())
}
