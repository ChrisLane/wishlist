#!/bin/sh
set -eu

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
project_dir=$(CDPATH= cd -- "$script_dir/.." && pwd)
cd "$project_dir"

latest_migration=$(find migrations -maxdepth 1 -type f -name '*.sql' -print | sed 's#.*/##' | sort | tail -n 1 | cut -d_ -f1)
if [ "$latest_migration" != "0009" ]; then
  printf 'Update the backup compatibility fixture for the current latest migration (%s).\n' "$latest_migration" >&2
  exit 1
fi

export COMPOSE_FILE="$project_dir/compose/backup-test.yml"
export COMPOSE_PROJECT_NAME=wishlist-backup-test

compose() {
  docker compose "$@"
}

latest_migration_applied() {
  compose exec -T db psql -U wishlist -d wishlist -Atc \
    "SELECT count(*) FROM _sqlx_migrations WHERE version = 9 AND success AND to_regclass('public.registration_invites') IS NOT NULL AND to_regclass('public.wishlists') IS NOT NULL" 2>/dev/null | grep -qx 1
}

tmp_root=${TMPDIR:-/tmp/opencode}
mkdir -p "$tmp_root"
tmp_dir=$(mktemp -d "$tmp_root/wishlist-backup-test.XXXXXX")
cleanup() {
  compose down --remove-orphans
  rm -rf "$tmp_dir"
}
trap cleanup EXIT INT TERM

compose up --build --detach --wait

attempt=0
until latest_migration_applied; do
  attempt=$((attempt + 1))
  if [ "$attempt" -ge 60 ]; then
    printf 'Timed out waiting for application migrations.\n' >&2
    exit 1
  fi
  sleep 1
done

compose exec -T db psql -v ON_ERROR_STOP=1 -U wishlist -d wishlist < tests/backup/seed.sql
photo_key=00000000-0000-4000-8000-000000000099.png
compose run --rm --no-deps -T --entrypoint sh app -c \
  "printf '%s' 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC' | base64 -d > /data/wishlist-images/$photo_key"
compose exec -T db psql -v ON_ERROR_STOP=1 -U wishlist -d wishlist -c \
  "UPDATE wishlist_items SET image_key = '$photo_key' WHERE id = '00000000-0000-4000-8000-000000000008'"
./scripts/backup.sh "$tmp_dir/current.dump"

# Confirm restoring a current backup recovers all representative app data.
compose exec -T db psql -v ON_ERROR_STOP=1 -U wishlist -d wishlist \
  -c "DELETE FROM users WHERE id = '00000000-0000-4000-8000-000000000001'"
compose run --rm --no-deps -T --entrypoint sh app -c \
  "rm -f /data/wishlist-images/$photo_key"
printf 'RESTORE wishlist\n' | ./scripts/restore.sh "$tmp_dir/current.dump"
compose exec -T db psql -v ON_ERROR_STOP=1 -U wishlist -d wishlist < tests/backup/verify.sql
compose run --rm --no-deps -T --entrypoint sh app -c \
  "test -s /data/wishlist-images/$photo_key"

# Simulate a backup made before gift preferences. Restoring it must let the
# current binary apply migration 0009 and retain the pre-existing data.
compose exec -T db psql -v ON_ERROR_STOP=1 -U wishlist -d wishlist -c \
  "ALTER TABLE wishlists DROP CONSTRAINT IF EXISTS wishlists_likes_length; ALTER TABLE wishlists DROP CONSTRAINT IF EXISTS wishlists_dislikes_length; ALTER TABLE wishlists DROP COLUMN IF EXISTS likes; ALTER TABLE wishlists DROP COLUMN IF EXISTS dislikes; DELETE FROM _sqlx_migrations WHERE version = 9"
./scripts/backup.sh "$tmp_dir/pre-0009.dump"
printf 'RESTORE wishlist\n' | ./scripts/restore.sh "$tmp_dir/pre-0009.dump"

attempt=0
until latest_migration_applied; do
  attempt=$((attempt + 1))
  if [ "$attempt" -ge 60 ]; then
    printf 'Timed out waiting for migration 0009 after restoring the pre-preferences backup.\n' >&2
    exit 1
  fi
  sleep 1
done

compose exec -T db psql -v ON_ERROR_STOP=1 -U wishlist -d wishlist < tests/backup/verify-pre-0004.sql
printf 'Backup/restore round-trip and pre-migration restore test passed.\n'
