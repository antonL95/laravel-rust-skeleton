# Laravel for Rust Application

This is a full-stack Laravel for Rust application with an Inertia + React + TypeScript + Tailwind frontend.

## Project Layout

- `src/app.rs` — Application configuration (`Application::configure()`), migrations, auth, routing, and middleware.
- `src/routes/` — Route definitions (`web.rs`, `api.rs`, `channels.rs`).
- `src/http/handlers/` — Request handlers organized by resource.
- `src/http/middleware/` — Application middleware (including `HandleInertiaRequests`).
- `src/models/` — Database models and factories.
- `src/config/` — Application configuration structs.
- `src/console/` — Console commands.
- `src/events/` & `src/listeners/` — Application events and listeners.
- `database/migrations/` — SQL migrations.
- `resources/js/pages/` — Inertia React page components.
- `tests/` — Feature and direct component tests (`#[laravel::test]`).

## Commands

Everything runs in Docker through `bin/dev`. Never run `cargo`, `bun`, `npm`, `node` or `laravel` on the Mac. Start the stack with `bin/dev up`.

| Task | Command |
|------|---------|
| Run tests | `bin/dev test` (filter by name, e.g. `bin/dev test posts`) |
| Run every check that CI runs | `bin/dev check` |
| Run app commands | `bin/dev laravel <command>` (e.g. `bin/dev laravel route:list`) |
| Lint Rust | `bin/dev tools cargo clippy --all-targets` |
| Format Rust | `bin/dev tools cargo fmt` |
| Typecheck frontend | `bin/dev bun run types:check` |
| Fix frontend lint and format | `bin/dev bun run check:fix` |
| Add a crate | `bin/dev cargo add <crate>` |
| Prune shared Rust build cache | `bin/dev cargo:sweep` |
| Add a JS package | `bin/dev bun add <package>` |
| Print the installed framework docs path | `bin/dev tools .agents/skills/writing-laravel-rust-apps/scripts/docs-path.sh` |

The docs live inside the container, so read them with `bin/dev tools cat <path>`. Where a skill names `cargo`, `bun`, `npm` or `laravel`, use the `bin/dev` form.

- The app is at https://laravel-rust-skeleton.test. A worktree is at `https://laravel-rust-skeleton-<folder>.test`.
- Rust changes rebuild and restart the app. Frontend changes hot reload.
- `bin`, `docker`, `compose.dev.yaml`, `.git`, `.github`, `.claude`, `.agents`, `AGENTS.md`, `CLAUDE.md` and `solo.yml` are read only inside containers. Edit them on the Mac.
- The framework has no SMTP mailer, so local email goes to the app log.

## Conventions

- Check the installed framework docs first. Never guess Laravel for Rust APIs from Laravel PHP or other Rust frameworks—use the `writing-laravel-rust-apps` skill to locate and read the exact Markdown docs for the installed `laravel-rust` version.
- Check sibling files before adding new code and match the application's existing patterns. Be disciplined about creating new folders—organize cleanly by domain, keep a model's factory and policy in the same file as the model, and group small sets of events or listeners together rather than splitting every type into its own file.
- Keep handlers lean and resource-oriented, using standard CRUD actions (`index`, `show`, `create`, `store`, `edit`, `update`, `destroy`). When an operation doesn't fit those verbs, create a focused sub-resource handler module rather than adding custom verb functions to an existing resource.
- Write expressive, direct, idiomatic Rust. Favor clear domain names, short cohesive functions, and shallow structure over layers of indirection (no speculative repositories or abstract wrappers). Write no comments. The exceptions are suppression directives naming a rule, and `///` on `#[command]` functions and their arguments, which the framework shows in `list` and `--help`.
- Keep tests straightforward and focused on app behavior. Write HTTP feature tests (`app.get`, `app.post`, etc.) with subsystem fakes (`queue::fake`, `mail::fake`, etc.), and test jobs, listeners, and scheduled logic directly in their own test files. Verify changes with real tests rather than throwaway scripts, and do not test framework behavior itself.

## Skills

Load the relevant skill under `.agents/skills/` when working on these areas:

- `writing-laravel-rust-apps` — Locating version-matched framework docs, application structure, resource handlers, action functions, and Rust style.
- `database-and-models` — Models, typed queries, relationships, forward-only migrations, schema builder, and factories.
- `validation-and-input` — Typed request bodies (`Valid<T>`), query structs (`Query<T>`), authorization hooks, and custom rules.
- `auth-and-authorization` — Session/request authentication, auth pages, `#[policy]` structs, and permission checks.
- `queues-and-workflows` — Queued jobs, durable workflows, events, listeners, and scheduled tasks.
- `testing-laravel-rust-apps` — Writing feature tests, database/factory/seeder setup, faking subsystems, and testing jobs and scheduled code directly.
- `inertia-frontend` — Building Inertia v3 + React + TypeScript pages, forms, shared props, and Vite Plus assets.
