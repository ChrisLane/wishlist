#!/bin/sh
set -eu

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
project_dir=$(CDPATH= cd -- "$script_dir/.." && pwd)
cd "$project_dir"

latest_migration=$(find migrations -maxdepth 1 -type f -name '*.sql' -print | sed 's#.*/##' | sort | tail -n 1 | cut -d_ -f1)
if [ "$latest_migration" != "0007" ]; then
  printf 'Update the backup compatibility fixture for the current latest migration (%s).\n' "$latest_migration" >&2
  exit 1
fi

export COMPOSE_FILE="$project_dir/compose/backup-test.yml"
export COMPOSE_PROJECT_NAME=wishlist-backup-test

compose() {
  docker compose "$@"
}

image_migration_applied() {
  compose exec -T db psql -U wishlist -d wishlist -Atc \
    "SELECT count(*) FROM _sqlx_migrations WHERE version = 7 AND success" 2>/dev/null | grep -qx 1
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
until image_migration_applied; do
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

# Simulate a backup made just before item-photo support. Restoring it must let
# the current binary apply migration 0007 and retain the pre-existing data.
compose exec -T db psql -v ON_ERROR_STOP=1 -U wishlist -d wishlist -c \
  "ALTER TABLE wishlist_items DROP CONSTRAINT wishlist_items_image_key_format; ALTER TABLE wishlist_items DROP COLUMN image_key; DELETE FROM _sqlx_migrations WHERE version = 7"
./scripts/backup.sh "$tmp_dir/pre-0007.dump"
printf 'RESTORE wishlist\n' | ./scripts/restore.sh "$tmp_dir/pre-0007.dump"

attempt=0
until image_migration_applied; do
  attempt=$((attempt + 1))
  if [ "$attempt" -ge 60 ]; then
    printf 'Timed out waiting for migration 0007 after restoring the pre-photo backup.\n' >&2
    exit 1
  fi
  sleep 1
done

compose exec -T db psql -v ON_ERROR_STOP=1 -U wishlist -d wishlist < tests/backup/verify-pre-0004.sql
printf 'Backup/restore round-trip and pre-migration restore test passed.\n'
