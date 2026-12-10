//! The webhook outbox, checked end to end: a delivery is stored before it is sent, retried
//! with backoff when the receiver is down or busy, never retried when the receiver refuses it,
//! and still there after the server restarts.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::atomic::{AtomicU16, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::{HeaderMap, StatusCode};
use common::*;
use hito_client::Client;
use hito_core::IntegrationId;
use hito_protocol::{
    ActivityKind, CreateInviteRequest, CreateWebhookRequest, DeliveryState, ErrorCode,
    WebhookDelivery, WEBHOOK_DELIVERY_HEADER,
};

/// A receiver whose answer the test controls, and which remembers each delivery id it saw.
#[derive(Clone, Default)]
struct Receiver {
    status: Arc<AtomicU16>,
    hits: Arc<AtomicUsize>,
    ids: Arc<Mutex<Vec<String>>>,
}

impl Receiver {
    async fn start(status: u16) -> (Receiver, std::net::SocketAddr) {
        let receiver = Receiver::default();
        receiver.status.store(status, Ordering::SeqCst);
        let shared = receiver.clone();
        let app = axum::Router::new().route(
            "/hook",
            axum::routing::post(move |headers: HeaderMap| {
                let shared = shared.clone();
                async move {
                    shared.hits.fetch_add(1, Ordering::SeqCst);
                    let id = headers
                        .get(WEBHOOK_DELIVERY_HEADER)
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_owned();
                    shared.ids.lock().unwrap().push(id);
                    StatusCode::from_u16(shared.status.load(Ordering::SeqCst)).unwrap()
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        (receiver, addr)
    }

    fn set(&self, status: u16) {
        self.status.store(status, Ordering::SeqCst);
    }

    fn hits(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }
}

fn config(database: &str, retry_base_ms: u64) -> hito_server::Config {
    hito_server::Config {
        database: database.into(),
        allow_private_webhooks: true,
        webhook_retry_base_ms: retry_base_ms,
        ..hito_server::Config::default()
    }
}

struct Scene {
    ana: Person,
    luis: Person,
    hook: IntegrationId,
    project: hito_core::ProjectId,
}

/// Ana (owner) and Luis (member) in one workspace, with a webhook for new tasks.
async fn scene(server: &Server, addr: std::net::SocketAddr) -> Scene {
    let ana = Person::register(server, "ana").await;
    let ws = ana.create_workspace("Laboratorio").await.unwrap();
    let invite = ana
        .create_invite(
            ws.id,
            &CreateInviteRequest {
                max_uses: Some(1),
                expires_in_hours: None,
                role: None,
            },
        )
        .await
        .unwrap();
    let luis = Person::register(server, "luis").await;
    luis.join_workspace(&invite.code).await.unwrap();
    let created = ana
        .create_webhook(
            ws.id,
            &CreateWebhookRequest {
                name: "Ágora".into(),
                url: format!("http://{addr}/hook"),
                project_id: None,
                events: vec![ActivityKind::TaskCreated],
                secret: None,
            },
        )
        .await
        .unwrap();
    let project = ana.create_project(ws.id, "Ventas").await.unwrap();
    Scene {
        ana,
        luis,
        hook: created.webhook.id,
        project: project.id,
    }
}

async fn wait_for<F: Fn(&[WebhookDelivery]) -> bool>(
    client: &Client,
    hook: IntegrationId,
    done: F,
) -> Vec<WebhookDelivery> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let log = client.webhook_deliveries(hook).await.unwrap();
        if done(&log) {
            return log;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the delivery log never reached the expected state: {log:?}"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

#[tokio::test]
async fn a_receiver_that_is_down_gets_the_delivery_again_with_the_same_id() {
    let (receiver, addr) = Receiver::start(503).await;
    let server = Server::start_with(config("sqlite::memory:", 20), 0).await;
    let s = scene(&server, addr).await;
    s.ana.task(s.project, "Llamar al cliente").await;

    // Two refusals, then the receiver recovers.
    wait_for(&s.ana, s.hook, |_| receiver.hits() >= 2).await;
    receiver.set(200);
    let log = wait_for(&s.ana, s.hook, |l| {
        l.iter().any(|d| d.state == DeliveryState::Delivered)
    })
    .await;

    let sent = log
        .iter()
        .find(|d| d.state == DeliveryState::Delivered)
        .unwrap();
    assert!(sent.attempts >= 3, "attempts: {}", sent.attempts);
    assert_eq!(sent.last_status, Some(200));
    // Every attempt carried the id the receiver can de-duplicate by.
    let ids = receiver.ids.lock().unwrap().clone();
    assert!(ids.len() >= 3);
    assert!(!ids[0].is_empty());
    assert!(ids.iter().all(|id| *id == ids[0]), "ids: {ids:?}");
    assert_eq!(ids[0], sent.delivery_id);
    server.stop().await;
}

#[tokio::test]
async fn a_refusal_is_final_until_an_admin_queues_it_again() {
    let (receiver, addr) = Receiver::start(400).await;
    let server = Server::start_with(config("sqlite::memory:", 20), 0).await;
    let s = scene(&server, addr).await;
    s.ana.task(s.project, "Llamar al cliente").await;

    let log = wait_for(&s.ana, s.hook, |l| {
        l.iter().any(|d| d.state == DeliveryState::Failed)
    })
    .await;
    let failed = log[0].clone();
    assert_eq!(failed.last_status, Some(400));
    assert_eq!(failed.attempts, 1);
    // A 400 is the receiver's answer: no second try on its own.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(receiver.hits(), 1);

    // Members may not read the log or queue anything.
    let denied = s.luis.webhook_deliveries(s.hook).await.unwrap_err();
    assert_eq!(denied.code(), Some(ErrorCode::Forbidden));
    let denied = s
        .luis
        .retry_webhook_delivery(s.hook, failed.id)
        .await
        .unwrap_err();
    assert_eq!(denied.code(), Some(ErrorCode::Forbidden));

    receiver.set(200);
    s.ana
        .retry_webhook_delivery(s.hook, failed.id)
        .await
        .unwrap();
    let log = wait_for(&s.ana, s.hook, |l| {
        l.iter().any(|d| d.state == DeliveryState::Delivered)
    })
    .await;
    assert_eq!(log[0].id, failed.id);
    assert_eq!(receiver.hits(), 2);
    // A delivery that is not failed cannot be queued again.
    let again = s
        .ana
        .retry_webhook_delivery(s.hook, failed.id)
        .await
        .unwrap_err();
    assert_eq!(again.code(), Some(ErrorCode::NotFound));
    server.stop().await;
}

#[tokio::test]
async fn a_pending_delivery_survives_a_restart_and_arrives_once() {
    let (receiver, addr) = Receiver::start(500).await;
    let (dir, db) = temp_db("outbox");
    // The first retry is due 600 ms after the first attempt: long enough to stop the server first.
    let server = Server::start_with(config(&db, 600), 0).await;
    let port = server.port();
    let s = scene(&server, addr).await;
    s.ana.task(s.project, "Llamar al cliente").await;
    wait_for(&s.ana, s.hook, |l| {
        l.first().is_some_and(|d| d.attempts >= 1)
    })
    .await;
    assert_eq!(receiver.hits(), 1);
    server.stop().await;

    receiver.set(200);
    let server = Server::start_with(config(&db, 20), port).await;
    let log = wait_for(&s.ana, s.hook, |l| {
        l.iter().any(|d| d.state == DeliveryState::Delivered)
    })
    .await;
    assert_eq!(log.len(), 1, "one task, one delivery: {log:?}");
    // The failed attempt before the restart and the one after.
    assert_eq!(receiver.hits(), 2);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(receiver.hits(), 2, "a delivered event is not sent again");
    server.stop().await;
    let _ = std::fs::remove_dir_all(dir);
}
