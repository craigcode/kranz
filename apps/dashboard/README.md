# Kranz Mission Control dashboard

React frontend for the Kranz server (`docs/protocol.md`), runnable two ways:
in a browser against `kranz serve`, or as a self-contained Tauri desktop app
that embeds the server.

In both modes the frontend discovers the server via the
`window.__KRANZ_SERVER__` global (a base URL like `http://127.0.0.1:4560`).
The desktop shell injects it with an initialization script; in browser mode it
is unset and the UI falls back to same-origin requests.

## Browser mode

Build the frontend, then let the CLI serve it:

```sh
cd apps/dashboard
npm install
npm run build          # emits apps/dashboard/dist
npm run sync-embedded  # updates the CLI's committed release bundle

kranz serve --dashboard "$PWD/dist" --open  # explicitly serve this trusted build
```

For frontend iteration you can also run `npm run dev` (Vite on
`http://localhost:5173`) alongside `kranz serve --dev-origins`. Only the
explicit development launch admits Vite/Tauri dev origins; reads still require
the read-only or mutation token (from `--token-file`/`--read-token-file`,
`$KRANZ_TOKEN`/`$KRANZ_READ_TOKEN`, or the 0600 file `kranz serve` names at
startup — pass `--show-tokens` to print a value once). Release builds use
bundled assets.

## Desktop mode (Tauri)

The Tauri shell (`src-tauri/`) binds a free localhost port at startup, runs
the embedded kranz server on that very listener inside the app process (the
port is never released for rebind — no pick-then-release race), and opens a
1280x800 "Kranz Mission Control" window pointed at the frontend.

Repo root resolution order: `KRANZ_REPO` env var, then the first CLI argument,
then the current working directory.

```sh
cd apps/dashboard
npm install

# development (starts Vite via beforeDevCommand)
KRANZ_REPO=/path/to/repo npx tauri dev

# release bundle — the frontend MUST be built first so dist/ exists for
# bundling (beforeBuildCommand runs `npm run build` automatically)
npx tauri build
```

Notes:

- `src-tauri/` is a standalone cargo workspace (empty `[workspace]` table in
  its `Cargo.toml`) so the heavy Tauri dependency tree stays out of root
  workspace builds. It depends on `kranz-server` / `kranz-engine` by path.
  Its `Cargo.lock` is committed and compiled by a dedicated macOS CI job
  (`cargo check --locked`), and Dependabot covers it as a separate cargo
  directory.
- The desktop app exposes two IPC commands as a fallback to the injected
  global: `get_server_url()` and `get_repo_root()`.
- The CSP in `src-tauri/tauri.conf.json` allows `connect-src` to
  `http://127.0.0.1:*` and `ws://127.0.0.1:*` because the embedded server's
  port is chosen at runtime.
