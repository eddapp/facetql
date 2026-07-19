# Security state — v0.1 checkpoint

## Fixed in this pass (persistence)

- **`enochian.data` was write-only.** Nothing ever read it back —
  every restart lost all data even though writes were being
  persisted correctly after the truncation fix. `StorageEngine::load()`
  now replays the file on boot via `binary::read_all()` and rebuilds
  the in-memory map + index from it.
- **`generate_genesis()` was dead code** — written but never called.
  `Database::new()` now seeds the 156-node genesis grid on a genuinely
  fresh install (empty/missing data file) and skips seeding if data
  already exists on disk.
- **Genesis addresses weren't actually Base62.** The old generator
  built addresses like `"0100"` (decimal digits), not real Base62 —
  contradicting the spec's own `A9k2`-style examples and leaving
  `base62::encode()` unused. Fixed to encode each coordinate component
  properly.
- **`recovery::recover()` was dead code**, never called on boot. Now
  runs at startup and prints the WAL contents. Worth being precise
  about what it does *not* yet do: it doesn't replay uncommitted WAL
  entries into storage — durability instead comes from every insert
  being written to disk (`binary::append_node`) before `insert()`
  returns. If you want real WAL-replay-based crash recovery (recovering
  writes that hit the WAL but never made it to `enochian.data`), that's
  still a gap — right now WAL is a log, not yet a recovery mechanism.

## Fixed earlier (security)


1. **Data-loss bug in binary.rs**: `write_node` used `File::create()`,
   which truncates `enochian.data` on every call. Every insert was
   silently destroying all previously stored nodes. Replaced with an
   append-only, length-prefixed record format (`append_node` /
   `read_node_at`) so writes are additive and each node is findable at
   its own offset.

2. **No auth on the API**: `/node` and `/node/:address` were fully
   open — any request from anywhere could create or read data. Added
   `auth_middleware` requiring a matching `x-api-key` header on both
   routes. Key comes from `ENOCHIAN_API_KEY`; a dev-only default is
   used (and a boot-time warning printed) if that env var isn't set.

3. **No permissions on nodes**: `Node` had no concept of who owns it
   or who can see it. Added `owner: String` and `visibility: Visibility`
   (`Private` / `Public`), with `can_read()` / `can_write()` checks.
   `get_node` now enforces `can_read()` — knowing a node's Base62
   address is no longer sufficient to read it.

## Explicitly NOT done yet — don't mistake this for finished

- **Single shared API key, not per-client scoped/rotating tokens.**
  This is the "one master password" version, not the JWT + refresh +
  revocation model discussed earlier. Anyone with the key can act as
  any owner (the `owner` field on write is client-supplied, not
  derived from an authenticated identity). That's the next real gap
  to close before this is internet-facing.
- **`x-requester` header is self-reported**, not verified — it's a
  placeholder for real authenticated identity, not a security boundary
  by itself yet.
- **No encryption at rest** for `enochian.data` or `enochian.wal` —
  both are plaintext bincode/text on disk.
- **No TLS enforced** at the server level — that's a deployment
  concern (reverse proxy / axum TLS config) not yet wired in.
- **`can_write` exists but isn't enforced anywhere yet** — there's no
  update/delete route in this checkpoint to enforce it on.
- **No audit log** separate from the WAL.

## Suggested next slice

Replace the shared API key with per-client tokens (even a static
token-to-owner-name map to start) so `owner` on write is derived from
who's authenticated, not self-reported in the request body. That one
change closes the biggest remaining gap.

## v0.2 checkpoint — relationships, per-client auth, update/delete

### Added

- **Edges (relationships between nodes).** New `Edge { from, to, kind, owner }`
  type, its own append-only log (`enochian.edges`), and an in-memory adjacency
  index in both directions. `POST /edge`, `GET /node/:address/edges/out`,
  `GET /node/:address/edges/in`. Both endpoints of an edge must already exist.
  This was the biggest functional gap for any real data model (people, orgs,
  goals, steps, resources all need to reference each other) — v0.1 had no way
  to connect two nodes at all.
- **Per-client tokens, replacing the single shared API key.** `ENOCHIAN_TOKENS`
  env var (`token1:alice,token2:bob`) maps each token to an owner identity.
  `owner` is no longer read from the request body on `create_node` — it comes
  entirely from the authenticated token via request extensions
  (`auth::AuthOwner`). A client can no longer claim to write data as anyone
  else; verified directly (see test below). This was flagged in the v0.1 notes
  as "the one change that closes the biggest remaining gap" — done, though it's
  still a static map, not JWT/refresh/revocation.
- **Update route.** `PUT /node/:address` — enforces `can_write` (owner-only,
  same as before), then re-inserts under the same address (the storage engine
  already treated same-address inserts as overwrites; this was just missing a
  route and an authorization check in front of it).
- **Delete route.** `DELETE /node/:address` — enforces `can_write`, then
  appends the address to a new `enochian.tombstones` log rather than mutating
  the append-only data file. `StorageEngine::load()` now filters tombstoned
  addresses out of the rebuilt in-memory view, so a delete survives a restart.
  The underlying record in `enochian.data` is untouched (still recoverable by
  an operator who needs to investigate), it's just no longer live.
- **`GET /node/:address/owned`** — every live node the authenticated caller
  owns. Linear scan; fine at this scale, flagged as the first thing to index
  properly once it isn't.

### Verified with a live smoke test (not just "should work")

Ran the built binary and exercised it with curl: created two nodes and an
edge as one identity, confirmed a second identity gets 403 on reading and
writing the first identity's private node, confirmed a client-supplied
`owner` field in the request body is silently overridden by the authenticated
token (i.e. ownership spoofing does not work), updated and deleted a node,
and confirmed both the edge and the delete survive a full process restart
(tombstone + both logs replay correctly together).

### Still NOT done — same honesty policy as the v0.1 notes

- **No edge deletion yet.** `Edge::can_write` exists but nothing calls it —
  same situation Node::can_write was in in the v0.1 notes. Needs a tombstone
  identity scheme for edges (no single address the way nodes have one; likely
  `(from, to, kind)`) before it's wired in.
- **Tokens are still a static map**, not real per-session JWT/refresh/
  revocation — anyone with a leaked token has that owner's full access until
  the token is rotated by changing the env var and restarting.
- **No encryption at rest, no TLS**, same as v0.1.
- **No query language beyond point-get, owner-scan, and edge traversal.** No
  filtering, no pagination, no full-text search. Anything resembling "find all
  Goals with status=incomplete" needs to be built client-side today by pulling
  everything and filtering, which won't scale past a small dataset.
- **No real transactions.** Creating a node and an edge to it are two separate
  operations, each individually durable — if the process dies between them
  you can be left with a node and no edge, not a clean rollback. The
  `Transaction`/`Operation` scaffolding in `storage/transaction.rs` still isn't
  wired to anything.
- **WAL is still a log, not a replay-based recovery mechanism** — durability
  continues to come from every write completing before the API call returns,
  not from replaying the WAL on boot. Real crash-mid-write recovery is still
  open.

### Suggested next slice

Multi-op transactions (create node + create edge as one atomic unit) is
probably the next highest-value piece — case data is inherently relational
(a goal doesn't mean much without being linked to a person), and right now
there's a window where that link can silently fail to happen.

## v0.3 checkpoint — typed nodes, querying, atomic create-with-edges

### Added

- **`Node.kind`** — every node now declares its entity type (`"Person"`,
  `"Goal"`, `"Resource"`, etc.). This is a breaking format change: a v0.1/v0.2
  `enochian.data` file will fail to deserialize under v0.3, since the byte
  layout gained a field. There's no data in production yet, so this wasn't
  written as a migration — if that's no longer true by the time this lands,
  say so before merging and a migration path needs to be written first.
- **`GET /nodes?kind=&owner=&limit=&offset=`** — filtered, paginated listing.
  This is what turns the API from "point lookups only" into something an
  application can actually build list views against. Same `can_read` rule as
  a single GET is applied per-node, so filters can't be used to enumerate
  private data.
- **Atomic create-with-edges** — `POST /node` now accepts an optional `edges`
  array and creates them right after the node in the same call
  (`StorageEngine::insert_with_edges`). Verified live: the success path
  (node + edge both created), and the failure path (edge target missing →
  node is tombstoned, confirmed gone via a follow-up GET). This is
  best-effort atomicity for the single most common write pattern, not a
  general transaction system — see the caveat in `API_REFERENCE.md` about
  what happens with more than one edge in the list.
- **`API_REFERENCE.md`** — full endpoint documentation for client teams
  (Swift/Kotlin/web) building against this without reading the Rust source.

### Still NOT done

Same list as the v0.2 notes, minus general node/edge querying (now done):
edge deletion, real multi-node-and-edge transactions beyond the
create-with-edges special case, TLS, encryption at rest, WAL-replay-based
crash recovery, and any kind of schema validation on `data` itself.

## v0.4 checkpoint — installable as a real binary, not just `cargo run` from the repo

### Added

- **`enochian init` / `enochian start [--port N]` CLI**, via `clap`. Running
  the binary with no subcommand still just starts the server (backward
  compatible with every prior checkpoint's behavior).
- **Configurable data directory** (`config.rs`), defaulting to `~/.enochian`
  instead of the current working directory. Every storage module
  (`binary.rs`, `wal.rs`, `tombstone.rs`, `recovery.rs`) now reads/writes
  through this instead of hardcoded `"enochian.data"`-style literals in the
  repo root — the thing that made this feel like a dev script instead of an
  installed service. Overridable via `--data-dir` or `ENOCHIAN_DATA_DIR`.
  Verified live: `--data-dir /tmp/enochian-test-data start --port 9090`
  correctly isolates its data files and serves on the requested port.
- **`.github/workflows/release.yml`** — on any `v*` tag push, builds native
  binaries on GitHub's own macOS, Linux, and Windows runners (no
  cross-compilation — each OS builds itself) and attaches them to a GitHub
  Release. **I was not able to actually trigger or watch this workflow run**
  — that requires a real push to GitHub, which I don't have access to do.
  It follows the standard, widely-used pattern for this
  (`dtolnay/rust-toolchain` + a build matrix + `softprops/action-gh-release`),
  and the Rust code itself is confirmed to build with `cargo build --release`
  in this checkpoint, but the workflow YAML itself is unverified until
  someone pushes a tag and watches it actually run. Check the Actions tab
  after the first tag push before assuming it's correct.
- **`install.sh`** — one-line `curl | sh` installer for macOS/Linux that
  detects OS/arch and pulls the matching release asset. Depends on the
  release workflow above actually publishing binaries with the exact asset
  names it expects (`enochian-macos-arm64`, `enochian-linux-x86_64`, etc.) —
  those two files need to stay in sync if either changes.
- **README rewritten** with real install instructions per platform, CLI
  reference, and a pointer to this file and `API_REFERENCE.md`.

### Still NOT done

Everything from the v0.3 notes, plus:

- **No LICENSE file.** Flagged in the README. This is a decision for you to
  make (MIT/Apache-2.0 are the usual choices for something meant to be
  broadly downloaded and built on), not something to pick by default.
- **No Homebrew formula / winget / apt package** — the install script and
  raw `.exe` download are real but one step below what "brew install
  enochian" would be. Worth doing once the release workflow is confirmed
  working and there's an actual version people are installing.
- **No Docker image** — mentioned early in planning ("docker run
  enochiandb") but not built. Given a working release binary now exists,
  a minimal Dockerfile (copy the linux-x86_64 binary, expose 8080, set
  ENOCHIAN_DATA_DIR to a volume mount) is a small follow-up, not a big one.
- **The release workflow is genuinely unverified** — see above. Don't
  advertise "download and install" publicly until a real tag has been
  pushed and the resulting release actually has working binaries attached.

## v0.5 checkpoint — atomic job claiming and a live change feed

### Added

- **`Node.claimed_by: Option<String>`** and **`POST /node/:address/claim`**.
  Whoever is authenticated (from their token, never the request body) atomically
  claims a node if nobody has yet — `409` with who already holds it otherwise.
  Correct by construction, not by anything clever: every write already goes
  through the single `RwLock::write()` guard every other mutation uses, so the
  check and the set happen with nothing able to run in between. **Verified
  live**, not just argued for: fired 4 genuinely concurrent claim requests at
  the same node from 4 different identities — exactly one won, the other 3
  each got a clean 409 naming the winner.
- **`GET /events`** — Server-Sent Events change feed. Every successful write
  (node created/updated/deleted, edge created, node claimed) publishes a
  message; anyone connected to `/events` gets it in real time. **Verified
  live**: connected a listener, performed a claim from another identity, the
  listener received the event immediately.
- Both features are built directly against this repo's actual types and
  functions (`StorageEngine`, `Node`, `Database.engine.write()`) — every line
  here was written by reading the real code first, then compiled, then
  exercised with curl before being called done.

### Known gap, stated plainly

**`/events` broadcasts every write to every connected subscriber, regardless
of node visibility or ownership.** A private node's changes are currently
visible on the live feed to anyone holding any valid token, even one that
couldn't read that node directly. Fine for single-tenant local dev, not fine
once this holds real multi-owner data (case records, PIAL identities, etc.).
The fix is per-subscriber filtering — only publish an event to a subscriber
who could actually read the node it's about — and it's a real piece of work,
not a toggle. Do not expose `/events` on anything with sensitive multi-owner
data until this is addressed.

### Still NOT done

Same list as v0.4, plus: `/events` has no visibility filtering (above), and
there's still no durable/guaranteed-delivery event log — `/events` is
fire-and-forget; a subscriber that isn't connected when something happens
simply never sees it, and a slow subscriber can silently drop messages past
the 1024-message buffer. If Project Interstate needs "catch me up on
everything I missed while I was offline," that's a different, not-yet-built
feature (an actual persisted event log with an offset/cursor), not something
this broadcast channel does.

## v0.6 checkpoint — roles and a real admin/user system

Prompted by: "doesn't Postgres/MySQL/Redis already do this?" — yes, and this
checkpoint brings Enochian to roughly the same place: a bootstrap
superuser plus a persistent, admin-manageable user store, instead of every
authenticated identity being equal.

### Added

- **`Role` (User/Admin)** on every identity. Admin bypasses ownership checks
  on reads/writes/queries — same rationale as a Postgres superuser bypassing
  row-level security by default. Verified live: an admin token read a
  private node it didn't own; a non-admin, non-owner identity correctly got
  403 on the same node.
- **Persistent, hashed user store** (`enochian.users`, same append-only
  format as nodes/edges). `POST /admin/users` (admin-only) generates a real
  random 32-byte token, returns it exactly once, and stores only its
  SHA-256 hash — the plaintext is never persisted or logged anywhere.
  `GET /admin/users` lists owner+role (never tokens or hashes).
  `DELETE /admin/users/:owner` revokes — verified live, including that the
  revoked token immediately stops authenticating.
- **`ENOCHIAN_TOKENS` now accepts a third field for role**:
  `token:owner:admin`. This static map remains the bootstrap layer only —
  the same job `POSTGRES_USER`/`POSTGRES_PASSWORD` do for a fresh Postgres
  container, or root's initial password in MySQL. Everything created after
  bootstrap should go through `POST /admin/users`, not grow this env var.
- If `ENOCHIAN_TOKENS` is unset, the dev fallback token is now Admin
  (previously undefined role) specifically so local dev has a way to call
  `POST /admin/users` and bootstrap a real first admin without hand-editing
  environment variables.

### Known gaps, stated plainly

- **No password/token rotation policy, no expiry.** A generated token is
  valid forever until explicitly revoked. Real systems generally support
  expiring credentials; this doesn't yet.
- **Only two roles.** Nothing like Postgres's per-table/per-column GRANT
  system — it's "regular user" or "bypasses everything," not fine-grained
  privileges. Fine for now, a real limitation if Project Interstate needs
  e.g. "this identity can verify Goal completions but not read Person
  records."
- **`revoke_user` revokes every persistent record for that owner name**,
  not a specific token. If one owner somehow has multiple tokens (not
  currently possible through `POST /admin/users`, which always creates one),
  revoking by owner takes all of them. Worth revisiting if multi-token-per-
  owner ever becomes a real use case.
- **Admin actions aren't yet written to a dedicated audit trail** beyond the
  existing WAL text log — "who created/revoked which user, when" is
  reconstructable from the WAL but there's no queryable audit log the way a
  compliance-sensitive deployment (e.g. anything touching PIAL identities)
  would eventually want.
