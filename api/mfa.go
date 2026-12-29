package main

import (
	"crypto/rand"
	"encoding/json"
	"net/http"
	"strings"
	"time"
)

func mfa(m *http.ServeMux) {
	staff := []string{"reception", "clinician", "lab", "pharmacist", "cashier"}
	session := func(r *http.Request) string { return strings.TrimPrefix(r.Header.Get("Authorization"), "Bearer ") }
	const me = "id=(SELECT user_id FROM sessions WHERE token_hash=encode(digest($1,'sha256'),'hex'))"

	// Setup stores a new secret. It takes effect only after a code from it is confirmed.
	m.HandleFunc("POST /api/mfa/setup", auth(func(w http.ResponseWriter, r *http.Request) {
		var c creds
		if err := json.NewDecoder(r.Body).Decode(&c); err != nil {
			fail(w, err)
			return
		}
		key := make([]byte, 20)
		if _, err := rand.Read(key); err != nil {
			fail(w, err)
			return
		}
		secret := b32.EncodeToString(key)
		res, err := db.Exec("UPDATE users SET totp_secret=$2 WHERE "+me+" AND pass_hash=crypt($3,pass_hash) AND NOT totp_enabled", session(r), secret, c.Password)
		if err != nil {
			fail(w, err)
			return
		}
		if n, _ := res.RowsAffected(); n == 0 {
			http.Error(w, "wrong password, or two-step sign-in is already on", 409)
			return
		}
		json.NewEncoder(w).Encode(map[string]string{"secret": secret})
	}, staff...))

	m.HandleFunc("POST /api/mfa/enable", auth(func(w http.ResponseWriter, r *http.Request) {
		var c creds
		if err := json.NewDecoder(r.Body).Decode(&c); err != nil {
			fail(w, err)
			return
		}
		var secret string
		err := db.QueryRow("SELECT coalesce(totp_secret,'') FROM users WHERE "+me+" AND NOT totp_enabled", session(r)).Scan(&secret)
		step, ok := matchStep(secret, c.Code, time.Now(), 0)
		if err != nil || !ok {
			http.Error(w, "wrong code, run setup again or check the phone's clock", 409)
			return
		}
		// Other sessions of this account are signed out.
		exec(w, `WITH u AS (UPDATE users SET totp_enabled=true,totp_step=$2 WHERE `+me+` AND totp_secret=$3 AND NOT totp_enabled RETURNING id),
			gone AS (DELETE FROM sessions WHERE user_id IN (SELECT id FROM u) AND token_hash<>encode(digest($1,'sha256'),'hex'))
			SELECT 1 FROM u`, session(r), step, secret)
	}, staff...))

	// For a lost phone. Admin only.
	m.HandleFunc("POST /api/users/{id}/mfa-reset", auth(func(w http.ResponseWriter, r *http.Request) {
		exec(w, `WITH gone AS (DELETE FROM sessions WHERE user_id=$1)
			UPDATE users SET totp_enabled=false,totp_secret=NULL,totp_step=0 WHERE id=$1`, r.PathValue("id"))
	}))
}
