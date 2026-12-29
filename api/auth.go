package main

import (
	"crypto/rand"
	"encoding/hex"
	"encoding/json"
	"log"
	"net/http"
	"os"
	"slices"
	"strings"
	"time"
)

type recorder struct {
	http.ResponseWriter
	code int
}

func (r *recorder) WriteHeader(c int) { r.code = c; r.ResponseWriter.WriteHeader(c) }

func record(user, method, path string, code int) {
	if _, err := db.Exec("INSERT INTO audit(username,method,path,status) VALUES($1,$2,$3,$4)", user, method, path, code); err != nil {
		log.Print("audit failed: ", err)
	}
}

func auth(h http.HandlerFunc, roles ...string) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		token := strings.TrimPrefix(r.Header.Get("Authorization"), "Bearer ")
		var user, role string
		var enabled bool
		err := db.QueryRow("SELECT u.username,u.role,u.totp_enabled FROM sessions s JOIN users u ON u.id=s.user_id WHERE s.token_hash=encode(digest($1,'sha256'),'hex') AND s.expires>now() AND u.active", token).Scan(&user, &role, &enabled)
		rec := &recorder{w, 200}
		if err != nil || (role != "admin" && !slices.Contains(roles, role)) {
			http.Error(rec, "sign in with an account that can do this", http.StatusForbidden)
		} else if needsMFA(role, enabled) && !slices.Contains(openBeforeMFA, r.URL.Path) {
			http.Error(rec, "set up two-step sign-in first", http.StatusForbidden)
		} else {
			r.Body = http.MaxBytesReader(w, r.Body, 1<<20)
			r.Header.Set("X-Role", role)
			h(rec, r)
		}
		record(user, r.Method, r.URL.Path, rec.code) // views are logged too
	}
}

type creds struct{ Username, Password, Role, Code string }

// Roles listed in MFA_REQUIRED_ROLES can only set up two-step sign-in until it is on.
func needsMFA(role string, enabled bool) bool {
	return !enabled && slices.Contains(strings.Split(os.Getenv("MFA_REQUIRED_ROLES"), ","), role)
}

var openBeforeMFA = []string{"/api/mfa/setup", "/api/mfa/enable", "/api/password", "/api/logout"}

// Five wrong passwords or codes lock the account for 15 minutes.
func login(w http.ResponseWriter, r *http.Request) {
	var c creds
	if err := json.NewDecoder(http.MaxBytesReader(w, r.Body, 4096)).Decode(&c); err != nil {
		fail(w, err)
		return
	}
	deny := func(msg string) {
		record(c.Username, "POST", "/api/login", 401)
		http.Error(w, msg, 401)
	}
	const wrong = "wrong username or password, or account locked"
	tx, err := db.Begin()
	if err != nil {
		fail(w, err)
		return
	}
	defer tx.Rollback()
	var id, failed int
	var role, secret string
	var passOK, enabled bool
	var last int64
	// The row stays locked until commit, so parallel guesses are counted one by one.
	err = tx.QueryRow(`SELECT id,role,pass_hash=crypt($2,pass_hash),failed,totp_enabled,coalesce(totp_secret,''),totp_step
		FROM users WHERE username=$1 AND active AND (locked_until IS NULL OR locked_until<now()) FOR UPDATE`,
		c.Username, c.Password).Scan(&id, &role, &passOK, &failed, &enabled, &secret, &last)
	if err != nil {
		deny(wrong)
		return
	}
	if passOK && enabled && c.Code == "" {
		deny("enter the code from your authenticator app")
		return
	}
	ok := passOK
	if ok && enabled {
		last, ok = matchStep(secret, c.Code, time.Now(), last)
	}
	if ok {
		_, err = tx.Exec("UPDATE users SET failed=0,locked_until=NULL,totp_step=$2 WHERE id=$1", id, last)
	} else {
		_, err = tx.Exec(`UPDATE users SET failed=CASE WHEN $2>=4 THEN 0 ELSE $2+1 END,
			locked_until=CASE WHEN $2>=4 THEN now()+interval '15 minutes' END WHERE id=$1`, id, failed)
	}
	if err == nil {
		err = tx.Commit()
	}
	if err != nil {
		fail(w, err)
		return
	}
	if !ok {
		if passOK {
			deny("wrong or already used code")
		} else {
			deny(wrong)
		}
		return
	}
	b := make([]byte, 32)
	if _, err = rand.Read(b); err != nil {
		fail(w, err)
		return
	}
	token := hex.EncodeToString(b)
	if _, err = db.Exec("INSERT INTO sessions VALUES(encode(digest($1,'sha256'),'hex'),$2,now()+interval '8 hours')", token, id); err != nil {
		fail(w, err)
		return
	}
	record(c.Username, "POST", "/api/login", 200)
	json.NewEncoder(w).Encode(map[string]any{"token": token, "role": role, "setup": needsMFA(role, enabled)})
}

func accounts(m *http.ServeMux) {
	m.HandleFunc("POST /api/login", login)
	m.HandleFunc("POST /api/logout", auth(func(w http.ResponseWriter, r *http.Request) {
		exec(w, "DELETE FROM sessions WHERE token_hash=encode(digest($1,'sha256'),'hex')", strings.TrimPrefix(r.Header.Get("Authorization"), "Bearer "))
	}, "reception", "clinician", "lab", "pharmacist", "cashier"))
	m.HandleFunc("GET /api/users", auth(get("SELECT id,username,role,active FROM users ORDER BY id")))
	m.HandleFunc("POST /api/users", auth(func(w http.ResponseWriter, r *http.Request) {
		var c creds
		if err := json.NewDecoder(r.Body).Decode(&c); err != nil || c.Username == "" || len(c.Password) < 10 {
			http.Error(w, "username and a password of 10+ characters are required", 400)
			return
		}
		exec(w, "INSERT INTO users(username,pass_hash,role) VALUES($1,crypt($2,gen_salt('bf',12)),$3)", c.Username, c.Password, c.Role)
	}))
	m.HandleFunc("POST /api/users/{id}/disable", auth(func(w http.ResponseWriter, r *http.Request) {
		exec(w, "UPDATE users SET active=false WHERE id=$1 AND role<>'admin'", r.PathValue("id"))
	}))
	m.HandleFunc("GET /api/audit", auth(get("SELECT at,username,method,path,status FROM audit ORDER BY id DESC LIMIT 200")))
}
