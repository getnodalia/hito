// SPDX-License-Identifier: MIT OR Apache-2.0
//! What the pages across projects show, worked out from the boards this device has loaded:
//! overdue and unassigned tasks, who carries what, the milestones ahead and the newest activity.

use hito_core::UserId;
use hito_protocol::{Activity, Milestone, Project, Task};

use crate::model::{Board, Model};

/// How many projects' boards the overview loads; more are opened one by one.
pub const BOARDS: usize = 40;

/// A milestone this close with less than half its work done puts its project at risk.
const SOON_MS: i64 = 14 * 24 * 60 * 60 * 1000;

/// How a project is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    /// Open tasks past their date.
    Overdue(u32),
    /// A milestone is near, or past, with less than half of it done.
    AtRisk,
    OnTrack,
}

/// The current workspace's projects that are not archived.
pub fn active(model: &Model) -> impl Iterator<Item = &Project> {
    model.current_projects().iter().filter(|p| !p.archived)
}

/// The active projects whose boards are here.
fn boards(model: &Model) -> impl Iterator<Item = (&Project, &Board)> {
    active(model).filter_map(|p| model.board(p.id).map(|b| (p, b)))
}

/// Open tasks of every active project that pass `keep`, soonest first, then by priority.
fn open_tasks(model: &Model, keep: impl Fn(&Task) -> bool) -> Vec<(&Project, &Task)> {
    let mut list: Vec<(&Project, &Task)> = boards(model)
        .flat_map(|(p, b)| b.tasks.iter().map(move |t| (p, t)))
        .filter(|(_, t)| !t.status.is_done() && keep(t))
        .collect();
    list.sort_by(|a, b| {
        let due = |t: &Task| t.due_at.unwrap_or(i64::MAX);
        due(a.1)
            .cmp(&due(b.1))
            .then(b.1.priority.cmp(&a.1.priority))
            .then(a.1.id.cmp(&b.1.id))
    });
    list
}

pub fn overdue(model: &Model, now: i64) -> Vec<(&Project, &Task)> {
    open_tasks(model, |t| hito_core::task::overdue(t.status, t.due_at, now))
}

pub fn unassigned(model: &Model) -> Vec<(&Project, &Task)> {
    open_tasks(model, |t| t.assignee_id.is_none())
}

/// Open tasks with a date, soonest first.
pub fn dated(model: &Model) -> Vec<(&Project, &Task)> {
    open_tasks(model, |t| t.due_at.is_some())
}

/// Each member of the workspace with the open tasks given to them, busiest first.
pub fn workload(model: &Model) -> Vec<(UserId, String, u32)> {
    let open = open_tasks(model, |t| t.assignee_id.is_some());
    let mut list: Vec<(UserId, String, u32)> = model
        .current_members()
        .iter()
        .map(|m| {
            let theirs = open
                .iter()
                .filter(|(_, t)| t.assignee_id == Some(m.user.id))
                .count();
            (
                m.user.id,
                m.user.display_name.clone(),
                u32::try_from(theirs).unwrap_or(u32::MAX),
            )
        })
        .collect();
    list.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));
    list
}

/// Milestones not reached yet that have a date, soonest first.
pub fn upcoming(model: &Model) -> Vec<(&Project, &Milestone)> {
    let mut list: Vec<(&Project, &Milestone)> = boards(model)
        .flat_map(|(p, b)| b.milestones.iter().map(move |m| (p, m)))
        .filter(|(_, m)| m.reached_at.is_none() && m.due_at.is_some())
        .collect();
    list.sort_by_key(|(_, m)| (m.due_at, m.id));
    list
}

/// The newest entries of every active project's activity.
pub fn activity(model: &Model, limit: usize) -> Vec<&Activity> {
    let mut list: Vec<&Activity> = boards(model).flat_map(|(_, b)| &b.activity).collect();
    list.sort_by_key(|a| std::cmp::Reverse((a.at, a.id)));
    list.truncate(limit);
    list
}

pub fn health(model: &Model, project: &Project, now: i64) -> Health {
    if project.overdue > 0 {
        return Health::Overdue(project.overdue);
    }
    let at_risk = model.board(project.id).is_some_and(|b| {
        b.milestones.iter().any(|m| {
            m.reached_at.is_none()
                && m.due_at.is_some_and(|d| d.saturating_sub(now) <= SOON_MS)
                && m.progress.total > 0
                && m.progress.fraction() < 0.5
        })
    });
    if at_risk {
        Health::AtRisk
    } else {
        Health::OnTrack
    }
}

/// The date of the next milestone of a project that has not been reached.
pub fn next_date(model: &Model, project: &Project) -> Option<i64> {
    model
        .board(project.id)?
        .milestones
        .iter()
        .filter(|m| m.reached_at.is_none())
        .filter_map(|m| m.due_at)
        .min()
}

/// The people with open tasks in a project, in the order their tasks appear.
pub fn people_on(model: &Model, project: &Project) -> Vec<UserId> {
    let mut out = Vec::new();
    if let Some(board) = model.board(project.id) {
        for t in board.tasks.iter().filter(|t| !t.status.is_done()) {
            if let Some(user) = t.assignee_id.filter(|u| !out.contains(u)) {
                out.push(user);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use hito_core::{Priority, Progress, ProjectId, Role, Status, TaskId, WorkspaceId};
    use hito_protocol::{Member, Sealed, User, Workspace};

    const DAY: i64 = 24 * 60 * 60 * 1000;

    fn sealed() -> Sealed {
        Sealed {
            key_id: 1,
            data: String::new(),
        }
    }

    fn user(id: i64, name: &str) -> User {
        User {
            id: UserId(id),
            username: name.to_lowercase(),
            display_name: name.into(),
        }
    }

    fn project(id: i64, archived: bool, overdue: u32) -> Project {
        Project {
            id: ProjectId(id),
            workspace_id: WorkspaceId(1),
            name: format!("P{id}"),
            description: None,
            archived,
            created_by: None,
            created_at: 0,
            updated_at: 0,
            progress: Progress::default(),
            overdue,
            guests: Vec::new(),
        }
    }

    fn task(id: i64, project: i64, status: Status, who: Option<i64>, due: Option<i64>) -> Task {
        Task {
            id: TaskId(id),
            project_id: ProjectId(project),
            milestone_id: None,
            content: sealed(),
            status,
            priority: Priority::Normal,
            assignee_id: who.map(UserId),
            due_at: due,
            rank: 0.0,
            created_by: None,
            created_at: 0,
            updated_at: 0,
            completed_at: None,
            comment_count: 0,
            revision: 1,
        }
    }

    /// A workspace with a live and an archived project, each with its board loaded.
    fn model() -> Model {
        let mut model = Model::new(user(1, "Ana"));
        model.workspaces = vec![Workspace {
            id: WorkspaceId(1),
            name: "Acme".into(),
            role: Role::Owner,
            created_at: 0,
        }];
        model.workspace = Some(WorkspaceId(1));
        model.projects.insert(
            WorkspaceId(1),
            vec![project(1, false, 0), project(2, true, 0)],
        );
        model.members.insert(
            WorkspaceId(1),
            [(1, "Ana"), (2, "Luis")]
                .into_iter()
                .map(|(id, name)| Member {
                    user: user(id, name),
                    role: Role::Member,
                    joined_at: 0,
                    online: false,
                })
                .collect(),
        );
        model.boards.insert(
            ProjectId(1),
            Board {
                tasks: vec![
                    task(1, 1, Status::Todo, Some(2), Some(10 * DAY)),
                    task(2, 1, Status::InProgress, Some(2), Some(DAY)),
                    task(3, 1, Status::Todo, None, None),
                    task(4, 1, Status::Done, None, Some(DAY)),
                ],
                loaded: true,
                ..Board::default()
            },
        );
        model.boards.insert(
            ProjectId(2),
            Board {
                tasks: vec![task(5, 2, Status::Todo, None, Some(DAY))],
                loaded: true,
                ..Board::default()
            },
        );
        model
    }

    fn ids(list: &[(&Project, &Task)]) -> Vec<i64> {
        list.iter().map(|(_, t)| t.id.0).collect()
    }

    #[test]
    fn the_views_across_projects_skip_done_tasks_and_archived_projects() {
        let model = model();
        assert_eq!(ids(&overdue(&model, 5 * DAY)), [2]);
        assert_eq!(ids(&unassigned(&model)), [3]);
        assert_eq!(ids(&dated(&model)), [2, 1]);
    }

    #[test]
    fn the_workload_counts_open_tasks_busiest_first() {
        let load = workload(&model());
        let counts: Vec<(&str, u32)> = load.iter().map(|(_, n, c)| (n.as_str(), *c)).collect();
        assert_eq!(counts, [("Luis", 2), ("Ana", 0)]);
    }

    #[test]
    fn a_project_with_late_tasks_says_how_many() {
        let model = model();
        assert_eq!(health(&model, &project(1, false, 3), 0), Health::Overdue(3));
        assert_eq!(health(&model, &project(1, false, 0), 0), Health::OnTrack);
    }

    #[test]
    fn a_near_milestone_half_done_or_less_puts_a_project_at_risk() {
        let mut model = model();
        let milestone = |due: i64, done: u32| Milestone {
            id: hito_core::MilestoneId(1),
            project_id: ProjectId(1),
            content: sealed(),
            due_at: Some(due),
            reached_at: None,
            progress: Progress { total: 4, done },
            created_at: 0,
        };
        let set = |model: &mut Model, m: Milestone| {
            if let Some(board) = model.boards.get_mut(&ProjectId(1)) {
                board.milestones = vec![m];
            }
        };
        let p = project(1, false, 0);
        set(&mut model, milestone(7 * DAY, 1));
        assert_eq!(health(&model, &p, 0), Health::AtRisk);
        assert_eq!(next_date(&model, &p), Some(7 * DAY));
        set(&mut model, milestone(30 * DAY, 1));
        assert_eq!(health(&model, &p, 0), Health::OnTrack);
        set(&mut model, milestone(7 * DAY, 3));
        assert_eq!(health(&model, &p, 0), Health::OnTrack);
    }
}
