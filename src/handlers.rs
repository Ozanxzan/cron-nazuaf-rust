use crate::auth::{
    extract_session_cookie, generate_token_32, hash_password, session_clear_cookie_header,
    session_set_cookie_header, sha256_hex, verify_password, RESET_TTL_MS, SESSION_TTL_MS,
};
use crate::db::{Db, UserRow};
use crate::scheduler::{
    compute_next_run_at, execute_job, validate_schedule, validate_url, Schedule,
};
use axum::{
    extract::{Path, State},
    http::{header::SET_COOKIE, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub http_client: reqwest::Client,
    pub port: u16,
}

pub struct ApiError {
    pub status: StatusCode,
    pub message: String,
}

impl ApiError {
    pub fn bad_request(msg: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            message: msg.into(),
        }
    }

    pub fn unauthorized(msg: impl Into<String>) -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            message: msg.into(),
        }
    }

    pub fn not_found(msg: impl Into<String>) -> Self {
        Self {
            status: StatusCode::NOT_FOUND,
            message: msg.into(),
        }
    }

    pub fn internal(msg: impl Into<String>) -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            message: msg.into(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({ "error": self.message }))).into_response()
    }
}

fn require_auth(state: &AppState, headers: &HeaderMap) -> Result<(UserRow, String), ApiError> {
    let session_id = extract_session_cookie(headers)
        .ok_or_else(|| ApiError::unauthorized("Sesi berakhir. Silakan masuk kembali."))?;
    let now_ms = Utc::now().timestamp_millis();
    let user = state
        .db
        .find_user_by_session(&session_id, now_ms)
        .map_err(|_| ApiError::internal("Terjadi kesalahan pada database."))?
        .ok_or_else(|| ApiError::unauthorized("Sesi berakhir. Silakan masuk kembali."))?;
    Ok((user, session_id))
}

fn validate_email(raw: &str) -> Result<String, ApiError> {
    let trimmed = raw.trim().to_lowercase();
    if trimmed.is_empty() || trimmed.len() > 200 {
        return Err(ApiError::bad_request("Format email tidak valid."));
    }
    let parts: Vec<&str> = trimmed.split('@').collect();
    if parts.len() != 2 || parts[0].is_empty() || !parts[1].contains('.') || parts[1].starts_with('.') || parts[1].ends_with('.') {
        return Err(ApiError::bad_request("Format email tidak valid."));
    }
    Ok(trimmed)
}

fn validate_password(password: &str) -> Result<(), ApiError> {
    let len = password.chars().count();
    if !(10..=100).contains(&len) {
        return Err(ApiError::bad_request(
            "Password harus terdiri dari 10 hingga 100 karakter.",
        ));
    }
    Ok(())
}

fn validate_name(raw: &str) -> Result<String, ApiError> {
    let trimmed = raw.trim();
    let len = trimmed.chars().count();
    if len == 0 || len > 50 {
        return Err(ApiError::bad_request(
            "Nama harus diisi dan maksimal 50 karakter.",
        ));
    }
    Ok(trimmed.to_string())
}

fn validate_title(raw: &str) -> Result<String, ApiError> {
    let trimmed = raw.trim();
    let len = trimmed.chars().count();
    if len == 0 || len > 80 {
        return Err(ApiError::bad_request(
            "Nama job harus diisi dan maksimal 80 karakter.",
        ));
    }
    Ok(trimmed.to_string())
}

// --- Auth handlers ---

#[derive(Deserialize)]
pub struct RegisterReq {
    pub name: String,
    pub email: String,
    pub password: String,
}

pub async fn register(
    State(state): State<AppState>,
    Json(req): Json<RegisterReq>,
) -> Result<Response, ApiError> {
    let name = validate_name(&req.name)?;
    let email = validate_email(&req.email)?;
    validate_password(&req.password)?;

    if state
        .db
        .find_user_by_email(&email)
        .map_err(|_| ApiError::internal("Terjadi kesalahan pada database."))?
        .is_some()
    {
        return Err(ApiError::bad_request("Email sudah terdaftar."));
    }

    let now_ms = Utc::now().timestamp_millis();
    let user_id = uuid::Uuid::new_v4().to_string();
    let (password_hash, password_salt) = hash_password(&req.password);

    state
        .db
        .create_user(&user_id, &name, &email, &password_hash, &password_salt, now_ms)
        .map_err(|_| ApiError::bad_request("Email sudah terdaftar."))?;

    let session_id = generate_token_32();
    state
        .db
        .create_session(&session_id, &user_id, now_ms, now_ms + SESSION_TTL_MS)
        .map_err(|_| ApiError::internal("Gagal membuat sesi."))?;

    let mut resp = Json(json!({
        "user": {
            "id": user_id,
            "name": name,
            "email": email,
            "created_at": now_ms
        }
    }))
    .into_response();

    if let Ok(val) = HeaderValue::from_str(&session_set_cookie_header(&session_id)) {
        resp.headers_mut().insert(SET_COOKIE, val);
    }
    Ok(resp)
}

#[derive(Deserialize)]
pub struct LoginReq {
    pub email: String,
    pub password: String,
}

pub async fn login(
    State(state): State<AppState>,
    Json(req): Json<LoginReq>,
) -> Result<Response, ApiError> {
    let email = req.email.trim().to_lowercase();
    let user = state
        .db
        .find_user_by_email(&email)
        .map_err(|_| ApiError::internal("Terjadi kesalahan pada database."))?
        .ok_or_else(|| ApiError::unauthorized("Email atau password salah."))?;

    if !verify_password(&req.password, &user.password_hash, &user.password_salt) {
        return Err(ApiError::unauthorized("Email atau password salah."));
    }

    let now_ms = Utc::now().timestamp_millis();
    let session_id = generate_token_32();
    state
        .db
        .create_session(&session_id, &user.id, now_ms, now_ms + SESSION_TTL_MS)
        .map_err(|_| ApiError::internal("Gagal membuat sesi."))?;

    let mut resp = Json(json!({
        "user": user
    }))
    .into_response();

    if let Ok(val) = HeaderValue::from_str(&session_set_cookie_header(&session_id)) {
        resp.headers_mut().insert(SET_COOKIE, val);
    }
    Ok(resp)
}

pub async fn logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(session_id) = extract_session_cookie(&headers) {
        let _ = state.db.delete_session(&session_id);
    }
    let mut resp = Json(json!({ "ok": true })).into_response();
    resp.headers_mut()
        .insert(SET_COOKIE, HeaderValue::from_static(session_clear_cookie_header()));
    resp
}

#[derive(Deserialize)]
pub struct ForgotReq {
    pub email: String,
}

pub async fn forgot_password(
    State(state): State<AppState>,
    Json(req): Json<ForgotReq>,
) -> Result<Response, ApiError> {
    let email = req.email.trim().to_lowercase();
    if let Ok(Some(user)) = state.db.find_user_by_email(&email) {
        let token = generate_token_32();
        let token_hash = sha256_hex(&token);
        let reset_id = uuid::Uuid::new_v4().to_string();
        let expires_at = Utc::now().timestamp_millis() + RESET_TTL_MS;
        if state
            .db
            .create_password_reset(&reset_id, &user.id, &token_hash, expires_at)
            .is_ok()
        {
            println!(
                "[reset-password] {} -> http://localhost:{}/?reset={}",
                user.email, state.port, token
            );
        }
    }

    Ok(Json(json!({
        "message": "Jika email terdaftar, tautan reset telah dikirim."
    }))
    .into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResetReq {
    pub token: String,
    pub new_password: String,
    pub confirm_password: String,
}

pub async fn reset_password(
    State(state): State<AppState>,
    Json(req): Json<ResetReq>,
) -> Result<Response, ApiError> {
    if req.token.trim().is_empty() {
        return Err(ApiError::bad_request(
            "Tautan reset tidak valid atau sudah kedaluwarsa.",
        ));
    }
    validate_password(&req.new_password)?;
    if req.new_password != req.confirm_password {
        return Err(ApiError::bad_request(
            "Konfirmasi password baru tidak cocok.",
        ));
    }

    let token_hash = sha256_hex(req.token.trim());
    let reset = state
        .db
        .find_password_reset_by_hash(&token_hash)
        .map_err(|_| ApiError::internal("Terjadi kesalahan pada database."))?
        .ok_or_else(|| {
            ApiError::bad_request("Tautan reset tidak valid atau sudah kedaluwarsa.")
        })?;

    let now_ms = Utc::now().timestamp_millis();
    if reset.used || reset.expires_at <= now_ms {
        return Err(ApiError::bad_request(
            "Tautan reset tidak valid atau sudah kedaluwarsa.",
        ));
    }

    let (password_hash, password_salt) = hash_password(&req.new_password);
    state
        .db
        .complete_password_reset(&reset.id, &reset.user_id, &password_hash, &password_salt)
        .map_err(|_| ApiError::internal("Gagal memperbarui password."))?;

    Ok(Json(json!({ "ok": true })).into_response())
}

// --- User / Jobs / History handlers ---

pub async fn get_me(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let (user, _) = require_auth(&state, &headers)?;
    let jobs = state
        .db
        .list_jobs_for_user(&user.id)
        .map_err(|_| ApiError::internal("Gagal memuat daftar cron job."))?;

    Ok(Json(json!({
        "user": user,
        "jobs": jobs
    }))
    .into_response())
}

pub async fn list_jobs(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let (user, _) = require_auth(&state, &headers)?;
    let jobs = state
        .db
        .list_jobs_for_user(&user.id)
        .map_err(|_| ApiError::internal("Gagal memuat daftar cron job."))?;

    Ok(Json(json!({ "jobs": jobs })).into_response())
}

#[derive(Deserialize)]
pub struct CreateJobReq {
    pub title: String,
    pub url: String,
    pub schedule: Schedule,
    #[serde(default = "default_true")]
    pub save_history: bool,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

pub async fn create_job(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateJobReq>,
) -> Result<Response, ApiError> {
    let (user, _) = require_auth(&state, &headers)?;
    let title = validate_title(&req.title)?;
    let url = validate_url(&req.url).map_err(ApiError::bad_request)?;
    validate_schedule(&req.schedule).map_err(ApiError::bad_request)?;

    let now_ms = Utc::now().timestamp_millis();
    let next_run_at = if req.enabled {
        Some(compute_next_run_at(&req.schedule, now_ms, None).map_err(ApiError::bad_request)?)
    } else {
        None
    };

    let schedule_json = serde_json::to_string(&req.schedule)
        .map_err(|_| ApiError::bad_request("Jadwal tidak valid."))?;
    let job_id = uuid::Uuid::new_v4().to_string();

    let job = state
        .db
        .create_job(
            &job_id,
            &user.id,
            &title,
            &url,
            &schedule_json,
            req.save_history,
            req.enabled,
            next_run_at,
            now_ms,
        )
        .map_err(|_| ApiError::internal("Gagal menyimpan cron job."))?;

    Ok(Json(json!({ "job": job })).into_response())
}

#[derive(Deserialize)]
pub struct PatchJobReq {
    pub title: Option<String>,
    pub url: Option<String>,
    pub schedule: Option<Schedule>,
    pub save_history: Option<bool>,
    pub enabled: Option<bool>,
}

pub async fn patch_job(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(job_id): Path<String>,
    Json(req): Json<PatchJobReq>,
) -> Result<Response, ApiError> {
    let (user, _) = require_auth(&state, &headers)?;
    let existing = state
        .db
        .find_job_for_user(&job_id, &user.id)
        .map_err(|_| ApiError::internal("Terjadi kesalahan pada database."))?
        .ok_or_else(|| ApiError::not_found("Cron job tidak ditemukan."))?;

    let title = match req.title {
        Some(t) => validate_title(&t)?,
        None => existing.title.clone(),
    };
    let url = match req.url {
        Some(u) => validate_url(&u).map_err(ApiError::bad_request)?,
        None => existing.url.clone(),
    };
    let save_history = req.save_history.unwrap_or(existing.save_history);
    let enabled = req.enabled.unwrap_or(existing.enabled);

    let (schedule_json, schedule_obj, schedule_changed) = match req.schedule {
        Some(s) => {
            validate_schedule(&s).map_err(ApiError::bad_request)?;
            let serialized = serde_json::to_string(&s)
                .map_err(|_| ApiError::bad_request("Jadwal tidak valid."))?;
            let changed = serialized != existing.schedule_json;
            (serialized, s, changed)
        }
        None => {
            let parsed = serde_json::from_str::<Schedule>(&existing.schedule_json)
                .map_err(|_| ApiError::internal("Jadwal tersimpan tidak valid."))?;
            (existing.schedule_json.clone(), parsed, false)
        }
    };

    let now_ms = Utc::now().timestamp_millis();
    let next_run_at = if !enabled {
        None
    } else if schedule_changed || !existing.enabled || existing.next_run_at.is_none() {
        Some(compute_next_run_at(&schedule_obj, now_ms, None).map_err(ApiError::bad_request)?)
    } else {
        existing.next_run_at
    };

    let updated = state
        .db
        .update_job(
            &job_id,
            &user.id,
            &title,
            &url,
            &schedule_json,
            save_history,
            enabled,
            next_run_at,
            now_ms,
        )
        .map_err(|_| ApiError::internal("Gagal memperbarui cron job."))?
        .ok_or_else(|| ApiError::not_found("Cron job tidak ditemukan."))?;

    Ok(Json(json!({ "job": updated })).into_response())
}

pub async fn delete_job(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(job_id): Path<String>,
) -> Result<Response, ApiError> {
    let (user, _) = require_auth(&state, &headers)?;
    let deleted = state
        .db
        .delete_job(&job_id, &user.id)
        .map_err(|_| ApiError::internal("Gagal menghapus cron job."))?;

    if !deleted {
        return Err(ApiError::not_found("Cron job tidak ditemukan."));
    }

    Ok(Json(json!({ "ok": true })).into_response())
}

pub async fn run_job_now(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(job_id): Path<String>,
) -> Result<Response, ApiError> {
    let (user, _) = require_auth(&state, &headers)?;
    let job = state
        .db
        .find_job_for_user(&job_id, &user.id)
        .map_err(|_| ApiError::internal("Terjadi kesalahan pada database."))?
        .ok_or_else(|| ApiError::not_found("Cron job tidak ditemukan."))?;

    let result = execute_job(&state.db, &state.http_client, &job, false)
        .await
        .map_err(ApiError::internal)?;

    Ok(Json(json!({
        "status": result.status,
        "http_code": result.http_code
    }))
    .into_response())
}

pub async fn get_history(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let (user, _) = require_auth(&state, &headers)?;
    let logs = state
        .db
        .list_history_for_user(&user.id, 100)
        .map_err(|_| ApiError::internal("Gagal memuat riwayat eksekusi."))?;

    Ok(Json(json!({ "logs": logs })).into_response())
}

// --- Account handlers ---

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeEmailReq {
    pub current_password: String,
    pub new_email: String,
}

pub async fn change_email(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ChangeEmailReq>,
) -> Result<Response, ApiError> {
    let (user, _) = require_auth(&state, &headers)?;
    if !verify_password(&req.current_password, &user.password_hash, &user.password_salt) {
        return Err(ApiError::unauthorized("Password saat ini salah."));
    }

    let new_email = validate_email(&req.new_email)?;
    if let Some(other) = state
        .db
        .find_user_by_email(&new_email)
        .map_err(|_| ApiError::internal("Terjadi kesalahan pada database."))?
    {
        if other.id != user.id {
            return Err(ApiError::bad_request("Email sudah digunakan oleh akun lain."));
        }
    }

    state
        .db
        .update_user_email(&user.id, &new_email)
        .map_err(|_| ApiError::internal("Gagal memperbarui email."))?;

    Ok(Json(json!({ "email": new_email })).into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangePasswordReq {
    pub current_password: String,
    pub new_password: String,
    pub confirm_password: String,
}

pub async fn change_password(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ChangePasswordReq>,
) -> Result<Response, ApiError> {
    let (user, current_session_id) = require_auth(&state, &headers)?;
    if !verify_password(&req.current_password, &user.password_hash, &user.password_salt) {
        return Err(ApiError::unauthorized("Password saat ini salah."));
    }
    validate_password(&req.new_password)?;
    if req.new_password != req.confirm_password {
        return Err(ApiError::bad_request(
            "Konfirmasi password baru tidak cocok.",
        ));
    }

    let (password_hash, password_salt) = hash_password(&req.new_password);
    state
        .db
        .update_user_password(&user.id, &password_hash, &password_salt)
        .map_err(|_| ApiError::internal("Gagal memperbarui password."))?;

    state
        .db
        .delete_other_user_sessions(&user.id, &current_session_id)
        .map_err(|_| ApiError::internal("Gagal mengakhiri sesi lain."))?;

    Ok(Json(json!({ "ok": true })).into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteAccountReq {
    pub current_password: String,
    pub confirmation: String,
}

pub async fn delete_account(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<DeleteAccountReq>,
) -> Result<Response, ApiError> {
    let (user, _) = require_auth(&state, &headers)?;
    if req.confirmation != "HAPUS AKUN" {
        return Err(ApiError::bad_request(
            "Ketik HAPUS AKUN dengan benar untuk melanjutkan.",
        ));
    }
    if !verify_password(&req.current_password, &user.password_hash, &user.password_salt) {
        return Err(ApiError::unauthorized("Password saat ini salah."));
    }

    state
        .db
        .delete_user_cascade(&user.id)
        .map_err(|_| ApiError::internal("Gagal menghapus akun."))?;

    let mut resp = Json(json!({ "ok": true })).into_response();
    resp.headers_mut()
        .insert(SET_COOKIE, HeaderValue::from_static(session_clear_cookie_header()));
    Ok(resp)
}
