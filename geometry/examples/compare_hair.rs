//! Reproduce the local checks with a matching Ultra GLB and spaced turnaround.
//! Writes new files only. The source library is never opened for writing.
use base64::{Engine, engine::general_purpose::STANDARD};
use skeuos::{Brush, Camera, Operation, inspect_glb, review};
use std::{fs, io::Write, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().collect();
    if args.len() != 4 {
        return Err("Expected ultra.glb turnaround.png new-directory".into());
    }
    let bytes = fs::read(&args[1])?;
    let sheet = fs::read(&args[2])?;
    let folder = PathBuf::from(&args[3]);
    fs::create_dir(&folder)?;
    let save = |name: String, data: &[u8]| fs::File::create_new(folder.join(name))?.write_all(data);
    let original = inspect_glb(&bytes)?;
    for (label, x, y, radius) in [("upper", 188, 34, 8.), ("whole", 192, 65, 12.)] {
        let brush = Brush {
            camera: Camera::Rear,
            x,
            y,
            radius,
        };
        for (name, op) in [
            ("cleanup", Operation::Hair),
            ("guided", Operation::GuidedHair),
        ] {
            let prefix = format!("{label}-{name}");
            let preview = review(&bytes, Some(brush), op, 1., &[(Camera::Front, &sheet)])?;
            let edited = preview.candidate.unwrap();
            let report = inspect_glb(&edited)?;
            assert_eq!(
                (original.vertices, original.triangles),
                (report.vertices, report.triangles)
            );
            save(format!("{prefix}.glb"), &edited)?;
            for (stage, image) in [
                ("before", preview.original_detail),
                ("after", preview.detail),
                ("movement", preview.changes),
            ] {
                save(
                    format!("{prefix}-{stage}.png"),
                    &STANDARD.decode(image.unwrap())?,
                )?;
            }
            let metrics = serde_json::json!({"selected":preview.selected,"moved":preview.moved,"flips":preview.flips,"passes":preview.passes,"maxShiftPercent":preview.max_shift_percent,"variation":preview.normal_angle,"outlineError":preview.fit_error});
            println!("{prefix} {metrics}");
            save(
                format!("{prefix}.json"),
                &serde_json::to_vec_pretty(&metrics)?,
            )?;
        }
    }
    Ok(())
}
