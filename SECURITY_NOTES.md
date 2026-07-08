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
