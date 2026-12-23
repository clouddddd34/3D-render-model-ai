#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::{
    fs,
    io::{self, BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex, TryLockError},
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{
    AppHandle, Manager, State,
    ipc::{Channel, Response},
};
use uuid::Uuid;

type StudioResult<T> = Result<T, String>;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Asset {
    id: Uuid,
    name: String,
    created_at: u64,
    bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    skeuos: Option<skeuos::MeshReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    design: Option<Design>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Design {
    recipe: skeuos::Recipe,
    source_id: Option<Uuid>,
}

#[derive(Clone, Serialize)]
struct Progress {
    label: String,
}

fn assets_dir(app: &AppHandle) -> StudioResult<PathBuf> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(message)?
        .join("models"))
}

fn message(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn asset_dir(app: &AppHandle, id: &str) -> StudioResult<PathBuf> {
    Ok(assets_dir(app)?.join(Uuid::parse_str(id).map_err(message)?.to_string()))
}

#[tauri::command]
fn list_assets(app: AppHandle) -> StudioResult<Vec<Asset>> {
    let dir = assets_dir(&app)?;
    fs::create_dir_all(&dir).map_err(message)?;
    let mut assets = Vec::new();
    for entry in fs::read_dir(dir).map_err(message)?.flatten() {
        let path = entry.path();
        if !path.join("model.glb").is_file() {
            continue;
        }
        if let Ok(file) = fs::File::open(path.join("asset.json")) {
            if let Ok(asset) = serde_json::from_reader::<_, Asset>(file) {
                if entry.file_name() == asset.id.to_string().as_str() {
                    assets.push(asset);
                }
            }
        }
    }
    assets.sort_by_key(|asset| std::cmp::Reverse(asset.created_at));
    Ok(assets)
}

fn input_path(path: &str) -> StudioResult<&Path> {
    let path = Path::new(path);
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if path.is_absolute() && matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp") {
        Ok(path)
    } else {
        Err("Choose a PNG, JPEG, or WebP image.".into())
    }
}

#[tauri::command]
fn assistant_paths(app: AppHandle, id: Option<String>) -> StudioResult<serde_json::Value> {
    let exe = std::env::current_exe()
        .map_err(message)?
        .with_file_name("skeuos.exe");
    if !exe.is_file() {
        return Err("Place skeuos.exe beside Creator3D Studio to use the assistant tools.".into());
    }
    let model = id
        .map(|value| asset_dir(&app, &value).map(|dir| dir.join("model.glb")))
        .transpose()?;
    Ok(serde_json::json!({"command":exe,"model":model}))
}

#[tauri::command]
async fn check_shared_image(path: String, sheet: bool) -> StudioResult<usize> {
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = read_image_bytes(input_path(&path)?)?;
        if bytes.len() > 16 * 1024 * 1024 {
            return Err("Choose a reference up to 16 MiB.".into());
        }
        skeuos::SharedReference::load(&bytes, skeuos::Camera::Front, sheet)
            .map(|images| images.len())
            .map_err(message)
    })
    .await
    .map_err(message)?
}

#[tauri::command]
fn read_reference(path: String) -> StudioResult<Response> {
    read_image_bytes(input_path(&path)?).map(Response::new)
}

fn read_image_bytes(path: &Path) -> StudioResult<Vec<u8>> {
    let file = fs::File::open(path).map_err(message)?;
    let mut bytes = Vec::new();
    file.take(32 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(message)?;
    if bytes.len() > 32 * 1024 * 1024 {
        return Err("Choose an image under 32 MB.".into());
    }
    Ok(bytes)
}

#[tauri::command]
fn read_model(app: AppHandle, id: String) -> StudioResult<Response> {
    let bytes = fs::read(asset_dir(&app, &id)?.join("model.glb")).map_err(message)?;
    Ok(Response::new(bytes))
}

#[tauri::command]
fn export_model(
    app: AppHandle,
    id: String,
    destination: String,
    assembly: Option<bool>,
) -> StudioResult<()> {
    let path = Path::new(&destination);
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("glb"))
    {
        return Err("Choose a .glb filename.".into());
    }
    let filename = if assembly.unwrap_or(false) {
        "assembly.glb"
    } else {
        "model.glb"
    };
    let mut input = fs::File::open(asset_dir(&app, &id)?.join(filename)).map_err(message)?;
    let mut output = tempfile::NamedTempFile::new_in(path.parent().ok_or("Invalid destination")?)
        .map_err(message)?;
    io::copy(&mut input, &mut output).map_err(message)?;
    output.persist(path).map_err(message)?;
    Ok(())
}

fn report_line(line: &str, channel: &Channel<Progress>) {
    if matches!(
        line,
        "Reading instruction" | "Encoding reference image" | "Decoding edited image"
    ) || line.starts_with("Editing reference ")
    {
        let _ = channel.send(Progress { label: line.into() });
    }
}

fn engine_dir() -> StudioResult<PathBuf> {
    Ok(std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or("LOCALAPPDATA is unavailable")?
        .join("Creator3D"))
}

fn editor_command(engine: &Path) -> StudioResult<Command> {
    let dlls = engine.join("libtorch/lib");
    if !dlls.join("torch_cuda.dll").is_file() {
        return Err(
            "CUDA runtime files are missing. Run setup.ps1 -ImageEditor from the project folder."
                .into(),
        );
    }
    let executable = engine.join("editor/reference-editor.exe");
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths(std::iter::once(dlls).chain(std::env::split_paths(&inherited)))
        .map_err(message)?;
    let mut command = Command::new(executable);
    command
        .env("PATH", path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped());
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    Ok(command)
}

fn run_worker(command: &mut Command, channel: &Channel<Progress>) -> StudioResult<()> {
    let mut stderr = tempfile::tempfile().map_err(message)?;
    command.stderr(stderr.try_clone().map_err(message)?);
    let mut child = command
        .spawn()
        .map_err(|e| format!("Could not start the image editor. {e}"))?;
    let stdout = child.stdout.take().expect("stdout configured as a pipe");
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        report_line(&line, channel);
    }
    let status = child.wait().map_err(message)?;
    if !status.success() {
        use std::io::{Seek, SeekFrom};
        stderr.seek(SeekFrom::Start(0)).map_err(message)?;
        let mut detail = Vec::new();
        stderr.take(4096).read_to_end(&mut detail).ok();
        return Err(format!(
            "Worker exited with {status}. {}",
            String::from_utf8_lossy(&detail).trim()
        ));
    }
    Ok(())
}

fn import_glb(path: &Path, dir: &Path) -> StudioResult<Asset> {
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("glb"))
    {
        return Err("Choose a .glb file.".into());
    }
    let input = fs::File::open(path).map_err(message)?;
    let name = path
        .file_stem()
        .ok_or("Missing model name")?
        .to_string_lossy()
        .into_owned();
    fs::create_dir_all(dir).map_err(message)?;
    let job = tempfile::tempdir_in(dir).map_err(message)?;
    // Inspect the exact copy that will be saved, even if the source changes.
    const MAX_BYTES: u64 = 64 * 1024 * 1024;
    let mut output = fs::File::create(job.path().join("model.glb")).map_err(message)?;
    let bytes = io::copy(&mut input.take(MAX_BYTES + 1), &mut output).map_err(message)?;
    drop(output);
    if bytes > MAX_BYTES {
        return Err("Choose a GLB up to 64 MiB.".into());
    }
    commit_asset(job, dir, name)
}

#[tauri::command]
async fn import_model(app: AppHandle, path: String) -> StudioResult<Asset> {
    let dir = assets_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || import_glb(Path::new(&path), &dir))
        .await
        .map_err(message)?
}

fn commit_asset(job: tempfile::TempDir, dir: &Path, name: String) -> StudioResult<Asset> {
    commit_design(job, dir, name, None)
}

fn commit_design(
    job: tempfile::TempDir,
    dir: &Path,
    name: String,
    design: Option<Design>,
) -> StudioResult<Asset> {
    let model = fs::read(job.path().join("model.glb")).map_err(message)?;
    let report = skeuos::inspect_embedded_glb(&model)
        .map_err(|e| format!("Skeuos mesh check failed: {e}"))?;
    let asset = Asset {
        id: Uuid::new_v4(),
        name,
        created_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(message)?
            .as_millis() as u64,
        bytes: model.len() as u64,
        skeuos: Some(report),
        design,
    };
    fs::write(
        job.path().join("asset.json"),
        serde_json::to_vec(&asset).map_err(message)?,
    )
    .map_err(message)?;
    fs::rename(job.path(), dir.join(asset.id.to_string())).map_err(message)?;
    Ok(asset)
}

#[cfg(test)]
mod asset_tests {
    use super::*;

    #[test]
    #[ignore = "requires the local Ultra model and front image"]
    fn face_sculpt_commits_the_preview_once_without_replacing_the_source() {
        let root = Path::new("../output/Skeuos-Phase5/examples");
        let original = fs::read(root.join("ultra.glb")).unwrap();
        let image = fs::read(root.join("character-front-reference.png")).unwrap();
        let guides: skeuos::face::Guides =
            serde_json::from_slice(include_bytes!("../../geometry/examples/ultra-face.json"))
                .unwrap();
        let sculpt = guides
            .sculpt(&original, &image, Default::default())
            .unwrap();
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path();
        let job = tempfile::tempdir_in(dir).unwrap();
        fs::write(job.path().join("model.glb"), &original).unwrap();
        let source = commit_asset(job, dir, "Ultra".into()).unwrap();
        let store = Arc::new(Mutex::new(Some(Refinement {
            ticket: "face".into(),
            name: String::new(),
            scene: None,
            design: None,
            bytes: vec![],
        })));
        stage_bytes(
            &store,
            "face".into(),
            "Ultra (face sculpt)".into(),
            sculpt.bytes.clone(),
        )
        .unwrap();
        assert!(commit_preview(&store, "expired", dir).is_err());
        let copy = commit_preview(&store, "face", dir).unwrap();
        assert!(commit_preview(&store, "face", dir).is_err());
        assert_ne!(copy.id, source.id);
        assert!(fs::read(dir.join(copy.id.to_string()).join("model.glb")).unwrap() == sculpt.bytes);
        assert!(fs::read(dir.join(source.id.to_string()).join("model.glb")).unwrap() == original);
    }

    #[test]
    #[ignore = "requires the local Ultra model and front image"]
    fn expression_copy_preserves_the_reviewed_glb() {
        check_expression_copy(Default::default(), None);
    }

    #[test]
    #[ignore = "requires the local Ultra model and front image"]
    fn illustrated_eyes_survive_studio_save() {
        let settings = serde_json::from_slice(include_bytes!(
            "../../geometry/examples/illustrated-eyes.json"
        ))
        .unwrap();
        check_expression_copy(settings, None);
    }

    #[test]
    #[ignore = "requires the local Ultra model and front image"]
    fn cel_copy_preserves_reviewed_geometry_and_lighting() {
        let cel =
            serde_json::from_slice(include_bytes!("../../geometry/examples/cel.json")).unwrap();
        check_expression_copy(Default::default(), Some(cel));
    }

    fn check_expression_copy(settings: skeuos::face::Relief, cel: Option<skeuos::face::Cel>) {
        let root = Path::new("../output/Skeuos-Phase5/examples");
        let original = fs::read(root.join("ultra.glb")).unwrap();
        let image = fs::read(root.join("character-front-reference.png")).unwrap();
        let guides: skeuos::face::Guides =
            serde_json::from_slice(include_bytes!("../../geometry/examples/ultra-face.json"))
                .unwrap();
        let bytes = guides.expression_rig(&original, &image, settings).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(Mutex::new(Some(Refinement {
            ticket: "expression".into(),
            name: String::new(),
            scene: None,
            design: None,
            bytes: vec![],
        })));
        stage_copy(&store, "expression".into(), "Ultra".into(), bytes.clone()).unwrap();
        let expected = cel.map_or_else(|| bytes.clone(), |style| style.apply(&bytes).unwrap());
        let saved = commit_preview_with_cel(&store, "expression", dir.path(), cel).unwrap();
        let file = dir.path().join(saved.id.to_string()).join("model.glb");
        assert!(fs::read(file).unwrap() == expected);
        assert!(commit_preview(&store, "expression", dir.path()).is_err());
    }

    #[test]
    #[ignore = "requires the local Ultra model and front image"]
    fn hairstyle_copy_keeps_the_reviewed_rig_and_reopens_for_edits() {
        let root = Path::new("../output/Skeuos-Phase5/examples");
        let original = fs::read(root.join("ultra.glb")).unwrap();
        let image = fs::read(root.join("character-front-reference.png")).unwrap();
        let guides: skeuos::face::Guides =
            serde_json::from_slice(include_bytes!("../../geometry/examples/ultra-face.json"))
                .unwrap();
        let source = guides
            .expression_rig(&original, &image, Default::default())
            .unwrap();
        let mist: skeuos::face::Hair =
            serde_json::from_slice(include_bytes!("../../geometry/examples/hair.json")).unwrap();
        let plum: skeuos::face::Hair =
            serde_json::from_slice(include_bytes!("../../geometry/examples/plum.json")).unwrap();
        let bytes = mist.apply(&source).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(Mutex::new(Some(Refinement {
            ticket: "hair".into(),
            name: String::new(),
            scene: None,
            design: None,
            bytes: Vec::new(),
        })));
        stage_copy(&store, "hair".into(), "Ultra (hair)".into(), bytes.clone()).unwrap();
        let saved = commit_preview(&store, "hair", dir.path()).unwrap();
        assert!(commit_preview(&store, "hair", dir.path()).is_err());
        let copy = fs::read(dir.path().join(saved.id.to_string()).join("model.glb")).unwrap();
        assert!(bytes == copy);
        assert!(plum.apply(&copy).unwrap() == plum.apply(&source).unwrap());
    }

    #[test]
    fn rig_preview_saves_exactly_once_and_preserves_the_unskinned_asset() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path();
        let job = tempfile::tempdir_in(dir).unwrap();
        let source = skeuos::Mesh {
            positions: vec![[-1., 0., 0.], [0., 1., 0.], [1., 0., 0.]],
            triangles: vec![[0, 1, 2]],
        }
        .glb();
        fs::write(job.path().join("model.glb"), &source).unwrap();
        let original = commit_asset(job, dir, "arm".into()).unwrap();
        let rig: skeuos::Rig = serde_json::from_value(serde_json::json!({
            "source":skeuos::checksum(&source), "blend":0.05,
            "bones":[
                {"name":"arm","start":[-1,0,0],"end":[0,0,0]},
                {"name":"hand","parent":0,"start":[0,0,0],"end":[1,0,0]}
            ]
        }))
        .unwrap();
        let bytes = rig.bind(&source).unwrap();
        let store = Arc::new(Mutex::new(Some(Refinement {
            ticket: "rig".into(),
            design: None,
            scene: None,
            name: String::new(),
            bytes: vec![],
        })));
        assert!(stage_copy(&store, "expired".into(), "old".into(), bytes.clone()).is_err());
        stage_copy(&store, "rig".into(), "arm (rigged)".into(), bytes.clone()).unwrap();
        assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
        let saved = commit_preview(&store, "rig", dir).unwrap();
        assert!(commit_preview(&store, "rig", dir).is_err());
        assert_ne!(saved.id, original.id);
        assert_eq!(
            fs::read(dir.join(original.id.to_string()).join("model.glb")).unwrap(),
            source
        );
        assert_eq!(
            fs::read(dir.join(saved.id.to_string()).join("model.glb")).unwrap(),
            bytes
        );
    }

    #[test]
    fn mesh_recipe_matches_assistant_and_rejects_invalid_or_read_only_saves() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path();
        let id = Uuid::new_v4();
        let path = dir.join(id.to_string());
        fs::create_dir(&path).unwrap();
        let source: skeuos::Recipe =
            serde_json::from_str(include_str!("../../geometry/examples/lock.json")).unwrap();
        let bytes = source.preview(None).unwrap().bytes;
        fs::write(path.join("model.glb"), &bytes).unwrap();
        let store = Arc::new(Mutex::new(Some(Refinement {
            ticket: "edit".into(),
            design: None,
            scene: None,
            name: String::new(),
            bytes: vec![],
        })));
        let design = |edits| Design {
            recipe: skeuos::Recipe::Mesh {
                source: skeuos::checksum(&bytes),
                edits,
            },
            source_id: Some(id),
        };
        let stage = |request| stage_design(dir, &store, "edit".into(), request, None);
        let valid = || design(vec![skeuos::MeshEdit::Subdivide { levels: 1 }]);
        let expected = valid().recipe.preview(Some(&bytes)).unwrap();
        stage(valid()).unwrap();
        assert!(stage(design(vec![skeuos::MeshEdit::Subdivide { levels: 20 }])).is_err());
        assert!(commit_preview(&store, "edit", dir).is_err());
        assert!(
            stage(design(vec![skeuos::MeshEdit::Inspect]))
                .unwrap()
                .read_only
        );
        assert!(commit_preview(&store, "edit", dir).is_err());
        let preview = stage(valid()).unwrap();
        assert_eq!(preview.images, expected.images);
        assert_eq!(preview.checksum, expected.checksum);
        let copy = commit_preview(&store, "edit", dir).unwrap();
        assert_ne!(copy.id, id);
        assert_eq!(
            fs::read(dir.join(copy.id.to_string()).join("model.glb")).unwrap(),
            expected.bytes
        );
        assert_eq!(fs::read(path.join("model.glb")).unwrap(), bytes);
        assert!(commit_preview(&store, "edit", dir).is_err());
    }

    #[test]
    fn evaluation_requires_verified_replay_and_separate_approval() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path();
        let ticket = "run".to_string();
        let store = Arc::new(Mutex::new(Some(Refinement {
            ticket: ticket.clone(),
            design: None,
            scene: None,
            name: String::new(),
            bytes: vec![],
        })));
        let base=Design{source_id:None,recipe:serde_json::from_value(serde_json::json!({
            "kind":"extrude.v1","profile":"rectangle","segments":4,"subdivisions":0,"sections":[
            {"x":0,"y":0,"z":0,"width":20,"depth":10},{"x":0,"y":20,"z":0,"width":20,"depth":10}]
        })).unwrap()};
        let preview = stage_design(dir, &store, ticket.clone(), base, None).unwrap();
        let refs = skeuos::SharedReference::sample_block().unwrap();
        let output =
            evaluate_iteration(dir, &store, &ticket, &preview.checksum, &refs, 4, 0.99).unwrap();
        assert_eq!(output["iteration"]["bestStep"], 2);
        assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
        assert_eq!(
            skeuos::checksum(&store.lock().unwrap().as_ref().unwrap().bytes),
            preview.checksum
        );
        let winner = Design {
            source_id: None,
            recipe: serde_json::from_value(output["recipe"].clone()).unwrap(),
        };
        assert!(
            stage_design(
                dir,
                &store,
                ticket.clone(),
                winner.clone(),
                Some(preview.checksum)
            )
            .is_err()
        );
        assert!(commit_preview(&store, &ticket, dir).is_err());
        let expected = output["checksum"].as_str().unwrap().to_string();
        stage_design(dir, &store, ticket.clone(), winner, Some(expected.clone())).unwrap();
        assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
        let copy = commit_preview(&store, &ticket, dir).unwrap();
        assert_eq!(
            skeuos::checksum(&fs::read(dir.join(copy.id.to_string()).join("model.glb")).unwrap()),
            expected
        );
        assert!(commit_preview(&store, &ticket, dir).is_err());
    }

    #[test]
    fn assembly_keeps_a_separate_named_export() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path();
        let store = Arc::new(Mutex::new(Some(Refinement {
            ticket: "mount".into(),
            design: None,
            scene: None,
            name: String::new(),
            bytes: Vec::new(),
        })));
        let recipe =
            serde_json::from_str(include_str!("../../geometry/examples/bracket.json")).unwrap();
        let preview = stage_design(
            dir,
            &store,
            "mount".into(),
            Design {
                recipe,
                source_id: None,
            },
            None,
        )
        .unwrap();
        assert_eq!(preview.parts.len(), 5);
        let asset = commit_preview(&store, "mount", dir).unwrap();
        let path = dir.join(asset.id.to_string());
        let restored: Asset =
            serde_json::from_slice(&fs::read(path.join("asset.json")).unwrap()).unwrap();
        let replay = restored.design.unwrap().recipe.preview(None).unwrap();
        assert_eq!(fs::read(path.join("model.glb")).unwrap(), replay.bytes);
        assert_eq!(
            fs::read(path.join("assembly.glb")).unwrap(),
            replay.scene.unwrap()
        );
    }

    #[test]
    fn saved_design_reopens_with_identical_geometry() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path();
        let store = Arc::new(Mutex::new(Some(Refinement {
            ticket: "part".into(),
            scene: None,
            design: None,
            name: String::new(),
            bytes: Vec::new(),
        })));
        let recipe: skeuos::Recipe =
            serde_json::from_str(include_str!("../../geometry/examples/lock.json")).unwrap();
        let design = Design {
            recipe,
            source_id: None,
        };
        let preview = stage_design(dir, &store, "part".into(), design, None).unwrap();
        assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
        let asset = commit_preview(&store, "part", dir).unwrap();
        let path = dir.join(asset.id.to_string());
        let restored: Asset =
            serde_json::from_slice(&fs::read(path.join("asset.json")).unwrap()).unwrap();
        let replay = restored.design.unwrap().recipe.preview(None).unwrap();
        assert_eq!(preview.checksum, replay.checksum);
        assert_eq!(replay.bytes, fs::read(path.join("model.glb")).unwrap());
        assert!(commit_preview(&store, "part", dir).is_err());
    }

    #[test]
    fn region_ticket_commits_exactly_once_to_a_separate_asset() {
        let library = tempfile::tempdir().unwrap();
        let dir = library.path();
        let part: skeuos::Part =
            serde_json::from_str(include_str!("../../geometry/examples/collar.json")).unwrap();
        let bytes = part.build().unwrap().glb();
        let job = tempfile::tempdir_in(dir).unwrap();
        fs::write(job.path().join("model.glb"), &bytes).unwrap();
        let original = commit_asset(job, dir, "collar".into()).unwrap();
        let brush = skeuos::Brush {
            camera: skeuos::Camera::Front,
            x: 192,
            y: 192,
            radius: 12.,
        };
        let candidate = skeuos::review(&bytes, Some(brush), skeuos::Operation::Inflate, 0.5, &[])
            .unwrap()
            .candidate
            .unwrap();
        let store = Arc::new(Mutex::new(Some(Refinement {
            ticket: "active".into(),
            scene: None,
            design: None,
            name: "collar (region)".into(),
            bytes: candidate.clone(),
        })));
        assert!(commit_preview(&store, "expired", dir).is_err());
        let copy = commit_preview(&store, "active", dir).unwrap();
        assert!(commit_preview(&store, "active", dir).is_err());
        assert_ne!(original.id, copy.id);
        assert_eq!(
            fs::read(dir.join(original.id.to_string()).join("model.glb")).unwrap(),
            bytes
        );
        assert_eq!(
            fs::read(dir.join(copy.id.to_string()).join("model.glb")).unwrap(),
            candidate
        );
        assert_eq!(fs::read_dir(dir).unwrap().count(), 2);
    }

    #[test]
    fn imports_independent_glb_copies_and_rejects_bad_inputs() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("library");
        let source = root.path().join("Draft.GLB");
        let bytes = skeuos::Mesh {
            positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
            triangles: vec![[0, 1, 2]],
        }
        .glb();
        fs::write(&source, &bytes).unwrap();
        let asset = import_glb(&source, &dir).unwrap();
        assert_eq!(asset.name, "Draft");
        assert_eq!(asset.skeuos.unwrap().triangles, 1);
        assert_eq!(fs::read(&source).unwrap(), bytes);
        fs::write(&source, b"invalid").unwrap();
        assert!(import_glb(&source, &dir).is_err());
        assert!(import_glb(Path::new("relative.glb"), &dir).is_err());
        let other = root.path().join("draft.bin");
        fs::write(&other, &bytes).unwrap();
        assert!(import_glb(&other, &dir).is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        assert_eq!(
            fs::read(dir.join(asset.id.to_string()).join("model.glb")).unwrap(),
            bytes
        );
    }

    #[test]
    fn bad_geometry_leaves_no_asset_and_valid_copy_preserves_bytes() {
        let library = tempfile::tempdir().unwrap();
        let dir = library.path();
        let job = tempfile::tempdir_in(dir).unwrap();
        fs::write(job.path().join("model.glb"), b"truncated").unwrap();
        assert!(commit_asset(job, dir, "invalid".into()).is_err());
        assert_eq!(fs::read_dir(dir).unwrap().count(), 0);

        let job = tempfile::tempdir_in(dir).unwrap();
        let bytes = skeuos::Mesh {
            positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
            triangles: vec![[0, 1, 2]],
        }
        .glb();
        fs::write(job.path().join("model.glb"), &bytes).unwrap();
        let asset = commit_asset(job, dir, "test".into()).unwrap();
        let saved = dir.join(asset.id.to_string());
        let metadata: Asset =
            serde_json::from_slice(&fs::read(saved.join("asset.json")).unwrap()).unwrap();
        assert_eq!(metadata.skeuos.unwrap().quality.unwrap().boundary_edges, 3);
        assert_eq!(fs::read(saved.join("model.glb")).unwrap(), bytes);
    }

    #[test]
    fn saves_preview_bytes_separately_without_touching_source() {
        let library = tempfile::tempdir().unwrap();
        let dir = library.path();
        let job = tempfile::tempdir_in(dir).unwrap();
        let bytes = skeuos::Mesh {
            positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 40.]],
            triangles: vec![[0, 1, 3], [1, 2, 3], [2, 0, 3]],
        }
        .glb();
        fs::write(job.path().join("model.glb"), &bytes).unwrap();
        let original = commit_asset(job, dir, "opening".into()).unwrap();
        let src = dir.join(original.id.to_string());
        let options = skeuos::RepairOptions {
            fill_holes: true,
            split_edges: false,
        };
        let preview = skeuos::repair_glb(&bytes, options).unwrap();
        let copy = commit_repair(&src, dir, options).unwrap();
        let dest = dir.join(copy.id.to_string());
        assert_ne!(original.id, copy.id);
        assert_eq!(fs::read(src.join("model.glb")).unwrap(), bytes);
        assert_eq!(fs::read(dest.join("model.glb")).unwrap(), preview);
        assert_eq!(copy.skeuos.unwrap().quality.unwrap().boundary_edges, 0);
        assert!(commit_repair(&dest, dir, options).is_err());
        assert_eq!(fs::read_dir(dir).unwrap().count(), 2);
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CleanedModel {
    asset: Asset,
    removed_triangles: usize,
}

#[tauri::command]
async fn inspect_model(app: AppHandle, id: String) -> StudioResult<skeuos::MeshReport> {
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = fs::read(asset_dir(&app, &id)?.join("model.glb")).map_err(message)?;
        skeuos::inspect_glb(&bytes).map_err(message)
    })
    .await
    .map_err(message)?
}

#[tauri::command]
async fn preview_repair(
    app: AppHandle,
    id: String,
    options: skeuos::RepairOptions,
    report: Channel<skeuos::MeshReport>,
) -> StudioResult<Response> {
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = fs::read(asset_dir(&app, &id)?.join("model.glb")).map_err(message)?;
        let copy = skeuos::repair_glb(&bytes, options).map_err(message)?;
        report
            .send(skeuos::inspect_glb(&copy).map_err(message)?)
            .map_err(message)?;
        Ok(Response::new(copy))
    })
    .await
    .map_err(message)?
}

#[tauri::command]
async fn save_repair(
    app: AppHandle,
    id: String,
    options: skeuos::RepairOptions,
) -> StudioResult<Asset> {
    tauri::async_runtime::spawn_blocking(move || {
        let source = asset_dir(&app, &id)?;
        commit_repair(&source, &assets_dir(&app)?, options)
    })
    .await
    .map_err(message)?
}

fn commit_repair(source: &Path, dir: &Path, options: skeuos::RepairOptions) -> StudioResult<Asset> {
    let original: Asset =
        serde_json::from_slice(&fs::read(source.join("asset.json")).map_err(message)?)
            .map_err(message)?;
    let bytes = fs::read(source.join("model.glb")).map_err(message)?;
    let model = skeuos::repair_glb(&bytes, options).map_err(message)?;
    let job = tempfile::tempdir_in(dir).map_err(message)?;
    fs::write(job.path().join("model.glb"), model).map_err(message)?;
    commit_asset(job, dir, format!("{} (repaired)", original.name))
}

#[tauri::command]
async fn preview_cleanup(app: AppHandle, id: String) -> StudioResult<Response> {
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = fs::read(asset_dir(&app, &id)?.join("model.glb")).map_err(message)?;
        let (model, _) = skeuos::keep_largest(&bytes).map_err(message)?;
        Ok(Response::new(model))
    })
    .await
    .map_err(message)?
}

#[tauri::command]
async fn clean_model(app: AppHandle, id: String) -> StudioResult<CleanedModel> {
    tauri::async_runtime::spawn_blocking(move || {
        let source = asset_dir(&app, &id)?;
        let original: Asset =
            serde_json::from_reader(fs::File::open(source.join("asset.json")).map_err(message)?)
                .map_err(message)?;
        let bytes = fs::read(source.join("model.glb")).map_err(message)?;
        let (model, removed_triangles) = skeuos::keep_largest(&bytes).map_err(message)?;
        let dir = assets_dir(&app)?;
        let job = tempfile::tempdir_in(&dir).map_err(message)?;
        fs::write(job.path().join("model.glb"), model).map_err(message)?;
        let asset = commit_asset(job, &dir, format!("{} (cleaned)", original.name))?;
        Ok(CleanedModel {
            asset,
            removed_triangles,
        })
    })
    .await
    .map_err(message)?
}

fn lock_gpu(busy: &Mutex<()>) -> StudioResult<std::sync::MutexGuard<'_, ()>> {
    busy.try_lock().map_err(|error| match error {
        TryLockError::WouldBlock => "Another GPU job is already running.".to_string(),
        TryLockError::Poisoned(_) => "Restart Studio to reset the image editor.".to_string(),
    })
}

#[derive(Default)]
struct ImageEditor(Mutex<Option<tempfile::TempDir>>);

#[tauri::command]
fn image_editor_available() -> bool {
    let Ok(engine) = engine_dir() else {
        return false;
    };
    let editor = engine.join("editor");
    engine.join("libtorch/lib/torch_cuda.dll").is_file()
        && [
            "reference-editor.exe",
            "clip.safetensors",
            "unet.safetensors",
            "vae.safetensors",
            "vocab.json",
            "merges.txt",
        ]
        .iter()
        .all(|file| editor.join(file).is_file())
}

#[tauri::command]
async fn edit_reference(
    source: String,
    instruction: String,
    progress: Channel<Progress>,
    busy: State<'_, Arc<Mutex<()>>>,
    editor: State<'_, Arc<ImageEditor>>,
) -> StudioResult<String> {
    let busy = busy.inner().clone();
    let editor = editor.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = lock_gpu(&busy)?;
        let source = input_path(&source)?;
        let instruction = instruction.trim();
        if instruction.is_empty() || instruction.chars().count() > 280 {
            return Err("Enter an instruction up to 280 characters.".into());
        }
        if !image_editor_available() {
            return Err("Install the local image editor with setup.ps1 -ImageEditor.".into());
        }
        let engine = engine_dir()?;
        let job = tempfile::tempdir().map_err(message)?;
        let mut name = source.file_stem().unwrap_or_default().to_os_string();
        name.push("-edited.png");
        let output = job.path().join(name);
        run_worker(
            editor_command(&engine)?
                .arg(source)
                .arg(&output)
                .arg(instruction)
                .arg(engine.join("editor")),
            &progress,
        )?;
        *editor.0.lock().map_err(message)? = Some(job);
        Ok(output.to_string_lossy().into_owned())
    })
    .await
    .map_err(message)?
}

struct Refinement {
    ticket: String,
    design: Option<Design>,
    scene: Option<Vec<u8>>,
    name: String,
    bytes: Vec<u8>,
}
type PreviewStore = Arc<Mutex<Option<Refinement>>>;

#[derive(Deserialize)]
struct AdditionalView {
    angle: skeuos::ViewAngle,
    path: String,
}

#[derive(Deserialize)]
struct OutlineReference {
    camera: skeuos::Camera,
    path: String,
}

#[derive(Deserialize)]
struct RegionRequest {
    brush: Option<skeuos::Brush>,
    operation: skeuos::Operation,
    strength: f64,
    references: Vec<OutlineReference>,
}

fn stage_design(
    dir: &Path,
    store: &PreviewStore,
    ticket: String,
    mut design: Design,
    expected: Option<String>,
) -> StudioResult<skeuos::ModelPreview> {
    // Invalidate the previous candidate even if a new recipe fails validation.
    {
        let mut state = store.lock().map_err(message)?;
        let session = state
            .as_mut()
            .filter(|s| s.ticket == ticket)
            .ok_or("Preview cancelled.")?;
        session.bytes.clear();
        session.scene = None;
        session.design = None;
    }
    let source = match (&design.recipe, design.source_id) {
        (skeuos::Recipe::Extrude { .. } | skeuos::Recipe::Assembly { .. }, None) => None,
        (skeuos::Recipe::Region { .. } | skeuos::Recipe::Mesh { .. }, Some(id)) => Some(
            fs::read(dir.join(id.to_string()).join("model.glb"))
                .map_err(|_| "Original library model unavailable.")?,
        ),
        _ => return Err("Select the original model for mesh and region edits.".into()),
    };
    // Only the read-only picker may request a fresh source fingerprint.
    if let (
        skeuos::Recipe::Mesh {
            source: hash,
            edits,
        },
        Some(original),
    ) = (&mut design.recipe, &source)
    {
        if hash.is_empty() && matches!(edits.as_slice(), [skeuos::MeshEdit::Inspect]) {
            *hash = skeuos::checksum(original);
        }
    }
    let mut preview = design.recipe.preview(source.as_deref()).map_err(message)?;
    if expected.is_some_and(|checksum| checksum != preview.checksum) {
        return Err("This recipe did not reproduce the proposed model. Check the source and Skeuos version.".into());
    }
    let mut state = store.lock().map_err(message)?;
    let session = state
        .as_mut()
        .filter(|s| s.ticket == ticket)
        .ok_or("Preview cancelled.")?;
    session.name = match &design.recipe {
        skeuos::Recipe::Extrude { sections, .. } => {
            format!("Skeuos part · {} sections", sections.len())
        }
        skeuos::Recipe::Mesh { .. } => "Skeuos mesh edit".into(),
        skeuos::Recipe::Region { .. } => "Skeuos region edit".into(),
        skeuos::Recipe::Assembly { output, .. } => format!("Skeuos · {output}"),
    };
    session.bytes = std::mem::take(&mut preview.bytes);
    session.scene = preview.scene.take();
    session.design = Some(design);
    Ok(preview)
}

#[tauri::command]
async fn preview_design(
    app: AppHandle,
    expected: Option<String>,
    ticket: String,
    design: Design,
    store: State<'_, PreviewStore>,
) -> StudioResult<skeuos::ModelPreview> {
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        stage_design(&assets_dir(&app)?, &store, ticket, design, expected)
    })
    .await
    .map_err(message)?
}

// Evaluation has no commit path. To stage the winner, the user must replay
// its recipe through preview_design with its expected checksum.
fn evaluate_iteration(
    dir: &Path,
    store: &PreviewStore,
    ticket: &str,
    checksum: &str,
    refs: &[skeuos::SharedReference],
    budget: usize,
    target: f64,
) -> StudioResult<serde_json::Value> {
    let current = || -> StudioResult<Design> {
        store
            .lock()
            .map_err(message)?
            .as_ref()
            .filter(|s| s.ticket == ticket)
            .and_then(|s| s.design.clone())
            .ok_or("Reopen the model preview.".into())
    };
    let design = current()?;
    let bytes = design
        .source_id
        .map(|id| fs::read(dir.join(id.to_string()).join("model.glb")))
        .transpose()
        .map_err(message)?;
    let plan = skeuos::IterationPlan {
        goal: "Match the supplied outlines at fixed height".into(),
        plan: vec![
            "Check all views and mesh quality".into(),
            "Fit dimensions and profile sections".into(),
        ],
        budget: budget.max(1),
        target,
    };
    let mut run =
        skeuos::Iteration::start(plan, refs, design.recipe, bytes.as_deref()).map_err(message)?;
    if run.best().checksum != checksum {
        return Err("The preview changed. Rebuild it before comparing.".into());
    }
    let baseline = run.overlays();
    while budget > 0 && run.report.stopped.is_none() {
        current()?;
        run.advance(run.report.history.len(), None)
            .map_err(message)?;
    }
    current()?;
    Ok(
        serde_json::json!({"iteration":run.report,"recipe":run.best().recipe,"checksum":run.best().checksum,
        "baseline":baseline,"overlays":run.overlays(),"measuredOnly":budget==0}),
    )
}

#[tauri::command]
async fn score_iteration(
    app: AppHandle,
    ticket: String,
    checksum: String,
    references: Vec<OutlineReference>,
    sample: bool,
    sheet: Option<String>,
    budget: usize,
    target: f64,
    store: State<'_, PreviewStore>,
) -> StudioResult<serde_json::Value> {
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        if references.len() > 4 || (sheet.is_some() && !references.is_empty()) {
            return Err("Use a sheet or individual views.".into());
        }
        if sample && (!references.is_empty() || sheet.is_some()) {
            return Err("Use the sample alone.".into());
        }
        let mut refs = if sample {
            skeuos::SharedReference::sample_block().map_err(message)?
        } else {
            vec![]
        };
        let mut load = |path: String, camera, sheet| -> StudioResult<()> {
            let data = read_image_bytes(input_path(&path)?)?;
            if data.len() > 16 * 1024 * 1024 {
                return Err("Choose images up to 16 MiB each.".into());
            }
            refs.extend(skeuos::SharedReference::load(&data, camera, sheet).map_err(message)?);
            Ok(())
        };
        if let Some(path) = sheet {
            load(path, skeuos::Camera::Front, true)?;
        }
        for r in references {
            load(r.path, r.camera, false)?;
        }
        evaluate_iteration(
            &assets_dir(&app)?,
            &store,
            &ticket,
            &checksum,
            &refs,
            budget,
            target,
        )
    })
    .await
    .map_err(message)?
}

#[tauri::command]
async fn review_region(
    app: AppHandle,
    id: String,
    request: RegionRequest,
    ticket: String,
    store: State<'_, PreviewStore>,
) -> StudioResult<skeuos::Review> {
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let dir = asset_dir(&app, &id)?;
        let original = fs::read(dir.join("model.glb")).map_err(message)?;
        if request.references.len() > 4 {
            return Err("Too many reference images.".into());
        }
        let images = request
            .references
            .iter()
            .map(|v| read_image_bytes(input_path(&v.path)?))
            .collect::<StudioResult<Vec<_>>>()?;
        let views: Vec<_> = request
            .references
            .iter()
            .zip(&images)
            .map(|(r, b)| (r.camera, b.as_slice()))
            .collect();
        let mut report = skeuos::review(
            &original,
            request.brush,
            request.operation,
            request.strength,
            &views,
        )
        .map_err(message)?;
        if let Some(bytes) = report.candidate.take() {
            let src: Asset =
                serde_json::from_slice(&fs::read(dir.join("asset.json")).map_err(message)?)
                    .map_err(message)?;
            let mut state = store.lock().map_err(message)?;
            let session = state
                .as_mut()
                .filter(|s| s.ticket == ticket)
                .ok_or("Preview cancelled.")?;
            session.design = request
                .brush
                .and_then(|brush| {
                    skeuos::Recipe::region(&original, brush, request.operation, request.strength)
                })
                .map(|recipe| Design {
                    recipe,
                    source_id: Some(src.id),
                });
            session.name = format!("{} (region)", src.name);
            session.bytes = bytes;
        }
        Ok(report)
    })
    .await
    .map_err(message)?
}

#[tauri::command]
async fn face_views(
    app: AppHandle,
    id: String,
    crop: skeuos::face::Crop,
) -> StudioResult<skeuos::face::Views> {
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = fs::read(asset_dir(&app, &id)?.join("model.glb")).map_err(message)?;
        skeuos::face::views(&bytes, crop).map_err(message)
    })
    .await
    .map_err(message)?
}

#[tauri::command]
async fn face_reference(path: String) -> StudioResult<skeuos::face::Reference> {
    tauri::async_runtime::spawn_blocking(move || {
        skeuos::face::reference(&read_image_bytes(input_path(&path)?)?).map_err(message)
    })
    .await
    .map_err(message)?
}

fn guide_path(path: &str) -> StudioResult<&Path> {
    let path = Path::new(path);
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    {
        return Err("Choose a .json file for face guides.".into());
    }
    Ok(path)
}

#[tauri::command]
fn read_face_guides(path: String) -> StudioResult<skeuos::face::Guides> {
    let file = fs::File::open(guide_path(&path)?).map_err(message)?;
    let mut bytes = Vec::new();
    file.take(65537).read_to_end(&mut bytes).map_err(message)?;
    if bytes.len() > 65536 {
        return Err("Face guide files must be 64 KiB or smaller.".into());
    }
    serde_json::from_slice(&bytes).map_err(message)
}

#[tauri::command]
async fn align_face(
    app: AppHandle,
    id: String,
    path: String,
    guides: skeuos::face::Guides,
    destination: Option<String>,
) -> StudioResult<skeuos::face::Alignment> {
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = fs::read(asset_dir(&app, &id)?.join("model.glb")).map_err(message)?;
        let image = read_image_bytes(input_path(&path)?)?;
        let result = guides.align(&bytes, &image).map_err(message)?;
        if let Some(dest) = destination {
            let path = guide_path(&dest)?;
            let mut temp =
                tempfile::NamedTempFile::new_in(path.parent().ok_or("Invalid destination")?)
                    .map_err(message)?;
            serde_json::to_writer_pretty(&mut temp, &guides).map_err(message)?;
            temp.persist_noclobber(path)
                .map_err(|e| format!("Choose a new guide filename. {e}"))?;
        }
        Ok(result)
    })
    .await
    .map_err(message)?
}

#[tauri::command]
async fn preview_face_sculpt(
    app: AppHandle,
    id: String,
    path: String,
    guides: skeuos::face::Guides,
    settings: skeuos::face::Relief,
    ticket: String,
    store: State<'_, PreviewStore>,
) -> StudioResult<skeuos::face::Sculpt> {
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let dir = asset_dir(&app, &id)?;
        let src: Asset =
            serde_json::from_slice(&fs::read(dir.join("asset.json")).map_err(message)?)
                .map_err(message)?;
        let original = fs::read(dir.join("model.glb")).map_err(message)?;
        let reference = read_image_bytes(input_path(&path)?)?;
        let mut result = guides
            .sculpt(&original, &reference, settings)
            .map_err(message)?;
        stage_bytes(
            &store,
            ticket,
            format!("{} (face sculpt)", src.name),
            std::mem::take(&mut result.bytes),
        )?;
        Ok(result)
    })
    .await
    .map_err(message)?
}

#[tauri::command]
async fn preview_expression_rig(
    app: AppHandle,
    id: String,
    path: String,
    guides: skeuos::face::Guides,
    settings: skeuos::face::Relief,
    speech_path: Option<String>,
    ticket: String,
    store: State<'_, PreviewStore>,
) -> StudioResult<Response> {
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let dir = asset_dir(&app, &id)?;
        let src: Asset =
            serde_json::from_slice(&fs::read(dir.join("asset.json")).map_err(message)?)
                .map_err(message)?;
        let original = fs::read(dir.join("model.glb")).map_err(message)?;
        let reference = read_image_bytes(input_path(&path)?)?;
        let speech = if let Some(path) = speech_path {
            let file = fs::File::open(guide_path(&path)?).map_err(message)?;
            let mut bytes = Vec::new();
            file.take(262145).read_to_end(&mut bytes).map_err(message)?;
            if bytes.len() > 262144 {
                return Err("Use a speech JSON file up to 256 KiB.".into());
            }
            serde_json::from_slice(&bytes).map_err(|e| format!("Invalid speech cues. {e}"))?
        } else {
            skeuos::face::example_speech()
        };
        let bytes = guides
            .speaking_rig(&original, &reference, settings, &speech)
            .map_err(message)?;
        stage_copy(
            &store,
            ticket,
            format!("{} (expression rig)", src.name),
            bytes,
        )
    })
    .await
    .map_err(message)?
}

#[tauri::command]
async fn save_face_sculpt(
    app: AppHandle,
    id: String,
    path: String,
    guides: skeuos::face::Guides,
    cel: Option<skeuos::face::Cel>,
    ticket: String,
    store: State<'_, PreviewStore>,
) -> StudioResult<Asset> {
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let original = fs::read(asset_dir(&app, &id)?.join("model.glb")).map_err(message)?;
        let reference = read_image_bytes(input_path(&path)?)?;
        if skeuos::checksum(&original) != guides.source
            || skeuos::checksum(&reference) != guides.reference
        {
            return Err("The model or reference changed. Reopen the face preview.".into());
        }
        commit_preview_with_cel(&store, &ticket, &assets_dir(&app)?, cel)
    })
    .await
    .map_err(message)?
}

#[tauri::command]
async fn preview_hair(
    app: AppHandle,
    id: String,
    style: skeuos::face::Hair,
    ticket: String,
    store: State<'_, PreviewStore>,
) -> StudioResult<Response> {
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let dir = asset_dir(&app, &id)?;
        let src: Asset =
            serde_json::from_slice(&fs::read(dir.join("asset.json")).map_err(message)?)
                .map_err(message)?;
        let original = fs::read(dir.join("model.glb")).map_err(message)?;
        let bytes = style.apply(&original).map_err(message)?;
        stage_copy(
            &store,
            ticket,
            format!("{} (hair)", src.name.trim_end_matches(" (hair)")),
            bytes,
        )
    })
    .await
    .map_err(message)?
}

#[tauri::command]
async fn preview_rig(
    app: AppHandle,
    id: String,
    ticket: String,
    store: State<'_, PreviewStore>,
) -> StudioResult<Response> {
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let dir = asset_dir(&app, &id)?;
        let src: Asset =
            serde_json::from_slice(&fs::read(dir.join("asset.json")).map_err(message)?)
                .map_err(message)?;
        let original = fs::read(dir.join("model.glb")).map_err(message)?;
        let rig = skeuos::Rig::fit(&original).map_err(message)?;
        let bytes = rig.bind(&original).map_err(message)?;
        stage_copy(&store, ticket, format!("{} (rigged)", src.name), bytes)
    })
    .await
    .map_err(message)?
}

#[tauri::command]
async fn preview_refinement(
    app: AppHandle,
    id: String,
    options: skeuos::RefineOptions,
    reference: Option<String>,
    additional: Vec<AdditionalView>,
    ticket: String,
    store: State<'_, PreviewStore>,
) -> StudioResult<Response> {
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let dir = asset_dir(&app, &id)?;
        let src: Asset =
            serde_json::from_slice(&fs::read(dir.join("asset.json")).map_err(message)?)
                .map_err(message)?;
        let original = fs::read(dir.join("model.glb")).map_err(message)?;
        let image = reference
            .as_deref()
            .map(|p| read_image_bytes(input_path(p)?))
            .transpose()?;
        if additional.len() > 3 {
            return Err("Too many views.".into());
        }
        let images = additional
            .iter()
            .map(|v| read_image_bytes(input_path(&v.path)?))
            .collect::<StudioResult<Vec<_>>>()?;
        let views: Vec<_> = additional
            .iter()
            .zip(&images)
            .map(|(v, b)| (v.angle, b.as_slice()))
            .collect();
        let bytes = skeuos::refine_with_views(&original, options, image.as_deref(), &views)
            .map_err(message)?;
        stage_copy(&store, ticket, format!("{} (refined)", src.name), bytes)
    })
    .await
    .map_err(message)?
}

fn stage_copy(
    store: &PreviewStore,
    ticket: String,
    name: String,
    bytes: Vec<u8>,
) -> StudioResult<Response> {
    stage_bytes(store, ticket, name, bytes.clone())?;
    Ok(Response::new(bytes))
}

fn stage_bytes(
    store: &PreviewStore,
    ticket: String,
    name: String,
    bytes: Vec<u8>,
) -> StudioResult<()> {
    let mut state = store.lock().map_err(message)?;
    if state.as_ref().is_some_and(|item| item.ticket == ticket) {
        *state = Some(Refinement {
            ticket,
            name,
            scene: None,
            design: None,
            bytes,
        });
    } else {
        return Err("Preview cancelled.".into());
    }
    Ok(())
}

#[tauri::command]
fn refinement_session(
    ticket: String,
    active: bool,
    store: State<'_, PreviewStore>,
) -> StudioResult<()> {
    let mut state = store.lock().map_err(message)?;
    if active {
        *state = Some(Refinement {
            ticket,
            name: String::new(),
            scene: None,
            design: None,
            bytes: Vec::new(),
        });
    } else if state.as_ref().is_some_and(|item| item.ticket == ticket) {
        *state = None;
    }
    Ok(())
}

fn commit_preview(store: &PreviewStore, ticket: &str, dir: &Path) -> StudioResult<Asset> {
    commit_preview_with_cel(store, ticket, dir, None)
}

fn commit_preview_with_cel(
    store: &PreviewStore,
    ticket: &str,
    dir: &Path,
    cel: Option<skeuos::face::Cel>,
) -> StudioResult<Asset> {
    let current = {
        let mut state = store.lock().map_err(message)?;
        let item = state
            .as_mut()
            .filter(|item| item.ticket == ticket && !item.bytes.is_empty())
            .ok_or("Preview expired. Open a new preview.")?;
        if let Some(style) = cel {
            item.bytes = style.apply(&item.bytes).map_err(message)?;
        }
        state.take().unwrap()
    };
    let job = tempfile::tempdir_in(dir).map_err(message)?;
    fs::write(job.path().join("model.glb"), current.bytes).map_err(message)?;
    if let Some(bytes) = current.scene {
        fs::write(job.path().join("assembly.glb"), bytes).map_err(message)?;
    }
    commit_design(job, dir, current.name, current.design)
}

#[tauri::command]
async fn save_refinement(
    app: AppHandle,
    ticket: String,
    store: State<'_, PreviewStore>,
) -> StudioResult<Asset> {
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        commit_preview(&store, &ticket, &assets_dir(&app)?)
    })
    .await
    .map_err(message)?
}

fn main() {
    tauri::Builder::default()
        .manage(Arc::new(Mutex::new(())))
        .manage(Arc::new(ImageEditor::default()))
        .manage(PreviewStore::default())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            list_assets,
            read_reference,
            assistant_paths,
            check_shared_image,
            image_editor_available,
            edit_reference,
            read_model,
            inspect_model,
            preview_repair,
            save_repair,
            preview_cleanup,
            refinement_session,
            preview_refinement,
            preview_rig,
            preview_hair,
            face_views,
            face_reference,
            read_face_guides,
            align_face,
            preview_face_sculpt,
            preview_expression_rig,
            save_face_sculpt,
            review_region,
            preview_design,
            score_iteration,
            save_refinement,
            clean_model,
            import_model,
            export_model
        ])
        .run(tauri::generate_context!())
        .expect("Could not start Creator3D Studio");
}
