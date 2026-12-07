# Agent guide

This repository is a server-rendered Rust/Axum wishlist application with Askama HTML templates, PostgreSQL/SQLx migrations, small progressive-enhancement scripts, and Playwright browser tests.

## Safety and environment

- Never point tests at a user's normal development, staging, or production database.
- The recommended complete local test command is `npm run test:e2e:local`. It provisions a dedicated PostgreSQL container with in-memory storage, runs the app against it, and removes the container afterward.
- The default app/test ports are 3000 for Compose and 3100 for the Playwright-managed server. The isolated E2E database listens on 55432.
- Local Compose may already be using port 3000 or 5432; the E2E workflow is intentionally independent of that stack.
- Do not run `docker compose down -v` or remove unrelated containers/volumes. The E2E script only tears down its uniquely named `wishlist-e2e` project and does not remove named volumes.
- Browser tests create accounts, wishlists, and claims. Their database must be disposable.

## Bootstrap

Required tools: Rust toolchain (edition 2024; stable toolchain with Rust 1.100+), Cargo, Node.js/npm, Docker with Compose, and Chromium dependencies.

```sh
npm ci
npx playwright install --with-deps chromium
```

The Playwright suite uses a Chromium virtual WebAuthn authenticator, so run it in Chromium. The app also supports Firefox and Chrome for manual checks, but no Firefox Playwright project is configured.

## Build and run

### Rust build

```sh
cargo build
cargo build --release
```

The container build is:

```sh
docker build -t wishlist:local .
```

### Full local app stack

Copy `.env.example` to `.env`, set a private random `POSTGRES_PASSWORD`, then run:

```sh
docker compose up --build
```

Open `http://localhost:3000`. The application runs SQLx migrations on startup. Stop the stack with `docker compose down` (without `-v` to preserve the normal development database).

### App without Compose

Set `DATABASE_URL` to a PostgreSQL database dedicated to local development, `RP_ID=localhost`, and `RP_ORIGIN=http://localhost:3000`, then run `cargo run`. Do not use this database for browser tests.

## Test and quality commands

Run the complete, automated browser suite on an isolated database:

```sh
npm run test:e2e:local
```

This command starts PostgreSQL with fresh in-memory storage, waits for readiness, starts `cargo run` via Playwright, runs the browser tests, and tears down only the E2E database container. Set `PLAYWRIGHT_PORT` to change the app port. It requires port 55432 for PostgreSQL unless `compose/e2e.yml` is deliberately changed.

Generate or refresh the README demo images:

```sh
npm run screenshots:local
```

This uses the same disposable database/server infrastructure and overwrites `docs/screenshots/*.png`. The GitHub Actions workflow `.github/workflows/demo-screenshots.yml` can also be run manually; it uploads generated screenshots as an artifact and does not commit them.

Run the Rust checks:

```sh
npm run lint:templates
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
npm run test:rust:local
```

Whenever a SQL migration changes, update the pre-migration compatibility scenario in `scripts/test-backup-restore-local.sh` and the assertions in `tests/backup/verify-latest-migration.sql` to cover the new latest migration, then run:

```sh
npm run test:backup:local
```

Do not commit or push a migration change until this backup/restore test passes. CI runs this check as well, but CI is not a substitute for the local pre-push verification.

`test:rust:local` provisions the same fresh E2E-only database and runs all Rust tests; it never uses the normal development database. Database-backed Rust tests fail (rather than skip) when `DATABASE_URL` is unset, and Playwright refuses a `DATABASE_URL` that is not clearly disposable. For an already-provisioned, dedicated database, the direct command is:

```sh
DATABASE_URL=postgres://wishlist:wishlist-test@localhost:5432/wishlist cargo test --all-targets
```

For an agent-run local validation, prefer `npm run test:e2e:local`; it provisions its own database and does not need a manually supplied `DATABASE_URL`. To run Playwright against an already running app, set both `PLAYWRIGHT_BASE_URL` and `DATABASE_URL` before `npm run test:e2e`. If `PLAYWRIGHT_BASE_URL` is set, Playwright does not start the Rust server.

CI uses PostgreSQL as a service, then runs formatting, Clippy, Rust tests, the Docker image build, and the Playwright Chromium suite. The E2E job's `DATABASE_URL` is a CI-only database.

## Project map

- `src/routes.rs`: HTTP routes, state, authentication, wishlist and claim behavior.
- `src/main.rs`: configuration, migrations, security headers, and server startup.
- `src/config.rs`: environment-based application configuration.
- `templates/`: Askama-rendered pages.
- `static/js/`: passkey ceremonies and progressive UI enhancements.
- `static/css/`: application styles.
- `migrations/`: ordered SQLx migrations.
- `tests/e2e/`: browser-level product tests.
- `docs/screenshots/`: README demo images produced by `npm run screenshots:local`.
- `compose/` and `scripts/test-e2e-local.sh`: disposable local test infrastructure.

## Design fidelity and visual verification

- When a supplied design reference exists, treat its HTML/CSS and screenshots as the specification, not inspiration. Inspect the reference and the existing templates/styles before editing; preserve its layout, spacing, typography, colors, and responsive behavior rather than redesigning it.
- `docs/reference/ui-design.html` stores its design pages in a compressed `__bundler/manifest`; the browser unpacks them at runtime. Inspect the unpacked page/template data (or the rendered page) to find reference SVGs; the top-level HTML alone does not contain them. When implementing a design from this document, copy SVG markup directly from its unpacked design data. Do not redraw, approximate, or substitute its SVGs with newly created or externally sourced assets.
- For design implementation work, also follow `.agents/skills/design-fidelity/SKILL.md`.
- Keep design references separate from generated product/demo screenshots. Store references under `designs/<screen>/` with the source files and screenshots, and record viewport dimensions for each screenshot. Do not overwrite or alter reference images.
- Reuse the existing CSS tokens and components when that does not reduce fidelity. If a reference is ambiguous or conflicts with the app's existing patterns, ask before inventing a visual decision.
- For user-visible UI changes, inspect the rendered page in Chromium at the reference viewport. Compare the implementation against the reference and fix the largest layout, spacing, typography, color, and overflow differences before considering the work done. Do not claim visual verification unless the rendered page was actually inspected.
- **Visual completion gate:** Never report a UI fix complete based only on code review, passing assertions, or refreshed snapshots. Capture and open the screenshot for the exact changed state (including error/empty/success states when relevant), inspect its layout and text placement, and compare it with the supplied reference. Add a state-specific screenshot assertion and geometry/content checks where practical. If the screenshot has not been opened and visually checked, the work is not complete.
- Use Playwright visual assertions for stable, intentionally maintained baselines. Update a baseline only when the visual change is intentional and reviewed; do not use generated `docs/screenshots/` demo images as design references or visual baselines.
- Keep screenshot tests deterministic: use fixed viewport sizes, stable test data, and disable animations where appropriate. Cover responsive layouts when a reference exists. Report when no reference image is available and visual comparison therefore could not be performed.

## Product/security invariants

- Passkeys are username-less for normal sign-in. One-time recovery codes are shown only at issuance/regeneration; the recovery account name also appears on the signed-in Account page (per the design).
- Gift claims are anonymous to wishlist owners; do not add claim counts, availability badges, or identities to owner-facing data or templates, and do not let any owner-editable value act as an oracle for claim state. The Rust privacy test snapshots every owner-facing page before and after a claim; add new owner pages to its list. `npm run lint:templates` rejects claim-state variables in owner templates.
- Rate limits are per client (and per subject); never key a throttle on a value an anonymous caller can spend for everyone else, and never trust `X-Forwarded-For` unless `TRUST_PROXY` is set.
- Claims are stored using hashed management secrets, checked transactionally against limited item quantities, and managed through a private browser cookie.
- Keep CSRF protections on authenticated mutations and same-origin checks on claim release.
- Avoid tracing request paths because claim-management tokens are part of URLs.
- Wishlists may be unlisted/public or password protected. Password grants expire server-side.
- Destructive actions require an explicit confirmation flow.

## Change workflow for agents

For application behavior changes, also follow `.agents/skills/behavior-testing/SKILL.md`.

1. Read nearby route, template, and test code before making changes.
2. Keep behavior in server-rendered forms where possible; preserve accessible labels, semantic headings, keyboard interactions, and progressive enhancement.
3. Add or update a Playwright test for user-visible behavior and Rust tests for lower-level invariants.
   - Tests must exercise the behavior changed, not merely pass an existing broad regression suite. For access-control changes, assert both allowed and denied paths, including replay/expiry where applicable.
   - Before reporting a feature as tested, confirm the new or updated test actually runs in the invoked test command; report any untested scenarios explicitly.
4. Run `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, and `npm run test:e2e:local` for changes that affect app behavior. Run `npm run test:rust:local` when adding/changing Rust database invariants.
5. Before committing or pushing, review the final diff and test output, confirm all checks required by the changed files passed—including `npm run test:backup:local` for migration changes—and verify the relevant behavior-specific test actually ran. Report which checks completed and any coverage gaps. If a required tool or environment is unavailable, state that explicitly rather than implying the check passed.
