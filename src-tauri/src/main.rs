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
}

#[derive(Clone, Serialize)]
struct Progress {
    label: String,
    percent: u8,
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
fn read_reference(path: String) -> StudioResult<Response> {
    let path = input_path(&path)?;
    let file = fs::File::open(path).map_err(message)?;
    let mut bytes = Vec::new();
    file.take(32 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(message)?;
    if bytes.len() > 32 * 1024 * 1024 {
        return Err("Choose an image under 32 MB.".into());
    }
    Ok(Response::new(bytes))
}

#[tauri::command]
fn read_model(app: AppHandle, id: String) -> StudioResult<Response> {
    let bytes = fs::read(asset_dir(&app, &id)?.join("model.glb")).map_err(message)?;
    Ok(Response::new(bytes))
}

#[tauri::command]
fn export_model(app: AppHandle, id: String, destination: String) -> StudioResult<()> {
    let path = Path::new(&destination);
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("glb"))
    {
        return Err("Choose a .glb filename.".into());
    }
    let mut input = fs::File::open(asset_dir(&app, &id)?.join("model.glb")).map_err(message)?;
    let mut output = tempfile::NamedTempFile::new_in(path.parent().ok_or("Invalid destination")?)
        .map_err(message)?;
    io::copy(&mut input, &mut output).map_err(message)?;
    output.persist(path).map_err(message)?;
    Ok(())
}

fn report_line(line: &str, channel: &Channel<Progress>) {
    let (label, percent) = if line.starts_with("Encoding image") {
        ("Encoding image".into(), 12)
    } else if let Some(step) = line.strip_prefix("Generating shape ") {
        let n = step
            .split('/')
            .next()
            .and_then(|s| s.parse::<u8>().ok())
            .unwrap_or(1)
            .min(5);
        (format!("Generating shape · {step}"), 25 + n * 7)
    } else if line == "Decoding shape" {
        ("Decoding mesh".into(), 62)
    } else if let Some(slice) = line.strip_prefix("Evaluating surface slice ") {
        let percent = slice
            .split_once('/')
            .and_then(|(n, total)| {
                Some(
                    n.parse::<u32>()
                        .ok()?
                        .saturating_mul(28)
                        .checked_div(total.parse().ok()?)?,
                )
            })
            .unwrap_or(0);
        ("Reconstructing surface".into(), 63 + percent.min(28) as u8)
    } else if line.starts_with("Extracting mesh") {
        ("Applying texture and exporting".into(), 94)
    } else {
        return;
    };
    let _ = channel.send(Progress { label, percent });
}

fn run_generator(
    app: &AppHandle,
    source: String,
    channel: Channel<Progress>,
) -> StudioResult<Asset> {
    let source = input_path(&source)?;
    let engine = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or("LOCALAPPDATA is unavailable")?
        .join("Creator3D");
    let weights = engine.join("mini.safetensors");
    let dlls = engine.join("libtorch/lib");
    if !weights.is_file() || !dlls.join("torch_cuda.dll").is_file() {
        return Err("Model files are missing. Run setup.ps1 from the project folder.".into());
    }
    let executable = std::env::current_exe()
        .map_err(message)?
        .with_file_name("creator3d.exe");
    let dir = assets_dir(app)?;
    fs::create_dir_all(&dir).map_err(message)?;
    let job = tempfile::tempdir_in(&dir).map_err(message)?;
    let output = job.path().join("model.glb");
    let mut stderr = tempfile::tempfile().map_err(message)?;
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths(std::iter::once(dlls).chain(std::env::split_paths(&inherited)))
        .map_err(message)?;
    let mut command = Command::new(executable);
    command
        .args([source, output.as_path()])
        .env("CREATOR3D_WEIGHTS", weights)
        .env("PATH", path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(stderr.try_clone().map_err(message)?);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    let mut child = command
        .spawn()
        .map_err(|e| format!("Could not start the generator. {e}"))?;
    let stdout = child.stdout.take().expect("stdout configured as a pipe");
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        report_line(&line, &channel);
    }
    let status = child.wait().map_err(message)?;
    if !status.success() {
        use std::io::{Seek, SeekFrom};
        stderr.seek(SeekFrom::Start(0)).map_err(message)?;
        let mut detail = String::new();
        stderr.take(4096).read_to_string(&mut detail).ok();
        return Err(format!("Generation failed ({status}). {}", detail.trim()));
    }
    let asset = Asset {
        id: Uuid::new_v4(),
        name: source
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        created_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(message)?
            .as_millis() as u64,
        bytes: fs::metadata(&output).map_err(message)?.len(),
    };
    fs::write(
        job.path().join("asset.json"),
        serde_json::to_vec(&asset).map_err(message)?,
    )
    .map_err(message)?;
    fs::rename(job.path(), dir.join(asset.id.to_string())).map_err(message)?;
    Ok(asset)
}

#[tauri::command]
async fn generate(
    app: AppHandle,
    source: String,
    progress: Channel<Progress>,
    busy: State<'_, Arc<Mutex<()>>>,
) -> StudioResult<Asset> {
    let busy = busy.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = busy.try_lock().map_err(|e| match e {
            TryLockError::WouldBlock => "A model is already generating.".to_string(),
            TryLockError::Poisoned(_) => "Restart Studio to reset the generator.".to_string(),
        })?;
        run_generator(&app, source, progress)
    })
    .await
    .map_err(message)?
}

fn main() {
    tauri::Builder::default()
        .manage(Arc::new(Mutex::new(())))
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            list_assets,
            read_reference,
            read_model,
            generate,
            export_model
        ])
        .run(tauri::generate_context!())
        .expect("Could not start Creator3D Studio");
}
