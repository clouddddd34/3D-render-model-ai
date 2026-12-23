mod mcp;
use skeuos::{Part, inspect_glb, keep_largest};
use std::{env, fs, io::Write};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().collect();
    if args.get(1).is_some_and(|a| a == "mcp") {
        let has_mesh = args
            .get(2)
            .is_some_and(|s| !s.to_string_lossy().starts_with("--"));
        let flags = &args[if has_mesh { 3 } else { 2 }..];
        if flags.len() > 18 || flags.len() % 2 != 0 {
            return Err("Usage: skeuos mcp [selected.glb] [--max-steps 1..8] [--share-front image | --share-sheet turnaround] [--front local-fit.png] ...".into());
        }
        return mcp::serve(has_mesh.then(|| args[2].as_os_str()), flags);
    }
    if args.get(1).is_some_and(|a| a == "build" || a == "scene") {
        if !(4..=5).contains(&args.len()) {
            return Err("Usage: skeuos build recipe.json new-file.glb [original.glb] | skeuos scene assembly.json new-scene.glb".into());
        }
        let recipe: skeuos::Recipe = serde_json::from_slice(&fs::read(&args[2])?)?;
        let source = args.get(4).map(fs::read).transpose()?;
        let preview = recipe.preview(source.as_deref())?;
        for check in &preview.checks {
            println!("{check}");
        }
        if preview.read_only {
            println!("Inspection only. No output written.");
            return Ok(());
        }
        let output = if args[1] == "scene" {
            preview
                .scene
                .as_deref()
                .ok_or("Scene export needs an assembly.v1 recipe.")?
        } else {
            &preview.bytes
        };
        fs::File::create_new(&args[3])?.write_all(output)?;
        println!(
            "{} triangles, checksum {}",
            preview.inspection.triangles,
            skeuos::checksum(output)
        );
        return Ok(());
    }
    if args.len() >= 4 && (args[1] == "refine" || args[1] == "texture") {
        let mut tail = &args[4..];
        let front = if tail
            .first()
            .is_some_and(|f| !f.to_string_lossy().starts_with("--"))
        {
            let bytes = fs::read(&tail[0])?;
            tail = &tail[1..];
            Some(bytes)
        } else {
            None
        };
        if tail.len() > 6 || tail.len() % 2 != 0 {
            return Err("Use one image per --rear, --positive-x or --negative-x flag.".into());
        }
        let mut images = Vec::new();
        for pair in tail.chunks_exact(2) {
            let angle = match pair[0].to_str() {
                Some("--rear") => skeuos::ViewAngle::Rear,
                Some("--positive-x") => skeuos::ViewAngle::PositiveX,
                Some("--negative-x") => skeuos::ViewAngle::NegativeX,
                _ => return Err("Unknown camera angle.".into()),
            };
            images.push((angle, fs::read(&pair[1])?));
        }
        let views: Vec<_> = images
            .iter()
            .map(|(angle, data)| (*angle, data.as_slice()))
            .collect();
        let copy = skeuos::refine_with_views(
            &fs::read(&args[2])?,
            skeuos::RefineOptions {
                surface: args[1] == "refine",
                texture: true,
            },
            front.as_deref(),
            &views,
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
        return Err("Usage: skeuos part.json new-file.glb | skeuos inspect model.glb | skeuos keep-largest model.glb new-file.glb | skeuos repair model.glb new-file.glb | skeuos refine|texture model.glb new-file.glb [front.png] [--rear rear.png] [--positive-x left-facing.png] [--negative-x right-facing.png]".into());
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
