#!/usr/bin/env bash
# One patient from registration to payment. Creates records: test databases only.
set -euo pipefail
API=${API:-https://localhost} RX=${RX:-https://localhost}
: "${ADMIN_PASSWORD:?set ADMIN_PASSWORD}"
T=$(curl -fsS "$API/api/login" -d "{\"username\":\"admin\",\"password\":\"$ADMIN_PASSWORD\"}" | grep -o '[0-9a-f]\{64\}')
req() { curl -fsS -X "$1" "$2" -H "Authorization: Bearer $T" -H 'Content-Type: application/json' ${3:+-d "$3"}; }
last() { grep -o "\"$1\": *[0-9]*" | sed -n 1p | grep -o '[0-9]*$'; }
name="Smoke $(date +%s)"
req POST "$API/api/patients" "{\"name\":\"$name\"}" >/dev/null
P=$(req GET "$API/api/patients?q=${name// /%20}" | last id)
req POST "$API/api/visits" "{\"patient_id\":$P}" >/dev/null
V=$(req GET "$API/api/visits" | last id)
req PUT "$API/api/visits/$V/consult" '{"diagnosis":"test","drug_id":1,"qty":2}' >/dev/null
RXID=$(req GET "$RX/api/rx/pending" | grep -o '{[^}]*}' | grep "\"visit_id\" *: *$V[,}]" | last id)
req POST "$RX/api/rx/$RXID/dispense" >/dev/null
req POST "$RX/api/bill/$V/pay" '{"cents":51000,"method":"cash"}' | grep '"balance_cents":0' >/dev/null
req GET "$API/api/patients/$P/history" | grep Paracetamol >/dev/null
req GET "$API/api/audit" | grep "/api/patients/$P/history" >/dev/null
echo PASS
