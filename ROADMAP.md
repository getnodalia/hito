# Roadmap

Where Hito is and what comes next. Only what is under "Done" exists; everything else is a plan. How Hito compares with the products it measures itself against, capability by capability and graded 0 to 6, is in [docs/parity.md](docs/parity.md).

## Done: first release (0.1.0)

- Server: accounts, sessions, workspaces with roles and invitations, guests limited to their
  projects, projects with milestones, tasks (status, priority, assignee, milestone, due date,
  labels, checklist, description), comments, an activity log, my tasks across projects, real time
  over an authenticated WebSocket, limits. SQLite with migrations.
- End-to-end encryption of task text, comments, milestone names and project descriptions with MLS
  (RFC 9420) through OpenMLS: one group per project, project keys shared inside it, a new key when
  someone leaves. Tests against a real server check what the database holds.
- Integrations: personal API tokens and signed webhooks, for Ágora and anything that accepts a signed POST of a project's
  changes in a channel once connected.
- Desktop app for Linux, macOS and Windows: overview, my tasks, board with drag and drop, list,
  milestones, activity, the task panel, project templates, the Enterprise suite's shell, a Home page, light,
  dark and high-contrast themes, Spanish and English, the global menu over D-Bus on Linux.
- Packages for every release: AppImage, .deb, .rpm and a tarball for Linux, a universal DMG with
  its own install window and a server zip for macOS, a portable zip for Windows, and the Linux
  server on its own (tarball with `install.sh`, `.deb`, `.rpm`). Merging a version bump with its
  notes releases it.

## Done: 0.3.0

- Task planning: a start date, an estimate in points and the tasks one task is blocked by, sealed
  with the rest of the task text, so the server learns none of them. A blocked task is marked on
  the board and in the list, and a dependency that would close a cycle is refused.
- Filters on the board, the list and the timeline (assignee, priority, label, overdue, blocked),
  and a list grouped by status, assignee, priority or milestone and sorted by title, priority, due
  date or estimate, with the points of each group.
- A timeline: a Gantt chart of tasks and milestones with days, weeks and months, dependency arrows
  (red when the dates conflict) and a line for today.
- Insights: open, overdue, blocked and remaining points, a 30-day burndown, tasks done per week
  with a forecast, workload per person and where tasks stand.
- A command palette (Ctrl+K) for commands, projects and tasks.

## Done: 0.4.0

- Recurring tasks: every day, weekday, week, month or year, with an interval and an optional end.
  Completing a task that repeats makes the next occurrence on the completing device (never before
  today, checklist unticked), and the repetition is sealed with the task text.
- File attachments: each file is encrypted on the device with its own XChaCha20-Poly1305 key,
  which is kept in the task's sealed content; the server stores ciphertext per project, with size
  and count limits (`max_file_bytes`, default 50 MB; 20 files per task, 2,000 per project).

## Done: 0.5.0

- A calmer, denser interface: the overview has tiles with a bold figure and an icon, project cards
  with the percentage and a bar that shows on any card, board cards that no longer double the height
  of every row of chips, and a task panel that lists its properties as name-and-control rows in one
  card.

## Done: 0.5.1

- Scrolling fix: every page, project view and the sidebar keep their own scroll position, so
  opening My tasks or another project no longer starts halfway down because of where the previous
  page was left.

## Done: 0.5.2

- Lists and side bars stop at their ends: a trackpad no longer stretches them past the top or bottom.

## Done: 0.6.0

- Workspace administration in the app: rename the workspace, change people's roles, remove them
  (a second click confirms), leave it, or delete it by typing its name. The server enforces who may
  touch whom: owners manage admins and owners, admins only members and guests, and the last owner
  cannot leave. Everyone connected is told, and removing someone makes the project keys rotate so
  they can no longer read what comes next.
- Account settings in the app: display name, change the password (it signs the other devices out),
  sign out other devices, and delete the account.

## Done (next release)

- Nodalia's own icon set in every button and list, and a redrawn app icon.

## Next

- A project's devices with their fingerprints in the app, so a device the server added shows.
- Time tracking.
- Previews for image attachments.
- Notifications on macOS and Windows; an in-app updater.

## Later

- A web client from the same Rust code (WebAssembly), and mobile apps.
- PostgreSQL as a second storage backend.
- Two-factor sign-in, single sign-on.
- Verified identities for end-to-end encryption, and an independent review of how Hito uses MLS.
