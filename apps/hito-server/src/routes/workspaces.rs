use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use hito_core::{limits, roles, validate, InviteId, ProjectId, Role, UserId, WorkspaceId};
use hito_protocol::{
    CreateInviteRequest, CreateWorkspaceRequest, Invite, JoinWorkspaceRequest, Member, ServerEvent,
    SetMemberRoleRequest, UpdateWorkspaceRequest, User, Workspace,
};
use hito_storage::workspaces::NewInvite;

use super::workspace_role;
use crate::auth::{self, now_ms, Auth};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Workspaces one person may create; keeps a single account from filling the disk.
const CREATED_MAX: usize = 50;

pub async fn list(State(state): State<AppState>, auth: Auth) -> AppResult<Json<Vec<Workspace>>> {
    Ok(Json(state.store.workspaces_of(auth.user.id).await?))
}

pub async fn get_one(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
) -> AppResult<Json<Workspace>> {
    let ws = state
        .store
        .workspace(WorkspaceId(id), auth.user.id)
        .await?
        .ok_or_else(AppError::not_found)?;
    Ok(Json(ws))
}

pub async fn create(
    State(state): State<AppState>,
    auth: Auth,
    Json(req): Json<CreateWorkspaceRequest>,
) -> AppResult<(StatusCode, Json<Workspace>)> {
    let name = validate::workspace_name(&req.name)?;
    let owned = state
        .store
        .workspaces_of(auth.user.id)
        .await?
        .iter()
        .filter(|w| w.role == Role::Owner)
        .count();
    if owned >= CREATED_MAX {
        return Err(AppError::forbidden(
            "you already own the maximum number of workspaces",
        ));
    }
    let id = state
        .store
        .create_workspace(&name, auth.user.id, now_ms())
        .await?;
    let ws = state
        .store
        .workspace(id, auth.user.id)
        .await?
        .ok_or_else(AppError::internal)?;
    Ok((StatusCode::CREATED, Json(ws)))
}

pub async fn members(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
) -> AppResult<Json<Vec<Member>>> {
    let ws = WorkspaceId(id);
    workspace_role(&state, ws, auth.user.id).await?;
    let mut members = state.store.members(ws).await?;
    for m in &mut members {
        m.online = state.hub.is_online(m.user.id);
    }
    Ok(Json(members))
}

pub async fn create_invite(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
    Json(req): Json<CreateInviteRequest>,
) -> AppResult<(StatusCode, Json<Invite>)> {
    let ws = WorkspaceId(id);
    let role = workspace_role(&state, ws, auth.user.id).await?;
    if !role.can_invite() {
        return Err(AppError::forbidden(
            "only owners and admins can invite people",
        ));
    }
    super::check_write(&state, auth.user.id)?;
    let max_uses = req.max_uses.unwrap_or(1);
    let hours = req.expires_in_hours.unwrap_or(168);
    if !(1..=1_000).contains(&max_uses) || !(1..=720).contains(&hours) {
        return Err(AppError::invalid(
            "max_uses must be 1–1000 and expires_in_hours 1–720",
        ));
    }
    let invite_role = req.role.unwrap_or(Role::Member);
    if !matches!(invite_role, Role::Member | Role::Guest) {
        return Err(AppError::invalid(
            "an invitation can make people members or guests",
        ));
    }
    let code = auth::random_token(15);
    let now = now_ms();
    let expires_at = now.saturating_add(i64::from(hours) * 3_600_000);
    let invite_id = state
        .store
        .create_invite(NewInvite {
            workspace: ws,
            code_hash: &auth::token_hash(&code),
            role: invite_role,
            by: auth.user.id,
            max_uses,
            expires_at,
            now,
        })
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(Invite {
            id: InviteId(invite_id),
            workspace_id: ws,
            code,
            max_uses,
            expires_at,
            role: invite_role,
        }),
    ))
}

/// Use an invitation for `user` and tell the workspace's members.
pub async fn redeem(state: &AppState, code_hash: &[u8], user: &User) -> AppResult<Workspace> {
    let joined = state
        .store
        .redeem_invite(code_hash, user.id, now_ms())
        .await?;
    notify_joined(state, user, joined).await?;
    state
        .store
        .workspace(joined.workspace_id, user.id)
        .await?
        .ok_or_else(AppError::internal)
}

/// Notify existing workspace members after a committed join.
pub async fn notify_joined(
    state: &AppState,
    user: &User,
    joined: hito_storage::workspaces::Joined,
) -> AppResult<()> {
    if joined.new_member {
        if state.store.member_count(joined.workspace_id).await?
            > i64::from(limits::WORKSPACE_MEMBERS_MAX)
        {
            tracing::warn!(workspace = %joined.workspace_id, "workspace is over its member limit");
        }
        let member = Member {
            user: user.clone(),
            role: joined.role,
            joined_at: now_ms(),
            online: state.hub.is_online(user.id),
        };
        let audience = state
            .store
            .workspace_member_ids(joined.workspace_id)
            .await?;
        state.hub.send(
            &audience,
            &ServerEvent::MemberJoined {
                workspace_id: joined.workspace_id,
                member,
            },
        );
    }
    Ok(())
}

pub async fn join(
    State(state): State<AppState>,
    auth: Auth,
    Json(req): Json<JoinWorkspaceRequest>,
) -> AppResult<Json<Workspace>> {
    if !state.limiter.allow(
        &format!("join:{}", auth.user.id),
        state.config.limits.auth_per_minute,
    ) {
        return Err(AppError::rate_limited());
    }
    let code = req.code.trim();
    if code.is_empty() || code.len() > 64 {
        return Err(AppError::not_found());
    }
    Ok(Json(
        redeem(&state, &auth::token_hash(code), &auth.user).await?,
    ))
}

/// Tell everyone in a workspace (and `also`, people who just left it) to refetch it, its members
/// and its projects.
async fn changed(state: &AppState, ws: WorkspaceId, also: &[UserId]) -> AppResult<()> {
    let mut audience = state.store.workspace_member_ids(ws).await?;
    audience.extend_from_slice(also);
    state.hub.send(
        &audience,
        &ServerEvent::WorkspaceChanged { workspace_id: ws },
    );
    Ok(())
}

/// Tell the apps of a workspace that who may read its projects changed: they catch each
/// project's encrypted log up, take out the devices that may no longer read it and make a new key.
async fn keys_changed(state: &AppState, ws: WorkspaceId, also: &[UserId]) -> AppResult<()> {
    let mut audience = state.store.workspace_member_ids(ws).await?;
    audience.extend_from_slice(also);
    for project in state.store.project_ids_of(ws).await? {
        state.hub.send(
            &audience,
            &ServerEvent::MlsChanged {
                project_id: ProjectId(project),
            },
        );
    }
    Ok(())
}

/// `PATCH /workspaces/{id}`: rename it. Owners and admins.
pub async fn rename(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
    Json(req): Json<UpdateWorkspaceRequest>,
) -> AppResult<Json<Workspace>> {
    let ws = WorkspaceId(id);
    let role = workspace_role(&state, ws, auth.user.id).await?;
    if !role.is_admin() {
        return Err(AppError::forbidden(
            "only owners and admins can rename the workspace",
        ));
    }
    super::check_write(&state, auth.user.id)?;
    let name = validate::workspace_name(&req.name)?;
    state.store.rename_workspace(ws, &name).await?;
    changed(&state, ws, &[]).await?;
    state
        .store
        .workspace(ws, auth.user.id)
        .await?
        .map(Json)
        .ok_or_else(AppError::not_found)
}

/// `PUT /workspaces/{id}/members/{user}`: change someone's role.
pub async fn set_role(
    State(state): State<AppState>,
    auth: Auth,
    Path((id, user)): Path<(i64, i64)>,
    Json(req): Json<SetMemberRoleRequest>,
) -> AppResult<StatusCode> {
    let ws = WorkspaceId(id);
    let target = UserId(user);
    let role = workspace_role(&state, ws, auth.user.id).await?;
    if !role.is_admin() {
        return Err(AppError::forbidden(
            "only owners and admins can change roles",
        ));
    }
    super::check_write(&state, auth.user.id)?;
    if target == auth.user.id {
        return Err(AppError::invalid(
            "you cannot change your own role: ask another owner, or delete the workspace",
        ));
    }
    let current = state
        .store
        .role(ws, target)
        .await?
        .ok_or_else(AppError::not_found)?;
    if !roles::can_set_role(role, current, req.role) {
        return Err(AppError::forbidden(
            "you cannot give or take that role: only owners manage admins and owners",
        ));
    }
    if current != req.role && state.store.set_member_role(ws, target, req.role).await? {
        tracing::info!(
            workspace = id,
            by = auth.user.id.0,
            user,
            role = req.role.as_str(),
            "role changed"
        );
        changed(&state, ws, &[]).await?;
        // A guest made a member (or the other way round) sees other projects: new keys.
        keys_changed(&state, ws, &[]).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /workspaces/{id}/members/{user}`: remove someone, or leave (your own id). The last
/// owner cannot leave: they delete the workspace or make someone else an owner first.
pub async fn remove_member(
    State(state): State<AppState>,
    auth: Auth,
    Path((id, user)): Path<(i64, i64)>,
) -> AppResult<StatusCode> {
    let ws = WorkspaceId(id);
    let target = UserId(user);
    let role = workspace_role(&state, ws, auth.user.id).await?;
    super::check_write(&state, auth.user.id)?;
    if target == auth.user.id {
        if role == Role::Owner && state.store.owner_count(ws).await? <= 1 {
            return Err(AppError::forbidden(
                "you are the only owner: make someone else an owner or delete the workspace",
            ));
        }
    } else {
        let current = state
            .store
            .role(ws, target)
            .await?
            .ok_or_else(AppError::not_found)?;
        if !roles::can_remove_member(role, current) {
            return Err(AppError::forbidden("you cannot remove this person"));
        }
    }
    if state.store.remove_member(ws, target).await? {
        tracing::info!(workspace = id, by = auth.user.id.0, user, "member removed");
        state.hub.send(
            &[target],
            &ServerEvent::WorkspaceRemoved { workspace_id: ws },
        );
        changed(&state, ws, &[]).await?;
        // Their devices leave every project's group and the key changes.
        keys_changed(&state, ws, &[target]).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, serde::Deserialize)]
pub struct DeleteQuery {
    /// The workspace's exact name, typed by the owner as the confirmation.
    #[serde(default)]
    confirm: String,
}

/// `DELETE /workspaces/{id}?confirm=`: delete a workspace and everything in it. Only the owner
/// may, and only after typing its name: the loss is permanent and reaches every member.
pub async fn delete(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
    axum::extract::Query(query): axum::extract::Query<DeleteQuery>,
) -> AppResult<StatusCode> {
    let ws = WorkspaceId(id);
    let role = workspace_role(&state, ws, auth.user.id).await?;
    if role != Role::Owner {
        return Err(AppError::forbidden(
            "only the workspace owner can delete it",
        ));
    }
    super::check_write(&state, auth.user.id)?;
    let workspace = state
        .store
        .workspace(ws, auth.user.id)
        .await?
        .ok_or_else(AppError::not_found)?;
    if query.confirm.trim() != workspace.name {
        return Err(AppError::invalid(
            "type the workspace's name exactly to confirm deleting it",
        ));
    }
    // Members are read first: nobody is left to ask once the rows are gone.
    let audience = state.store.workspace_member_ids(ws).await?;
    if state.store.delete_workspace(ws).await? {
        tracing::info!(workspace = id, user = auth.user.id.0, "workspace deleted");
        state.hub.send(
            &audience,
            &ServerEvent::WorkspaceRemoved { workspace_id: ws },
        );
    }
    Ok(StatusCode::NO_CONTENT)
}
