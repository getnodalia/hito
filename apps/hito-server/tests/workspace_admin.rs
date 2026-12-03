//! Workspace administration and account security, end to end against a real server.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use common::*;
use hito_core::Role;
use hito_protocol::{CreateInviteRequest, ServerEvent, Workspace};

async fn invite(server: &Server, by: &Person, ws: &Workspace, name: &str, role: Role) -> Person {
    let invite = by
        .create_invite(
            ws.id,
            &CreateInviteRequest {
                max_uses: Some(1),
                expires_in_hours: None,
                role: Some(role),
            },
        )
        .await
        .unwrap();
    let person = Person::register(server, name).await;
    person.join_workspace(&invite.code).await.unwrap();
    person
}

#[tokio::test]
async fn admins_rename_and_manage_roles_within_their_limits() {
    let server = Server::start("sqlite::memory:").await;
    let ana = Person::register(&server, "ana").await;
    let ws = ana.create_workspace("Equipo").await.unwrap();
    let beto = invite(&server, &ana, &ws, "beto", Role::Member).await;
    let carla = invite(&server, &ana, &ws, "carla", Role::Guest).await;

    let mut live = Live::open(&beto);
    live.ready().await;

    // Members cannot rename; owners can, and everyone is told.
    assert!(beto.rename_workspace(ws.id, "Otro").await.is_err());
    let renamed = ana.rename_workspace(ws.id, "Equipo nuevo").await.unwrap();
    assert_eq!(renamed.name, "Equipo nuevo");
    live.server_event(|e| {
        matches!(e, ServerEvent::WorkspaceChanged { workspace_id } if *workspace_id == ws.id)
            .then_some(())
    })
    .await;
    assert_eq!(beto.workspaces().await.unwrap()[0].name, "Equipo nuevo");

    // Nobody changes their own role, and members change nobody's.
    assert!(ana
        .set_member_role(ws.id, ana.user.id, Role::Member)
        .await
        .is_err());
    assert!(beto
        .set_member_role(ws.id, carla.user.id, Role::Member)
        .await
        .is_err());

    // An owner makes Beto an admin; an admin manages members and guests but not owners or admins.
    ana.set_member_role(ws.id, beto.user.id, Role::Admin)
        .await
        .unwrap();
    beto.set_member_role(ws.id, carla.user.id, Role::Member)
        .await
        .unwrap();
    assert!(beto
        .set_member_role(ws.id, carla.user.id, Role::Admin)
        .await
        .is_err());
    assert!(beto
        .set_member_role(ws.id, ana.user.id, Role::Member)
        .await
        .is_err());
    assert!(beto.remove_member(ws.id, ana.user.id).await.is_err());
    let roles: Vec<(String, Role)> = ana
        .members(ws.id)
        .await
        .unwrap()
        .into_iter()
        .map(|m| (m.user.username, m.role))
        .collect();
    assert!(roles.contains(&("beto".into(), Role::Admin)));
    assert!(roles.contains(&("carla".into(), Role::Member)));
    server.stop().await;
}

#[tokio::test]
async fn a_removed_person_loses_the_workspace_and_is_told() {
    let server = Server::start("sqlite::memory:").await;
    let ana = Person::register(&server, "ana").await;
    let ws = ana.create_workspace("Equipo").await.unwrap();
    let beto = invite(&server, &ana, &ws, "beto", Role::Member).await;
    ana.create_project(ws.id, "Lanzamiento").await.unwrap();
    assert_eq!(beto.projects(ws.id).await.unwrap().len(), 1);

    let mut live = Live::open(&beto);
    live.ready().await;
    ana.remove_member(ws.id, beto.user.id).await.unwrap();
    live.server_event(|e| {
        matches!(e, ServerEvent::WorkspaceRemoved { workspace_id } if *workspace_id == ws.id)
            .then_some(())
    })
    .await;
    assert!(beto.workspaces().await.unwrap().is_empty());
    assert!(beto.projects(ws.id).await.is_err());
    assert!(beto.members(ws.id).await.is_err());

    // The only owner cannot leave; with a second owner they can.
    assert!(ana.remove_member(ws.id, ana.user.id).await.is_err());
    let carla = invite(&server, &ana, &ws, "carla", Role::Member).await;
    ana.set_member_role(ws.id, carla.user.id, Role::Owner)
        .await
        .unwrap();
    ana.remove_member(ws.id, ana.user.id).await.unwrap();
    assert!(ana.workspaces().await.unwrap().is_empty());
    server.stop().await;
}

#[tokio::test]
async fn only_the_owner_deletes_a_workspace_and_must_type_its_name() {
    let server = Server::start("sqlite::memory:").await;
    let ana = Person::register(&server, "ana").await;
    let ws = ana.create_workspace("Equipo").await.unwrap();
    let beto = invite(&server, &ana, &ws, "beto", Role::Member).await;
    ana.set_member_role(ws.id, beto.user.id, Role::Admin)
        .await
        .unwrap();
    ana.create_project(ws.id, "Lanzamiento").await.unwrap();

    assert!(beto.delete_workspace(ws.id, "Equipo").await.is_err());
    assert!(ana.delete_workspace(ws.id, "equipo").await.is_err());
    let mut live = Live::open(&beto);
    live.ready().await;
    ana.delete_workspace(ws.id, "Equipo").await.unwrap();
    live.server_event(|e| {
        matches!(e, ServerEvent::WorkspaceRemoved { workspace_id } if *workspace_id == ws.id)
            .then_some(())
    })
    .await;
    assert!(ana.workspaces().await.unwrap().is_empty());
    assert!(beto.workspaces().await.unwrap().is_empty());
    server.stop().await;
}

#[tokio::test]
async fn changing_the_password_signs_the_other_sessions_out() {
    let server = Server::start("sqlite::memory:").await;
    let ana = Person::register(&server, "ana").await;
    let other = ana.another_device(&server).await;
    let mut live = Live::open(&other);
    live.ready().await;

    // The old password is asked again, and the new one must be strong enough.
    assert!(ana
        .change_password("wrong", "a long new password")
        .await
        .is_err());
    assert!(ana
        .change_password("ana-test-password", "short")
        .await
        .is_err());
    ana.change_password("ana-test-password", "a long new password")
        .await
        .unwrap();
    assert!(other.me().await.unwrap_err().is_unauthenticated());
    assert!(ana.me().await.is_ok());
    assert!(server
        .anonymous()
        .login("ana", "ana-test-password")
        .await
        .is_err());
    assert!(server
        .anonymous()
        .login("ana", "a long new password")
        .await
        .is_ok());
    // The socket of the session that was ended is closed.
    live.assert_none(Duration::from_millis(200), |_| false)
        .await;
    server.stop().await;
}

#[tokio::test]
async fn deleting_an_account_needs_the_password_the_username_and_no_orphaned_workspace() {
    let server = Server::start("sqlite::memory:").await;
    let ana = Person::register(&server, "ana").await;
    let ws = ana.create_workspace("Equipo").await.unwrap();
    let beto = invite(&server, &ana, &ws, "beto", Role::Member).await;
    ana.create_project(ws.id, "Lanzamiento").await.unwrap();

    assert!(beto.delete_account("wrong", "beto").await.is_err());
    assert!(beto
        .delete_account("beto-test-password", "someone else")
        .await
        .is_err());
    // The only owner of a workspace has to hand it over first.
    assert!(ana
        .delete_account("ana-test-password", "ana")
        .await
        .is_err());

    let mut live = Live::open(&ana);
    live.ready().await;
    beto.delete_account("beto-test-password", "beto")
        .await
        .unwrap();
    live.server_event(|e| {
        matches!(e, ServerEvent::WorkspaceChanged { workspace_id } if *workspace_id == ws.id)
            .then_some(())
    })
    .await;
    assert!(beto.me().await.unwrap_err().is_unauthenticated());
    assert!(server
        .anonymous()
        .login("beto", "beto-test-password")
        .await
        .is_err());
    let names: Vec<String> = ana
        .members(ws.id)
        .await
        .unwrap()
        .into_iter()
        .map(|m| m.user.username)
        .collect();
    assert_eq!(names, vec!["ana".to_string()]);
    // The name is free again.
    let (_again, _) = register_with_invite(&server, "beto", None).await;
    server.stop().await;
}
