# Wishlist

Self-hosted, HTML-first wishlists with WebAuthn passkeys, optional item photos, and anonymous gift claims. The server uses Axum, Askama, SQLx, and PostgreSQL; no email service or client-side app framework is required.

## Run locally

Requires Rust 1.100+ and Docker Compose:

```sh
cp .env.example .env
# Replace the placeholder with a random URL-safe value (for example: openssl rand -hex 32)
docker compose up --build
```

Open <http://localhost:3000>. Create an account with a passkey, save the recovery codes shown once, then create and share wishlists from the account dashboard. Public visitors need no account; claims are quantity-checked transactionally and remembered in an HttpOnly browser cookie for inline management. Owners see their requested quantities only; owner queries and the authenticated owner rendering never read claim data.

Wishlist items can optionally include a JPG, PNG, or WebP photo up to 5 MB. Photos are visible to people who can access the list. Compose stores them in a persistent `wishlist_images` volume; for non-Compose runs, set `IMAGE_STORAGE_PATH` to a persistent writable directory.

The application runs versioned SQLx migrations automatically at startup. `GET /health/live` checks process availability and `GET /health/ready` checks database connectivity. For local development without Docker, set `DATABASE_URL`, `RP_ID=localhost`, and `RP_ORIGIN=http://localhost:3000`, then run `cargo run`.

## Screenshots

Wishlist is a self-hosted, passkey-based way to share gift ideas and let visitors privately claim gifts.

| Homepage | Wishlist editor |
| --- | --- |
| ![Wishlist homepage](docs/screenshots/homepage.png) | ![Wishlist editor](docs/screenshots/wishlist-editor.png) |

| Shared wishlist | Shared wishlist on mobile |
| --- | --- |
| ![Shared wishlist](docs/screenshots/shared-wishlist.png) | ![Shared wishlist on mobile](docs/screenshots/shared-wishlist-mobile.png) |

Regenerate these README images locally with `npm run screenshots:local`. This uses the disposable E2E database and overwrites `docs/screenshots/*.png`. GitHub Actions also has a **Generate demo screenshots** workflow (Actions → Generate demo screenshots → Run workflow); it uploads the images as a downloadable artifact without committing changes to the repository.

## Deployment

The Compose deployment stores PostgreSQL data and uploaded photos in the external Docker volumes `wishlist_postgres_data` and `wishlist_wishlist_images`. Because they are external, `docker compose down --volumes` will not remove them. This protects persistent app data from routine Compose cleanup; it is not a backup, so keep regular off-host backups. On a fresh host, create the volumes once before starting Compose:

```sh
docker volume create wishlist_postgres_data
docker volume create wishlist_wishlist_images
```

Keep `.env` private and use a long random URL-safe database password (`openssl rand -hex 32` is suitable). Compose intentionally refuses to start without `POSTGRES_PASSWORD`. Set `RP_ID` to the public DNS relying-party domain (for example `wishlist.example.org`) and `RP_ORIGIN` to the exact HTTPS origin (for example `https://wishlist.example.org`) before allowing account creation. Put the app behind a TLS-terminating reverse proxy; WebAuthn requires a secure origin outside localhost.

The application image is published to GitHub Container Registry (`ghcr.io/<owner>/<repo>`) on pushes to `main` and version tags (`v*`). A private GitHub repository produces a private package by default; grant the deployment host access to that package and authenticate with a read-only GitHub token.

### Back up and restore

Create a complete backup of the PostgreSQL database and uploaded item photos with:

```sh
./scripts/backup.sh
```

This writes a timestamped PostgreSQL archive and a matching `.images.tar.gz` photo archive under `backups/` (ignored by Git). Keep both files together. To choose a destination, pass the database archive path; the photo archive is created beside it:

```sh
./scripts/backup.sh /secure/off-host/path/wishlist.dump
```

Copy backups off-host, restrict access, and encrypt them at rest and in transit. A database backup contains private account and wishlist data; the script does not encrypt the archive or upload it anywhere. Schedule the script with your host's backup scheduler and monitor that new archives are being produced.

Restore an archive into this Compose project's database:

```sh
./scripts/restore.sh /secure/off-host/path/wishlist.dump
```

The script validates the archives before changing anything, asks you to type `RESTORE wishlist`, pauses the app if it is running, and restores the database in one transaction along with the photo files. **This replaces all current database data and photos**; take a fresh backup first if you may need the current state. Keep the app and database image versions compatible with the backup's schema migrations. Restoring a pre-photo database archive without a photo sidecar clears the photo directory.

Before relying on backups, perform a restore drill on a separate disposable host/instance, start the app, and verify sign-in, lists, and claims. Do not test restoration against a database containing data you need to keep. This is a full service/database recovery mechanism, not an individual wishlist export; user-facing wishlist exports are a separate planned feature.

Run the automated disposable-database round-trip and old-schema compatibility test with:

```sh
npm run test:backup:local
```

It creates representative account, passkey, recovery, session, wishlist, and claim data; backs it up; deletes and restores it; then simulates a backup from immediately before the latest SQL migration and verifies that the current app migrates that restored database forward. It uses a uniquely named Compose project and temporary PostgreSQL storage. CI runs this test on changes as well.

For future schema changes, prefer additive, backward-compatible migrations. Extend this test to represent the previous released schema before introducing changes that remove or reinterpret stored data. Take a backup before deploying a new app version and keep the matching previous image available. A backup can be restored and migrated forward by the new version; running an old app against a database already migrated by a newer version is not guaranteed to work. Restoring a backup also discards writes made after that backup, so it is recovery—not a zero-data-loss rollback mechanism.

## CI

GitHub Actions runs formatting, Clippy, tests, and a Docker build for pushes and pull requests. Container publishing is performed by a separate workflow on `main` and version tags, using the automatically provided `GITHUB_TOKEN`.

The database-backed route/security regression test requires PostgreSQL and a migrated test database:

```sh
DATABASE_URL=postgres://wishlist:wishlist-test@localhost:5432/wishlist cargo test --all-targets
```

CI provisions PostgreSQL and runs this test, covering claim quantity concurrency, owner privacy, cookie persistence/loss, same-origin release protection, and password-gated lists. Tests do not use a shared production database.

## Browser tests

Playwright covers the browser experience, including passkey registration and sign-in through Chromium's virtual authenticator, wishlist and item management, claim quantity validation/release, and password-protected sharing. Use a dedicated test database; the app applies migrations at startup.

```sh
npm install
npx playwright install chromium
npm run test:e2e:local
```

`test:e2e:local` starts a fresh, disposable PostgreSQL container (port 55432, in-memory data), starts the Rust server on port 3100, runs Playwright, and removes the database container on exit. It does not use or modify the normal development database. To run against an already-started app, set `PLAYWRIGHT_BASE_URL` and `DATABASE_URL` and run `npm run test:e2e`; the runner then skips starting its own server. The browser suite is Chromium-only because the virtual WebAuthn authenticator uses the Chromium DevTools protocol.

The screenshot test is excluded from normal test runs. `npm run screenshots:local` runs only that flow and saves desktop and mobile images under `docs/screenshots/`.

Run the Rust test suite against its own disposable database with `npm run test:rust:local`.

## Implemented behavior and security notes

- Accounts use discoverable WebAuthn passkeys for username-less sign-in, allow multiple credentials, provide single-use recovery codes, and support session revocation/account deletion.
- Wishlists support unlisted public or Argon2id-protected access. Password grants are server-side and expire after 24 hours.
- Items support descriptions, URL, minor-unit price/currency, quantities, unlimited availability, editing, deletion, and manual ordering.
- Claims use 256-bit random management secrets; only SHA-256 digests are stored. Limited-quantity claims lock the item row inside a database transaction.
- CSRF tokens protect authenticated form mutations. Session and access cookies are HttpOnly, Secure, and SameSite.
- Request paths are deliberately excluded from tracing because claim-management secrets are URL bearer credentials.
- A process-local throttle limits registration, login, recovery, password, and claim attempts. When deploying multiple app replicas or behind a reverse proxy, put a shared rate limiter at the trusted edge; this in-process limit is not distributed.
- Rate limiting and authentication flows have not had an independent security audit. Review the deployment proxy/TLS configuration and test recovery codes and passkeys on the actual target browsers before production.

## Schema invariants

- Claims do not expire automatically and claim secrets are stored only as hashes.
- Public wishlist identifiers are 32 random bytes generated by the application.
- Password-protected wishlists must have a password hash; public wishlists must not.
- Claim quantity checks must lock the relevant `wishlist_items` row in a transaction before reading aggregate claims and inserting.
- Owner-facing queries must not join or aggregate `claims`.
