# HMIS core
Rust API server (`server/`) · React + TypeScript frontend (`web/`) · PostgreSQL

1. Create `.env` with `DB_PASSWORD=` and a long random value.
2. `docker compose up --build`
3. Create the first admin (use your own password, 10+ characters):
   `docker compose exec db psql -U hmis hmis -c "INSERT INTO users(username,pass_hash,role) VALUES('admin',crypt('CHANGE-ME',gen_salt('bf',12)),'admin')"`
4. Open https://localhost and sign in (see HTTPS below).

Roles: admin, reception, clinician, lab, pharmacist, cashier.

Amounts are in cents. Admins set prices, the consultation fee, beds and insurers on screen.

Not for real patient data yet: it needs HTTPS, backups and tests.
Existing database? Run once: `docker compose exec -T db psql -U hmis hmis < db/modules.sql`, then the same with `db/users.sql` `db/wards.sql`, `db/yclaims.sql` and `db/zpatients.sql` and `db/zz_final.sql` and `db/zzz_mfa.sql`.

Bed charges are added at discharge. Sample beds and prices are in db/wards.sql.

Not included: insurer integration (claims are only recorded, see below).

## Two-step sign-in
Each user can turn it on: "Set up two-step", add the key to an authenticator app, then "Confirm two-step". It is required for admins and clinicians: until it is on, they can only set it up or change their password. Change this with `MFA_REQUIRED_ROLES` in `.env` (comma separated, empty turns it off). The smoke and access tests sign in with passwords only, so run them with `MFA_REQUIRED_ROLES=` on the test server. Admins can reset it for a lost phone. If the only admin loses theirs, run on the server:
`docker compose exec db psql -U hmis hmis -c "UPDATE users SET totp_enabled=false,totp_secret=NULL,totp_step=0 WHERE username='admin'"`

## Frontend
The browser application is built with React, TypeScript and Vite. The Rust API remains in `server/`; the frontend calls it through same-origin `/api/*` routes. For local development, run the API on port 8080 and the frontend with `cd web && npm install && npm run dev`. The Caddy frontend container proxies `/api/*` to `API_UPSTREAM` (defaults to `api:8080` for Docker Compose) and serves the Vite build.

## Upgrading from the Go version
No database change beyond `db/zzz_mfa.sql`. Run `docker compose up -d --build --remove-orphans` so the old `rx` container is removed.

## Claims
Claims are recorded here only; nothing is sent to SHA or any insurer. Submit them through the insurer's own channel, then record the status.
SHA claims need an ICD-11 code (format is not checked). Live SHA exchange needs a DHA-certified system: https://afyalink.dha.go.ke/hmis-sha-integration-guide

## HTTPS
Set in `.env`:
- Cloud, with a domain pointing at the server and ports 80 and 443 open: `SITE_ADDRESS=hmis.example.org`
- Facility network: `SITE_ADDRESS=hmis.lan` and `TLS_DIRECTIVE=tls internal`. Then run `docker compose cp web:/data/caddy/pki/authorities/local/root.crt .` and install root.crt on each staff computer.

## Backups
1. On a separate, safe computer run `age-keygen -o key.txt`. Keep key.txt off the server: without it the backups cannot be read.
2. On the server install `age` and `rsync`, then create `backup.env`:
   `BACKUP_RECIPIENT=age1...`
   `BACKUP_COPY_TO=user@other-machine:/backups/` (needs an SSH key)
3. Schedule with `crontab -e`: `0 */6 * * * /path/to/hmis/backup.sh >> /var/log/hmis-backup.log 2>&1`

Restore: `age -d -i key.txt FILE.age | docker compose exec -T db pg_restore -U hmis -d hmis --clean --if-exists`

## Smoke test
On a test database only (it creates records): `ADMIN_PASSWORD=... ./smoke.sh` (with `tls internal`, set `CURL_CA_BUNDLE=root.crt`)

## Access test
On a test database only: `ADMIN_PASSWORD=... ./access.sh` checks role refusals, lockout and simultaneous actions. It leaves one bed occupied.
