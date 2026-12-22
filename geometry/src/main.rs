use skeuos::{Part, inspect_glb, keep_largest};
use std::{env, fs, io::Write};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().collect();
    if (4..=5).contains(&args.len()) && (args[1] == "refine" || args[1] == "texture") {
        let reference = args.get(4).map(fs::read).transpose()?;
        let copy = skeuos::refine_glb(
            &fs::read(&args[2])?,
            skeuos::RefineOptions {
                surface: args[1] == "refine",
                texture: true,
            },
            reference.as_deref(),
        )?;
        fs::File::create_new(&args[3])?.write_all(&copy)?;
        return Ok(());
    }
    if args.len() == 4 && args[1] == "repair" {
        let copy = skeuos::repair_glb(
            &fs::read(&args[2])?,
            skeuos::RepairOptions {
                fill_holes: true,
                split_edges: true,
            },
        )?;
        fs::File::create_new(&args[3])?.write_all(&copy)?;
        return Ok(());
    }
    if args.len() == 4 && args[1] == "keep-largest" {
        let (copy, removed) = keep_largest(&fs::read(&args[2])?)?;
        let report = inspect_glb(&copy)?;
        fs::File::create_new(&args[3])?.write_all(&copy)?;
        println!(
            "Removed {removed} triangles. Saved {} triangles.",
            report.triangles
        );
        return Ok(());
    }
    if args.len() != 3 {
        return Err("Usage: skeuos part.json new-file.glb | skeuos inspect model.glb | skeuos keep-largest model.glb new-file.glb | skeuos repair model.glb new-file.glb | skeuos refine|texture model.glb new-file.glb [reference.png]".into());
    }
    if args[1] == "inspect" {
        let report = inspect_glb(&fs::read(&args[2])?)?;
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }
    let part: Part = serde_json::from_slice(&fs::read(&args[1])?)?;
    let mesh = part.build()?;
    let glb = mesh.glb();
    inspect_glb(&glb)?;
    fs::File::create_new(&args[2])?.write_all(&glb)?;
    println!(
        "{} vertices, {} triangles",
        mesh.positions.len(),
        mesh.triangles.len()
    );
    Ok(())
}
