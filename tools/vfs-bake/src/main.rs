use anyhow::{Context, Result, bail, ensure};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};
use vfs_bake::{
    detail, glb, pavement,
    texture::{self, TextureKind},
};
const HELP: &str = "vfs-bake texture --kind color|normal <source.png> <output.ktx2>\nvfs-bake gltf --interaction-map <map.toml> <source.glb> <output.glb>\nvfs-bake pavement --source <osm.json> --config <airport.json> <output.json>\nvfs-bake detail --config <detail.toml> --sources <dir> <output.ktx2>";
fn read(path: &Path) -> Result<Vec<u8>> {
    let file = fs::File::open(path).with_context(|| format!("open {}", path.display()))?;
    ensure!(file.metadata()?.len() <= 256 * 1024 * 1024, "input exceeds 256 MiB");
    let mut bytes = Vec::new();
    std::io::Read::take(file, 256 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 256 * 1024 * 1024, "input exceeds 256 MiB");
    Ok(bytes)
}
fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let parent = path.parent().filter(|x| !x.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let temp = parent.join(format!(
        ".vfs-bake-{}-{}.partial",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
    let result = (|| -> Result<()> {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path).with_context(|| format!("publish {}", path.display()))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}
fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || (args.len() == 1 && ["--help", "-h"].contains(&args[0].as_str())) {
        println!("{HELP}");
        return Ok(());
    }
    match args[0].as_str() {
        "texture" => {
            ensure!(args.len() == 5 && args[1] == "--kind", "{HELP}");
            let kind = match args[2].as_str() {
                "color" => TextureKind::Color,
                "normal" => TextureKind::Normal,
                _ => bail!("texture kind must be color or normal"),
            };
            let bytes = read(Path::new(&args[3]))?;
            let image = texture::decode_png(&bytes)?;
            let (width, height) = (image.width, image.height);
            let baked = texture::bake(image, kind)?;
            write(Path::new(&args[4]), &baked)?;
            println!("{}: {width}x{height}, {:?}, {} bytes", args[4], kind.format(), baked.len());
        }
        "pavement" => {
            ensure!(args.len() == 6 && args[1] == "--source" && args[3] == "--config", "{HELP}");
            let source = read(Path::new(&args[2]))?;
            let config = read(Path::new(&args[4]))?;
            let baked = pavement::bake(&source, &config)?;
            write(Path::new(&args[5]), &baked)?;
            println!("{}: {} bytes of offline pavement data", args[5], baked.len());
        }
        "detail" => {
            ensure!(args.len() == 6 && args[1] == "--config" && args[3] == "--sources", "{HELP}");
            let config = detail::Config::parse(std::str::from_utf8(&read(Path::new(&args[2]))?)?)?;
            let sources = Path::new(&args[4]);
            let mut layers = Vec::new();
            for layer in &config.layer {
                let image = |kind: &str| -> Result<detail::Rgb> {
                    let path = sources.join(&layer.asset).join(format!("{}_1K-JPG_{kind}.jpg", layer.asset));
                    detail::decode_jpeg(&read(&path)?).with_context(|| format!("{}", path.display()))
                };
                layers.push((layer.name.clone(), detail::layer(&image("Color")?, &image("NormalGL")?)?));
            }
            let baked = detail::bake(&layers)?;
            write(Path::new(&args[5]), &baked)?;
            println!("{}: {} layers of {} px, {} bytes", args[5], layers.len(), detail::SIZE, baked.len());
        }
        "gltf" => {
            ensure!(args.len() == 5 && args[1] == "--interaction-map", "{HELP}");
            let map = read(Path::new(&args[2]))?;
            let map = std::str::from_utf8(&map).context("interaction map must be UTF-8")?;
            let bytes = read(Path::new(&args[3]))?;
            let validation = glb::validate(&bytes, map)?;
            write(Path::new(&args[4]), &bytes)?;
            println!(
                "{}: {} nodes, {} interactive controls; GLB bytes preserved",
                args[4], validation.nodes, validation.controls
            );
        }
        _ => bail!("{HELP}"),
    }
    Ok(())
}
fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("vfs-bake: {error:#}");
            std::process::ExitCode::FAILURE
        }
    }
}
