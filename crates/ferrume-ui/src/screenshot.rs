use std::fs::File;
use std::io::{self, BufWriter};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use ferrume_gfx::Image;

pub(crate) fn save(image: &Image, directory: &Path) -> io::Result<PathBuf> {
    let timestamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let path = directory.join(format!("ferrume-{timestamp}.png"));
    let file = File::create_new(&path)?;
    if let Err(error) = encode(image, file) {
        let _ = std::fs::remove_file(&path);
        return Err(io::Error::other(error));
    }
    Ok(path)
}

fn encode(image: &Image, file: File) -> Result<(), png::EncodingError> {
    let mut encoder = png::Encoder::new(
        BufWriter::new(file),
        image.width() as u32,
        image.height() as u32,
    );
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header()?;
    let rgba: Vec<_> = image
        .pixels()
        .iter()
        .flat_map(|pixel| pixel.rotate_left(8).to_be_bytes())
        .collect();
    writer.write_image_data(&rgba)?;
    writer.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshot_round_trips_canvas_dimensions_and_argb() {
        let image = Image::from_argb(2, 1, &[0xff123456, 0x78abcdef], true).unwrap();
        let path = save(&image, &std::env::temp_dir()).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        let decoded = Image::decode(&bytes).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (2, 1));
        assert_eq!(decoded.pixels(), image.pixels());
    }
}
