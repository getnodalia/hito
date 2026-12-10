//! Outgoing webhooks: where a workspace's activity is posted, signed with each one's secret.

use hito_core::{IntegrationId, ProjectId, UserId, WorkspaceId};
use hito_protocol::{ActivityKind, DeliveryState, Timestamp, Webhook, WebhookDelivery};
use sqlx::sqlite::SqliteRow;
use sqlx::Row;

use crate::{Result, Store, StoreError};

/// Most webhooks one workspace may have.
pub const WEBHOOKS_PER_WORKSPACE_MAX: i64 = 50;

/// A webhook with the secret the server signs its deliveries with.
#[derive(Clone, Debug)]
pub struct WebhookRow {
    pub webhook: Webhook,
    pub secret: String,
}

const SELECT: &str = "SELECT id, workspace_id, project_id, name, url, events, secret, created_at,
        last_delivery_at, last_delivery_ok FROM webhooks";

fn webhook(row: &SqliteRow) -> Result<WebhookRow> {
    let project: Option<i64> = row.try_get("project_id")?;
    let events: String = row.try_get("events")?;
    let ok: Option<i64> = row.try_get("last_delivery_ok")?;
    Ok(WebhookRow {
        webhook: Webhook {
            id: IntegrationId(row.try_get("id")?),
            workspace_id: WorkspaceId(row.try_get("workspace_id")?),
            project_id: project.map(ProjectId),
            name: row.try_get("name")?,
            url: row.try_get("url")?,
            // An unknown kind (from a newer version) is dropped rather than failing the list.
            events: events
                .split_whitespace()
                .filter_map(ActivityKind::parse)
                .collect(),
            created_at: row.try_get("created_at")?,
            last_delivery_at: row.try_get("last_delivery_at")?,
            last_delivery_ok: ok.map(|v| v != 0),
        },
        secret: row.try_get("secret")?,
    })
}

/// A new webhook's settings.
#[derive(Clone, Debug)]
pub struct NewWebhook<'a> {
    pub workspace: WorkspaceId,
    pub project: Option<ProjectId>,
    pub name: &'a str,
    pub url: &'a str,
    pub events: &'a [ActivityKind],
    pub secret: &'a str,
}

impl Store {
    pub async fn create_webhook(
        &self,
        new: NewWebhook<'_>,
        by: UserId,
        now: Timestamp,
    ) -> Result<WebhookRow> {
        let mut tx = self.pool.begin().await?;
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM webhooks WHERE workspace_id = ?")
            .bind(new.workspace.0)
            .fetch_one(&mut *tx)
            .await?;
        if n >= WEBHOOKS_PER_WORKSPACE_MAX {
            return Err(StoreError::Limit);
        }
        let events: Vec<&str> = new.events.iter().map(|e| e.as_str()).collect();
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO webhooks (workspace_id, project_id, name, url, events, secret, created_by,
                created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(new.workspace.0)
        .bind(new.project.map(|p| p.0))
        .bind(new.name)
        .bind(new.url)
        .bind(events.join(" "))
        .bind(new.secret)
        .bind(by.0)
        .bind(now)
        .fetch_one(&mut *tx)
        .await?;
        let row = sqlx::query(&format!("{SELECT} WHERE id = ?"))
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        tx.commit().await?;
        webhook(&row)
    }

    pub async fn webhooks(&self, workspace: WorkspaceId) -> Result<Vec<WebhookRow>> {
        let rows = sqlx::query(&format!("{SELECT} WHERE workspace_id = ? ORDER BY id"))
            .bind(workspace.0)
            .fetch_all(&self.pool)
            .await?;
        rows.iter().map(webhook).collect()
    }

    pub async fn webhook(&self, id: IntegrationId) -> Result<Option<WebhookRow>> {
        let row = sqlx::query(&format!("{SELECT} WHERE id = ?"))
            .bind(id.0)
            .fetch_optional(&self.pool)
            .await?;
        row.map(|r| webhook(&r)).transpose()
    }

    /// The webhooks that want `kind` for a project of `workspace`.
    pub async fn webhooks_for(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        kind: ActivityKind,
    ) -> Result<Vec<WebhookRow>> {
        Ok(self
            .webhooks(workspace)
            .await?
            .into_iter()
            .filter(|w| w.webhook.project_id.is_none_or(|p| p == project))
            .filter(|w| w.webhook.events.is_empty() || w.webhook.events.contains(&kind))
            .collect())
    }

    pub async fn delete_webhook(&self, id: IntegrationId) -> Result<()> {
        let done = sqlx::query("DELETE FROM webhooks WHERE id = ?")
            .bind(id.0)
            .execute(&self.pool)
            .await?
            .rows_affected();
        if done == 0 {
            return Err(StoreError::NotFound);
        }
        Ok(())
    }

    /// Record how a delivery went.
    pub async fn webhook_delivered(
        &self,
        id: IntegrationId,
        ok: bool,
        now: Timestamp,
    ) -> Result<()> {
        sqlx::query("UPDATE webhooks SET last_delivery_at = ?, last_delivery_ok = ? WHERE id = ?")
            .bind(now)
            .bind(i64::from(ok))
            .bind(id.0)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

// --- The delivery outbox -------------------------------------------------------------------------

/// Deliveries one webhook may have waiting. When a receiver stays down long enough to fill this,
/// the oldest waiting deliveries are given up so the table cannot grow without bound.
pub const PENDING_PER_WEBHOOK_MAX: i64 = 1_000;

/// How long a finished delivery stays in the log.
const DELIVERED_KEPT_MS: i64 = 7 * 24 * 60 * 60 * 1_000;
const FAILED_KEPT_MS: i64 = 30 * 24 * 60 * 60 * 1_000;

/// A delivery the worker has to try now.
#[derive(Clone, Debug)]
pub struct DueDelivery {
    pub id: i64,
    pub webhook_id: IntegrationId,
    pub delivery_id: String,
    pub event: String,
    pub body: Vec<u8>,
    /// Attempts made before this one.
    pub attempts: u32,
}

/// How one attempt went.
#[derive(Clone, Debug)]
pub enum Attempt {
    /// The receiver accepted it.
    Delivered { status: u16 },
    /// Try again at `at`.
    Retry {
        at: Timestamp,
        status: Option<u16>,
        error: String,
    },
    /// Give up.
    Failed { status: Option<u16>, error: String },
}

fn state_name(state: DeliveryState) -> &'static str {
    match state {
        DeliveryState::Pending => "pending",
        DeliveryState::Delivered => "delivered",
        DeliveryState::Failed => "failed",
    }
}

impl Store {
    /// Queue a delivery for `webhook`. Returns false when the webhook is gone.
    pub async fn enqueue_delivery(
        &self,
        webhook: IntegrationId,
        delivery_id: &str,
        event: &str,
        body: &[u8],
        now: Timestamp,
    ) -> Result<bool> {
        let mut tx = self.pool.begin().await?;
        let pending: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM webhook_deliveries WHERE webhook_id = ? AND state = 'pending'",
        )
        .bind(webhook.0)
        .fetch_one(&mut *tx)
        .await?;
        if pending >= PENDING_PER_WEBHOOK_MAX {
            sqlx::query(
                "UPDATE webhook_deliveries SET state = 'failed', last_error = 'queue full'
                 WHERE id = (SELECT id FROM webhook_deliveries
                             WHERE webhook_id = ? AND state = 'pending' ORDER BY id LIMIT 1)",
            )
            .bind(webhook.0)
            .execute(&mut *tx)
            .await?;
        }
        let done = sqlx::query(
            "INSERT INTO webhook_deliveries (webhook_id, delivery_id, event, body, created_at,
                next_attempt_at)
             SELECT id, ?, ?, ?, ?, ? FROM webhooks WHERE id = ?",
        )
        .bind(delivery_id)
        .bind(event)
        .bind(body)
        .bind(now)
        .bind(now)
        .bind(webhook.0)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        tx.commit().await?;
        Ok(done > 0)
    }

    /// Up to `limit` pending deliveries whose time has come, oldest first.
    pub async fn due_deliveries(&self, now: Timestamp, limit: i64) -> Result<Vec<DueDelivery>> {
        let rows = sqlx::query(
            "SELECT id, webhook_id, delivery_id, event, body, attempts FROM webhook_deliveries
             WHERE state = 'pending' AND next_attempt_at <= ?
             ORDER BY next_attempt_at, id LIMIT ?",
        )
        .bind(now)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|r| {
                let attempts: i64 = r.try_get("attempts")?;
                Ok(DueDelivery {
                    id: r.try_get("id")?,
                    webhook_id: IntegrationId(r.try_get("webhook_id")?),
                    delivery_id: r.try_get("delivery_id")?,
                    event: r.try_get("event")?,
                    body: r.try_get("body")?,
                    attempts: u32::try_from(attempts).unwrap_or(u32::MAX),
                })
            })
            .collect()
    }

    /// When the earliest pending delivery is due, if any is waiting.
    pub async fn next_delivery_due(&self) -> Result<Option<Timestamp>> {
        Ok(sqlx::query_scalar(
            "SELECT MIN(next_attempt_at) FROM webhook_deliveries WHERE state = 'pending'",
        )
        .fetch_one(&self.pool)
        .await?)
    }

    /// Record an attempt, and the webhook's last-delivery summary with it.
    pub async fn delivery_attempted(
        &self,
        delivery: i64,
        outcome: &Attempt,
        now: Timestamp,
    ) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        let (state, next, delivered, status, error, ok) = match outcome {
            Attempt::Delivered { status } => (
                DeliveryState::Delivered,
                now,
                Some(now),
                Some(i64::from(*status)),
                None,
                Some(true),
            ),
            Attempt::Retry { at, status, error } => (
                DeliveryState::Pending,
                *at,
                None,
                status.map(i64::from),
                Some(error.as_str()),
                Some(false),
            ),
            Attempt::Failed { status, error } => (
                DeliveryState::Failed,
                now,
                None,
                status.map(i64::from),
                Some(error.as_str()),
                Some(false),
            ),
        };
        let hook: Option<i64> = sqlx::query_scalar(
            "UPDATE webhook_deliveries SET state = ?, attempts = attempts + 1,
                next_attempt_at = ?, delivered_at = ?, last_status = ?, last_error = ?
             WHERE id = ? RETURNING webhook_id",
        )
        .bind(state_name(state))
        .bind(next)
        .bind(delivered)
        .bind(status)
        .bind(error)
        .bind(delivery)
        .fetch_optional(&mut *tx)
        .await?;
        if let (Some(hook), Some(ok)) = (hook, ok) {
            sqlx::query(
                "UPDATE webhooks SET last_delivery_at = ?, last_delivery_ok = ? WHERE id = ?",
            )
            .bind(now)
            .bind(i64::from(ok))
            .bind(hook)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// The newest `limit` deliveries of a webhook, newest first.
    pub async fn deliveries(
        &self,
        webhook: IntegrationId,
        limit: i64,
    ) -> Result<Vec<WebhookDelivery>> {
        let rows = sqlx::query(
            "SELECT id, delivery_id, event, state, attempts, created_at, next_attempt_at,
                    delivered_at, last_status, last_error
             FROM webhook_deliveries WHERE webhook_id = ? ORDER BY id DESC LIMIT ?",
        )
        .bind(webhook.0)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|r| {
                let state: String = r.try_get("state")?;
                let state = match state.as_str() {
                    "delivered" => DeliveryState::Delivered,
                    "failed" => DeliveryState::Failed,
                    _ => DeliveryState::Pending,
                };
                let attempts: i64 = r.try_get("attempts")?;
                let status: Option<i64> = r.try_get("last_status")?;
                Ok(WebhookDelivery {
                    id: r.try_get("id")?,
                    delivery_id: r.try_get("delivery_id")?,
                    event: r.try_get("event")?,
                    state,
                    attempts: u32::try_from(attempts).unwrap_or(u32::MAX),
                    created_at: r.try_get("created_at")?,
                    next_attempt_at: (state == DeliveryState::Pending)
                        .then(|| r.try_get("next_attempt_at"))
                        .transpose()?,
                    delivered_at: r.try_get("delivered_at")?,
                    last_status: status.and_then(|s| u16::try_from(s).ok()),
                    last_error: r.try_get("last_error")?,
                })
            })
            .collect()
    }

    /// Put a delivery that was given up back in the queue, for the webhook it belongs to.
    /// Returns false when there is no such failed delivery.
    pub async fn retry_delivery(
        &self,
        webhook: IntegrationId,
        delivery: i64,
        now: Timestamp,
    ) -> Result<bool> {
        let done = sqlx::query(
            "UPDATE webhook_deliveries SET state = 'pending', attempts = 0, next_attempt_at = ?,
                last_error = NULL
             WHERE id = ? AND webhook_id = ? AND state = 'failed'",
        )
        .bind(now)
        .bind(delivery)
        .bind(webhook.0)
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(done > 0)
    }

    /// Drop finished deliveries that have been in the log long enough.
    pub async fn prune_deliveries(&self, now: Timestamp) -> Result<u64> {
        Ok(sqlx::query(
            "DELETE FROM webhook_deliveries
             WHERE (state = 'delivered' AND created_at < ?) OR (state = 'failed' AND created_at < ?)",
        )
        .bind(now.saturating_sub(DELIVERED_KEPT_MS))
        .bind(now.saturating_sub(FAILED_KEPT_MS))
        .execute(&self.pool)
        .await?
        .rows_affected())
    }
}
