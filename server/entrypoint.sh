#!/bin/sh
set -eu

: "${DATABASE_URL:?DATABASE_URL is required}"

echo "Waiting for PostgreSQL..."
until psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -c 'SELECT 1' >/dev/null 2>&1; do
  sleep 2
done

BOOTSTRAPPED="$(psql "$DATABASE_URL" -Atqc "SELECT to_regclass('public._hmis_schema_bootstrap') IS NOT NULL")"
if [ "$BOOTSTRAPPED" != "t" ]; then
  echo "Applying HMIS database initialization scripts..."
  for file in /app/db/*.sql; do
    echo "Applying $(basename "$file")"
    psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -f "$file"
  done
  psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -c "CREATE TABLE IF NOT EXISTS public._hmis_schema_bootstrap (completed_at timestamptz NOT NULL DEFAULT now())"
fi

gosu nobody /usr/local/bin/hmis-server &
exec /usr/bin/caddy run --config /etc/caddy/Caddyfile --adapter caddyfile
