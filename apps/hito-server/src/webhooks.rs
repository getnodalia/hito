//! Delivering activity to webhooks: a signed JSON POST per entry, off the request path, through a
//! durable queue (the outbox) so that a receiver that is down, a restart or a crash loses nothing.
//!
//! The body is a [`WebhookPayload`] and its HMAC-SHA256, keyed with the webhook's secret, goes in
//! [`WEBHOOK_SIGNATURE_HEADER`] as `sha256=<hex>`. A delivery carries only metadata (ids, status,
//! people, dates, the project's name): task and milestone text is end-to-end encrypted, and a
//! receiver has no project keys, so it is left out rather than sent sealed.

use std::collections::BTreeMap;
use std::time::Duration;

use hito_protocol::{
    Activity, ActivityKind, Milestone, ProjectRef, Task, WebhookPayload, WEBHOOK_DELIVERY_HEADER,
    WEBHOOK_EVENT_HEADER, WEBHOOK_SIGNATURE_HEADER,
};
use hito_storage::webhooks::{Attempt, DueDelivery};
use hmac::{Hmac, Mac};
use sha2::Sha256;

use crate::auth::{self, now_ms};
use crate::net_guard;
use crate::state::AppState;

/// How long a receiver has to answer.
const TIMEOUT: Duration = Duration::from_secs(10);

/// `sha256=<hex>` of `body`, keyed with `secret`.
pub fn signature(secret: &str, body: &[u8]) -> String {
    let mut out = String::from("sha256=");
    // HMAC accepts keys of any length, so this cannot fail; an empty signature is the fallback.
    if let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) {
        mac.update(body);
        for b in mac.finalize().into_bytes() {
            out.push_str(&format!("{b:02x}"));
        }
    }
    out
}

/// A one-line English summary that names no secret text.
fn summary(activity: &Activity, project: &str) -> String {
    let who = activity
        .actor
        .as_ref()
        .map_or("Someone", |u| u.display_name.as_str());
    let what = match activity.kind {
        ActivityKind::ProjectCreated => "created the project",
        ActivityKind::ProjectUpdated => "updated the project",
        ActivityKind::ProjectArchived => "archived the project",
        ActivityKind::MilestoneCreated => "added a milestone to",
        ActivityKind::MilestoneUpdated => "changed a milestone in",
        ActivityKind::MilestoneDeleted => "deleted a milestone from",
        ActivityKind::MilestoneReached => "reached a milestone in",
        ActivityKind::TaskCreated => "added a task to",
        ActivityKind::TaskUpdated => "updated a task in",
        ActivityKind::TaskMoved => "moved a task in",
        ActivityKind::TaskAssigned => "assigned a task in",
        ActivityKind::TaskCompleted => "completed a task in",
        ActivityKind::TaskReopened => "reopened a task in",
        ActivityKind::TaskDeleted => "deleted a task from",
        ActivityKind::CommentAdded => "commented on a task in",
    };
    format!("{who} {what} {project}")
}

/// Queue `activity` for every webhook that wants it. The worker sends it (see [`spawn_worker`]),
/// so the request that caused it never waits and a receiver that is down loses nothing. Sealed
/// text is stripped before anything is stored.
pub fn deliver(
    state: &AppState,
    activity: Activity,
    task: Option<Task>,
    milestone: Option<Milestone>,
) {
    let state = state.clone();
    tokio::spawn(async move {
        let Ok(Some(project)) = state.store.project(activity.project_id, now_ms()).await else {
            return;
        };
        let project = project.project;
        let Ok(hooks) = state
            .store
            .webhooks_for(project.workspace_id, project.id, activity.kind)
            .await
        else {
            return;
        };
        if hooks.is_empty() {
            return;
        }
        let payload = WebhookPayload {
            event: activity.kind,
            workspace_id: project.workspace_id,
            project: ProjectRef {
                id: project.id,
                name: project.name.clone(),
            },
            text: summary(&activity, &project.name),
            activity: Activity {
                subject: None,
                ..activity
            },
            task: task.map(|t| t.without_content()),
            milestone: milestone.map(|m| m.without_content()),
            server_url: state.config.public_url.clone(),
        };
        let Ok(body) = serde_json::to_vec(&payload) else {
            return;
        };
        for hook in hooks {
            let queued = state
                .store
                .enqueue_delivery(
                    hook.webhook.id,
                    &auth::random_token(16),
                    payload.event.as_str(),
                    &body,
                    now_ms(),
                )
                .await;
            if let Err(e) = queued {
                tracing::warn!(error = %e, "could not queue a webhook delivery");
            }
        }
        state.outbox.notify_one();
    });
}

/// Most attempts one delivery gets before it is given up.
pub const MAX_ATTEMPTS: u32 = 8;

/// The delay after the `failed`-th failed attempt, as multiples of the configured base (10 s by
/// default): 10 s, 1 min, 5 min, 30 min, 2 h, 6 h, 12 h.
fn retry_delay_ms(failed: u32, base_ms: u64) -> i64 {
    const STEPS: [u64; 7] = [1, 6, 30, 180, 720, 2_160, 4_320];
    let step = STEPS
        .get(usize::try_from(failed.saturating_sub(1)).unwrap_or(usize::MAX))
        .copied()
        .unwrap_or(4_320);
    i64::try_from(base_ms.saturating_mul(step)).unwrap_or(i64::MAX)
}

/// Whether a status is worth another try. A receiver that says no for good (bad request, gone,
/// unauthorised) will say it again; one that is busy, timed out or broken may recover.
fn retryable(status: u16) -> bool {
    status == 408 || status == 429 || status >= 500
}

/// What to record after a failure on the attempt that follows `attempts` earlier ones.
fn after_failure(
    state: &AppState,
    attempts: u32,
    status: Option<u16>,
    error: String,
    permanent: bool,
) -> Attempt {
    let failed = attempts.saturating_add(1);
    if permanent || failed >= MAX_ATTEMPTS {
        return Attempt::Failed { status, error };
    }
    Attempt::Retry {
        at: now_ms().saturating_add(retry_delay_ms(failed, state.config.webhook_retry_base_ms)),
        status,
        error,
    }
}

/// One attempt to send a queued delivery.
async fn send(state: &AppState, due: &DueDelivery) -> Attempt {
    let Ok(Some(hook)) = state.store.webhook(due.webhook_id).await else {
        return Attempt::Failed {
            status: None,
            error: "the webhook was removed".into(),
        };
    };
    // Resolve and check at delivery time, and connect to what was checked, so a name that
    // changes its answer cannot redirect the request (see `net_guard`).
    let target = match net_guard::resolve(&hook.webhook.url, state.config.allow_private_webhooks)
        .await
    {
        Ok(target) => target,
        // A name that does not resolve now may resolve later; an address that is not allowed
        // will not become allowed by waiting.
        Err(net_guard::Refused::Unresolvable) => {
            return after_failure(
                state,
                due.attempts,
                None,
                "the address did not resolve".into(),
                false,
            )
        }
        Err(refused) => {
            tracing::warn!(webhook = %hook.webhook.id, reason = %refused, "webhook not delivered");
            return after_failure(state, due.attempts, None, refused.to_string(), true);
        }
    };
    let Ok(client) = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .resolve_to_addrs(&target.host, &target.addrs)
        .build()
    else {
        return after_failure(
            state,
            due.attempts,
            None,
            "could not build a client".into(),
            true,
        );
    };
    let sent = client
        .post(&hook.webhook.url)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .header(WEBHOOK_EVENT_HEADER, due.event.as_str())
        .header(WEBHOOK_DELIVERY_HEADER, due.delivery_id.as_str())
        .header(WEBHOOK_SIGNATURE_HEADER, signature(&hook.secret, &due.body))
        .body(due.body.clone())
        .send()
        .await;
    match sent {
        Ok(r) if r.status().is_success() => Attempt::Delivered {
            status: r.status().as_u16(),
        },
        Ok(r) => {
            let status = r.status().as_u16();
            after_failure(
                state,
                due.attempts,
                Some(status),
                format!("the receiver answered {status}"),
                !retryable(status),
            )
        }
        // The URL is the admin's own setting; never log the secret or the body.
        Err(e) => {
            let why = if e.is_timeout() {
                "the receiver did not answer in time"
            } else if e.is_connect() {
                "could not connect to the receiver"
            } else {
                "the request failed"
            };
            after_failure(state, due.attempts, None, why.into(), false)
        }
    }
}

/// How many deliveries one pass takes from the queue.
const BATCH: i64 = 50;
/// The longest the worker sleeps with nothing due.
const IDLE: Duration = Duration::from_secs(60);

/// Send what is queued, forever, until `stop` says so: due deliveries go out at once (one task
/// per webhook, in order), then the worker sleeps until the next one is due or something new is
/// queued. Delivery is at least once: a receiver that handled a delivery but failed to answer
/// gets it again, with the same `x-hito-delivery` header.
pub fn spawn_worker(state: AppState, mut stop: tokio::sync::watch::Receiver<bool>) {
    tokio::spawn(async move {
        let mut last_prune = 0_i64;
        loop {
            if *stop.borrow() {
                return;
            }
            let now = now_ms();
            match state.store.due_deliveries(now, BATCH).await {
                Ok(due) if !due.is_empty() => {
                    let mut per_hook: BTreeMap<i64, Vec<DueDelivery>> = BTreeMap::new();
                    for d in due {
                        per_hook.entry(d.webhook_id.0).or_default().push(d);
                    }
                    let mut tasks = tokio::task::JoinSet::new();
                    for (_, list) in per_hook {
                        let state = state.clone();
                        tasks.spawn(async move {
                            for d in list {
                                let outcome = send(&state, &d).await;
                                if let Err(e) =
                                    state.store.delivery_attempted(d.id, &outcome, now_ms()).await
                                {
                                    tracing::warn!(error = %e, "could not record a webhook delivery");
                                }
                            }
                        });
                    }
                    while tasks.join_next().await.is_some() {}
                    continue;
                }
                Ok(_) => {}
                Err(e) => tracing::warn!(error = %e, "could not read the webhook queue"),
            }
            if now.saturating_sub(last_prune) > 3_600_000 {
                last_prune = now;
                if let Err(e) = state.store.prune_deliveries(now).await {
                    tracing::warn!(error = %e, "could not prune the webhook log");
                }
            }
            let wait = match state.store.next_delivery_due().await {
                Ok(Some(at)) => {
                    Duration::from_millis(u64::try_from(at.saturating_sub(now)).unwrap_or(0))
                        .min(IDLE)
                }
                _ => IDLE,
            };
            tokio::select! {
                () = state.outbox.notified() => {}
                () = tokio::time::sleep(wait) => {}
                _ = stop.changed() => {}
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_back_off_and_the_last_delay_repeats() {
        assert_eq!(retry_delay_ms(1, 10_000), 10_000);
        assert_eq!(retry_delay_ms(2, 10_000), 60_000);
        assert_eq!(retry_delay_ms(7, 10_000), 43_200_000);
        assert_eq!(retry_delay_ms(99, 10_000), 43_200_000);
        assert_eq!(retry_delay_ms(1, 0), 0);
        assert_eq!(retry_delay_ms(u32::MAX, u64::MAX), i64::MAX);
    }

    #[test]
    fn only_busy_or_broken_receivers_are_retried() {
        for status in [408, 429, 500, 502, 503] {
            assert!(retryable(status), "{status}");
        }
        for status in [301, 400, 401, 403, 404, 410, 422] {
            assert!(!retryable(status), "{status}");
        }
    }

    #[test]
    fn signatures_match_a_known_hmac() {
        // RFC 4231, test case 2.
        assert_eq!(
            signature("Jefe", b"what do ya want for nothing?"),
            "sha256=5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }
}
