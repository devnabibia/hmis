#!/usr/bin/env bash
# Encrypted database backup. Settings come from backup.env (see README).
set -euo pipefail
umask 077
cd "$(dirname "$0")"
source ./backup.env
: "${BACKUP_RECIPIENT:?set BACKUP_RECIPIENT in backup.env}"
mkdir -p backups
out="backups/hmis-$(date +%F-%H%M%S).dump.age"
docker compose exec -T db pg_dump -U hmis -Fc hmis | age -r "$BACKUP_RECIPIENT" > "$out.part"
mv "$out.part" "$out"
if [ -n "${BACKUP_COPY_TO:-}" ]; then rsync -a "$out" "$BACKUP_COPY_TO"; else echo "WARNING: no off-machine copy"; fi
echo "$out"
