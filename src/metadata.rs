//! Lossless metadata removal for JPEG and PNG.
//!
//! The image data is never decoded or re-encoded: JPEG APP1/COM segments and
//! PNG text/time/eXIf chunks are skipped while everything else is copied
//! byte-for-byte. The EXIF orientation tag is preserved (JPEG only) so the
//! sanitized copy still displays upright.

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

pub(crate) fn strip_metadata(input: &Path, output: &Path, orientation: u32) -> io::Result<()> {
    let extension = input
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase());

    let mut reader = BufReader::new(File::open(input)?);

    match extension.as_deref() {
        Some("jpg" | "jpeg") => {
            let mut writer = BufWriter::new(File::create(output)?);
            strip_jpeg(&mut reader, &mut writer, orientation)
        }
        Some("png") => {
            let mut writer = BufWriter::new(File::create(output)?);
            strip_png(&mut reader, &mut writer)
        }
        _ => Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "only JPEG and PNG metadata can be stripped",
        )),
    }
}

/// Builds the output path next to the original, never overwriting it.
pub(crate) fn clean_output_path(source: &Path) -> PathBuf {
    let stem = source
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .filter(|stem| !stem.is_empty())
        .unwrap_or_else(|| "image".to_string());
    let extension = source
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("png")
        .to_string();
    let parent = source.parent().map(Path::to_path_buf).unwrap_or_default();

    let mut candidate = parent.join(format!("{stem}-clean.{extension}"));
    let mut counter = 2;
    while candidate.exists() && counter < 1000 {
        candidate = parent.join(format!("{stem}-clean-{counter}.{extension}"));
        counter += 1;
    }
    candidate
}

fn strip_jpeg<R: Read, W: Write>(
    reader: &mut R,
    writer: &mut W,
    orientation: u32,
) -> io::Result<()> {
    let mut soi = [0u8; 2];
    reader.read_exact(&mut soi)?;
    if soi != [0xFF, 0xD8] {
        return Err(invalid_data("not a JPEG file"));
    }
    writer.write_all(&soi)?;

    // Keep only the orientation tag when the image needs rotating, so the
    // sanitized file still renders upright without any other metadata.
    if (2..=8).contains(&orientation) {
        writer.write_all(&minimal_exif_app1(orientation))?;
    }

    loop {
        let marker = read_marker(reader)?;
        match marker {
            0xD8 => return Err(invalid_data("unexpected SOI marker")),
            0xDA => {
                // Copy the scan header, then everything up to EOF verbatim.
                copy_segment(reader, writer, marker)?;
                io::copy(reader, writer)?;
                return Ok(());
            }
            0xD9 => {
                writer.write_all(&[0xFF, 0xD9])?;
                return Ok(());
            }
            // APP1 (EXIF/XMP) and COM carry the private metadata: drop them.
            0xE1 | 0xFE => {
                let length = read_segment_length(reader)?;
                skip_exact(reader, (length - 2) as u64)?;
            }
            // Standalone markers have no payload.
            0x01 | 0xD0..=0xD7 => writer.write_all(&[0xFF, marker])?,
            _ => copy_segment(reader, writer, marker)?,
        }
    }
}

fn strip_png<R: Read, W: Write>(reader: &mut R, writer: &mut W) -> io::Result<()> {
    let mut signature = [0u8; 8];
    reader.read_exact(&mut signature)?;
    if signature != [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        return Err(invalid_data("not a PNG file"));
    }
    writer.write_all(&signature)?;

    loop {
        let mut header = [0u8; 8];
        reader.read_exact(&mut header)?;
        let length = u32::from_be_bytes(header[..4].try_into().unwrap()) as u64;
        let chunk: [u8; 4] = header[4..8].try_into().unwrap();
        let is_metadata = matches!(&chunk, b"tEXt" | b"zTXt" | b"iTXt" | b"eXIf" | b"tIME");

        if !is_metadata {
            writer.write_all(&header)?;
            copy_exact(reader, writer, length)?;
        } else {
            skip_exact(reader, length)?;
        }

        // CRC over the chunk type and payload.
        let mut crc = [0u8; 4];
        reader.read_exact(&mut crc)?;
        if !is_metadata {
            writer.write_all(&crc)?;
        }

        if &chunk == b"IEND" {
            return Ok(());
        }
    }
}

fn read_marker<R: Read>(reader: &mut R) -> io::Result<u8> {
    let mut byte = [0u8; 1];
    loop {
        reader.read_exact(&mut byte)?;
        if byte[0] != 0xFF {
            continue;
        }
        loop {
            reader.read_exact(&mut byte)?;
            match byte[0] {
                0xFF => continue,
                // Byte-stuffing cannot appear outside scan data; treat as filler.
                0x00 => continue,
                marker => return Ok(marker),
            }
        }
    }
}

fn read_segment_length<R: Read>(reader: &mut R) -> io::Result<u16> {
    let mut bytes = [0u8; 2];
    reader.read_exact(&mut bytes)?;
    let length = u16::from_be_bytes(bytes);
    if length < 2 {
        return Err(invalid_data("invalid JPEG segment length"));
    }
    Ok(length)
}

fn copy_segment<R: Read, W: Write>(reader: &mut R, writer: &mut W, marker: u8) -> io::Result<()> {
    let length = read_segment_length(reader)?;
    writer.write_all(&[0xFF, marker])?;
    writer.write_all(&length.to_be_bytes())?;
    copy_exact(reader, writer, (length - 2) as u64)
}

fn copy_exact<R: Read, W: Write>(reader: &mut R, writer: &mut W, length: u64) -> io::Result<()> {
    let copied = io::copy(&mut reader.take(length), writer)?;
    if copied != length {
        return Err(invalid_data("unexpected end of file"));
    }
    Ok(())
}

fn skip_exact<R: Read>(reader: &mut R, length: u64) -> io::Result<()> {
    let copied = io::copy(&mut reader.take(length), &mut io::sink())?;
    if copied != length {
        return Err(invalid_data("unexpected end of file"));
    }
    Ok(())
}

/// Smallest EXIF APP1 segment containing a single Orientation tag.
fn minimal_exif_app1(orientation: u32) -> Vec<u8> {
    let mut payload = Vec::with_capacity(32);
    payload.extend_from_slice(b"Exif\0\0");
    payload.extend_from_slice(b"II\x2A\x00");
    payload.extend_from_slice(&8u32.to_le_bytes());
    payload.extend_from_slice(&1u16.to_le_bytes());
    payload.extend_from_slice(&0x0112u16.to_le_bytes());
    payload.extend_from_slice(&3u16.to_le_bytes());
    payload.extend_from_slice(&1u32.to_le_bytes());
    payload.extend_from_slice(&(orientation as u16).to_le_bytes());
    payload.extend_from_slice(&[0, 0]);
    payload.extend_from_slice(&0u32.to_le_bytes());

    let mut segment = Vec::with_capacity(payload.len() + 4);
    segment.extend_from_slice(&[0xFF, 0xE1]);
    segment.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
    segment.extend_from_slice(&payload);
    segment
}

fn invalid_data(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests {
    use super::{clean_output_path, minimal_exif_app1, strip_jpeg, strip_png};
    use image::GenericImageView;
    use std::io::Cursor;

    fn strip_jpeg_bytes(bytes: &[u8], orientation: u32) -> Vec<u8> {
        let mut output = Vec::new();
        strip_jpeg(&mut Cursor::new(bytes), &mut output, orientation).expect("strip jpeg");
        output
    }

    fn jpeg_with_app1() -> Vec<u8> {
        let mut bytes = vec![0xFF, 0xD8];
        // APP0 (JFIF) must be kept.
        bytes.extend_from_slice(&[0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00]);
        // APP1 (private metadata) must be dropped.
        bytes.extend_from_slice(&[0xFF, 0xE1, 0x00, 0x06, b's', b'e', b'c', b'r']);
        // COM must be dropped.
        bytes.extend_from_slice(&[0xFF, 0xFE, 0x00, 0x04, b'h', b'i']);
        // SOS header followed by entropy data containing a stuffed 0xFF00.
        bytes.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x04, 0x01, 0x02]);
        bytes.extend_from_slice(&[0x12, 0x34, 0xFF, 0x00, 0x56]);
        bytes.extend_from_slice(&[0xFF, 0xD9]);
        bytes
    }

    #[test]
    fn jpeg_drops_app1_and_com_but_keeps_image_data() {
        let input = jpeg_with_app1();
        let output = strip_jpeg_bytes(&input, 1);

        assert!(!output.windows(4).any(|w| w == b"secr"));
        assert_eq!(&output[..2], &[0xFF, 0xD8]);
        // APP0 kept.
        assert_eq!(&output[2..4], &[0xFF, 0xE0]);
        // Scan data and EOI preserved.
        assert!(output.ends_with(&[0x12, 0x34, 0xFF, 0x00, 0x56, 0xFF, 0xD9]));
        // No orientation tag injected when the image is already upright.
        assert!(!output.windows(2).any(|w| w == [0xFF, 0xE1].as_slice()));
    }

    #[test]
    fn jpeg_keeps_only_orientation_when_rotated() {
        let input = jpeg_with_app1();
        let output = strip_jpeg_bytes(&input, 6);

        let exif = exif::Reader::new()
            .read_from_container(&mut Cursor::new(&output))
            .expect("clean JPEG still has valid EXIF");
        let orientation = exif
            .get_field(exif::Tag::Orientation, exif::In::PRIMARY)
            .and_then(|field| field.value.get_uint(0));
        assert_eq!(orientation, Some(6));

        // The original metadata payload is gone.
        assert!(!output.windows(4).any(|w| w == b"secr"));
    }

    #[test]
    fn strips_real_fixture_without_touching_pixels() {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/exif_orientation_6.jpg");
        let dir = std::env::temp_dir().join(format!("lumaview_strip_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let output = dir.join("clean.jpg");

        let orientation = crate::image_io::read_orientation(&source);
        super::strip_metadata(&source, &output, orientation).expect("strip fixture");

        assert_eq!(crate::image_io::read_orientation(&output), 6);

        let original = image::open(&source).expect("decode original");
        let clean = image::open(&output).expect("decode clean copy");
        assert_eq!(original.dimensions(), clean.dimensions());
        assert_eq!(
            original.to_rgba8().into_raw(),
            clean.to_rgba8().into_raw(),
            "pixels must survive metadata stripping"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unsupported_metadata_strip_leaves_no_output_file() {
        let dir = std::env::temp_dir().join(format!(
            "lumaview_strip_unsupported_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("photo.webp");
        std::fs::write(&source, b"x").unwrap();
        let output = dir.join("photo-clean.webp");

        let error = super::strip_metadata(&source, &output, 1).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::Unsupported);
        assert!(!output.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn minimal_exif_segment_has_valid_header() {
        let segment = minimal_exif_app1(8);
        assert_eq!(&segment[..2], &[0xFF, 0xE1]);
        let length = u16::from_be_bytes([segment[2], segment[3]]) as usize;
        assert_eq!(length + 2, segment.len());
    }

    fn png_chunk(chunk: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        bytes.extend_from_slice(chunk);
        bytes.extend_from_slice(payload);
        bytes.extend_from_slice(&[0, 0, 0, 0]); // CRC placeholder
        bytes
    }

    #[test]
    fn png_drops_metadata_chunks_and_keeps_image_chunks() {
        let mut input = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        input.extend_from_slice(&png_chunk(
            b"IHDR",
            &[0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0],
        ));
        input.extend_from_slice(&png_chunk(b"tEXt", b"GPS=52.5,13.4"));
        input.extend_from_slice(&png_chunk(b"eXIf", b"camera serial"));
        input.extend_from_slice(&png_chunk(b"IDAT", &[1, 2, 3, 4]));
        input.extend_from_slice(&png_chunk(b"tIME", &[7, 232, 12, 1, 0, 0, 0]));
        input.extend_from_slice(&png_chunk(b"IEND", &[]));

        let mut output = Vec::new();
        strip_png(&mut Cursor::new(&input), &mut output).expect("strip png");

        assert!(!output.windows(4).any(|w| w == b"GPS="));
        assert!(!output.windows(4).any(|w| w == b"eXIf"));
        assert!(!output.windows(4).any(|w| w == b"tIME"));
        assert!(output.windows(4).any(|w| w == b"IHDR"));
        assert!(output.windows(4).any(|w| w == b"IDAT"));
        assert!(output.windows(4).any(|w| w == b"IEND"));
        assert_eq!(&output[..8], &input[..8]);
    }

    #[test]
    fn clean_output_path_never_overwrites() {
        let dir = std::env::temp_dir().join(format!(
            "lumaview_clean_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("photo.jpg");
        std::fs::write(&source, b"x").unwrap();

        let first = clean_output_path(&source);
        assert_eq!(first.file_name().unwrap(), "photo-clean.jpg");
        std::fs::write(&first, b"x").unwrap();

        let second = clean_output_path(&source);
        assert_eq!(second.file_name().unwrap(), "photo-clean-2.jpg");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "manual performance check"]
    fn strip_large_jpeg_performance() {
        let dir = std::env::temp_dir().join(format!("lumaview_perf_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("large.jpg");
        let output = dir.join("large-clean.jpg");

        let image = image::RgbImage::from_fn(4000, 3000, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, 64])
        });
        image.save(&source).expect("encode benchmark jpeg");
        let input_bytes = std::fs::metadata(&source).unwrap().len();

        let started = std::time::Instant::now();
        super::strip_metadata(&source, &output, 1).expect("strip benchmark jpeg");
        let elapsed = started.elapsed();
        let output_bytes = std::fs::metadata(&output).unwrap().len();

        println!(
            "strip 12MP JPEG: {} ms, {:.1} MB -> {:.1} MB",
            elapsed.as_millis(),
            input_bytes as f64 / (1024.0 * 1024.0),
            output_bytes as f64 / (1024.0 * 1024.0)
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
