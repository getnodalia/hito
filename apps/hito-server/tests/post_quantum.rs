//! The post-quantum hybrid suite, checked against a real server: new projects use it when every
//! device can, an older device keeps a project classical, and nothing breaks either way.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use common::*;
use hito_core::ProjectId;
use hito_e2e::Suite;
use hito_protocol::{CreateInviteRequest, Workspace};

async fn suite_of(person: &Person, project: ProjectId) -> Suite {
    let state = person.client.mls_state(project, None).await.unwrap();
    let info = STANDARD.decode(state.group_info.unwrap()).unwrap();
    hito_e2e::group_info_suite(&info).unwrap()
}

async fn team(server: &Server) -> (Person, Person, Workspace) {
    let ana = Person::register(server, "ana").await;
    let ws = ana.create_workspace("Laboratorio").await.unwrap();
    let invite = ana
        .create_invite(
            ws.id,
            &CreateInviteRequest {
                max_uses: Some(5),
                expires_in_hours: None,
                role: None,
            },
        )
        .await
        .unwrap();
    let luis = Person::register(server, "luis").await;
    luis.join_workspace(&invite.code).await.unwrap();
    (ana, luis, ws)
}

#[tokio::test]
async fn new_projects_are_hybrid_and_every_device_reads_them() {
    let server = Server::start("sqlite::memory:").await;
    let (ana, luis, ws) = team(&server).await;

    let project = ana.create_project(ws.id, "Con ML-KEM").await.unwrap();
    let task = ana.task(project.id, "Primera tarea").await;
    assert_eq!(suite_of(&ana, project.id).await, Suite::Hybrid);
    assert_eq!(luis.title(&task).await.as_deref(), Some("Primera tarea"));
    ana.e2e.sync(project.id).await.unwrap();
    assert_eq!(
        luis.e2e.members(project.id).await.len(),
        2,
        "both devices are in the hybrid group"
    );

    // A laptop joining later enters the hybrid group by external commit and gets the keys.
    let laptop = luis.another_device(&server).await;
    luis.e2e.sync(project.id).await.unwrap();
    ana.e2e.sync(project.id).await.unwrap();
    let next = ana.task(project.id, "Después del portátil").await;
    assert_eq!(
        laptop.title(&next).await.as_deref(),
        Some("Después del portátil")
    );

    // Both stocks of key packages are on the server.
    let key = ana.e2e.members(project.id).await[0].public_key.clone();
    let store = &server.state.store;
    assert!(
        store
            .key_package_count(&key, Suite::Classic.code())
            .await
            .unwrap()
            > 0
    );
    assert!(
        store
            .key_package_count(&key, Suite::Hybrid.code())
            .await
            .unwrap()
            > 0
    );
    server.stop().await;
}

/// A device from before the hybrid suite: it registers and publishes classical key packages only.
async fn old_device(server: &Server, person: &Person) -> (hito_client::Client, Vec<u8>) {
    let (client, session) = server
        .anonymous()
        .login(
            &person.user.username,
            &format!("{}-test-password", person.user.username),
        )
        .await
        .unwrap();
    let mut device = hito_e2e::Device::new(session.user.id).unwrap();
    let key = device.public_key();
    client
        .register_device(&STANDARD.encode(&key))
        .await
        .unwrap();
    let packages = device.key_packages(Suite::Classic, 3).unwrap();
    client
        .publish_key_packages(packages.iter().map(|p| STANDARD.encode(p)).collect())
        .await
        .unwrap();
    (client, key)
}

#[tokio::test]
async fn an_older_device_keeps_the_project_classical() {
    let server = Server::start("sqlite::memory:").await;
    let (ana, luis, ws) = team(&server).await;
    let (old, old_key) = old_device(&server, &luis).await;

    let project = ana.create_project(ws.id, "Sin ML-KEM").await.unwrap();
    let task = ana.task(project.id, "Con un dispositivo viejo").await;
    assert_eq!(suite_of(&ana, project.id).await, Suite::Classic);
    assert_eq!(
        luis.title(&task).await.as_deref(),
        Some("Con un dispositivo viejo")
    );

    // The server hands the older device a classical package, and never a hybrid one.
    let wanted = vec![STANDARD.encode(&old_key)];
    let hybrid = ana
        .client
        .claim_key_packages(project.id, wanted.clone(), Some(Suite::Hybrid.code()))
        .await
        .unwrap();
    assert!(hybrid.is_empty());
    let classic = ana
        .client
        .claim_key_packages(project.id, wanted, None)
        .await
        .unwrap();
    assert_eq!(classic.len(), 1);
    let package = STANDARD.decode(&classic[0].key_package).unwrap();
    assert_eq!(
        hito_e2e::inspect_key_package(&package).unwrap().1,
        Suite::Classic
    );
    drop(old);
    server.stop().await;
}

#[tokio::test]
async fn the_server_refuses_what_it_cannot_serve() {
    let server = Server::start("sqlite::memory:").await;
    let (ana, _luis, ws) = team(&server).await;
    let project = ana.create_project(ws.id, "Obra").await.unwrap();
    let err = ana
        .client
        .claim_key_packages(project.id, Vec::new(), Some(0x7777))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Some(hito_protocol::ErrorCode::Invalid));

    // Each suite has its own room: filling the hybrid stock leaves the classical one alone.
    let mut device = hito_e2e::Device::new(ana.user.id).unwrap();
    let (client, session) = server
        .anonymous()
        .login("ana", "ana-test-password")
        .await
        .unwrap();
    assert_eq!(session.user.id, ana.user.id);
    client
        .register_device(&STANDARD.encode(device.public_key()))
        .await
        .unwrap();
    let hybrid = device.key_packages(Suite::Hybrid, 200).unwrap();
    client
        .publish_key_packages(hybrid.iter().map(|p| STANDARD.encode(p)).collect())
        .await
        .unwrap();
    let one_more = device.key_packages(Suite::Hybrid, 1).unwrap();
    assert!(client
        .publish_key_packages(vec![STANDARD.encode(&one_more[0])])
        .await
        .is_err());
    let classic = device.key_packages(Suite::Classic, 1).unwrap();
    let status = client
        .publish_key_packages(vec![STANDARD.encode(&classic[0])])
        .await
        .unwrap();
    assert_eq!((status.key_packages, status.key_packages_hybrid), (1, 200));
    server.stop().await;
}
