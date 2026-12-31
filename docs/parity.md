# Hito parity matrix

Status: revision 4, 2026-12-10. Audit of Hito 0.6.1 at commit `3c67d00`, plus the changes in the
pull requests that added this file, two-step verification, (0.9.0) the post-quantum row and (0.10.0) downgrade detection, the suite indicator and `require_post_quantum`. Maintained in the same pull request as any capability change.

Levels, never percentages:

| | |
|---|---|
| 0 | Does not exist |
| 1 | Prototype |
| 2 | Basic working implementation |
| 3 | Usable and tested |
| 4 | Professional |
| 5 | Demonstrable parity for the defined scope |
| 6 | Demonstrable superiority (benchmark, user test or an objective differentiator) |

A level is given for what a person can finish end to end, not for the existence of a screen. Every
row names its evidence (a test, a file) or says there is none. "Reference" is the product whose
capability the row is measured against; this revision grades Hito's own side from the code and
tests, and has **not** yet re-verified each reference product against its current vendor
documentation. Do that before anyone quotes a row as a comparison.

## Architectural constraint that shapes the matrix

Task text, comments and attachments are end-to-end encrypted (MLS plus per-project keys). The
server sees status, priority, assignee, dates, milestone and the activity log, and nothing else.
So anything that needs task text on the server (full-text search, text-based rules, server-side AI,
imports that must be sealed) either runs on a device that holds the keys or is not possible in the
default mode. Rows below say which. A server-readable "enterprise mode" would be an explicit,
separate security mode, never a hidden one; it has not been designed.

## Work model and tasks

| Capability | Reference | Level | Evidence | Limits | Next |
|---|---|---|---|---|---|
| Workspaces, roles (owner, admin, member, guest), guests limited to projects | Linear, Jira | 3 | `tests/mvp.rs`, `tests/workspace_admin.rs`, `hito_core::roles` | Fixed roles; no custom roles, no departments, teams or portfolios | Teams and departments (metadata, server-visible) |
| Projects, milestones, tasks | Jira, Linear | 3 | `tests/mvp.rs` | Flat: no epics, programs, initiatives, goals or subtask hierarchy (a checklist only) | Epics and parent/child tasks (P1) |
| Task fields: status, priority, assignee, due and start date, labels, estimate, checklist | Jira | 3 | `tests/mvp.rs`, `hito_core::task` | Four fixed statuses; one assignee; no custom statuses or custom fields | Custom statuses per project (P1), multiple assignees |
| Dependencies | Jira, MS Project | 2 | `hito_core::plan`, timeline | "Blocked by" only; cycles refused; no FS/SS/FF/SF, lead or lag | Typed dependencies (P2) |
| Recurring tasks | Asana, Todoist | 2 | `hito_core::recur`, `tests/files.rs` | The next occurrence is made by the device that completes the task, so nothing is created if nobody completes it; days are plain day numbers: no time zones, DST, working calendars or exceptions | Design time zones and working calendars first (see the brief, 4.2) |
| Attachments, end-to-end encrypted | Jira | 3 | `tests/files.rs` | 50 MB default, stored in the database; no previews, no versioning | Files outside the database, previews |
| Comments | Jira | 3 | `routes/comments.rs`, `tests/mvp.rs` | No mentions or notifications by mention; no reactions | Mentions (needs a metadata field for who is mentioned) |
| Templates | Asana | 2 | desktop project templates | Project templates only | Task templates |
| Bulk actions, duplication, import and export (CSV, JSON), restore deleted items | Jira, Linear | 0 | none | Deletion is final | Export first (data portability), then import (P1) |
| Optimistic concurrency on task edits | any | 3 | `revision` in `update_task` | | |

## Views

| Capability | Reference | Level | Evidence | Limits | Next |
|---|---|---|---|---|---|
| Board with drag and drop | Linear, Trello | 3 | `tests/mvp.rs` (move), desktop | No WIP limits, no swimlanes | WIP limits |
| List with grouping, sorting, filters | Linear | 3 | desktop | Filters not saved or shared | Saved and shared views |
| Timeline (Gantt) with dependency arrows | MS Project, Jira | 2 | desktop timeline | No critical path, baselines, resources or leveling; dates are not working-day aware | Planning engine with a proven critical path (P2) |
| Cross-project overview: project health, due soon, upcoming milestones, open tasks per person; agenda by date | Asana, ClickUp | 2 | desktop `summary.rs` tests | Computed on this device from the first 40 active projects; nothing to configure or share | Saved dashboards |
| Calendar grid, roadmap, portfolio, executive dashboards | ClickUp | 0 | none | | |
| Insights: open, overdue, blocked, burndown (30 days), throughput with forecast, workload | Jira | 2 | `hito_core::progress`, desktop | No velocity, cumulative flow, lead or cycle time | Flow metrics (no per-person activity ranking, by design) |
| Command palette, keyboard use | Linear | 2 | desktop (Ctrl+K) | Not every action is reachable | |

## Agile and project management

| Capability | Reference | Level | Evidence | Limits | Next |
|---|---|---|---|---|---|
| Backlog, sprints or cycles, goals, velocity, retrospectives, releases | Jira, Linear | 0 | none | | Cycles and releases (P1) |
| Capacity planning, resource calendars, leveling | MS Project | 0 | none | | |
| Critical path, PERT, baselines, earned value, budgets, risks, change requests | MS Project | 0 | none | | Only after typed dependencies and working calendars |
| Objectives and key results | Linear, Asana | 0 | none | | |

## Automation, integrations, service management, AI

| Capability | Reference | Level | Evidence | Limits | Next |
|---|---|---|---|---|---|
| Outbound signed webhooks | Jira | 3 | `tests/mvp.rs` (`webhooks_carry_signed_metadata_and_no_text`), `tests/outbox.rs` | Stored before sending, retried with backoff (8 attempts, about 21 hours), survives a restart, stable `X-Hito-Delivery` id, admin delivery log and manual retry over the API; at-least-once; the desktop app does not show the log; metadata only | Delivery log in the desktop app |
| Webhook destination safety (SSRF) | any | 3 | `net_guard.rs`, `tests/mvp.rs` | Private networks refused unless `allow_private_webhooks`; cloud metadata always refused; destination re-resolved and pinned at delivery | |
| API tokens (metadata only, cannot manage tokens) | Linear | 3 | `tests/mvp.rs` | No scopes, no expiry | Scopes and expiry |
| Rules engine (trigger, condition, action), approvals, escalations | Jira, Asana | 0 | none | Needs the model decision above | Design: persistent, idempotent, loop-safe, metadata-only first (P1) |
| GitHub and GitLab: branches, commits, pull requests, releases | Linear, Jira | 0 | none | | P1 for the dogfooding case |
| Service portals, queues, SLAs | Jira Service Management | 0 | none | | |
| AI: summaries, decomposition, duplicates, risk | Linear, Jira | 0 | none | Optional by design; must run on a device holding keys, or against a local model | |

## Security and administration

| Capability | Reference | Level | Evidence | Limits | Next |
|---|---|---|---|---|---|
| Passwords: Argon2id, constant-time unknown-user path | any | 4 | `auth.rs`, `tests/accounts.rs` | | |
| Sessions: hashed tokens, expiry, revoke others, close sockets on logout | any | 3 | `tests/accounts.rs` | No per-device list in the app | |
| Rate limits, body limits | any | 3 | `limiter.rs`, `tests/accounts.rs` | In process memory only | |
| Two-step verification (TOTP, recovery codes), passkeys | any | 3 for TOTP, 0 for passkeys | TOTP ported from Ágora: secret sealed with a key file, recovery codes, step consumed once, per-account rate limit, Account dialog with QR; API tokens cannot manage it | `tests/mfa.rs` (server), `two_step` and `i18n` tests (desktop). Account deletion removes the factor | Optional per account; no admin-enforced MFA, no passkeys, no SSO. The code is a copy of Ágora's: move it to a shared crate (P1) |
| Password recovery without email | any | 0 | none (Ágora has it) | | Port with the above |
| SSO (OIDC, SAML), SCIM, mandatory MFA | Jira, Asana | 0 | none | | After MFA |
| Post-quantum hybrid key agreement (ML-KEM-768 + X25519) | Signal (PQXDH), Apple iMessage (PQ3) | 3 | `hito-e2e` tests, `tests/post_quantum.rs` | New projects only, when every device can; a server that stops accepting hybrid keys is flagged, project settings show the suite, `require_post_quantum` refuses new classical ones; existing projects stay classical; the MLS suite is an Internet-Draft with provisional code points; device signatures are still Ed25519; the desktop's TLS is classical | Migrate existing groups, ML-DSA signatures, TLS with `X25519MLKEM768` |
| End-to-end encryption (MLS) | none in the references | 3 | `hito-e2e`, `tests/mvp.rs` | Server can add a device unnoticed (no fingerprint list in the app); no independent audit | Device list with fingerprints, verified identities, external review |
| Audit log, exportable | Jira | 1 | the project activity log (`Activity`) | Per project, not for administrative actions, not exportable | Workspace audit log |
| Retention policies, legal hold, DLP | enterprise suites | 0 | none | | |
| Storage: SQLite | | 3 | `hito-storage` | PostgreSQL does not exist | PostgreSQL backend with migration tests |
| Backups and restore | | 1 | self-update backs the database up before an update | No scheduled, encrypted backup or verified restore | |
| Health and metrics | | 1 | `/healthz` | No metrics endpoint or tracing | |
| Deployment: .deb, .rpm, tarball, systemd, self-update | | 3 | `docs/deployment.md`, `self_update.rs` | No container image, no HA | Container image and Compose file |

## Platforms

Desktop for Linux, macOS and Windows: level 3 (CI builds and tests; macOS and Windows notifications
are not watched on real desktops). Web, Android, iOS: level 0.

## Changes

- Rev 5, 2026-12-10: outbound webhooks now go through a persistent outbox (migration 0005) with retries, a stable delivery id, a delivery log and manual retry (API only). Level stays 3: no desktop UI for the log, and delivery is at-least-once (Ágora drops repeats by body hash).
- Rev 1, 2026-12-09: first matrix. Added `net_guard` (webhook destinations): private and loopback
  addresses are now refused unless `allow_private_webhooks = true`; link-local addresses (cloud
  metadata) are always refused; the address is resolved and pinned at delivery.

## Revision history

- Revision 3 (2026-12-31): Home and Agenda across projects.
- Revision 2 (2026-12-09): TOTP two-step verification landed; account deletion now removes the second factor.
- Revision 1 (2026-12-09): first audit.
