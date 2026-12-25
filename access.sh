#!/usr/bin/env bash
# Role refusals, lockout and simultaneous actions. Creates records: test databases only.
set -uo pipefail
API=${API:-https://localhost} RX=${RX:-https://localhost}
: "${ADMIN_PASSWORD:?set ADMIN_PASSWORD}"
pw=access-test-password; n=$(date +%s); bad=0
login() { curl -s "$API/api/login" -d "{\"username\":\"$1\",\"password\":\"$2\"}" | grep -o '[0-9a-f]\{64\}'; }
code() { curl -s -o /dev/null -w '%{http_code}\n' -X "$2" "$3" -H "Authorization: Bearer $1" -H 'Content-Type: application/json' ${4:+-d "$4"}; }
get() { curl -s "$API$1" -H "Authorization: Bearer $A"; }
check() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: got $2, wanted $3"; bad=1; fi; }
first() { grep -o "\"$1\": *[0-9]*" | sed -n 1p | grep -o '[0-9]*$'; }
A=$(login admin "$ADMIN_PASSWORD"); [ -n "$A" ] || { echo "admin sign-in failed"; exit 1; }

for role in reception clinician lab pharmacist cashier; do
  code "$A" POST "$API/api/users" "{\"username\":\"a_${role}_$n\",\"password\":\"$pw\",\"role\":\"$role\"}" >/dev/null
  T=$(login "a_${role}_$n" "$pw")
  check "$role cannot list users" "$(code "$T" GET "$API/api/users")" 403
  check "$role cannot read audit log" "$(code "$T" GET "$API/api/audit")" 403
  [ $role = clinician ] || check "$role cannot open history" "$(code "$T" GET "$API/api/patients/1/history")" 403
  [ $role = pharmacist ] || check "$role cannot dispense" "$(code "$T" POST "$RX/api/rx/1/dispense")" 403
  [ $role = cashier ] || check "$role cannot take payment" "$(code "$T" POST "$RX/api/bill/1/pay" '{"cents":1,"method":"cash"}')" 403
done
check "no token is refused" "$(code none GET "$API/api/patients")" 403

for i in 1 2 3 4 5; do login "a_lab_$n" wrong-password >/dev/null; done
check "locked after 5 wrong passwords" "$(login "a_lab_$n" "$pw" | wc -l | tr -d ' ')" 0

# two visits with a prescription, then fire identical requests together
for i in 1 2; do
  code "$A" POST "$API/api/patients" "{\"name\":\"Race $n-$i\"}" >/dev/null
  P=$(get "/api/patients?q=Race%20$n-$i" | first id)
  code "$A" POST "$API/api/visits" "{\"patient_id\":$P}" >/dev/null
  V=$(get "/api/visits?q=Race%20$n-$i" | first id)
  code "$A" PUT "$API/api/visits/$V/consult" '{"diagnosis":"t","drug_id":1,"qty":1}' >/dev/null
  eval V$i=$V
done
count() { for i in $(seq 8); do code "$A" POST "$1" "${2:-}" & done | grep -c '^200'; wait; }
R=$(curl -s "$RX/api/rx/pending" -H "Authorization: Bearer $A" | grep -o '{[^}]*}' | grep "\"visit_id\" *: *$V1[,}]" | first id)
check "8 dispenses at once, 1 succeeds" "$(count "$RX/api/rx/$R/dispense")" 1
check "8 full payments at once, 1 succeeds" "$(count "$RX/api/bill/$V1/pay" '{"cents":50500,"method":"cash"}')" 1
bed=$(get /api/beds | grep -o '{[^}]*}' | grep '"admission_id" *: *null' | first id)
[ -n "$bed" ] || { echo "no free bed for the bed test"; exit 1; }
ok=$( code "$A" POST "$API/api/admissions" "{\"visit_id\":$V1,\"bed_id\":$bed}" & code "$A" POST "$API/api/admissions" "{\"visit_id\":$V2,\"bed_id\":$bed}" & wait )
check "one bed, two admissions at once" "$(echo "$ok" | grep -c '^200')" 1
exit $bad
