mod editor;
mod weights;
use anyhow::{Context, Result, ensure};
use std::path::Path;
use tch::Cuda;

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    ensure!(
        args.len() == 4,
        "Usage: reference-editor <input> <output.png> <instruction> <model directory>"
    );
    ensure!(
        Cuda::is_available(),
        "CUDA is unavailable. Check the driver and LibTorch build"
    );
    editor::run(
        Path::new(&args[0]),
        Path::new(&args[1]),
        args[2].to_str().context("Invalid instruction text")?,
        Path::new(&args[3]),
    )
}
