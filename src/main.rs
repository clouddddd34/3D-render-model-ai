mod editor;
mod export;
mod model;
mod weights;
use anyhow::{Context, Result, ensure};
use image::{Rgb, RgbImage, RgbaImage, imageops};
use std::{path::Path, time::Instant};
use tch::{Cuda, Device, Kind, Tensor};

fn similar_color(a: image::Rgba<u8>, b: image::Rgba<u8>, tolerance: u8) -> bool {
    (0..3).all(|channel| a[channel].abs_diff(b[channel]) <= tolerance)
}

fn remove_uniform_background(image: &mut RgbaImage) {
    let (width, height) = image.dimensions();
    // Give each edge equal weight and sample away from corners. A screenshot frame
    // can occupy one edge without matching the background behind the subject.
    let samples: Vec<_> = (0..32)
        .flat_map(|i| {
            let x = ((2 * i + 1) as u64 * width as u64 / 64) as u32;
            let y = ((2 * i + 1) as u64 * height as u64 / 64) as u32;
            [(x, 0), (x, height - 1), (0, y), (width - 1, y)]
        })
        .map(|(x, y)| *image.get_pixel(x, y))
        .collect();
    let votes = |color| {
        samples
            .iter()
            .filter(|&&pixel| similar_color(pixel, color, 12))
            .count()
    };
    let background = *samples.iter().max_by_key(|&&color| votes(color)).unwrap();
    if votes(background) < samples.len() / 2 {
        return;
    }

    // Trim thin, uniform screenshot borders only when they lead to the matte.
    for (length, depth, vertical, reverse) in [
        (height, width, true, false),
        (height, width, true, true),
        (width, height, false, false),
        (width, height, false, true),
    ] {
        let point = |offset, index| {
            let offset = if reverse { depth - 1 - offset } else { offset };
            if vertical {
                (offset, index)
            } else {
                (index, offset)
            }
        };
        let pixel_at = |image: &RgbaImage, offset, index| {
            let (x, y) = point(offset, index);
            *image.get_pixel(x, y)
        };
        let frame_color = pixel_at(image, 0, length / 2);
        if similar_color(frame_color, background, 24) {
            continue;
        }
        let matches = |offset, color, tolerance| {
            (0..32)
                .filter(|&sample| {
                    let position = ((2 * sample + 1) as u64 * length as u64 / 64) as u32;
                    similar_color(pixel_at(image, offset, position), color, tolerance)
                })
                .count()
        };
        for offset in 0..(depth / 20).min(32) {
            if matches(offset, frame_color, 16) >= 30 {
                continue;
            }
            if offset > 0 && matches(offset, background, 24) >= 24 {
                for row in 0..offset {
                    for index in 0..length {
                        let (x, y) = point(row, index);
                        image.get_pixel_mut(x, y)[3] = 0;
                    }
                }
            }
            break;
        }
    }

    let mut stack = Vec::new();
    for x in 0..width {
        stack.extend([(x, 0), (x, height - 1)]);
    }
    for y in 0..height {
        stack.extend([(0, y), (width - 1, y)]);
    }
    while let Some((x, y)) = stack.pop() {
        let pixel = image.get_pixel_mut(x, y);
        if pixel[3] == 0 || !similar_color(*pixel, background, 24) {
            continue;
        }
        pixel[3] = 0;
        if x > 0 {
            stack.push((x - 1, y));
        }
        if y > 0 {
            stack.push((x, y - 1));
        }
        if x + 1 < width {
            stack.push((x + 1, y));
        }
        if y + 1 < height {
            stack.push((x, y + 1));
        }
    }
}

fn prepare(path: &Path) -> Result<RgbaImage> {
    let mut image = image::open(path)?.to_rgba8();
    let (width, height) = image.dimensions();
    ensure!(width > 1 && height > 1, "Image is too small");
    // Preserve supplied masks. For studio photos remove only the connected, uniform backdrop.
    if image.pixels().all(|p| p[3] == 255) {
        remove_uniform_background(&mut image);
    }
    let (mut left, mut top, mut right, mut bottom) = (width, height, 0, 0);
    for (x, y, _) in image.enumerate_pixels().filter(|(_, _, p)| p[3] > 100) {
        left = left.min(x);
        top = top.min(y);
        right = right.max(x);
        bottom = bottom.max(y);
    }
    ensure!(
        left < right && top < bottom,
        "No foreground found. Use a transparent image with one object."
    );
    Ok(imageops::crop_imm(&image, left, top, right - left + 1, bottom - top + 1).to_image())
}

#[test]
fn screenshot_border_does_not_become_the_background_sample() {
    use image::Rgba;
    let mut image = RgbaImage::from_pixel(100, 100, Rgba([190, 188, 189, 255]));
    for y in 0..100 {
        for x in 0..3 {
            image.put_pixel(x, y, Rgba([18, 19, 20, 255]));
        }
    }
    for y in 20..80 {
        for x in 42..58 {
            image.put_pixel(x, y, Rgba([91, 35, 42, 255]));
        }
    }
    remove_uniform_background(&mut image);
    assert_eq!(image.pixels().filter(|p| p[3] > 0).count(), 16 * 60);
}

fn model_input(image: &RgbaImage) -> RgbImage {
    let scale = 869. / image.width().max(image.height()) as f32;
    let size = |n| ((n as f32 * scale).round() as u32).max(1);
    let crop = imageops::resize(
        image,
        size(image.width()),
        size(image.height()),
        imageops::FilterType::Triangle,
    );
    let mut input = RgbImage::from_pixel(1022, 1022, Rgb([255; 3]));
    for (x, y, p) in crop.enumerate_pixels() {
        let color = [0, 1, 2].map(|c| (255 - (255 - p[c] as u16) * p[3] as u16 / 255) as u8);
        input.put_pixel(
            x + (1022 - crop.width()) / 2,
            y + (1022 - crop.height()) / 2,
            Rgb(color),
        );
    }
    input
}

fn main() -> Result<()> {
    let start = Instant::now();
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "--edit-image") {
        ensure!(
            args.len() == 5,
            "Usage: creator3d --edit-image <input> <output.png> <instruction> <model directory>"
        );
        ensure!(
            Cuda::is_available(),
            "CUDA is unavailable. Check the driver and LibTorch build"
        );
        return editor::run(
            Path::new(&args[1]),
            Path::new(&args[2]),
            args[3].to_str().context("Invalid instruction text")?,
            Path::new(&args[4]),
        );
    }
    ensure!(
        args.len() == 2 || (args.len() == 1 && args[0] == "--smoke"),
        "Usage: creator3d <input.png> <output.glb> or --smoke"
    );
    ensure!(
        Cuda::is_available(),
        "CUDA is unavailable. Check the driver and LibTorch build"
    );
    let x = Tensor::from_slice(&[1f32, 2., 3.]).to_device(Device::Cuda(0));
    let sum = x.square().sum(Kind::Float).double_value(&[]);
    ensure!(sum == 14., "Unexpected CUDA result {sum}");
    println!(
        "CUDA tensor test passed on {:?}, sum of squares = {sum}",
        x.device()
    );
    if args.len() == 1 {
        return Ok(());
    }
    let output = Path::new(&args[1]);
    ensure!(
        output
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("glb")),
        "Use a .glb output path"
    );
    ensure!(
        !output.exists(),
        "Output already exists. Choose a new filename."
    );
    let image = prepare(Path::new(&args[0]))?;
    let file =
        std::env::var_os("CREATOR3D_WEIGHTS").context("Set CREATOR3D_WEIGHTS via run.ps1")?;
    let mut checkpoint = weights::Checkpoint::open(Path::new(&file))?;
    const SIDE: usize = 97;
    let field = model::reconstruct(&mut checkpoint, model_input(&image).as_raw(), SIDE)?;
    println!("Extracting mesh and projecting texture");
    let glb = export::glb(field, SIDE, &image)?;
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    std::io::Write::write_all(&mut file, &glb)?;
    file.persist_noclobber(output)?;
    println!("Saved {} ({} bytes)", output.display(), glb.len());
    println!("Done in {:.2}s", start.elapsed().as_secs_f32());
    Ok(())
}
