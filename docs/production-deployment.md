# Production deployment guide

This repository currently ships as a Docker Compose application with PostgreSQL, a Rust server, a WebAssembly web app (also written in Rust), and Caddy. Deploy the complete stack on one Linux VPS or dedicated facility server first; do not deploy only the frontend or API.

## Important status

Automated CI and disposable-database integration tests pass. This is not a clinical production-readiness certification. Do not enter real patient information until the facility has completed security review, privacy/compliance review, backup-and-restore drills, access-control review, and operational acceptance testing. Insurer/SHA claim submission is not implemented. Two-step sign-in is required for admins and clinicians by default.

## Server requirements

- Supported 64-bit Linux server with Docker Engine and the Docker Compose plugin.
- A static public IP and a DNS A/AAAA record for the chosen hostname, if internet-facing.
- At least 2 vCPU and 4 GB RAM for a small evaluation deployment; size storage and memory from measured workload and database growth.
- Firewall permits inbound TCP 80/443 only. Do not expose PostgreSQL, or API ports publicly.
- Restrict SSH to trusted administrator IPs and use SSH keys.

## Deploy

1. Clone the repository on the server and enter the project directory.
2. Create `.env` with a long, unique database password and the public hostname:
   ```dotenv
   DB_PASSWORD=REPLACE_WITH_A_LONG_RANDOM_SECRET
   SITE_ADDRESS=hmis.example.org
   ```
   Do not commit `.env` or share it in chat.
3. Confirm DNS points to the server and ports 80/443 reach it.
4. Start the stack:
   ```sh
   docker compose up -d --build
   docker compose ps
   docker compose logs --tail=100
   ```
5. Create the first administrator with a unique password of at least 10 characters. Use the documented local SQL setup method from README.md; do not place a real password in shell history or commit it.
6. Open `https://hmis.example.org`, verify the certificate, and sign in. Create named staff accounts and remove/disable any temporary setup account if the application supports it.
7. Verify every service, perform a test patient/visit/lab/billing/pharmacy workflow using dummy data only, and review the audit trail.

## Operations and recovery

- Keep PostgreSQL data on a persistent volume and monitor disk usage.
- Configure encrypted off-server backups using `backup.sh` and `backup.env`; keep the age private key off the server and separately protected.
- Schedule backups at an interval approved by the facility. Monitor backup failures and off-site transfer.
- Perform and document restore drills into a separate test environment before accepting real data.
- Apply OS and Docker security updates, monitor service logs, and restrict who can administer the host.
- Document incident response, staff onboarding/offboarding, retention, and downtime procedures.

## Before real patient data

Obtain a qualified security and privacy review, validate Kenyan health-data and facility requirements, confirm lawful processing and data residency/transfer arrangements, test tenant/facility isolation if multiple facilities will share an installation, and complete a restore drill. Do not assume passing CI proves compliance or clinical safety.