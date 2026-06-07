use std::net::SocketAddr;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use tokio::fs;
use tower_http::services::ServeDir;
use tower_http::trace::TraceLayer;

use crate::container;

#[derive(Clone)]
struct AppState {
    web_root: Arc<PathBuf>,
    browse_root: Arc<PathBuf>,
}

#[derive(Debug, Deserialize)]
struct PackRequest {
    input_path: String,
    output_path: Option<String>,
    password: String,
    mode: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PackQuickRequest {
    input_path: String,
    password: String,
}

#[derive(Debug, Deserialize)]
struct InspectRequest {
    input_path: String,
}

#[derive(Debug, Deserialize)]
struct DetectRequest {
    input_path: String,
}

#[derive(Debug, Deserialize)]
struct UnpackRequest {
    input_path: String,
    output_path: String,
    password: String,
}

#[derive(Debug, Deserialize)]
struct UnpackQuickRequest {
    input_path: String,
    password: String,
}

#[derive(Debug, Deserialize)]
struct PreviewRequest {
    input_path: String,
    password: String,
}

#[derive(Debug, Deserialize)]
struct BrowseRequest {
    path: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MediaQuery {
    path: String,
}

#[derive(Debug, Serialize)]
struct BrowseEntry {
    name: String,
    path: String,
    is_dir: bool,
    size_bytes: Option<u64>,
}

#[derive(Debug, Serialize)]
struct BrowseResponse {
    root_path: String,
    current_path: String,
    can_go_up: bool,
    parent_path: Option<String>,
    entries: Vec<BrowseEntry>,
}

#[derive(Debug, Serialize)]
struct FileOperationResponse {
    input_path: String,
    output_path: String,
    original_name: Option<String>,
}

#[derive(Debug, Serialize)]
struct ApiResponse<T> {
    ok: bool,
    data: T,
}

#[derive(Debug, Serialize)]
struct ErrorResponse {
    ok: bool,
    error: String,
}

pub async fn run() -> Result<()> {
    let web_root = Arc::new(PathBuf::from("web"));
    let browse_root = Arc::new(std::env::current_dir()?);
    let state = AppState {
        web_root,
        browse_root,
    };

    let app = Router::new()
        .route("/", get(index))
        .route("/api/pack", post(pack))
        .route("/api/pack-quick", post(pack_quick))
        .route("/api/detect", post(detect))
        .route("/api/inspect", post(inspect))
        .route("/api/unpack", post(unpack))
        .route("/api/unpack-quick", post(unpack_quick))
        .route("/api/preview", post(preview))
        .route("/api/browse", post(browse))
        .route("/api/media", get(media))
        .nest_service("/assets", ServeDir::new("web/assets"))
        .with_state(state)
        .layer(TraceLayer::new_for_http());

    let addr = SocketAddr::from(([127, 0, 0, 1], 3847));
    println!("Vimitsu running at http://{}", addr);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

async fn index(State(state): State<AppState>) -> Result<Html<String>, AppError> {
    let index_path = state.web_root.join("index.html");
    let mut html = fs::read_to_string(index_path)
        .await
        .map_err(AppError::from)?;
    let bootstrap = read_browse_response(&state.browse_root, &state.browse_root).await?;
    let bootstrap_json = serde_json::to_string(&bootstrap).map_err(anyhow::Error::from)?;
    html = html.replace("\"__BROWSE_BOOTSTRAP__\"", &bootstrap_json);
    Ok(Html(html))
}

async fn pack(
    Json(req): Json<PackRequest>,
) -> Result<Json<ApiResponse<container::ContainerInfo>>, AppError> {
    let input = PathBuf::from(&req.input_path);
    let output = req
        .output_path
        .map(PathBuf::from)
        .unwrap_or_else(|| container::default_output_for(&input));
    let mode = match req.mode.as_deref() {
        Some(value) => container::PackMode::parse(value)?,
        None => container::PackMode::default_for_pack(),
    };

    let info = container::pack_file(&input, &output, &req.password, mode).await?;
    Ok(Json(ApiResponse {
        ok: true,
        data: info,
    }))
}

async fn inspect(
    Json(req): Json<InspectRequest>,
) -> Result<Json<ApiResponse<container::ContainerInfo>>, AppError> {
    let info = container::inspect_file(PathBuf::from(req.input_path).as_path()).await?;
    Ok(Json(ApiResponse {
        ok: true,
        data: info,
    }))
}

async fn pack_quick(
    Json(req): Json<PackQuickRequest>,
) -> Result<Json<ApiResponse<FileOperationResponse>>, AppError> {
    let input = PathBuf::from(&req.input_path);
    let output = derive_encrypted_output(&input);
    container::pack_file(
        &input,
        &output,
        &req.password,
        container::PackMode::default_for_pack(),
    )
    .await?;

    Ok(Json(ApiResponse {
        ok: true,
        data: FileOperationResponse {
            input_path: input.display().to_string(),
            output_path: output.display().to_string(),
            original_name: None,
        },
    }))
}

async fn detect(
    Json(req): Json<DetectRequest>,
) -> Result<Json<ApiResponse<container::DetectionInfo>>, AppError> {
    let info = container::detect_file(PathBuf::from(req.input_path).as_path()).await?;
    Ok(Json(ApiResponse {
        ok: true,
        data: info,
    }))
}

async fn unpack(
    Json(req): Json<UnpackRequest>,
) -> Result<Json<ApiResponse<container::ContainerInfo>>, AppError> {
    let info = container::unpack_file(
        PathBuf::from(req.input_path).as_path(),
        PathBuf::from(req.output_path).as_path(),
        &req.password,
    )
    .await?;
    Ok(Json(ApiResponse {
        ok: true,
        data: info,
    }))
}

async fn unpack_quick(
    Json(req): Json<UnpackQuickRequest>,
) -> Result<Json<ApiResponse<FileOperationResponse>>, AppError> {
    let input = PathBuf::from(&req.input_path);
    let decrypted = container::decrypt_to_memory(&input, &req.password).await?;
    let output = derive_decrypted_output(&input, decrypted.header.original_name());
    fs::write(&output, &decrypted.bytes).await?;

    Ok(Json(ApiResponse {
        ok: true,
        data: FileOperationResponse {
            input_path: input.display().to_string(),
            output_path: output.display().to_string(),
            original_name: Some(decrypted.header.original_name().to_string()),
        },
    }))
}

async fn preview(Json(req): Json<PreviewRequest>) -> Result<Response, AppError> {
    let decrypted =
        container::decrypt_to_memory(PathBuf::from(req.input_path).as_path(), &req.password)
            .await?;

    let mut headers = HeaderMap::new();
    headers.insert(
        axum::http::header::CONTENT_TYPE,
        HeaderValue::from_str(decrypted.header.mime_type())
            .unwrap_or(HeaderValue::from_static("application/octet-stream")),
    );
    headers.insert(
        axum::http::header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!(
            "inline; filename=\"{}\"",
            sanitize_filename(decrypted.header.original_name())
        ))
        .unwrap_or(HeaderValue::from_static("inline")),
    );

    Ok((headers, Body::from(decrypted.bytes)).into_response())
}

async fn browse(
    State(state): State<AppState>,
    Json(req): Json<BrowseRequest>,
) -> Result<Json<ApiResponse<BrowseResponse>>, AppError> {
    let current = resolve_browse_path(&state.browse_root, req.path.as_deref())?;
    let data = read_browse_response(&state.browse_root, &current).await?;
    Ok(Json(ApiResponse { ok: true, data }))
}

async fn media(
    State(state): State<AppState>,
    Query(query): Query<MediaQuery>,
) -> Result<Response, AppError> {
    let path = resolve_file_path(&state.browse_root, &query.path)?;
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    let content_type = match ext.as_str() {
        "wav" => "audio/wav",
        "mp4" => "video/mp4",
        _ => return Err(AppError(anyhow::anyhow!("只支援 wav 與 mp4 預覽"))),
    };

    let bytes = fs::read(&path).await?;
    let mut headers = HeaderMap::new();
    headers.insert(
        axum::http::header::CONTENT_TYPE,
        HeaderValue::from_static(content_type),
    );
    Ok((headers, Body::from(bytes)).into_response())
}

async fn read_browse_response(root: &Path, current: &Path) -> Result<BrowseResponse, AppError> {
    let mut reader = fs::read_dir(current).await?;
    let mut entries = Vec::new();

    while let Some(entry) = reader.next_entry().await? {
        let file_type = entry.file_type().await?;

        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }

        let path = entry.path();
        let metadata = entry.metadata().await?;
        entries.push(BrowseEntry {
            name: name.to_string(),
            path: path.display().to_string(),
            is_dir: file_type.is_dir(),
            size_bytes: if file_type.is_dir() {
                None
            } else {
                Some(metadata.len())
            },
        });
    }

    entries.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.name.cmp(&b.name),
    });

    Ok(BrowseResponse {
        root_path: root.display().to_string(),
        current_path: current.display().to_string(),
        can_go_up: current != root,
        parent_path: current
            .parent()
            .filter(|parent| parent.starts_with(root) && *parent != current)
            .map(|parent| parent.display().to_string()),
        entries,
    })
}

fn resolve_browse_path(root: &Path, requested: Option<&str>) -> Result<PathBuf, AppError> {
    let candidate = match requested {
        Some(raw) if !raw.trim().is_empty() => {
            let requested = Path::new(raw);
            if requested.is_absolute() {
                requested.to_path_buf()
            } else {
                sanitize_browse_path(root, requested)?
            }
        }
        _ => root.to_path_buf(),
    };

    let canonical = candidate.canonicalize()?;
    let root_canonical = root.canonicalize()?;

    if !canonical.starts_with(&root_canonical) {
        return Err(AppError(anyhow::anyhow!("不能移出執行路徑")));
    }
    if !canonical.is_dir() {
        return Err(AppError(anyhow::anyhow!("瀏覽目標不是資料夾")));
    }

    Ok(canonical)
}

fn resolve_file_path(root: &Path, requested: &str) -> Result<PathBuf, AppError> {
    let requested = Path::new(requested);
    let candidate = if requested.is_absolute() {
        requested.to_path_buf()
    } else {
        sanitize_browse_path(root, requested)?
    };
    let canonical = candidate.canonicalize()?;
    let root_canonical = root.canonicalize()?;

    if !canonical.starts_with(&root_canonical) {
        return Err(AppError(anyhow::anyhow!("不能移出執行路徑")));
    }
    if !canonical.is_file() {
        return Err(AppError(anyhow::anyhow!("預覽目標不是檔案")));
    }

    Ok(canonical)
}

fn sanitize_browse_path(root: &Path, requested: &Path) -> Result<PathBuf, AppError> {
    let mut path = root.to_path_buf();

    for component in requested.components() {
        match component {
            Component::RootDir | Component::Prefix(_) => {}
            Component::CurDir => {}
            Component::ParentDir => {
                if path == root || !path.pop() {
                    return Err(AppError(anyhow::anyhow!("不能移到執行路徑的父目錄")));
                }
            }
            Component::Normal(part) => path.push(part),
        }
    }

    Ok(path)
}

fn sanitize_filename(name: &str) -> String {
    name.chars()
        .map(|ch| match ch {
            '"' | '\\' | '\n' | '\r' => '_',
            _ => ch,
        })
        .collect()
}

fn derive_encrypted_output(input: &Path) -> PathBuf {
    let parent = input.parent().unwrap_or_else(|| Path::new("."));
    let stem = input
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("file");
    parent.join(format!("{stem}_encrypted.wav"))
}

fn derive_decrypted_output(container_path: &Path, original_name: &str) -> PathBuf {
    let parent = container_path.parent().unwrap_or_else(|| Path::new("."));
    let original = Path::new(original_name);
    let stem = original
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("file");

    match original.extension().and_then(|value| value.to_str()) {
        Some(ext) if !ext.is_empty() => parent.join(format!("{stem}_decrypted.{ext}")),
        _ => parent.join(format!("{stem}_decrypted")),
    }
}

struct AppError(anyhow::Error);

impl From<anyhow::Error> for AppError {
    fn from(value: anyhow::Error) -> Self {
        Self(value)
    }
}

impl From<std::io::Error> for AppError {
    fn from(value: std::io::Error) -> Self {
        Self(value.into())
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = StatusCode::BAD_REQUEST;
        let body = Json(ErrorResponse {
            ok: false,
            error: self.0.to_string(),
        });
        (status, body).into_response()
    }
}
