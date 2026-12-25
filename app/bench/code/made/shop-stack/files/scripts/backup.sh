#!/bin/bash
# Usage: scripts/backup.sh <folder>
DIR=$1
FILE=$DIR/shop-$(date +%Y-%m-%d).sql.gz
docker compose exec -T db pg_dump -U shop shop | gzip > $FILE
ls -t $DIR/*.gz | tail -n +7 | xargs rm
echo "Backup written to $FILE"
