//! Grava sessões visuais curtas como quadros PNG com timestamps locais.
//!
//! O formato comum evita trazer um encoder de vídeo por plataforma. Cada superfície usa a
//! captura que a ADE já possui; navegador entrega os quadros pelo componente que o desenha.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

const DEFAULT_INTERVAL_MS: u64 = 500;
const MIN_INTERVAL_MS: u64 = 250;
const MAX_INTERVAL_MS: u64 = 5_000;
const MAX_DURATION: Duration = Duration::from_secs(180);
const MAX_FRAMES: usize = 600;
const MAX_BYTES: usize = 128 * 1024 * 1024;
const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const UPDATE_EVENT: &str = "screen-recording-update";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub id: String,
    pub surface: String,
    pub target: String,
    pub interval_ms: u64,
    pub started_at: String,
    pub elapsed_ms: u64,
    pub frames: usize,
    pub bytes: usize,
    pub state: String,
    pub manifest_path: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
enum Source {
    Ios(String),
    Android(String),
    Browser(String),
    Desktop,
}

struct Metrics {
    frames: usize,
    bytes: usize,
    state: &'static str,
    error: Option<String>,
}

struct Recording {
    id: String,
    source: Source,
    surface: &'static str,
    target: String,
    owner: Option<String>,
    interval: Duration,
    started: Instant,
    started_at: String,
    directory: PathBuf,
    manifest: PathBuf,
    stop: AtomicBool,
    finished: AtomicBool,
    finalizing: Mutex<()>,
    done: tokio::sync::Notify,
    metrics: Mutex<Metrics>,
}

fn active() -> &'static Mutex<Option<Arc<Recording>>> {
    static ACTIVE: OnceLock<Mutex<Option<Arc<Recording>>>> = OnceLock::new();
    ACTIVE.get_or_init(|| Mutex::new(None))
}

fn interval_ms(value: Option<u64>) -> Result<u64, String> {
    let value = value.unwrap_or(DEFAULT_INTERVAL_MS);
    if !(MIN_INTERVAL_MS..=MAX_INTERVAL_MS).contains(&value) {
        return Err(format!(
            "--interval-ms precisa estar entre {MIN_INTERVAL_MS} e {MAX_INTERVAL_MS}."
        ));
    }
    Ok(value)
}

fn source(surface: &str, target: &str) -> Result<Source, String> {
    match surface {
        "ios" if !target.trim().is_empty() => Ok(Source::Ios(target.trim().to_string())),
        "android" if !target.trim().is_empty() => Ok(Source::Android(target.trim().to_string())),
        "browser" if !target.trim().is_empty() => Ok(Source::Browser(target.trim().to_string())),
        "desktop" => Ok(Source::Desktop),
        "ios" | "android" | "browser" => Err(format!("Informe o alvo da superfície {surface}.")),
        other => Err(format!(
            "Superfície desconhecida: {other}. Use ios, android, browser ou desktop."
        )),
    }
}

fn surface_name(source: &Source) -> &'static str {
    match source {
        Source::Ios(_) => "ios",
        Source::Android(_) => "android",
        Source::Browser(_) => "browser",
        Source::Desktop => "desktop",
    }
}

fn default_data_root(app: &AppHandle) -> Result<PathBuf, String> {
    if let Some(root) = crate::util::datadir::ags_home() {
        return Ok(root);
    }
    app.path().app_data_dir().map_err(|error| error.to_string())
}

fn status(recording: &Recording) -> Status {
    let metrics = recording
        .metrics
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    Status {
        id: recording.id.clone(),
        surface: recording.surface.to_string(),
        target: recording.target.clone(),
        interval_ms: recording.interval.as_millis() as u64,
        started_at: recording.started_at.clone(),
        elapsed_ms: recording.started.elapsed().as_millis() as u64,
        frames: metrics.frames,
        bytes: metrics.bytes,
        state: metrics.state.to_string(),
        manifest_path: recording.manifest.to_string_lossy().into_owned(),
        error: metrics.error.clone(),
    }
}

fn emit(app: &AppHandle, recording: &Recording) {
    let _ = app.emit(UPDATE_EVENT, status(recording));
}

fn set_error(recording: &Recording, error: String) {
    if let Ok(mut metrics) = recording.metrics.lock() {
        metrics.error = Some(error);
        metrics.state = "complete";
    }
}

fn append_png(recording: &Recording, png: &[u8]) -> Result<usize, String> {
    if !png.starts_with(PNG_SIGNATURE) {
        return Err("A captura não é um PNG válido.".into());
    }
    if png.len() > MAX_FRAME_BYTES {
        return Err("O quadro excede o limite de 16 MB.".into());
    }
    let mut metrics = recording
        .metrics
        .lock()
        .map_err(|_| "A gravação está indisponível.")?;
    if metrics.state != "recording" {
        return Err("A gravação já foi encerrada.".into());
    }
    if metrics.frames >= MAX_FRAMES || metrics.bytes.saturating_add(png.len()) > MAX_BYTES {
        metrics.state = "complete";
        drop(metrics);
        finish(
            recording,
            Some("Limite de duração, quadros ou espaço atingido.".into()),
        )?;
        return Err("A gravação atingiu o limite local de segurança.".into());
    }
    let index = metrics.frames + 1;
    let elapsed = recording.started.elapsed().as_millis() as u64;
    let filename = format!("{:06}-{elapsed:010}.png", index);
    let path = recording.directory.join("frames").join(&filename);
    std::fs::write(&path, png)
        .map_err(|error| format!("Não foi possível guardar o quadro: {error}"))?;
    let line = json!({
        "type": "frame",
        "index": index,
        "atMs": elapsed,
        "file": format!("frames/{filename}"),
        "bytes": png.len(),
    });
    use std::io::Write;
    let mut manifest = std::fs::OpenOptions::new()
        .append(true)
        .open(&recording.manifest)
        .map_err(|error| error.to_string())?;
    serde_json::to_writer(&mut manifest, &line).map_err(|error| error.to_string())?;
    manifest
        .write_all(b"\n")
        .map_err(|error| error.to_string())?;
    metrics.frames = index;
    metrics.bytes += png.len();
    Ok(index)
}

fn finish(recording: &Recording, error: Option<String>) -> Result<(), String> {
    let _finalizing = recording
        .finalizing
        .lock()
        .map_err(|_| "A gravação está indisponível.")?;
    if recording.finished.load(Ordering::Acquire) {
        return Ok(());
    }
    {
        let mut metrics = recording
            .metrics
            .lock()
            .map_err(|_| "A gravação está indisponível.")?;
        if let Some(error) = error {
            metrics.error = Some(error);
        }
        metrics.state = "complete";
    }
    let final_status = status(recording);
    let summary = json!({
        "format": "ade-screen-session",
        "version": 1,
        "id": recording.id,
        "surface": recording.surface,
        "target": recording.target,
        "startedAt": recording.started_at,
        "durationMs": final_status.elapsed_ms,
        "intervalMs": final_status.interval_ms,
        "frames": final_status.frames,
        "bytes": final_status.bytes,
        "manifest": recording.manifest,
        "error": final_status.error,
    });
    std::fs::write(
        recording.directory.join("summary.json"),
        serde_json::to_vec_pretty(&summary).map_err(|error| error.to_string())?,
    )
    .map_err(|error| format!("Não foi possível fechar o índice da gravação: {error}"))?;
    recording.finished.store(true, Ordering::Release);
    recording.done.notify_waiters();
    Ok(())
}

fn create_recording(
    app: &AppHandle,
    source: Source,
    interval_ms: u64,
    owner: Option<String>,
) -> Result<Arc<Recording>, String> {
    let id = uuid::Uuid::new_v4().simple().to_string();
    let started_at = chrono::Utc::now().to_rfc3339();
    let target = match &source {
        Source::Ios(id) | Source::Android(id) | Source::Browser(id) => id.clone(),
        Source::Desktop => "main-display".into(),
    };
    let directory = default_data_root(app)?.join("recordings").join(&id);
    std::fs::create_dir_all(directory.join("frames"))
        .map_err(|error| format!("Não foi possível criar a pasta da gravação: {error}"))?;
    let manifest = directory.join("manifest.ndjson");
    let header = json!({
        "type": "session",
        "format": "ade-screen-session",
        "version": 1,
        "id": id,
        "surface": surface_name(&source),
        "target": target,
        "startedAt": started_at,
        "intervalMs": interval_ms,
        "frameFormat": "PNG",
        "timestamps": "milliseconds since session start",
        "framesDirectory": "frames/",
    });
    std::fs::write(
        &manifest,
        [
            serde_json::to_vec(&header).map_err(|error| error.to_string())?,
            vec![b'\n'],
        ]
        .concat(),
    )
    .map_err(|error| format!("Não foi possível criar o índice da gravação: {error}"))?;
    Ok(Arc::new(Recording {
        id,
        surface: surface_name(&source),
        source,
        target,
        owner,
        interval: Duration::from_millis(interval_ms),
        started: Instant::now(),
        started_at,
        directory,
        manifest,
        stop: AtomicBool::new(false),
        finished: AtomicBool::new(false),
        finalizing: Mutex::new(()),
        done: tokio::sync::Notify::new(),
        metrics: Mutex::new(Metrics {
            frames: 0,
            bytes: 0,
            state: "recording",
            error: None,
        }),
    }))
}

fn capture_desktop() -> Result<Vec<u8>, String> {
    #[cfg(target_os = "macos")]
    {
        let path = std::env::temp_dir().join(format!(
            "ade-recording-{}.png",
            uuid::Uuid::new_v4().simple()
        ));
        let mut command = crate::util::spawn::hidden_command("/usr/sbin/screencapture");
        command.args(["-x", "-t", "png"]).arg(&path);
        let output = crate::util::spawn::output(&mut command, Duration::from_secs(15))
            .map_err(|error| error.to_string())?;
        if !output.status.success() {
            let _ = std::fs::remove_file(&path);
            return Err("Não foi possível capturar a tela principal do Mac.".into());
        }
        let result = std::fs::read(&path).map_err(|error| error.to_string());
        let _ = std::fs::remove_file(path);
        result
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("A gravação de Computer Use do desktop está disponível no macOS.".into())
    }
}

async fn capture(app: &AppHandle, source: &Source) -> Result<Vec<u8>, String> {
    match source {
        Source::Ios(id) => {
            let app = app.clone();
            let id = id.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let path = std::env::temp_dir().join(format!(
                    "ade-recording-{}.png",
                    uuid::Uuid::new_v4().simple()
                ));
                let result = if crate::iphone::model::is_physical(&id) {
                    crate::iphone::ops::screenshot_to(&app, &id, &path)
                } else {
                    crate::simulator::ops::screenshot_to(&id, &path)
                };
                result?;
                let bytes = std::fs::read(&path).map_err(|error| error.to_string());
                let _ = std::fs::remove_file(path);
                bytes
            })
            .await
            .map_err(|error| error.to_string())?
        }
        Source::Android(serial) => {
            let serial = serial.clone();
            tauri::async_runtime::spawn_blocking(move || crate::android::screenshot(&serial))
                .await
                .map_err(|error| error.to_string())?
        }
        Source::Desktop => tauri::async_runtime::spawn_blocking(capture_desktop)
            .await
            .map_err(|error| error.to_string())?,
        Source::Browser(_) => Err("O navegador entrega os quadros pelo painel aberto.".into()),
    }
}

async fn record_loop(app: AppHandle, recording: Arc<Recording>) {
    let mut failures = 0;
    while !recording.stop.load(Ordering::Acquire)
        && recording.started.elapsed() < MAX_DURATION
        && status(&recording).frames < MAX_FRAMES
        && status(&recording).bytes < MAX_BYTES
    {
        let next = tokio::time::Instant::now() + recording.interval;
        match capture(&app, &recording.source).await {
            Ok(png) => match append_png(&recording, &png) {
                Ok(_) => failures = 0,
                Err(error) => {
                    set_error(&recording, error);
                    break;
                }
            },
            Err(error) => {
                failures += 1;
                if failures >= 3 {
                    set_error(&recording, error);
                    break;
                }
            }
        }
        emit(&app, &recording);
        if tokio::time::Instant::now() < next && !recording.stop.load(Ordering::Acquire) {
            tokio::time::sleep_until(next).await;
        }
    }
    if !recording.finished.load(Ordering::Acquire) {
        let reason = if recording.started.elapsed() >= MAX_DURATION
            || status(&recording).frames >= MAX_FRAMES
            || status(&recording).bytes >= MAX_BYTES
        {
            Some("Limite local de 180 segundos, 600 quadros ou 128 MB atingido.".into())
        } else {
            None
        };
        let _ = finish(&recording, reason);
    }
    emit(&app, &recording);
}

fn install(app: &AppHandle, recording: Arc<Recording>) -> Result<Status, String> {
    let mut current = active()
        .lock()
        .map_err(|_| "O gravador está indisponível.")?;
    if let Some(active) = current.as_ref() {
        return Err(format!(
            "Já existe uma gravação em {}. Pare essa sessão antes de iniciar outra.",
            active.surface
        ));
    }
    *current = Some(recording.clone());
    if !matches!(recording.source, Source::Browser(_)) {
        let app = app.clone();
        tauri::async_runtime::spawn(record_loop(app, recording.clone()));
    } else {
        let app = app.clone();
        tauri::async_runtime::spawn(browser_watchdog(app, recording.clone()));
    }
    emit(app, &recording);
    Ok(status(&recording))
}

/// Fecha a sessão de navegador no limite rígido de duração caso ela siga ativa.
async fn browser_watchdog(app: AppHandle, recording: Arc<Recording>) {
    tokio::time::sleep(MAX_DURATION).await;
    if !recording.finished.load(Ordering::Acquire) {
        let _ = finish(
            &recording,
            Some("Limite local de 180 segundos atingido.".into()),
        );
        emit(&app, &recording);
    }
}

pub fn start_user(
    app: &AppHandle,
    surface: &str,
    target: &str,
    interval: Option<u64>,
) -> Result<Value, String> {
    let interval = interval_ms(interval)?;
    let source = source(surface, target)?;
    if matches!(source, Source::Desktop) {
        return Err("Para gravar o desktop, use Computer Use: ele pede autorização antes da primeira captura.".into());
    }
    let recording = create_recording(app, source, interval, None)?;
    Ok(serde_json::to_value(install(app, recording)?).map_err(|error| error.to_string())?)
}

fn resolve_agent_source(actor: &str, surface: &str, wanted: &str) -> Result<Source, String> {
    let reachable = crate::surfaces::reach(actor);
    let kind = match surface {
        "ios" => "ios",
        "android" => "android",
        other => {
            return Err(format!(
                "Agente usa gravação ios, android ou desktop; recebido {other}."
            ));
        }
    };
    let mut matches: Vec<_> = reachable
        .into_iter()
        .filter(|item| {
            item.kind() == Some(kind)
                && (item.id == wanted
                    || item.portal.name.eq_ignore_ascii_case(wanted)
                    || item.portal.udid.as_deref() == Some(wanted)
                    || item.portal.serial.as_deref() == Some(wanted))
        })
        .collect();
    if matches.len() != 1 {
        let reachable_names: Vec<_> = crate::surfaces::reach(actor)
            .into_iter()
            .filter(|item| item.kind() == Some(kind))
            .map(|item| format!("{} ({})", item.portal.name, item.id))
            .collect();
        return Err(if matches.is_empty() {
            format!(
                "'{wanted}' não é uma superfície {kind} conectada a este agente. Acessíveis: {}.",
                if reachable_names.is_empty() {
                    "nenhuma".into()
                } else {
                    reachable_names.join(", ")
                }
            )
        } else {
            format!("Há mais de uma superfície chamada '{wanted}'. Use o id.")
        });
    }
    let item = matches.pop().ok_or("Superfície indisponível.")?;
    item.allows("shot")?;
    if kind == "ios" {
        return Ok(Source::Ios(
            item.portal
                .udid
                .filter(|id| !id.is_empty())
                .ok_or("Escolha um aparelho no nó iOS antes de gravar.")?,
        ));
    }
    let serial = item
        .portal
        .serial
        .filter(|value| !value.is_empty())
        .ok_or("Escolha um dispositivo Android no nó antes de gravar.")?;
    Ok(Source::Android(crate::android::pick_serial(
        Some(&serial),
        &crate::android::devices()?,
    )?))
}

fn owner_actor(args: &Value) -> Result<String, String> {
    let session = args
        .get("session")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty());
    crate::terminal::authorize_actor(
        session,
        args.get("from").and_then(Value::as_str),
        crate::ipc::current_client_pid(),
    )
}

pub fn start_agent(app: &AppHandle, args: &Value) -> Result<Value, String> {
    let owner = owner_actor(args)?;
    let surface = args
        .get("surface")
        .and_then(Value::as_str)
        .ok_or("Informe --surface ios, android ou desktop.")?;
    let target = args.get("target").and_then(Value::as_str).unwrap_or("");
    let interval = interval_ms(
        args.get("intervalMs")
            .or_else(|| args.get("interval_ms"))
            .and_then(Value::as_u64),
    )?;
    let source = if surface == "desktop" {
        authorize_desktop(app, &owner)?;
        Source::Desktop
    } else {
        resolve_agent_source(&owner, surface, target)?
    };
    let recording = create_recording(app, source, interval, Some(owner))?;
    Ok(serde_json::to_value(install(app, recording)?).map_err(|error| error.to_string())?)
}

fn authorize_desktop(app: &AppHandle, owner: &str) -> Result<(), String> {
    let db = app
        .try_state::<crate::database::DbConnection>()
        .ok_or("Banco de dados indisponível.")?
        .inner()
        .clone();
    crate::computer_use::desktop::authorize_recording(app, db, owner)?;
    Ok(())
}

pub async fn stop_user(
    app: &AppHandle,
    id: Option<&str>,
    owner: Option<&str>,
) -> Result<Value, String> {
    let recording = active()
        .lock()
        .map_err(|_| "O gravador está indisponível.")?
        .clone()
        .ok_or("Não há gravação ativa.")?;
    if id.is_some_and(|id| id != recording.id) {
        return Err("O id não corresponde à sessão ativa.".into());
    }
    if owner.is_some_and(|owner| {
        recording
            .owner
            .as_deref()
            .is_some_and(|active_owner| active_owner != owner)
    }) {
        return Err("Só o agente que iniciou esta sessão pode encerrá-la.".into());
    }
    if !recording.finished.load(Ordering::Acquire) {
        recording.stop.store(true, Ordering::Release);
        if matches!(recording.source, Source::Browser(_)) {
            // O produtor de quadros fica no frontend; encerrar no backend precisa fechar o manifesto na hora.
            finish(&recording, None)?;
        } else {
            let notified = recording.done.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if !recording.finished.load(Ordering::Acquire) {
                let _ = tokio::time::timeout(Duration::from_secs(30), notified).await;
            }
        }
    }
    if !recording.finished.load(Ordering::Acquire) {
        return Err("A captura atual ainda está terminando; consulte status e pare de novo em alguns segundos.".into());
    }
    let value = serde_json::to_value(status(&recording)).map_err(|error| error.to_string())?;
    let mut current = active()
        .lock()
        .map_err(|_| "O gravador está indisponível.")?;
    if current
        .as_ref()
        .is_some_and(|active| active.id == recording.id)
    {
        *current = None;
    }
    let _ = app.emit(UPDATE_EVENT, Value::Null);
    Ok(value)
}

pub fn status_value(owner: Option<&str>) -> Result<Value, String> {
    let current = active()
        .lock()
        .map_err(|_| "O gravador está indisponível.")?;
    let Some(recording) = current.as_ref() else {
        return Ok(Value::Null);
    };
    if recording
        .owner
        .as_deref()
        .is_some_and(|active_owner| Some(active_owner) != owner)
    {
        return Err("Esta sessão pertence a outro agente.".into());
    }
    serde_json::to_value(status(recording)).map_err(|error| error.to_string())
}

/// A interface do usuário pode acompanhar uma sessão iniciada por qualquer agente.
pub fn user_status() -> Result<Value, String> {
    let current = active()
        .lock()
        .map_err(|_| "O gravador está indisponível.")?;
    current.as_ref().map_or(Ok(Value::Null), |recording| {
        serde_json::to_value(status(recording)).map_err(|error| error.to_string())
    })
}

pub fn append_browser_frame(app: &AppHandle, id: &str, path: &Path) -> Result<Value, String> {
    let recording = active()
        .lock()
        .map_err(|_| "O gravador está indisponível.")?
        .clone()
        .ok_or("Não há gravação ativa.")?;
    if recording.id != id || recording.surface != "browser" {
        return Err("O quadro não corresponde à gravação de navegador ativa.".into());
    }
    let root = crate::preview::capture::capture_dir();
    let root = std::fs::canonicalize(root).map_err(|error| error.to_string())?;
    let file = std::fs::canonicalize(path).map_err(|error| error.to_string())?;
    if !file.starts_with(&root) {
        return Err("O arquivo do quadro precisa vir da captura local da ADE.".into());
    }
    let size = std::fs::metadata(&file)
        .map_err(|error| error.to_string())?
        .len();
    if size > MAX_FRAME_BYTES as u64 {
        let _ = std::fs::remove_file(&file);
        return Err("O quadro excede o limite de 16 MB.".into());
    }
    let bytes = std::fs::read(&file).map_err(|error| error.to_string())?;
    let _ = std::fs::remove_file(file);
    let frame = match append_png(&recording, &bytes) {
        Ok(frame) => frame,
        Err(error) => {
            if recording.finished.load(Ordering::Acquire) {
                emit(app, &recording);
            }
            return Err(error);
        }
    };
    let value = serde_json::to_value(status(&recording))
        .map_err(|error| error.to_string())
        .map(|mut value| {
            value["frame"] = json!(frame);
            value
        })?;
    emit(app, &recording);
    Ok(value)
}

#[tauri::command]
pub fn screen_recording_status() -> Result<Value, String> {
    user_status()
}

#[tauri::command]
pub fn screen_recording_start(
    app: AppHandle,
    surface: String,
    target: String,
    interval_ms: Option<u64>,
) -> Result<Value, String> {
    start_user(&app, &surface, &target, interval_ms)
}

#[tauri::command]
pub async fn screen_recording_stop(app: AppHandle, id: Option<String>) -> Result<Value, String> {
    stop_user(&app, id.as_deref(), None).await
}

#[tauri::command]
pub fn screen_recording_append_browser_frame(
    app: AppHandle,
    id: String,
    path: String,
) -> Result<Value, String> {
    append_browser_frame(&app, &id, Path::new(&path))
}

pub(crate) fn agent_status(args: &Value) -> Result<Value, String> {
    let owner = owner_actor(args)?;
    status_value(Some(&owner))
}

pub(crate) fn agent_stop(app: &AppHandle, args: &Value) -> Result<Value, String> {
    let owner = owner_actor(args)?;
    let id = args.get("id").and_then(Value::as_str);
    tauri::async_runtime::block_on(stop_user(app, id, Some(&owner)))
}
