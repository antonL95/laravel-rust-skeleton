# Laravel Rust Skeleton

A starting point for web applications built with [Laravel for Rust](https://laravel.com/rust/docs), with Inertia, React, TypeScript and Tailwind. Laravel for Rust is in beta, so updates before 1.0 can break things.

## Local development

Everything runs in Docker. No Rust, Bun or Node runs on the Mac.

### One time setup

1. Set up `antonL95/devstack` next to this checkout, run `bin/devstack trust` in it once, and install the Bitwarden Secrets Manager CLI `bws`.
2. Store the Bitwarden access token in the Keychain item `bws-dev`.
3. Create `.dev.local` with the line `BWS_PROJECT_ID=<project id>`.
4. Add the secret `LARAVEL_RUST_SKELETON_APP_KEY` to that Bitwarden project. Its value is `base64:` followed by the output of `openssl rand -base64 32`.
5. Copy `.env.example` to `.env`. It holds no real secrets.
6. Run:
   ```bash
   bin/dev bun install --frozen-lockfile
   bin/dev up
   bin/dev laravel migrate
   ```
7. Open https://laravel-rust-skeleton.test.

### Daily commands

| Command | What it does |
|---------|--------------|
| `bin/dev up` | Starts the app, Vite, Reverb and Postgres |
| `bin/dev up --workers` | Also starts the queue worker, which queued emails and live toasts need |
| `bin/dev down` | Stops the stack and keeps its data |
| `bin/dev laravel ...` | Runs a Laravel command |
| `bin/dev test` | Runs the tests in a separate database |
| `bin/dev check` | Runs every check that CI runs |
| `bin/dev cargo ...`, `bin/dev bun ...` | Runs Cargo or Bun |

Run `bin/dev help` for the rest, including worktrees. Each git worktree gets its own stack.

Always use `bin/dev compose` instead of `docker compose`, because a plain `docker compose up` starts the app without its secrets.

## Passkeys

Passkeys keep their sign in and registration state in the session, so `SESSION_DRIVER` must be `database` or `redis`. The default, `cookie`, is refused and the app stops at boot. The relying party ID and origin come from `APP_URL` alone, so `APP_URL` must hold the real public hostname (not an IP address) before anyone registers a passkey. Changing the hostname later invalidates every registered passkey.

## License

MIT
