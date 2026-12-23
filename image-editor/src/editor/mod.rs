mod clip;
mod net;

use crate::weights::Checkpoint;
use anyhow::{Context, Result, ensure};
use image::{Rgb, RgbImage, imageops};
use std::path::Path;
use tch::{Device, Kind, Tensor};

const SIDE: u32 = 384;
const STEPS: usize = 24;

fn sigmas() -> Vec<f64> {
    let mut alpha_product = 1.;
    let schedule: Vec<_> = (0..1000)
        .map(|i| {
            let beta =
                0.00085f64.sqrt() + (0.012f64.sqrt() - 0.00085f64.sqrt()) * (i as f64 / 999.);
            alpha_product *= 1. - beta * beta;
            ((1. - alpha_product) / alpha_product).sqrt()
        })
        .collect();
    (0..STEPS)
        .map(|i| {
            let t = timestep(i);
            let lower = t.floor() as usize;
            let fraction = t - lower as f64;
            schedule[lower] * (1. - fraction) + schedule[t.ceil() as usize] * fraction
        })
        .chain([0.])
        .collect()
}

fn timestep(index: usize) -> f64 {
    999. * (STEPS - index - 1) as f64 / (STEPS - 1) as f64
}

pub fn run(source: &Path, destination: &Path, prompt: &str, model: &Path) -> Result<()> {
    let prompt = prompt.trim();
    ensure!(
        !prompt.is_empty() && prompt.chars().count() <= 280,
        "Enter an instruction under 281 characters."
    );
    ensure!(!destination.exists(), "Edited image already exists.");
    let _guard = tch::no_grad_guard();
    let device = Device::Cuda(0);
    println!("Reading instruction");
    let tokenizer = clip::Tokenizer::open(model)
        .context("Install the image editor with setup.ps1 -ImageEditor")?;
    let tokens = tokenizer.encode(prompt)?;
    let negative_tokens = tokenizer.encode("")?;
    let mut checkpoint = Checkpoint::open_sized(&model.join("clip.safetensors"), 246144864)?;
    let (text, negative) = {
        let clip = checkpoint.stage("text_model.")?;
        (
            clip::encode_text(&clip, &tokens),
            clip::encode_text(&clip, &negative_tokens),
        )
    };

    println!("Encoding reference image");
    let input = image::open(source)?.to_rgba8();
    let scale = SIDE as f32 / input.width().max(input.height()) as f32;
    let size = |length: u32| ((length as f32 * scale).round() as u32).clamp(1, SIDE);
    let resized = imageops::resize(
        &input,
        size(input.width()),
        size(input.height()),
        imageops::FilterType::Triangle,
    );
    let (left, top) = ((SIDE - resized.width()) / 2, (SIDE - resized.height()) / 2);
    let mut canvas = RgbImage::from_pixel(SIDE, SIDE, Rgb([255; 3]));
    for (x, y, p) in resized.enumerate_pixels() {
        let rgb = [0, 1, 2].map(|i| (255 - (255 - p[i] as u16) * p[3] as u16 / 255) as u8);
        canvas.put_pixel(x + left, y + top, Rgb(rgb));
    }
    let image = (Tensor::from_slice(canvas.as_raw())
        .to_device(device)
        .to_kind(Kind::Float)
        .reshape([1, SIDE as i64, SIDE as i64, 3])
        .permute([0, 3, 1, 2])
        / 127.5
        - 1.)
        .to_kind(Kind::Half);
    let mut vae = Checkpoint::open_sized(&model.join("vae.safetensors"), 167335342)?;
    let image_latent = net::encode_image(&vae.stage("")?, &image);
    let empty_image = image_latent.zeros_like();
    let sigmas = sigmas();
    tch::manual_seed(42);
    let mut latent = Tensor::randn_like(&image_latent) * sigmas[0];

    {
        let mut weights = Checkpoint::open_sized(&model.join("unet.safetensors"), 1719148344)?;
        let unet = weights.stage("")?;
        for i in 0..STEPS {
            println!("Editing reference {}/{}", i + 1, STEPS);
            let sigma = sigmas[i];
            let next = sigmas[i + 1];
            let scaled = &latent / (1. + sigma * sigma).sqrt();
            let positive_input = Tensor::cat(&[&scaled, &image_latent], 1);
            let unconditional_input = Tensor::cat(&[&scaled, &empty_image], 1);
            // Call the U-Net sequentially for the three conditions to cap memory usage.
            let conditioned =
                net::denoise(&unet, &positive_input, &text, timestep(i)).to_kind(Kind::Float);
            let image_only =
                net::denoise(&unet, &positive_input, &negative, timestep(i)).to_kind(Kind::Float);
            let unconditioned = net::denoise(&unet, &unconditional_input, &negative, timestep(i))
                .to_kind(Kind::Float);
            let prediction = &unconditioned
                + (&conditioned - &image_only) * 7.5
                + (&image_only - &unconditioned) * 1.5;
            let up = (next * next * (sigma * sigma - next * next) / (sigma * sigma))
                .max(0.)
                .sqrt();
            let down = (next * next - up * up).max(0.).sqrt();
            latent = (latent.to_kind(Kind::Float)
                + prediction * (down - sigma)
                + Tensor::randn_like(&latent).to_kind(Kind::Float) * up)
                .to_kind(Kind::Half);
        }
    }

    println!("Decoding edited image");
    let result = net::decode_image(&vae.stage("")?, &(latent / 0.18215)).to_kind(Kind::Float);
    ensure!(
        result.isfinite().all().int64_value(&[]) != 0,
        "The image editor produced invalid pixels."
    );
    let pixels = ((result.clamp(-1., 1.) + 1.) * 127.5)
        .to_kind(Kind::Uint8)
        .permute([0, 2, 3, 1])
        .contiguous()
        .view([-1]);
    let image = RgbImage::from_raw(SIDE, SIDE, Vec::<u8>::try_from(&pixels)?)
        .context("Unexpected image dimensions")?;
    let crop = imageops::crop_imm(&image, left, top, resized.width(), resized.height());
    crop.to_image()
        .save_with_format(destination, image::ImageFormat::Png)?;
    Ok(())
}
