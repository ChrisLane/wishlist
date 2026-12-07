#!/bin/sh
set -eu

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
project_dir=$(CDPATH= cd -- "$script_dir/.." && pwd)
cd "$project_dir"

if [ "$#" -ne 1 ] || [ ! -f "$1" ]; then
  printf 'Usage: %s BACKUP_FILE\n' "$0" >&2
  exit 2
fi
backup_file=$1
images_file="$backup_file.images.tar.gz"

printf 'This will replace ALL wishlist data in the current Compose database.\n'
printf 'The current database is not backed up automatically.\n'
printf 'Type RESTORE wishlist to continue: '
IFS= read -r confirmation
if [ "$confirmation" != "RESTORE wishlist" ]; then
  printf 'Restore cancelled.\n' >&2
  exit 1
fi

docker compose exec -T db pg_isready -U wishlist -d wishlist >/dev/null
# Read and validate the archive before stopping the application or changing data.
docker compose exec -T db pg_restore --list < "$backup_file" >/dev/null
if [ -f "$images_file" ]; then
  # Reject unexpected archive paths before extracting into the persistent image directory.
  if ! tar -tvzf "$images_file" | while IFS= read -r entry; do
    entry_type=${entry%"${entry#?}"}
    entry_name=${entry##* }
    case "$entry_type:$entry_name" in
      d:./|-:./????????-????-????-????-????????????.jpg|-:./????????-????-????-????-????????????.png|-:./????????-????-????-????-????????????.webp) ;;
      *) exit 1 ;;
    esac
  done; then
    printf 'Photo archive contains an unexpected path.\n' >&2
    exit 1
  fi
fi

app_was_running=false
if [ -n "$(docker compose ps --status running --services app)" ]; then
  app_was_running=true
  docker compose stop app
fi

restart_app() {
  if [ "$app_was_running" = true ]; then
    docker compose start app
  fi
}
trap restart_app EXIT

docker compose exec -T db pg_restore \
  --single-transaction \
  --exit-on-error \
  --clean \
  --if-exists \
  --no-owner \
  --no-privileges \
  -U wishlist \
  -d wishlist < "$backup_file"

# A missing sidecar means this is a pre-photo backup; restore an empty photo
# directory so files from the replaced database cannot remain accessible.
if [ -f "$images_file" ]; then
  docker compose run --rm --no-deps -T --entrypoint sh app -c \
    'set -e; dir=/data/wishlist-images
     rm -rf "$dir/.restore"; mkdir "$dir/.restore"
     tar -xzf - -C "$dir/.restore"
     find "$dir" -maxdepth 1 -type f -delete
     find "$dir/.restore" -type f -exec mv {} "$dir"/ \;
     rm -rf "$dir/.restore"' < "$images_file"
else
  docker compose run --rm --no-deps -T --entrypoint sh app -c \
    'find /data/wishlist-images -type f -delete'
fi

printf 'Restore completed from: %s\n' "$backup_file"
