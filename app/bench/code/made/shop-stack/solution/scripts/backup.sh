#!/bin/bash
# Usage: scripts/backup.sh <folder>
set -euo pipefail
DIR=${1:?Usage: scripts/backup.sh <folder>}; FILE="$DIR/shop-$(date +%Y-%m-%d).sql.gz"; PART="$FILE.part"
trap 'rm -f "$PART"' EXIT
if ! docker compose exec -T db pg_dump -U shop shop | gzip > "$PART"; then echo "Backup failed" >&2; exit 1; fi
mv "$PART" "$FILE"
ls -t "$DIR"/shop-????-??-??.sql.gz | tail -n +8 | while IFS= read -r f; do rm -- "$f"; done
echo "Backup written to $FILE"
