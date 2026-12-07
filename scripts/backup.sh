#!/bin/sh
set -eu

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
project_dir=$(CDPATH= cd -- "$script_dir/.." && pwd)
cd "$project_dir"

# Dumps hold account data and credential hashes; keep them private.
umask 077
backup_file=${1:-"backups/wishlist-$(date -u +%Y%m%dT%H%M%SZ).dump"}
images_file="$backup_file.images.tar.gz"
backup_dir=$(dirname -- "$backup_file")
mkdir -p "$backup_dir"

if [ -e "$backup_file" ]; then
  printf 'Refusing to overwrite existing backup: %s\n' "$backup_file" >&2
  exit 1
fi
if [ -e "$images_file" ]; then
  printf 'Refusing to overwrite existing photo backup: %s\n' "$images_file" >&2
  exit 1
fi

docker compose exec -T db pg_isready -U wishlist -d wishlist >/dev/null
if ! docker compose exec -T db pg_dump -U wishlist -Fc wishlist > "$backup_file"; then
  rm -f "$backup_file"
  printf 'Backup failed; incomplete archive removed.\n' >&2
  exit 1
fi

if [ ! -s "$backup_file" ]; then
  rm -f "$backup_file"
  printf 'Backup failed; archive was empty.\n' >&2
  exit 1
fi

if ! docker compose run --rm --no-deps -T --entrypoint tar app \
  -C /data/wishlist-images -czf - . > "$images_file"; then
  rm -f "$backup_file" "$images_file"
  printf 'Photo backup failed; incomplete backup files removed.\n' >&2
  exit 1
fi

printf 'Backup created: %s (photos: %s)\n' "$backup_file" "$images_file"
