mod mcp;
use skeuos::{Part, inspect_glb, keep_largest};
use std::{env, fs, io::Write};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().collect();
    if args.get(1).is_some_and(|a| a == "hair-style") {
        if args.len() != 5 {
            return Err("Usage: skeuos hair-style expression.glb hair.json new.glb".into());
        }
        let style: skeuos::face::Hair = serde_json::from_slice(&fs::read(&args[3])?)?;
        let result = style.apply(&fs::read(&args[2])?)?;
        fs::File::create_new(&args[4])?.write_all(&result)?;
        println!("Hair rig saved, checksum {}", skeuos::checksum(&result));
        return Ok(());
    }
    if args.get(1).is_some_and(|a| a == "cel-style") {
        if args.len() != 5 {
            return Err("Usage: skeuos cel-style expression.glb cel.json new.glb".into());
        }
        let style: skeuos::face::Cel = serde_json::from_slice(&fs::read(&args[3])?)?;
        let result = style.apply(&fs::read(&args[2])?)?;
        fs::File::create_new(&args[4])?.write_all(&result)?;
        println!("Cel rig saved, checksum {}", skeuos::checksum(&result));
        return Ok(());
    }
    if args.get(1).is_some_and(|a| a == "expression-rig") {
        if !(6..=8).contains(&args.len()) {
            return Err("Usage: skeuos expression-rig guides.json source.glb reference.png new.glb [relief.json] [speech.json]".into());
        }
        let guides: skeuos::face::Guides = serde_json::from_slice(&fs::read(&args[2])?)?;
        let settings = match args.get(6) {
            Some(path) => serde_json::from_slice(&fs::read(path)?)?,
            None => Default::default(),
        };
        let speech = match args.get(7) {
            Some(path) => serde_json::from_slice(&fs::read(path)?)?,
            None => skeuos::face::example_speech(),
        };
        let result = guides.speaking_rig(
            &fs::read(&args[3])?,
            &fs::read(&args[4])?,
            settings,
            &speech,
        )?;
        fs::File::create_new(&args[5])?.write_all(&result)?;
        println!(
            "Expression rig saved, checksum {}",
            skeuos::checksum(&result)
        );
        return Ok(());
    }
    if args.get(1).is_some_and(|a| a == "sculpt-face") {
        use base64::{Engine, engine::general_purpose::STANDARD};
        if !(6..=7).contains(&args.len()) {
            return Err("Usage: skeuos sculpt-face guides.json source.glb reference.png new-directory [relief.json]".into());
        }
        let guides: skeuos::face::Guides = serde_json::from_slice(&fs::read(&args[2])?)?;
        let settings: skeuos::face::Relief = match args.get(6) {
            Some(path) => serde_json::from_slice(&fs::read(path)?)?,
            None => Default::default(),
        };
        let dir = std::path::Path::new(&args[5]);
        let result = guides.sculpt(&fs::read(&args[3])?, &fs::read(&args[4])?, settings)?;
        fs::create_dir(dir)?;
        for (stage, views) in [("before", &result.before), ("after", &result.after)] {
            for (angle, v) in [
                "front",
                "positive",
                "negative",
                "left-profile",
                "right-profile",
            ]
            .into_iter()
            .zip(views)
            {
                for (layer, png) in [("clay", &v.clay), ("wire", &v.wire), ("texture", &v.color)] {
                    fs::File::create_new(dir.join(format!("{stage}-{angle}-{layer}.png")))?
                        .write_all(&STANDARD.decode(png)?)?;
                }
            }
        }
        fs::File::create_new(dir.join("relief.json"))?
            .write_all(&serde_json::to_vec_pretty(&settings)?)?;
        fs::File::create_new(dir.join("model.glb"))?.write_all(&result.bytes)?;
        if let Some(report) = &result.shape {
            fs::File::create_new(dir.join("shape.json"))?
                .write_all(&serde_json::to_vec_pretty(report)?)?;
        }
        println!(
            "{} vertices moved, {} added, {} triangles, maximum depth {:.2}% of eye spacing, checksum {}",
            result.moved,
            result.added,
            result.triangles,
            result.max_depth_percent,
            skeuos::checksum(&result.bytes)
        );
        return Ok(());
    }
    if args.get(1).is_some_and(|a| a == "align-face") {
        if args.len() != 5 {
            return Err("Usage: skeuos align-face guides.json source.glb reference.png".into());
        }
        let guides: skeuos::face::Guides = serde_json::from_slice(&fs::read(&args[2])?)?;
        let result = guides.align(&fs::read(&args[3])?, &fs::read(&args[4])?)?;
        println!("{}", serde_json::to_string_pretty(&result)?);
        return Ok(());
    }
    if args.get(1).is_some_and(|a| a == "fit-rig") {
        if args.len() != 4 {
            return Err("Usage: skeuos fit-rig source.glb new-skeleton.json".into());
        }
        let rig = skeuos::Rig::fit(&fs::read(&args[2])?)?;
        let recipe = serde_json::to_vec_pretty(&rig)?;
        fs::File::create_new(&args[3])?.write_all(&recipe)?;
        println!(
            "Estimated A-pose skeleton. Review joint positions before binding with skeuos rig."
        );
        return Ok(());
    }
    if args.get(1).is_some_and(|a| a == "rig") {
        if args.len() != 5 {
            return Err("Usage: skeuos rig skeleton.json source.glb new-rig.glb".into());
        }
        let rig: skeuos::Rig = serde_json::from_slice(&fs::read(&args[2])?)?;
        let source = fs::read(&args[3])?;
        let output = rig.bind(&source)?;
        fs::File::create_new(&args[4])?.write_all(&output)?;
        println!("Rig exported, checksum {}", skeuos::checksum(&output));
        return Ok(());
    }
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
