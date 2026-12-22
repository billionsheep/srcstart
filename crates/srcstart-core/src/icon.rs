//! Native icon families from a single project image or a vector monogram.
use crate::{AppManifest, port::fnv1a};
use anyhow::{Context, Result, ensure};
use image::{
    ExtendedColorType, ImageFormat, RgbaImage,
    codecs::ico::{IcoEncoder, IcoFrame},
    imageops,
};
use resvg::{tiny_skia, usvg};
use std::{fs, io::Cursor};

const GLYPHS: [&str; 26] = [
    "M31 73L50 27 69 73M38 58H62",
    "M35 50H53C74 50 73 27 54 27H35V73H55C75 73 75 50 53 50",
    "M68 34C56 19 31 27 31 50S56 81 68 66",
    "M34 27V73H45C76 73 76 27 45 27Z",
    "M65 27H35V73H65M35 50H60",
    "M65 27H35V73M35 50H60",
    "M67 34C55 19 30 27 30 50S53 80 68 68V52H54",
    "M33 27V73M67 27V73M33 50H67",
    "M37 27H63M50 27V73M37 73H63",
    "M63 27V58Q63 74 48 74Q36 74 33 62",
    "M34 27V73M66 27L34 57M48 45L68 73",
    "M36 27V73H66",
    "M27 73V27L50 57 73 27V73",
    "M33 73V27L67 73V27",
    "M50 27C24 27 24 73 50 73S76 27 50 27",
    "M35 73V27H52C73 27 73 54 52 54H35",
    "M49 26C23 26 23 72 49 72S75 26 49 26M55 58L70 75",
    "M35 73V27H52C73 27 73 53 52 53H35M51 53L68 73",
    "M65 32C53 21 33 27 34 39S67 47 66 61S43 78 33 68",
    "M30 27H70M50 27V73",
    "M33 27V56C33 80 67 80 67 56V27",
    "M30 27L50 73 70 27",
    "M25 27L37 73 50 41 63 73 75 27",
    "M33 27L67 73M67 27L33 73",
    "M31 27L50 53 69 27M50 53V73",
    "M34 27H66L34 73H66",
];

fn monogram(name: &str) -> String {
    let glyph = name
        .bytes()
        .find(u8::is_ascii_alphabetic)
        .map(|c| GLYPHS[(c.to_ascii_uppercase() - b'A') as usize])
        .unwrap_or("M37 29L66 50 37 71Z");
    let palette = [
        ("#39aa91", "#125259"),
        ("#8185ee", "#47339b"),
        ("#ed9167", "#ac3846"),
        ("#429fd8", "#154590"),
        ("#ad75df", "#743095"),
        ("#77aa59", "#205742"),
    ];
    let (a, b) = palette[fnv1a(name.as_bytes()) as usize % palette.len()];
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
        <defs><linearGradient id="g" x2="0.35" y2="1">
        <stop stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient></defs>
        <path fill="url(#g)" d="M50 5C88 5 95 12 95 50S88 95 50 95 5 88 5 50 12 5 50 5"/>
        <path d="{glyph}" fill="none" stroke="white" stroke-width="8.5"
            stroke-linejoin="round" stroke-linecap="round"/></svg>"##
    )
}

fn svg(data: &[u8]) -> Result<RgbaImage> {
    let mut resolvers = usvg::Resolvers::default();
    // An icon in an untrusted project must not load arbitrary local files.
    resolvers.image_href.resolve_string = Box::new(|_, _, _| None);
    let tree = usvg::Tree::from_data(data, &usvg::Options::default(), &resolvers)?;
    let size = tree.size();
    let scale = 1024. / size.width().max(size.height());
    let transform = tiny_skia::Transform::from_scale(scale, scale).post_translate(
        (1024. - size.width() * scale) / 2.,
        (1024. - size.height() * scale) / 2.,
    );
    let mut surface = tiny_skia::Pixmap::new(1024, 1024).context("create icon surface")?;
    resvg::render(&tree, transform, &mut surface.as_mut());
    let mut image = RgbaImage::new(1024, 1024);
    for (dst, src) in image.pixels_mut().zip(surface.pixels()) {
        let c = src.demultiply();
        *dst = image::Rgba([c.red(), c.green(), c.blue(), c.alpha()]);
    }
    Ok(image)
}

pub fn render(app: &AppManifest) -> Result<RgbaImage> {
    let Some(path) = &app.icon else {
        return svg(monogram(&app.name).as_bytes());
    };
    let src = app.root.join(path).canonicalize()?;
    ensure!(
        path.is_relative() && src.starts_with(app.root.canonicalize()?) && src.is_file(),
        "icon must be inside project"
    );
    ensure!(src.metadata()?.len() <= 16 * 1024 * 1024, "icon too large");
    if src.extension().is_some_and(|ext| ext == "svg") {
        return svg(&fs::read(src)?);
    }
    let mut reader = image::ImageReader::open(src)?.with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    reader.limits(limits);
    let decoded = reader.decode()?;
    if decoded.width() == 1024 && decoded.height() == 1024 {
        return Ok(decoded.into_rgba8());
    }
    let img = decoded
        .resize(1024, 1024, imageops::FilterType::Lanczos3)
        .into_rgba8();
    let mut square = RgbaImage::new(1024, 1024);
    imageops::replace(
        &mut square,
        &img,
        (1024 - img.width() as i64) / 2,
        (1024 - img.height() as i64) / 2,
    );
    Ok(square)
}

fn scaled(image: &RgbaImage, n: u32) -> RgbaImage {
    imageops::resize(image, n, n, imageops::FilterType::Triangle)
}

pub fn png(image: &RgbaImage) -> Result<Vec<u8>> {
    let mut data = Cursor::new(Vec::new());
    image.write_to(&mut data, ImageFormat::Png)?;
    Ok(data.into_inner())
}

/// Read the installed artwork, including the actual 128 px PNG in an ICNS.
pub fn thumbnail(path: &std::path::Path) -> Option<Vec<u8>> {
    if fs::metadata(path).ok()?.len() > 16 * 1024 * 1024 {
        return None;
    }
    let data = fs::read(path).ok()?;
    #[cfg(not(target_os = "macos"))]
    {
        let image = image::load_from_memory(&data).ok()?;
        png(&image.thumbnail(128, 128).to_rgba8()).ok()
    }
    #[cfg(target_os = "macos")]
    icns_thumbnail(&data)
}

// Avoid linking a PNG decoder into the Mac runner just to display an ICNS layer.
#[cfg(target_os = "macos")]
fn icns_thumbnail(data: &[u8]) -> Option<Vec<u8>> {
    if !data.starts_with(b"icns") {
        return None;
    }
    let mut rest = data.get(8..)?;
    while rest.len() >= 8 {
        let length = u32::from_be_bytes(rest[4..8].try_into().ok()?) as usize;
        if length < 8 {
            return None;
        }
        if &rest[..4] == b"ic07" {
            return Some(rest.get(8..length)?.to_vec());
        }
        rest = rest.get(length..)?;
    }
    None
}

pub fn ico(image: &RgbaImage) -> Result<Vec<u8>> {
    let mut frames = Vec::new();
    for n in [16, 32, 48, 64, 128, 256] {
        frames.push(IcoFrame::as_png(
            &scaled(image, n),
            n,
            n,
            ExtendedColorType::Rgba8,
        )?);
    }
    let mut bytes = Vec::new();
    IcoEncoder::new(&mut bytes).encode_images(&frames)?;
    Ok(bytes)
}

pub fn icns(image: &RgbaImage) -> Result<Vec<u8>> {
    let mut bytes = b"icns\0\0\0\0".to_vec();
    // Modern ICNS elements store PNG, with a separate tag per Retina scale.
    let mut layer = image.clone();
    for (n, tags) in [
        (1024, &[b"ic10"][..]),
        (512, &[b"ic09", b"ic14"]),
        (256, &[b"ic08", b"ic13"]),
        (128, &[b"ic07"]),
        (64, &[b"ic12"]),
        (32, &[b"ic11", b"icp5"]),
        (16, &[b"icp4"]),
    ] {
        if layer.width() != n {
            layer = scaled(&layer, n);
        }
        let payload = png(&layer)?;
        for tag in tags {
            bytes.extend_from_slice(*tag);
            bytes.extend_from_slice(&((payload.len() + 8) as u32).to_be_bytes());
            bytes.extend_from_slice(&payload);
        }
    }
    let len = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&len.to_be_bytes());
    Ok(bytes)
}

#[cfg(target_os = "macos")]
pub fn studio_icns() -> Result<Vec<u8>> {
    let pixels = svg(
        br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40">
    <defs><linearGradient id="bg" x2="0.3" y2="1">
    <stop stop-color="#548cff"/><stop offset="1" stop-color="#1946b0"/></linearGradient></defs>
    <rect x="2" y="2" width="36" height="36" rx="10" fill="url(#bg)"/>
    <g stroke-linecap="round" stroke-linejoin="round" stroke-width="2.7" fill="none">
    <path d="M13 13l-5 7 5 7m14-14 5 7-5 7" stroke="white"/>
    <path d="M17 27l6-14m-5 0h5l2 5" stroke="#98e5ff"/></g></svg>"##,
    )?;
    icns(&pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vector_raster_and_ico_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = AppManifest {
            name: "Paper".into(),
            root: dir.path().into(),
            ..Default::default()
        };
        let pixels = render(&app).unwrap();
        assert_eq!(pixels.get_pixel(0, 0)[3], 0);
        assert_eq!(pixels.get_pixel(500, 500)[3], 255);
        for (path, bytes) in [
            ("icon.svg", monogram("Paper").into_bytes()),
            ("icon.png", png(&pixels).unwrap()),
            ("icon.ico", ico(&pixels).unwrap()),
        ] {
            fs::write(dir.path().join(path), bytes).unwrap();
            app.icon = Some(path.into());
            let result = render(&app).unwrap();
            assert_eq!(result.get_pixel(500, 500)[3], 255);
            if path != "icon.ico" {
                assert!(result == pixels, "{path} pixels changed");
            }
        }
    }
}
