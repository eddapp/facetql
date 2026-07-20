# EnochianDB — CLI Command Reference (v0.9)

Every command below is real and built into the `enochian` binary — run
`enochian --help` or `enochian <command> --help` any time to see this
from the tool itself.

## `enochian` (no subcommand)

Starts the server on port 8080. Identical to `enochian start`, kept as the
default so a plain `enochian` does the obvious thing.

## `enochian init`

Creates the data directory and exits. Not required before `start` (start
does the same setup itself) — useful for scripting an install.

```
enochian init
enochian --data-dir /custom/path init
```

## `enochian start [--port N]`

Runs the server.

```
enochian start
enochian start --port 9090
```

| Flag / env var | Default | What it does |
|---|---|---|
| `--port` / `ENOCHIAN_PORT` | 8080 | Port to listen on |
| `--data-dir` / `ENOCHIAN_DATA_DIR` | `~/.enochian` | Where data files live |

## `enochian backup <output_dir>`

Copies every data file to a directory — a plain file copy, meant for a
data directory that isn't actively being written to by a running server
at the same moment.

```
enochian backup ~/enochian-backups/2026-07-20
```

## `enochian restore <input_dir>`

Copies data files from a `backup` directory back into the configured data
directory. Refuses to run if the target already has data in it, so it
can't silently clobber something.

```
enochian restore ~/enochian-backups/2026-07-20
```

## `enochian import postgres`

Pulls rows from an existing Postgres table in, one row = one Enochian
node, through the same API any other client uses. Needs a *running*
`enochian start` to import into — it's a client of the API, not a
direct file-level import.

```
enochian import postgres \
  --pg-url postgres://user:pass@host/dbname \
  --table clients \
  --kind Client \
  --token <admin-or-user-token> \
  --id-column id \
  --server http://localhost:8080
```

| Flag / env var | Required? | Default | What it does |
|---|---|---|---|
| `--pg-url` | yes | — | Postgres connection string |
| `--table` | yes | — | Table to import |
| `--kind` | yes | — | Node `kind` assigned to every imported row |
| `--token` / `ENOCHIAN_TOKEN` | yes | — | Enochian token to authenticate the import as |
| `--id-column` | no | `id` | Column used to build a stable node address |
| `--server` | no | `http://localhost:8080` | Enochian server to import into |

## Global flag (works with every command)

| Flag / env var | Default | What it does |
|---|---|---|
| `--data-dir` / `ENOCHIAN_DATA_DIR` | `~/.enochian` | Where all data files live |

## Environment variables (not tied to a specific command)

| Variable | What it does |
|---|---|
| `ENOCHIAN_TOKENS` | Bootstrap identities, e.g. `token1:alice,token2:bob:admin` (the `:admin` suffix marks that identity as Admin) |
| `ENOCHIAN_DATA_DIR` | Same as `--data-dir` |
| `ENOCHIAN_PORT` | Same as `--port` |
| `ENOCHIAN_TOKEN` | Default `--token` for `import postgres` |

## What's NOT a CLI command (common asks that don't exist yet)

- No `enochian stop` — it's a foreground process; stop it the normal way (Ctrl+C, or however your process manager/systemd handles it)
- No `enochian users` — user management is via the HTTP API (`POST/GET/DELETE /admin/users`), not the CLI, since it needs a running server anyway
- No `enochian query` / interactive shell — there's no `psql`-style REPL yet; use the HTTP API or `enochian-console.html`
