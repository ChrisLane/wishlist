#!/bin/sh
set -eu

compose() {
  docker compose -f compose/e2e.yml -p wishlist-e2e "$@"
}

test_script="${1:-test:e2e}"
tmp_root=${TMPDIR:-/tmp}
mkdir -p "$tmp_root"
image_dir=$(mktemp -d "$tmp_root/wishlist-e2e-images.XXXXXX")

cleanup() {
  compose down --remove-orphans
  rm -rf "$image_dir"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

compose up --detach --wait
database_url=postgres://wishlist:e2e-only-password@127.0.0.1:55432/wishlist
export IMAGE_STORAGE_PATH="$image_dir"
if [ "$test_script" = "rust-tests" ]; then
  DATABASE_URL="$database_url" cargo test --all-targets
else
  DATABASE_URL="$database_url" \
    PLAYWRIGHT_PORT="${PLAYWRIGHT_PORT:-3100}" \
    GENERATE_DEMO_SCREENSHOTS="${GENERATE_DEMO_SCREENSHOTS:-}" \
    npm run "$test_script"
fi
