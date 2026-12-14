//! Shared sample builder for the executable example and acceptance test.
//! javac reads FerruME's actual generated API; the JAR contains application code only.

use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use ferrume_jvm::classloader::ClassLoader;
use ferrume_jvm::interpreter::{Vm, native};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

pub fn build(directory: &Path) -> Result<PathBuf, Box<dyn Error>> {
    build_demo(directory, "canvas", "CanvasDemo", "Canvas")
}

pub fn build_demo(
    directory: &Path,
    folder: &str,
    class: &str,
    title: &str,
) -> Result<PathBuf, Box<dyn Error>> {
    let sdk = directory.join("sdk");
    let classes = directory.join("classes");
    fs::create_dir_all(&classes)?;
    let mut loader = ClassLoader::with_bundled_system_lib();
    let mut vm = Vm::new(&mut loader);
    native::register_minimal_natives(&mut vm);
    ferrume_midp::lcdui::register(&mut vm)?;
    ferrume_midp::rms::register(&mut vm, None)?;
    for name in [
        "javax/microedition/midlet/MIDlet",
        "javax/microedition/lcdui/Display",
        "javax/microedition/lcdui/Displayable",
        "javax/microedition/lcdui/Canvas",
        "javax/microedition/lcdui/Graphics",
        "javax/microedition/lcdui/Image",
        "javax/microedition/lcdui/Font",
        "javax/microedition/lcdui/Screen",
        "javax/microedition/lcdui/Item",
        "javax/microedition/lcdui/Form",
        "javax/microedition/lcdui/List",
        "javax/microedition/lcdui/Choice",
        "javax/microedition/lcdui/ChoiceGroup",
        "javax/microedition/lcdui/Gauge",
        "javax/microedition/lcdui/DateField",
        "javax/microedition/lcdui/TextBox",
        "javax/microedition/lcdui/TextField",
        "javax/microedition/lcdui/Alert",
        "javax/microedition/lcdui/AlertType",
        "javax/microedition/lcdui/Command",
        "javax/microedition/lcdui/CommandListener",
        "javax/microedition/lcdui/game/GameCanvas",
        "javax/microedition/lcdui/game/Layer",
        "javax/microedition/lcdui/game/LayerManager",
        "javax/microedition/lcdui/game/Sprite",
        "javax/microedition/lcdui/game/TiledLayer",
        "javax/microedition/rms/RecordStore",
        "javax/microedition/rms/RecordEnumeration",
        "javax/microedition/rms/RecordComparator",
        "javax/microedition/rms/RecordFilter",
        "javax/microedition/rms/RecordStoreException",
    ] {
        let path = sdk.join(format!("{name}.class"));
        fs::create_dir_all(path.parent().ok_or("class path has no parent")?)?;
        fs::write(
            path,
            vm.loader_mut()
                .system_class_bytes(name)
                .ok_or("missing generated API")?,
        )?;
    }
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../samples/{folder}/{class}.java"));
    let output = Command::new("javac")
        .args(["--release", "8", "-Xlint:-options", "-classpath"])
        .arg(&sdk)
        .arg("-d")
        .arg(&classes)
        .arg(source)
        .output()?;
    if !output.status.success() {
        return Err(format!("javac failed: {}", String::from_utf8_lossy(&output.stderr)).into());
    }
    let jar_path = directory.join(format!("{class}.jar"));
    let mut jar = ZipWriter::new(fs::File::create(&jar_path)?);
    let options = SimpleFileOptions::default();
    jar.start_file("META-INF/MANIFEST.MF", options)?;
    write!(
        jar,
        "Manifest-Version: 1.0\r\nMIDlet-Name: FerruME {title}\r\nMIDlet-Version: 1.0.0\r\nMIDlet-Vendor: FerruME\r\nMIDlet-1: {title} Demo, , sample.{class}\r\nMicroEdition-Configuration: CLDC-1.1\r\nMicroEdition-Profile: MIDP-2.0\r\n\r\n"
    )?;
    let main = format!("sample/{class}.class");
    jar.start_file(&main, options)?;
    jar.write_all(&fs::read(classes.join(main))?)?;
    if class == "GameDemo" {
        let name = "sample/GameDemo$Board.class";
        jar.start_file(name, options)?;
        jar.write_all(&fs::read(classes.join(name))?)?;
    } else if class == "CanvasDemo" {
        let name = "sample/CanvasDemo$DemoCanvas.class";
        jar.start_file(name, options)?;
        jar.write_all(&fs::read(classes.join(name))?)?;
        jar.start_file("badge.png", options)?;
        jar.write_all(&badge_png()?)?;
    }
    jar.finish()?;
    Ok(jar_path)
}

fn badge_png() -> Result<Vec<u8>, Box<dyn Error>> {
    let mut pixels = Vec::new();
    for y in 0..16 {
        for x in 0..16 {
            let rgb = if x < 8 {
                [255, 204, 51]
            } else {
                [51, 204, 238]
            };
            pixels.extend_from_slice(&rgb);
            pixels.push(if x == 0 && y == 0 { 0 } else { 255 });
        }
    }
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 16, 16);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&pixels)?;
    Ok(bytes)
}
