# Laravel Rust Skeleton

A starting point for web applications built with [Laravel for Rust](https://laravel.com/rust/docs), with Inertia, React, TypeScript and Tailwind. Laravel for Rust is in beta, so updates before 1.0 can break things.

## Features

- **Authentication**: email and password login, registration, email verification, password reset, recent confirmation, and Google OAuth.
- **Account security**: TOTP two factor authentication with recovery codes, WebAuthn passkeys (including conditional UI), and session history encryption.
- **User settings**: profile editing with signed pending email confirmation, password management (including setting an initial password for Google only accounts), appearance preferences (light, dark, system), and account deletion.
- **Billing**: Stripe Embedded Checkout, subscription management, product syncing, and idempotent webhook handling.
- **Realtime**: Laravel Reverb private user channels and queued toast notifications.
- **Frontend**: Inertia v3, React, TypeScript, Tailwind CSS v4 (OKLCH theme tokens), `shadcn/ui` components, embedded translations, Bun tooling, and server side rendering (SSR).
- **Production ready**: multi stage `Dockerfile`, Coolify Compose stack, OpenTelemetry tracing, Amazon SES mail, S3 compatible storage, and GitHub Actions CI.

## Local development

### Standard setup

Requires Rust (`1.99+`), Bun (`1.4.5+`), the [Laravel CLI](https://laravel.com/rust/docs/installation), and PostgreSQL 18.

1. Copy `.env.example` to `.env` and update `APP_URL` and `DATABASE_URL` for your local environment:
   ```bash
   cp .env.example .env
   ```
2. Generate an application key, install frontend dependencies, run migrations, and start the dev server:
   ```bash
   laravel key:generate
   bun install --frozen-lockfile
   laravel migrate
   bun run dev
   ```
3. Run `laravel reverb:start` in a separate terminal if you want local WebSocket broadcasts.
4. Run tests and checks with `cargo test`, `cargo clippy --all-targets -- -D warnings`, `bun run types:check`, and `bun run check`.

### Isolated container workflow (optional)

If you prefer running everything inside isolated Docker containers with zero host runtimes, this repository includes `compose.dev.yaml`, `docker/dev/`, and `bin/dev`. That setup expects an external Docker reverse proxy and local CA network. It needs no secrets manager: configuration comes from `.env`, and the first `bin/dev up` generates a local `APP_KEY` in it. You can adapt `compose.dev.yaml` and `bin/dev` to your own local Docker proxy or ignore them and use the standard setup above.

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
- `MAIL_MAILER=ses`, `MAIL_FROM_ADDRESS`, and `AWS_DEFAULT_REGION` (plus `AWS_ACCESS_KEY_ID` and `AWS_SECRET_ACCESS_KEY` when not using an IAM role, and optionally `SES_CONFIGURATION_SET`). The framework has no SMTP mailer.
- `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET` and `GOOGLE_REDIRECT_URI` for Google login.
- `STRIPE_KEY`, `STRIPE_SECRET`, `STRIPE_WEBHOOK_SECRET`, `STRIPE_CURRENCY` and `STRIPE_CURRENCY_LOCALE` for billing.
- Reverb runs outside this stack. Point `REVERB_*` at the external server, or leave broadcasting unconfigured.
- For uploads, set `FILESYSTEM_DISK=s3` and the `AWS_*` variables. `AWS_ENDPOINT` and `AWS_URL` cover S3 compatible stores such as DigitalOcean Spaces. Without them, files live in the `app-storage` volume.

### Observability

Traces go out over OTLP when `OTEL_EXPORTER_OTLP_ENDPOINT` is set, and `OTEL_TRACES_SAMPLER` and `OTEL_TRACES_SAMPLER_ARG` control sampling. The framework exports URL paths as written, and `/reset-password/{token}` carries a secret in its path. Drop or mask `url.path` at the OpenTelemetry collector before the traces are stored.

### Proxies

`trust_proxies` in `src/app.rs` trusts the private ranges `10.0.0.0/8`, `172.16.0.0/12` and `192.168.0.0/16`. Check that the `coolify` network falls inside them, or client IPs and `https` URLs will be wrong. Any container on that network can then set a client IP, so keep untrusted containers off it.

## Roadmap

- **Admin panel**: role based access control, MFA gated `/admin` routes, transactional audit logs, user management, and read only billing and Stripe sync views built in Inertia and React.
- **Runtime application settings**: typed, cached settings editable from the admin panel.

## License

MIT
