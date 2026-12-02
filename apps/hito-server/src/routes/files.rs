// SPDX-License-Identifier: MIT OR Apache-2.0
//! Files attached to tasks. Clients encrypt each file before uploading it and put its key in the
//! task's sealed content, so the server stores and serves bytes it cannot read.

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use hito_core::{limits, ProjectId};
use hito_protocol::UploadedFile;

use super::{check_write, project_access};
use crate::auth::{now_ms, Auth};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// The smallest ciphertext a client can produce: an XChaCha20-Poly1305 nonce and tag around nothing.
const MIN_BYTES: usize = 24 + 16;

/// A little more than the largest file, for the nonce and tag.
pub const HARD_MAX_BYTES: usize = limits::FILE_MAX_BYTES as usize + 64;

/// `POST /projects/{id}/files`: the raw ciphertext as the body.
pub async fn upload(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
    bytes: Bytes,
) -> AppResult<(StatusCode, Json<UploadedFile>)> {
    let access = project_access(&state, ProjectId(id), auth.user.id).await?;
    access.check_edit()?;
    check_write(&state, auth.user.id)?;
    let max = state.config.limits.max_file_bytes.min(HARD_MAX_BYTES);
    if bytes.len() > max {
        let mut e = AppError::invalid(format!(
            "files can be at most {} MB on this server",
            max / (1024 * 1024)
        ));
        e.body.field = Some("file".into());
        return Err(e);
    }
    if bytes.len() < MIN_BYTES {
        return Err(AppError::invalid("this is not an encrypted file"));
    }
    let file = match state
        .store
        .insert_file(access.id(), auth.user.id, &bytes, now_ms())
        .await
    {
        Ok(file) => file,
        Err(hito_storage::StoreError::Limit) => {
            return Err(AppError::conflict(format!(
                "a project holds at most {} files",
                limits::FILES_PER_PROJECT_MAX
            )))
        }
        Err(e) => return Err(e.into()),
    };
    Ok((
        StatusCode::CREATED,
        Json(UploadedFile {
            id: file,
            size: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
        }),
    ))
}

/// `GET /files/{id}`: the ciphertext, for anyone who can read the project. Anyone else gets
/// "not found", as for a file that does not exist.
pub async fn download(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    let project = state
        .store
        .file_project(id)
        .await?
        .ok_or_else(AppError::not_found)?;
    project_access(&state, project, auth.user.id).await?;
    let data = state
        .store
        .file_data(id)
        .await?
        .ok_or_else(AppError::not_found)?;
    Ok((
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/octet-stream"),
        )],
        data,
    )
        .into_response())
}

/// `DELETE /files/{id}`: whoever may edit the project can remove one of its files.
pub async fn remove(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
) -> AppResult<StatusCode> {
    let project = state
        .store
        .file_project(id)
        .await?
        .ok_or_else(AppError::not_found)?;
    let access = project_access(&state, project, auth.user.id).await?;
    access.check_edit()?;
    check_write(&state, auth.user.id)?;
    state.store.delete_file(id).await?;
    Ok(StatusCode::NO_CONTENT)
}
