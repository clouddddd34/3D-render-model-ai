//! Reproduce the README with the same CPU renderer and brush used in Studio.
use base64::{Engine, engine::general_purpose::STANDARD};
use skeuos::{Brush, Camera, Operation, Part, review};
use std::{io::Write, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("Pass a new output directory")?,
    );
    std::fs::create_dir(&out)?;
    let save = |name: &str, data: &[u8]| std::fs::File::create_new(out.join(name))?.write_all(data);
    // Turn a hollow profile, then twist twelve flutes around the body.
    let sections: Vec<_> = (0..=100)
        .map(|i| {
            let t = i as f64 / 100.;
            let bell = |c: f64, w: f64| (-((t - c) / w).powi(2)).exp();
            let radius = 18. + 21. * bell(0.36, 0.29) - 6. * bell(0.82, 0.16)
                + 5. * bell(0.985, 0.024)
                + 3. * bell(0.02, 0.02);
            serde_json::json!({"height":i,"inner_radius":radius-4.,"outer_radius":radius})
        })
        .collect();
    let part: Part =
        serde_json::from_value(serde_json::json!({"segments":144,"sections_mm":sections}))?;
    let mut mesh = part.build()?;
    for [x, y, z] in &mut mesh.positions {
        let t = *y * 10.;
        let scale =
            1. + 0.08 * (std::f32::consts::PI * t).sin() * (12. * z.atan2(*x) + 10. * t).cos();
        *x *= scale;
        *z *= scale;
    }
    let bytes = mesh.glb();
    save("fluted-vessel.glb", &bytes)?;
    let brush = Brush {
        camera: Camera::Front,
        x: 258,
        y: 228,
        radius: 23.,
    };
    let plain = review(&bytes, None, Operation::Inspect, 1., &[])?;
    let mask = review(&bytes, Some(brush), Operation::Inspect, 1., &[])?;
    for (file, png) in [
        ("vessel.png", &plain.images[0]),
        ("selection.png", &mask.images[0]),
        ("profile.png", &mask.images[1]),
    ] {
        save(file, &STANDARD.decode(png)?)?;
    }
    let edited = review(&bytes, Some(brush), Operation::Smooth, 0.75, &[])?;
    save("smoothed.glb", &edited.candidate.unwrap())?;
    println!(
        "{} surface vertices selected, {} moved",
        mask.selected, edited.moved
    );
    Ok(())
}
