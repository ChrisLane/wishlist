# Deployment

Wishlist runs with Docker Compose and PostgreSQL. For a local preview, see the
quick start in the [README](../README.md).

## Production setup

On a fresh host, create the persistent volumes and configure the environment:

```sh
docker volume create wishlist_postgres_data
docker volume create wishlist_wishlist_images
```

Keep `.env` private and set a long random `POSTGRES_PASSWORD`
(`openssl rand -hex 32` is suitable). Compose refuses to start without it.
Set `RP_ID` to the public DNS relying-party domain (for example,
`wishlist.example.org`) and `RP_ORIGIN` to the exact HTTPS origin
(`https://wishlist.example.org`). Put the app behind a TLS-terminating reverse
proxy; WebAuthn requires a secure origin outside localhost.

### First account and invites

The first visitor to register on an empty instance creates the first account,
so complete that step before exposing the app publicly. Every later account
needs a single-use invite link (valid for seven days) created from the Account
page. An abandoned registration is cleaned up after an hour and its invite is
returned.

### Reverse proxy

Compose publishes the app on `127.0.0.1` only (`BIND_ADDRESS`, default
`127.0.0.1`), so a TLS-terminating proxy on the same host is the only way in.
Set `BIND_ADDRESS=0.0.0.0` if the proxy runs elsewhere.

Rate limits are applied per client address. Behind a proxy every client
otherwise shares the proxy's address, so set `TRUST_PROXY=true` only when the
proxy appends the real client address to `X-Forwarded-For` (the right-most
entry is used). Never enable it when the app is reachable without the proxy,
because clients could then choose their own address. `RP_ORIGIN` must be an
`https://` origin unless it is `localhost`.

The Compose deployment stores PostgreSQL data and uploaded photos in external
volumes named `wishlist_postgres_data` and `wishlist_wishlist_images`. Routine
Compose cleanup will not remove them, but this is not a backup. Photos are
visible to anyone who can access the corresponding wishlist.

The application image is published to GitHub Container Registry
(`ghcr.io/<owner>/<repo>`) on pushes to `main` and version tags (`v*`), after the CI checks pass. Private
repositories produce private packages; grant the deployment host access with a
read-only GitHub token.

## Back up and restore

Create a database archive and matching photo archive:

```sh
./scripts/backup.sh
# Or choose the database archive path; the photo archive is created beside it.
./scripts/backup.sh /secure/off-host/path/wishlist.dump
```

Keep both files together. Copy backups off-host, restrict access, and encrypt
them at rest and in transit. The script does not encrypt or upload the
archives. Schedule backups and monitor that they are being produced.

Restore into this Compose project's database:

```sh
./scripts/restore.sh /secure/off-host/path/wishlist.dump
```

The script validates the archives, asks you to type `RESTORE wishlist`, pauses
the app if running, and restores the database and photos. **This replaces all
current database data and photos.** Take a fresh backup first if you may need
the current state. A database archive contains private account and wishlist
data; test restores on a separate disposable instance, never on data you need
to keep.

Keep app and database image versions compatible with the backup schema. A
restore can discard writes made since the backup; it is a recovery mechanism,
not a zero-data-loss rollback. Restoring a database archive without a photo
sidecar clears the photo directory. Individual wishlist export is not
currently available.

Run the automated disposable-database backup/restore and migration-compatibility
test with:

```sh
npm run test:backup:local
```
