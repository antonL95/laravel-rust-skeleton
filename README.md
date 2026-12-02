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

## Production

Production runs on Coolify behind Traefik, from `docker-compose.yaml` and the multi stage `Dockerfile`. The stack has four services: `migrate` (runs `migrate --force` once per deploy), `app`, `ssr` (shares the network of `app`, so the app reaches it at `127.0.0.1:13714`) and `worker`. There is no scheduler service until the app has a scheduled task. The `ssr` entrypoint exits when `app` stops answering `/up`, so Docker restarts it into the new network of `app`.

Never run `docker compose -f docker-compose.yaml up` in a local checkout. Both compose files have a service named `app`, so it would replace the dev container.

### Setup

1. Create a Coolify resource from the Docker Compose file and set `APP_DOMAIN` to the public hostname.
2. Rename the Traefik routers, middlewares and services (`laravel-rust-skeleton`) and the two image names (`laravel-rust-skeleton-app`, `laravel-rust-skeleton-ssr`) for each project, or two apps on one Traefik will collide.
3. Set `VITE_APP_NAME` and the `VITE_REVERB_*` variables as build arguments, because Vite bakes them into the bundle.
4. In Coolify, turn off "Available at Buildtime" for every variable except the `VITE_*` ones, and turn off the setting that injects build arguments into the Dockerfile. The compose file already passes what the build needs, and anything else could end up in image history. After the first deploy, check `docker history --no-trunc` for secrets.

### Environment

- `APP_ENV=production`, `APP_DEBUG=false`, `APP_KEY`, `APP_URL=https://<APP_DOMAIN>` and `DATABASE_URL`. `APP_URL` also drives passkeys, so it must match the real hostname.
- `SESSION_DRIVER=database` (or `redis`), which passkeys require, and `CACHE_STORE=database` so every instance shares one cache.
- `MAIL_MAILER=resend`, `RESEND_API_KEY` and `MAIL_FROM_ADDRESS`. The framework has no SMTP mailer.
- `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET` and `GOOGLE_REDIRECT_URI` for Google login.
- `STRIPE_KEY`, `STRIPE_SECRET`, `STRIPE_WEBHOOK_SECRET`, `STRIPE_CURRENCY` and `STRIPE_CURRENCY_LOCALE` for billing.
- Reverb runs outside this stack. Point `REVERB_*` at the external server, or leave broadcasting unconfigured.
- For uploads, set `FILESYSTEM_DISK=s3` and the `AWS_*` variables. `AWS_ENDPOINT` and `AWS_URL` cover S3 compatible stores such as DigitalOcean Spaces. Without them, files live in the `app-storage` volume.

### Observability

Traces go out over OTLP when `OTEL_EXPORTER_OTLP_ENDPOINT` is set, and `OTEL_TRACES_SAMPLER` and `OTEL_TRACES_SAMPLER_ARG` control sampling. The framework exports URL paths as written, and `/reset-password/{token}` carries a secret in its path. Drop or mask `url.path` at the OpenTelemetry collector before the traces are stored.

### Proxies

`trust_proxies` in `src/app.rs` trusts the private ranges `10.0.0.0/8`, `172.16.0.0/12` and `192.168.0.0/16`. Check that the `coolify` network falls inside them, or client IPs and `https` URLs will be wrong. Any container on that network can then set a client IP, so keep untrusted containers off it.

## License

MIT
