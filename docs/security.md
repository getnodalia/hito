# Security model

What Hito protects, how, and what it does not. Report a vulnerability as
[SECURITY.md](../SECURITY.md) says, never in a public issue.

## End-to-end encryption

What a team writes in Hito is encrypted on the writer's device and decrypted on the readers'
devices. The server stores and relays only ciphertext and cannot read it, and neither can whoever
gets a copy of its database or backups.

**Encrypted**: task titles, descriptions, labels and checklists; whether a task repeats and how;
the name, type, size and key of each attached file and the file itself; comments; milestone names and
descriptions; project descriptions.

**Not encrypted** (the server needs it to sort, count, filter and notify): project names, task
statuses, priorities, due dates, who a task is assigned to, which milestone it belongs to, its
place on the board, milestone dates, who is in which workspace and project, and the activity log
(who did what, to which task, when).

### How

- **One MLS group per project**, one member per device. MLS
  ([RFC 9420](https://www.rfc-editor.org/rfc/rfc9420)) runs through the
  [OpenMLS](https://github.com/openmls/openmls) library (MIT; its HPKE dependency `hpke-rs` is
  MPL-2.0, used unmodified) with one of two ciphersuites chosen when a project's group is created:
  the post-quantum hybrid `MLS_128_MLKEM768X25519_AES256GCM_SHA384_Ed25519` or the classical
  `MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519` (see
  [Post-quantum cryptography](#post-quantum-cryptography)).
  A device is a signed-in client: a laptop signed in later is a new device with its own keys.
- **Project keys.** The group carries no task text. It hands out project keys: random 256-bit keys
  that devices use to encrypt each field with XChaCha20-Poly1305 (the `chacha20poly1305` crate).
  The associated data binds a ciphertext to its project, its field and its key
  (`hito:v1:<project>:<field>:<key id>`), so a ciphertext moved to another task field or project
  fails to open instead of showing the wrong text.
- **Joining.** A device that joins a project receives every key of that project, inside the MLS
  group, from a member's device that is online. Until then the app shows the project's tasks as
  locked ("waiting for keys") and nothing can be read or changed there.
- **Leaving.** When someone leaves a project, or a guest is removed from it, the device that
  removes them starts a new key. Nothing written afterwards opens with the keys they had. The
  same holds when an owner or admin removes someone from the workspace, or someone is demoted to
  guest: the server tells every connected device that the keys changed, and the next device to
  notice rotates them. Deleting an account removes its devices the same way.
- **The server keeps the order.** Each project has a log of MLS commits with a sequence number. A
  commit is accepted only at the current epoch, which moves the group to the next one atomically.
- Nothing in Hito is a cryptographic algorithm of its own. `crates/hito-e2e` only decides when to
  create, join, add, remove, share keys and seal.
- **On the device.** The device's MLS state and keys live in its device file
  (`device-*.json` in the config folder, mode `0600`, written atomically). Without "Stay signed
  in", the device lives in memory only. Log out deletes the file.

### Attached files

A device encrypts each file with XChaCha20-Poly1305 under a fresh random 256-bit key and uploads
`nonce ‖ ciphertext ‖ tag` to its project. The key, the name, the type and the size travel inside
the task's sealed content, so only devices that can open the task can open its files, and a file
cannot be swapped for another without the tag failing. The server sees that a file exists in a
project and how large its ciphertext is. It refuses to serve a file to anyone who cannot read the
project. It does not know which task a file belongs to or what the file is. Taking a file off a
task deletes it from the server once the task is saved; deleting the task deletes its files.

### Integrations see no task text

API tokens and webhooks have no device, so they never hold project keys. A script or app using an
API token reads and changes statuses, assignees, dates and the like, but sees task text only as
ciphertext. A webhook delivery carries only metadata (ids, status, people, dates, the project's
name) and a one-line English summary that names no encrypted text.

### What it does not protect against

- **A server that lies about devices.** The server decides who is in a project, so a dishonest
  server could add a device of its own to the group and receive the keys. The desktop app does not
  yet list a project's devices with their fingerprints, so this would go unnoticed today. A device
  list with fingerprints, and verified identities after it, are planned.
- **A compromised device.** Whoever controls a device reads what it reads, including its device
  file.
- **Metadata**, listed above, and the size of each encrypted field.
- **No independent audit** of Hito's use of MLS yet.
- **Projects created before 0.9.0 are classical** (X25519 key agreement). See
  [Post-quantum cryptography](#post-quantum-cryptography).

## Post-quantum cryptography

The threat is **harvest now, decrypt later**: someone records ciphertext today (a server's
database, a backup, traffic) and opens it once a large quantum computer can break elliptic-curve
key agreement. Hito keeps every task, comment and file as ciphertext on the server for as long as
the project lives, so that is the case that matters. State as of version 0.9.0:

| What | Algorithm | Quantum-safe? | Notes |
|---|---|---|---|
| Project keys (MLS key agreement) | **ML-KEM-768 + X25519 hybrid** in new projects; X25519 alone in older ones | Hybrid: yes. Classical: no | Hybrid means an attacker must break both. The project keys travel inside the MLS group, so they inherit its protection. |
| Task, comment and file encryption | XChaCha20-Poly1305 with random 256-bit keys | Yes | Grover's algorithm only halves symmetric key strength. |
| Device signatures (MLS) | Ed25519 | **No** | A future quantum computer could forge a device's signature then, but cannot decrypt anything recorded earlier. Authenticity needs an attacker with a quantum computer *at the time of the attack*, so it is the less urgent half. ML-DSA suites exist in the draft and in OpenMLS; moving to them is planned. |
| Passwords | Argon2id | Yes | Memory-hard hash. |
| Session tokens, invitation codes, API tokens | Random 256-bit, stored as SHA-256 | Yes | |
| Two-step verification | HMAC-SHA1 (RFC 6238), secret sealed with AES-256-GCM | Yes | |
| Webhook signatures | HMAC-SHA256 | Yes | |
| Transport (client to server) | TLS 1.3 at the reverse proxy | **Depends on the proxy and on the client** | The desktop app's TLS library (rustls with `ring`) offers classical key exchange only. A proxy that supports `X25519MLKEM768` (Cloudflare's edge does) does not help until the client offers it too. Task text is end-to-end encrypted inside TLS, so a broken TLS exposes metadata (see above) and session tokens, not task text. |

**How the hybrid suite is chosen.** Each device publishes key packages for both suites (the
server keeps them apart and counts them separately). When a project's group is first created, the
creating device asks the server which devices may read it, and creates a **hybrid** group only if
every one of them has hybrid key packages; otherwise the group is classical and everything works
as before. A group's suite cannot change afterwards (MLS has no way to), so:

- **Existing projects stay classical** until they are migrated; this release does not migrate
  them. The ciphertext already stored for them is protected by X25519 only. Migrating needs a new
  group per project with the project keys handed over, and is the next step.
- **An older client cannot join a hybrid project.** It does not know the suite and says it cannot
  join. Upgrade every device before relying on hybrid projects, and the server first (an older
  server refuses hybrid key packages and the new client falls back to classical).

**Noticing a downgrade (0.10.0).** A device remembers, in its device file, that its server once
accepted its hybrid key packages. If the same server later refuses them, that is not an old
server (which refused from the start) but one that was rolled back or that someone is standing
in front of; the app then says so in the project's settings and with a notice, and the client
keeps working classically instead of failing. Each project also shows its key agreement
(post-quantum or classical), and a classical one is flagged when the server reports every device
that may read it could join a hybrid group. That hint comes from the server, so it can be
withheld by a dishonest one; it is a prompt to upgrade, not a proof. What this does *not* catch:
a server that lies from the very first connection of a brand-new device, or one that hides
hybrid-capable devices from the creator of a group so it is created classical. Those need the
device list to be verified, which is planned together with safety numbers.

**Requiring it (0.10.0).** `require_post_quantum = true` in `hito.toml` (or
`HITO_REQUIRE_POST_QUANTUM=1`) makes the server refuse to start a project's group in the
classical suite, with a message that tells people to update their devices. Projects that already
exist are classical and keep working; this only stops new ones from being created classical. Turn
it on once every device is on 0.9.0 or later.

**What is standard and what is not.** The hybrid suite is in
[`draft-ietf-mls-pq-ciphersuites`](https://datatracker.ietf.org/doc/draft-ietf-mls-pq-ciphersuites/),
an Internet-Draft in progress: its code points are still placeholders, and OpenMLS uses
provisional values (0x004E here). The suite is spoken only between Hito clients, so a later
renumbering would need a migration, not an interoperability fix. The primitives are
[ML-KEM](https://csrc.nist.gov/pubs/fips/203/final) (FIPS 203) through RustCrypto's `ml-kem`
crate and X25519, both inside `hpke-rs` as OpenMLS uses them; Hito implements none of them. There
is no independent audit of these crates' post-quantum code, and OpenMLS offers a `libcrux`
provider (formally verified ML-KEM) that Hito may move to.

**RUSTSEC-2026-0330 and -0331.** `cargo audit` reports these panics in `libcrux-kem 0.0.9`
because `Cargo.lock` names that crate: `hpke-rs` lists its `libcrux` backend as an optional
dependency. Hito does not turn it on and no build compiles it
(`cargo tree -i libcrux-kem --target all` finds nothing to print), so the advisories do not apply. The
hybrid key agreement is RustCrypto's `x-wing`, which answers a key of the wrong length with an
error; a test checks that. The lockfile entry goes away, or moves to a fixed version, with
OpenMLS 0.10. That release also renumbers the hybrid suite (0x004E to 0x0011), so taking it
needs a plan for the hybrid projects that already exist.

## Transport

The server speaks plain HTTP and WebSocket and expects a TLS reverse proxy in front of it
([deployment.md](deployment.md)). It refuses to listen on a non-loopback address unless
`trust_proxy` (a TLS proxy is in front) or `allow_insecure_public_bind` (an isolated lab network)
is set, and the desktop app warns on the sign-in screen when the address is `http://` and not on
this computer.

## Accounts and sessions

- Passwords are hashed with **Argon2id** (the `argon2` crate's defaults: 19 MiB, 2 passes, a
  random salt each), on Tokio's blocking pool. Passwords are 10 to 256 characters.
- A sign-in that names an unknown account still verifies against a dummy hash, so the response
  time does not tell which usernames exist.
- **Session tokens** are 32 random bytes from the operating system. The database keeps only their
  SHA-256, so a stolen database cannot be used to sign in. Sessions expire (`session_days`, 30 by
  default), and **Log out** deletes the session and closes its WebSockets at once.
- **The first account** on a server with closed registration needs a one-use setup token from
  `hito-server init-token`, valid for 15 minutes.
- **Invitation codes** are random, stored as SHA-256, limited in uses and time. Registration with
  an invitation consumes it, creates the account and adds the membership in one transaction.
- **API tokens** start with `hito_pat_`, are 32 random bytes, are shown once and stored as SHA-256.
  They act as their owner but cannot manage tokens; revoke one from **API tokens and webhooks**.
- **Webhook secrets** are random, shown once, and sign each delivery: the body's HMAC-SHA256 goes
  in `X-Hito-Signature` as `sha256=<hex>`.
- **Two-step verification (TOTP)** is optional. The secret is sealed with AES-256-GCM, bound to the
  user id, under the key in `mfa_key_file` (default `<database>.mfa-key`, mode `0600`): **back it up
  with the database**, because without it enrolled accounts cannot sign in. Recovery codes are stored
  as SHA-256 and each works once; a used code step is consumed together with the session. Wrong codes
  are rate-limited per account. Turning it on signs the other devices out, and API tokens cannot
  manage it.
- The desktop app keeps a session only when "Stay signed in" is ticked, in `session.json` in its
  config folder, mode `0600`, written atomically. Log out deletes it.

## Authorisation and isolation

- Every HTTP request but registration, sign-in and server info needs `Authorization: Bearer`
  (a session or an API token).
- The WebSocket at `/api/v1/ws` authenticates with its first frame within a few seconds. Until
  then nothing is sent; a bad token gets one error and close code 4001.
- Every read and write checks membership. A workspace's projects, tasks and people are visible only
  to its members. A guest sees only the projects they were added to. Something you cannot see
  answers 404, the same as something that does not exist. Real-time events go only to the people
  who could read the same thing over HTTP.
- Roles (owner, admin, member, guest) decide who may create projects, invite, archive, manage
  integrations and delete other people's comments. The rules live in one place,
  `hito_core::roles`, with tests. An archived project is read-only for everyone.

## Input and output

- Every input is validated (`hito_core::validate`): names, lengths, Unicode control characters,
  webhook addresses. Request bodies are at most 1 MiB.
- All SQL goes through SQLx with bound parameters.
- The desktop app never interprets HTML. Responses carry `X-Content-Type-Options: nosniff` and
  `Cache-Control: no-store`.

## Webhook destinations

A webhook address is chosen by a workspace admin, so the server checks where it points
(`net_guard.rs`). Addresses that are never a legitimate receiver are always refused: unspecified,
link-local (which holds cloud metadata services such as `169.254.169.254`), multicast and
broadcast. Addresses on private networks (loopback, `10.x`, `172.16.x`, `192.168.x`, carrier-grade
NAT, IPv6 unique-local) are refused unless the operator sets `allow_private_webhooks = true`, for a
setup where the receiver (Ágora, a CI hook) runs on the same network. IPv4 addresses written inside
IPv6 are judged as the IPv4 they carry. The check runs when the webhook is created and again at
every delivery: the name is resolved, every address it gives must be allowed, and the request
connects to those checked addresses, so a name that later answers differently cannot move it
(DNS rebinding). Redirects are not followed.

Deliveries wait in the database (`webhook_deliveries`) until sent: their bodies hold metadata only,
the same as a delivery on the wire, and are removed with the webhook, after 7 days when delivered
and after 30 days when given up.

**Upgrading from 0.6.x:** a webhook to a private address (Hito to an Ágora on the same host or LAN)
stops being delivered until `allow_private_webhooks = true` is set in `hito.toml` (or
`HITO_ALLOW_PRIVATE_WEBHOOKS=1`). The server logs `webhook not delivered` with the reason.

## Abuse limits

Per minute: sign-in and registration attempts per address (10), writes per account (120), reads
per account (1200); at most 16 WebSockets per account. All are in `hito.toml` (`[limits]`).
Behind a proxy, set `trust_proxy = true` so the address comes from `X-Forwarded-For`; restrict the
server port to that proxy, or a direct client can forge its address. Limits are kept in process
memory and reset on restart.

## Desktop notifications

On Linux, an opt-in notification tells you a task was assigned to you, at most every 30 seconds.
It never includes the task's title or its project.

## Logs

The server logs events with ids (`account created user=2`), never passwords, tokens, invitation
codes, webhook secrets, keys or task text (which it does not have). Keep production at `info`.

## Known limits

- Two-step verification is optional per account (no admin-enforced policy, no passkeys). There is no password reset by email yet.
- Webhook destinations are checked (see "Webhook destinations"). With `allow_private_webhooks`
  on, an admin can still point a webhook at services on the server's own network; only admins can
  create webhooks, so treat that role accordingly.
- Rate limits are kept in memory per server process.
- A server administrator sees metadata and could try to add a device: see above.
