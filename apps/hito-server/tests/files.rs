//! Files attached to tasks, end to end: encrypted on one device, opened on another, and never
//! readable by the server or by people outside the project.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use hito_core::Role;
use hito_protocol::{CreateInviteRequest, CreateTaskRequest, ErrorCode, TaskContent, Workspace};
use hito_server::config::Config;

async fn invite(
    server: &Server,
    by: &Person,
    ws: &Workspace,
    username: &str,
    role: Option<Role>,
) -> Person {
    let invite = by
        .create_invite(
            ws.id,
            &CreateInviteRequest {
                max_uses: Some(1),
                expires_in_hours: None,
                role,
            },
        )
        .await
        .unwrap();
    let person = Person::register(server, username).await;
    person.join_workspace(&invite.code).await.unwrap();
    person
}

#[tokio::test]
async fn an_attached_file_opens_on_another_device_and_the_server_holds_only_ciphertext() {
    let server = Server::start("sqlite::memory:").await;
    let ana = Person::register(&server, "ana").await;
    let ws = ana.create_workspace("Laboratorio").await.unwrap();
    let luis = invite(&server, &ana, &ws, "luis", None).await;
    let project = ana.create_project(ws.id, "Obra").await.unwrap();
    ana.e2e.sync(project.id).await.unwrap();

    let secret = b"el presupuesto del proyecto: 48.000 euros";
    let attachment = ana
        .e2e
        .attach(project.id, "../presupuesto.txt", "text/plain", secret)
        .await
        .unwrap();
    assert_eq!(attachment.name, "presupuesto.txt");
    assert_eq!(attachment.size, secret.len() as u64);

    let content = ana
        .e2e
        .seal_task(
            project.id,
            &TaskContent {
                title: "Revisar presupuesto".into(),
                attachments: vec![attachment.clone()],
                ..TaskContent::default()
            },
        )
        .await
        .unwrap();
    let task = ana
        .client
        .create_task(
            project.id,
            &CreateTaskRequest {
                content,
                status: None,
                priority: None,
                assignee_id: None,
                milestone_id: None,
                due_at: None,
            },
        )
        .await
        .unwrap();

    // What the server holds is not the file.
    let stored = ana.client.download_file(attachment.file).await.unwrap();
    assert!(!stored.windows(secret.len()).any(|w| w == secret));
    assert!(stored.len() > secret.len());

    // Luis, another member, opens the task, finds the key in it and reads the file.
    luis.e2e.sync(project.id).await.unwrap();
    ana.e2e.sync(project.id).await.unwrap();
    luis.e2e.sync(project.id).await.unwrap();
    let opened = luis
        .e2e
        .task_content(&task)
        .await
        .expect("luis opens the task");
    assert_eq!(opened.attachments.len(), 1);
    assert_eq!(
        luis.e2e
            .open_attachment(&opened.attachments[0])
            .await
            .unwrap(),
        secret
    );

    // Without the key from the task the bytes cannot be opened.
    let mut wrong = opened.attachments[0].clone();
    wrong.key = ana.e2e.attach(project.id, "x", "", b"x").await.unwrap().key;
    assert!(luis.e2e.open_attachment(&wrong).await.is_err());
    server.stop().await;
}

#[tokio::test]
async fn strangers_cannot_upload_download_or_delete_and_guests_only_read() {
    let server = Server::start("sqlite::memory:").await;
    let ana = Person::register(&server, "ana").await;
    let ws = ana.create_workspace("Laboratorio").await.unwrap();
    let guest = invite(&server, &ana, &ws, "cliente", Some(Role::Guest)).await;
    let project = ana.create_project(ws.id, "Encargo").await.unwrap();
    ana.e2e.sync(project.id).await.unwrap();
    let file = ana
        .e2e
        .attach(project.id, "a.txt", "", b"hola")
        .await
        .unwrap();

    let eva = Person::register(&server, "eva").await;
    eva.create_workspace("Otra").await.unwrap();
    let code = |e: Option<hito_client::ClientError>| e.and_then(|e| e.code());
    assert_eq!(
        code(eva.client.upload_file(project.id, vec![0; 64]).await.err()),
        Some(ErrorCode::NotFound)
    );
    assert_eq!(
        code(eva.client.download_file(file.file).await.err()),
        Some(ErrorCode::NotFound)
    );
    assert_eq!(
        code(eva.client.delete_file(file.file).await.err()),
        Some(ErrorCode::NotFound)
    );
    // A guest who was not added to the project is a stranger to it.
    assert_eq!(
        code(guest.client.download_file(file.file).await.err()),
        Some(ErrorCode::NotFound)
    );

    // Added, the guest reads but neither uploads nor deletes.
    ana.set_guest(project.id, guest.user.id, true)
        .await
        .unwrap();
    assert!(!guest
        .client
        .download_file(file.file)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        code(
            guest
                .client
                .upload_file(project.id, vec![0; 64])
                .await
                .err()
        ),
        Some(ErrorCode::Forbidden)
    );
    assert_eq!(
        code(guest.client.delete_file(file.file).await.err()),
        Some(ErrorCode::Forbidden)
    );

    // Someone who can edit may delete, and the file is gone.
    ana.client.delete_file(file.file).await.unwrap();
    assert_eq!(
        code(ana.client.download_file(file.file).await.err()),
        Some(ErrorCode::NotFound)
    );
    assert_eq!(
        code(ana.client.delete_file(file.file).await.err()),
        Some(ErrorCode::NotFound)
    );
    server.stop().await;
}

#[tokio::test]
async fn the_server_refuses_what_is_not_an_encrypted_file_or_is_too_big() {
    let mut config = Config {
        database: "sqlite::memory:".into(),
        ..Config::default()
    };
    config.limits.max_file_bytes = 1_000;
    let server = Server::start_with(config, 0).await;
    let ana = Person::register(&server, "ana").await;
    let ws = ana.create_workspace("Laboratorio").await.unwrap();
    let project = ana.create_project(ws.id, "Obra").await.unwrap();
    let invalid = |e: Option<hito_client::ClientError>| e.and_then(|e| e.code());

    assert_eq!(
        invalid(ana.client.upload_file(project.id, vec![1; 5]).await.err()),
        Some(ErrorCode::Invalid),
        "too short to hold a nonce and a tag"
    );
    assert_eq!(
        invalid(
            ana.client
                .upload_file(project.id, vec![1; 1_001])
                .await
                .err()
        ),
        Some(ErrorCode::Invalid),
        "over the server's limit"
    );
    assert!(ana
        .client
        .upload_file(project.id, vec![1; 1_000])
        .await
        .is_ok());

    ana.client
        .update_project(
            project.id,
            &hito_protocol::UpdateProjectRequest {
                archived: Some(true),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        invalid(ana.client.upload_file(project.id, vec![1; 64]).await.err()),
        Some(ErrorCode::Forbidden),
        "an archived project takes no new files"
    );
    server.stop().await;
}

#[tokio::test]
async fn a_recurring_task_repeats_only_on_the_devices_that_can_open_it() {
    let server = Server::start("sqlite::memory:").await;
    let ana = Person::register(&server, "ana").await;
    let ws = ana.create_workspace("Laboratorio").await.unwrap();
    let project = ana.create_project(ws.id, "Obra").await.unwrap();
    ana.e2e.sync(project.id).await.unwrap();
    let repeating = TaskContent {
        title: "Informe semanal".into(),
        recurrence: Some(hito_core::Recurrence::new(hito_core::Repeat::Weekly, 2)),
        ..TaskContent::default()
    };
    let content = ana.e2e.seal_task(project.id, &repeating).await.unwrap();
    let task = ana
        .client
        .create_task(
            project.id,
            &CreateTaskRequest {
                content,
                status: None,
                priority: None,
                assignee_id: None,
                milestone_id: None,
                due_at: None,
            },
        )
        .await
        .unwrap();
    // What the server stores is the sealed text: no sign that the task repeats.
    let stored = serde_json::to_string(&task).unwrap();
    assert!(!stored.contains("weekly") && !stored.contains("recurrence"));
    let opened = ana.e2e.task_content(&task).await.unwrap();
    assert_eq!(opened.recurrence, repeating.recurrence);
    server.stop().await;
}
