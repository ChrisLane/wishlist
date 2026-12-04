# Development and testing

## Requirements

Install Rust (edition 2024, stable 1.100+), Node.js/npm, Docker with Compose,
and Chromium dependencies:

```sh
npm ci
npx playwright install --with-deps chromium
```

For app development, copy `.env.example` to `.env` and run `docker compose up
--build`. The app listens on port 3000 and runs SQLx migrations at startup.
Without Compose, set `DATABASE_URL`, `RP_ID=localhost`, and
`RP_ORIGIN=http://localhost:3000`, then run `cargo run` against a dedicated
development database.

## Checks

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
npm run test:rust:local
npm run test:e2e:local
```

The `:local` test scripts provision an isolated disposable PostgreSQL database.
Never point tests at a normal development, staging, or production database.
The Playwright suite uses Chromium's virtual WebAuthn authenticator.

For visual baselines, use `npm run test:visual:local`; update them only for
intentional, reviewed changes with `npm run test:visual:update:local`.
Regenerate the README demo screenshots with `npm run screenshots:local`.

CI runs formatting, Clippy, Rust tests, a Docker build, and the browser suite.
For schema changes, update the pre-migration compatibility scenario in
`scripts/test-backup-restore-local.sh` and run `npm run test:backup:local`.

## Project map

- `src/routes.rs`: HTTP routes, authentication, wishlists, and claims
- `templates/`: Askama-rendered pages
- `static/`: styles, fonts, and progressive-enhancement scripts
- `migrations/`: ordered SQLx migrations
- `tests/e2e/`: Playwright browser tests
