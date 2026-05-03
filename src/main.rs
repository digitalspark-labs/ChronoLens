mod proof;

use std::{
    collections::HashMap,
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::Arc,
};

use axum::{
    Json, Router,
    extract::{ConnectInfo, Multipart, Path as AxumPath, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use tokio::{fs, sync::RwLock};
use tower_http::{services::ServeDir, trace::TraceLayer};
use tracing::info;
use uuid::Uuid;

use crate::proof::{ProofRecord, build_proof_record, sanitize_filename};

type SharedProofs = Arc<RwLock<HashMap<Uuid, ProofRecord>>>;

#[derive(Clone)]
struct AppState {
    proofs: SharedProofs,
    data_dir: PathBuf,
}

#[derive(Serialize)]
struct ApiError {
    error: String,
}

#[derive(Serialize)]
struct ApiStatus {
    service: &'static str,
    status: &'static str,
    generated_at: chrono::DateTime<Utc>,
    stored_proofs: usize,
}

#[derive(Deserialize)]
struct VerifyPayload {
    proof_id: Uuid,
    sha256: String,
}

#[derive(Serialize)]
struct VerifyResponse {
    proof_id: Uuid,
    is_match: bool,
    expected_sha256: String,
    provided_sha256: String,
}

#[tokio::main]
async fn main() {
    init_tracing();

    let data_dir = PathBuf::from("data");
    prepare_data_directories(&data_dir)
        .await
        .expect("failed to prepare data directories");

    let proofs = load_proofs(&data_dir)
        .await
        .expect("failed to load stored proofs");

    let state = AppState {
        proofs: Arc::new(RwLock::new(proofs)),
        data_dir,
    };

    let app = Router::new()
        .route("/", get(index))
        .route("/api/health", get(health))
        .route("/api/proofs", post(create_proof))
        .route("/api/proofs/{id}", get(get_proof))
        .route("/api/verify", post(verify_hash))
        .route("/api/verify-upload", post(verify_upload))
        .nest_service("/assets", ServeDir::new("static"))
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let addr = SocketAddr::from(([127, 0, 0, 1], 3000));
    info!("ChronoLens listening on http://{addr}");

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind TCP listener");

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
    .expect("server exited unexpectedly");
}

async fn index() -> Result<Html<String>, AppError> {
    let html = fs::read_to_string("static/index.html").await?;
    Ok(Html(html))
}

async fn health(State(state): State<AppState>) -> Json<ApiStatus> {
    let count = state.proofs.read().await.len();

    Json(ApiStatus {
        service: "chronolens",
        status: "ok",
        generated_at: Utc::now(),
        stored_proofs: count,
    })
}

async fn create_proof(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Result<Json<ProofRecord>, AppError> {
    let mut file_name = None;
    let mut content_type = None;
    let mut bytes = None;

    while let Some(field) = multipart.next_field().await? {
        if field.name() != Some("file") {
            continue;
        }

        file_name = field.file_name().map(sanitize_filename);
        content_type = field.content_type().map(ToOwned::to_owned);
        bytes = Some(field.bytes().await?.to_vec());
        break;
    }

    let bytes = bytes.ok_or_else(|| AppError::bad_request("missing file field"))?;
    let file_name = file_name.unwrap_or_else(|| "upload.bin".to_owned());
    let user_agent = headers
        .get("user-agent")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("unknown")
        .to_owned();

    let record = build_proof_record(
        &file_name,
        content_type,
        bytes,
        addr.ip().to_string(),
        user_agent,
    );

    persist_proof(&state, &record).await?;
    state.proofs.write().await.insert(record.id, record.clone());

    Ok(Json(record))
}

async fn get_proof(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<Uuid>,
) -> Result<Json<ProofRecord>, AppError> {
    let record = state
        .proofs
        .read()
        .await
        .get(&id)
        .cloned()
        .ok_or_else(|| AppError::not_found("proof not found"))?;

    Ok(Json(record))
}

async fn verify_hash(
    State(state): State<AppState>,
    Json(payload): Json<VerifyPayload>,
) -> Result<Json<VerifyResponse>, AppError> {
    let record = state
        .proofs
        .read()
        .await
        .get(&payload.proof_id)
        .cloned()
        .ok_or_else(|| AppError::not_found("proof not found"))?;

    let is_match = record.sha256 == payload.sha256.to_lowercase();

    Ok(Json(VerifyResponse {
        proof_id: record.id,
        is_match,
        expected_sha256: record.sha256,
        provided_sha256: payload.sha256,
    }))
}

async fn verify_upload(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> Result<Json<VerifyResponse>, AppError> {
    let mut proof_id = None;
    let mut uploaded = None;

    while let Some(field) = multipart.next_field().await? {
        match field.name() {
            Some("proof_id") => {
                let value = field.text().await?;
                proof_id = Some(
                    Uuid::parse_str(value.trim())
                        .map_err(|_| AppError::bad_request("invalid proof_id"))?,
                );
            }
            Some("file") => {
                uploaded = Some(field.bytes().await?.to_vec());
            }
            _ => {}
        }
    }

    let proof_id = proof_id.ok_or_else(|| AppError::bad_request("missing proof_id"))?;
    let file_bytes = uploaded.ok_or_else(|| AppError::bad_request("missing file field"))?;

    let record = state
        .proofs
        .read()
        .await
        .get(&proof_id)
        .cloned()
        .ok_or_else(|| AppError::not_found("proof not found"))?;

    let provided_sha256 = proof::sha256_hex(&file_bytes);
    let is_match = provided_sha256 == record.sha256;

    Ok(Json(VerifyResponse {
        proof_id,
        is_match,
        expected_sha256: record.sha256,
        provided_sha256,
    }))
}

async fn prepare_data_directories(data_dir: &Path) -> Result<(), AppError> {
    fs::create_dir_all(data_dir.join("uploads")).await?;
    fs::create_dir_all(data_dir.join("proofs")).await?;
    Ok(())
}

async fn load_proofs(data_dir: &Path) -> Result<HashMap<Uuid, ProofRecord>, AppError> {
    let mut proofs = HashMap::new();
    let proofs_dir = data_dir.join("proofs");
    let mut entries = fs::read_dir(proofs_dir).await?;

    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("json") {
            continue;
        }

        let content = fs::read_to_string(&path).await?;
        let proof: ProofRecord = serde_json::from_str(&content)?;
        proofs.insert(proof.id, proof);
    }

    Ok(proofs)
}

async fn persist_proof(state: &AppState, record: &ProofRecord) -> Result<(), AppError> {
    let proofs_path = state
        .data_dir
        .join("proofs")
        .join(format!("{}.json", record.id));
    let upload_path = state
        .data_dir
        .join("uploads")
        .join(format!("{}-{}", record.id, record.original_filename));

    fs::write(upload_path, &record.file_bytes).await?;
    let json = serde_json::to_vec_pretty(record)?;
    fs::write(proofs_path, json).await?;

    Ok(())
}

fn init_tracing() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "chronolens=info,tower_http=info".into()),
        )
        .init();
}

#[derive(Debug)]
enum AppError {
    BadRequest(String),
    NotFound(String),
    Io(std::io::Error),
    Multipart(axum::extract::multipart::MultipartError),
    Serde(serde_json::Error),
}

impl AppError {
    fn bad_request(message: impl Into<String>) -> Self {
        Self::BadRequest(message.into())
    }

    fn not_found(message: impl Into<String>) -> Self {
        Self::NotFound(message.into())
    }
}

impl From<std::io::Error> for AppError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<axum::extract::multipart::MultipartError> for AppError {
    fn from(value: axum::extract::multipart::MultipartError) -> Self {
        Self::Multipart(value)
    }
}

impl From<serde_json::Error> for AppError {
    fn from(value: serde_json::Error) -> Self {
        Self::Serde(value)
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            AppError::BadRequest(message) => (StatusCode::BAD_REQUEST, message),
            AppError::NotFound(message) => (StatusCode::NOT_FOUND, message),
            AppError::Io(error) => (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
            AppError::Multipart(error) => (StatusCode::BAD_REQUEST, error.to_string()),
            AppError::Serde(error) => (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
        };

        (status, Json(ApiError { error: message })).into_response()
    }
}
