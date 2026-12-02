// SPDX-License-Identifier: MIT OR Apache-2.0
//! Encrypted files attached to tasks. The server stores ciphertext it cannot read, per project.

use hito_core::{limits, ProjectId, UserId};

use crate::{Result, Store, StoreError};

impl Store {
    /// Store an uploaded file's ciphertext. Returns its id. A project holds at most
    /// [`limits::FILES_PER_PROJECT_MAX`] files.
    pub async fn insert_file(
        &self,
        project: ProjectId,
        uploader: UserId,
        data: &[u8],
        now: i64,
    ) -> Result<i64> {
        let size = i64::try_from(data.len()).unwrap_or(i64::MAX);
        let mut tx = self.pool.begin().await?;
        let held: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM files WHERE project_id = ?")
            .bind(project.0)
            .fetch_one(&mut *tx)
            .await?;
        if held >= i64::from(limits::FILES_PER_PROJECT_MAX) {
            return Err(StoreError::Limit);
        }
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO files (project_id, uploader_id, size, created_at, data)
             VALUES (?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(project.0)
        .bind(uploader.0)
        .bind(size)
        .bind(now)
        .bind(data)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(id)
    }

    /// The project a file belongs to, so access can be checked before reading it.
    pub async fn file_project(&self, id: i64) -> Result<Option<ProjectId>> {
        let project: Option<i64> = sqlx::query_scalar("SELECT project_id FROM files WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(project.map(ProjectId))
    }

    /// A file's ciphertext.
    pub async fn file_data(&self, id: i64) -> Result<Option<Vec<u8>>> {
        Ok(sqlx::query_scalar("SELECT data FROM files WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?)
    }

    /// Delete a file. `false` when it did not exist.
    pub async fn delete_file(&self, id: i64) -> Result<bool> {
        let done = sqlx::query("DELETE FROM files WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(done.rows_affected() > 0)
    }
}
