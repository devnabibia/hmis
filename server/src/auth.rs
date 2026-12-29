//! Sign-in, sessions, roles, two-step sign-in, accounts and the audit log.
use axum::extract::{DefaultBodyLimit, Path, Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, MethodRouter};
use axum::{Extension, Router};
use data_encoding::{BASE32_NOPAD, HEXLOWER};
use serde_json::json;
use sqlx::PgPool;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::http::{exec, json_text, list, Body, Fail, Reply, BAD};
use crate::totp::match_step;

pub const STAFF: &[&str] = &["reception", "clinician", "lab", "pharmacist", "cashier"];
pub const ADMIN: &[&str] = &[];
const OPEN_BEFORE_MFA: &[&str] = &["/api/mfa/setup", "/api/mfa/enable", "/api/password", "/api/logout"];
const WRONG: &str = "wrong username or password, or account locked";

/// The signed-in account, available to handlers.
#[derive(Clone)]
pub struct User {
    pub role: String,
    pub id: i32,
    pub token: String,
}

async fn record(db: &PgPool, user: &str, method: &str, path: &str, status: StatusCode) {
    let q = sqlx::query("INSERT INTO audit(username,method,path,status) VALUES($1,$2,$3,$4)")
        .bind(user).bind(method).bind(path).bind(i32::from(status.as_u16()));
    if let Err(e) = q.execute(db).await {
        eprintln!("audit failed: {e}");
    }
}

/// Roles listed in MFA_REQUIRED_ROLES can only set up two-step sign-in until it is on.
fn needs_mfa(required: &str, role: &str, enabled: bool) -> bool {
    !enabled && required.split(',').any(|r| r == role)
}

fn required_roles() -> String {
    std::env::var("MFA_REQUIRED_ROLES").unwrap_or_default()
}

type Gate = (PgPool, &'static [&'static str]);

// Every request is checked here and logged, including views and refusals.
async fn gate(State((db, roles)): State<Gate>, mut req: Request, next: Next) -> Response {
    let method = req.method().to_string();
    let path = req.uri().path().to_string();
    let token = req.headers().get("authorization").and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer ")).unwrap_or_default().to_string();
    let found: Result<Option<(i32, String, String, bool)>, sqlx::Error> = sqlx::query_as(
        "SELECT u.id,u.username,u.role,u.totp_enabled FROM sessions s JOIN users u ON u.id=s.user_id \
         WHERE s.token_hash=encode(digest($1,'sha256'),'hex') AND s.expires>now() AND u.active")
        .bind(&token).fetch_optional(&db).await;
    let found = found.unwrap_or_else(|e| {
        eprintln!("{e}");
        None
    });
    let name = found.as_ref().map(|f| f.1.clone()).unwrap_or_default();
    let res = match found {
        Some((id, _, role, mfa)) if role == "admin" || roles.contains(&role.as_str()) => {
            if needs_mfa(&required_roles(), &role, mfa) && !OPEN_BEFORE_MFA.contains(&path.as_str()) {
                Fail(StatusCode::FORBIDDEN, "set up two-step sign-in first").into_response()
            } else {
                req.extensions_mut().insert(User { role, id, token });
                next.run(req).await
            }
        }
        _ => Fail(StatusCode::FORBIDDEN, "sign in with an account that can do this").into_response(),
    };
    record(&db, &name, &method, &path, res.status()).await;
    res
}

/// Allows the listed roles (and always admin) to use a route.
pub fn guard(db: &PgPool, roles: &'static [&'static str], route: MethodRouter<PgPool>) -> MethodRouter<PgPool> {
    route.route_layer(middleware::from_fn_with_state((db.clone(), roles), gate))
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn random<const N: usize>() -> Result<[u8; N], Fail> {
    let mut b = [0u8; N];
    getrandom::getrandom(&mut b).map_err(|_| BAD)?;
    Ok(b)
}

async fn deny(db: &PgPool, username: &str, msg: &'static str) -> Reply {
    record(db, username, "POST", "/api/login", StatusCode::UNAUTHORIZED).await;
    Err(Fail(StatusCode::UNAUTHORIZED, msg))
}

// Five wrong passwords or codes lock the account for 15 minutes.
async fn login(State(db): State<PgPool>, Body(c): Body) -> Reply {
    let mut tx = db.begin().await?;
    // The row stays locked until commit, so parallel guesses are counted one by one.
    let row: Option<(i32, String, bool, i32, bool, String, i64)> = sqlx::query_as(
        "SELECT id,role,pass_hash=crypt($2,pass_hash),failed,totp_enabled,coalesce(totp_secret,''),totp_step \
         FROM users WHERE username=$1 AND active AND (locked_until IS NULL OR locked_until<now()) FOR UPDATE")
        .bind(&c.username).bind(&c.password).fetch_optional(&mut *tx).await?;
    let Some((id, role, pass_ok, failed, mfa, secret, mut last)) = row else {
        drop(tx);
        return deny(&db, &c.username, WRONG).await;
    };
    if pass_ok && mfa && c.code.is_empty() {
        drop(tx);
        return deny(&db, &c.username, "enter the code from your authenticator app").await;
    }
    let mut ok = pass_ok;
    if ok && mfa {
        match match_step(&secret, &c.code, now(), last) {
            Some(step) => last = step,
            None => ok = false,
        }
    }
    if ok {
        sqlx::query("UPDATE users SET failed=0,locked_until=NULL,totp_step=$2 WHERE id=$1")
            .bind(id).bind(last).execute(&mut *tx).await?;
    } else {
        sqlx::query("UPDATE users SET failed=CASE WHEN $2>=4 THEN 0 ELSE $2+1 END, \
            locked_until=CASE WHEN $2>=4 THEN now()+interval '15 minutes' END WHERE id=$1")
            .bind(id).bind(failed).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    if !ok {
        return deny(&db, &c.username, if pass_ok { "wrong or already used code" } else { WRONG }).await;
    }
    let token = HEXLOWER.encode(&random::<32>()?);
    sqlx::query("INSERT INTO sessions VALUES(encode(digest($1,'sha256'),'hex'),$2,now()+interval '8 hours')")
        .bind(&token).bind(id).execute(&db).await?;
    record(&db, &c.username, "POST", "/api/login", StatusCode::OK).await;
    let setup = needs_mfa(&required_roles(), &role, mfa);
    Ok(json_text(json!({"token": token, "role": role, "setup": setup}).to_string()))
}

async fn logout(State(db): State<PgPool>, Extension(u): Extension<User>) -> Reply {
    exec(&db, sqlx::query("DELETE FROM sessions WHERE token_hash=encode(digest($1,'sha256'),'hex')").bind(u.token)).await
}

// A new secret takes effect only after a code from it is confirmed.
async fn mfa_setup(State(db): State<PgPool>, Extension(u): Extension<User>, Body(c): Body) -> Reply {
    let secret = BASE32_NOPAD.encode(&random::<20>()?);
    let done = sqlx::query("UPDATE users SET totp_secret=$2 WHERE id=$1 AND pass_hash=crypt($3,pass_hash) AND NOT totp_enabled")
        .bind(u.id).bind(&secret).bind(c.password).execute(&db).await?;
    if done.rows_affected() == 0 {
        return Err(Fail(StatusCode::CONFLICT, "wrong password, or two-step sign-in is already on"));
    }
    Ok(json_text(json!({"secret": secret}).to_string()))
}

// Turning it on signs out this account's other sessions.
async fn mfa_enable(State(db): State<PgPool>, Extension(u): Extension<User>, Body(c): Body) -> Reply {
    let secret: Option<String> = sqlx::query_scalar("SELECT coalesce(totp_secret,'') FROM users WHERE id=$1 AND NOT totp_enabled")
        .bind(u.id).fetch_optional(&db).await?;
    let secret = secret.unwrap_or_default();
    let Some(step) = match_step(&secret, &c.code, now(), 0) else {
        return Err(Fail(StatusCode::CONFLICT, "wrong code, run setup again or check the phone's clock"));
    };
    exec(&db, sqlx::query(
        "WITH u AS (UPDATE users SET totp_enabled=true,totp_step=$2 WHERE id=$1 AND totp_secret=$3 AND NOT totp_enabled RETURNING id), \
         gone AS (DELETE FROM sessions WHERE user_id IN (SELECT id FROM u) AND token_hash<>encode(digest($4,'sha256'),'hex')) \
         SELECT 1 FROM u")
        .bind(u.id).bind(step).bind(secret).bind(u.token)).await
}

// For a lost phone.
async fn mfa_reset(State(db): State<PgPool>, Path(id): Path<String>) -> Reply {
    exec(&db, sqlx::query("WITH gone AS (DELETE FROM sessions WHERE user_id=$1::int) \
        UPDATE users SET totp_enabled=false,totp_secret=NULL,totp_step=0 WHERE id=$1::int").bind(id)).await
}

async fn users(State(db): State<PgPool>) -> Reply {
    list(&db, "SELECT id,username,role,active FROM users ORDER BY id", &[]).await
}

async fn add_user(State(db): State<PgPool>, Body(c): Body) -> Reply {
    if c.username.is_empty() || c.password.len() < 10 {
        return Err(Fail(StatusCode::BAD_REQUEST, "username and a password of 10+ characters are required"));
    }
    exec(&db, sqlx::query("INSERT INTO users(username,pass_hash,role) VALUES($1,crypt($2,gen_salt('bf',12)),$3)")
        .bind(c.username).bind(c.password).bind(c.role)).await
}

async fn disable(State(db): State<PgPool>, Path(id): Path<String>) -> Reply {
    exec(&db, sqlx::query("UPDATE users SET active=false WHERE id=$1::int AND role<>'admin'").bind(id)).await
}

const SHORT: Fail = Fail(StatusCode::BAD_REQUEST, "new password needs 10+ characters");

// Changing or resetting a password signs that account out everywhere.
async fn own_password(State(db): State<PgPool>, Extension(u): Extension<User>, Body(c): Body) -> Reply {
    if c.new_password.len() < 10 {
        return Err(SHORT);
    }
    exec(&db, sqlx::query(
        "WITH u AS (UPDATE users SET pass_hash=crypt($1,gen_salt('bf',12)) WHERE pass_hash=crypt($2,pass_hash) AND id=$3 RETURNING id) \
         DELETE FROM sessions WHERE user_id IN (SELECT id FROM u)")
        .bind(c.new_password).bind(c.password).bind(u.id)).await
}

async fn reset_password(State(db): State<PgPool>, Path(id): Path<String>, Body(c): Body) -> Reply {
    if c.new_password.len() < 10 {
        return Err(SHORT);
    }
    // Count the user row, not the sessions, so a signed-out user can be reset.
    exec(&db, sqlx::query("WITH gone AS (DELETE FROM sessions WHERE user_id=$2::int) \
        UPDATE users SET pass_hash=crypt($1,gen_salt('bf',12)),failed=0,locked_until=NULL WHERE id=$2::int")
        .bind(c.new_password).bind(id)).await
}

async fn audit_log(State(db): State<PgPool>) -> Reply {
    list(&db, "SELECT at,username,method,path,status FROM audit ORDER BY id DESC LIMIT 200", &[]).await
}

pub fn routes(db: &PgPool) -> Router<PgPool> {
    Router::new()
        .route("/api/login", post(login).layer(DefaultBodyLimit::max(4096)))
        .route("/api/logout", guard(db, STAFF, post(logout)))
        .route("/api/mfa/setup", guard(db, STAFF, post(mfa_setup)))
        .route("/api/mfa/enable", guard(db, STAFF, post(mfa_enable)))
        .route("/api/users", guard(db, ADMIN, get(users).post(add_user)))
        .route("/api/users/:id/disable", guard(db, ADMIN, post(disable)))
        .route("/api/users/:id/mfa-reset", guard(db, ADMIN, post(mfa_reset)))
        .route("/api/password", guard(db, STAFF, post(own_password)))
        .route("/api/users/:id/password", guard(db, ADMIN, post(reset_password)))
        .route("/api/audit", guard(db, ADMIN, get(audit_log)))
}

#[cfg(test)]
mod tests {
    use super::needs_mfa;

    #[test]
    fn two_step_rule() {
        assert!(needs_mfa("admin,clinician", "admin", false));
        assert!(!needs_mfa("admin,clinician", "admin", true));
        assert!(!needs_mfa("admin,clinician", "cashier", false));
        assert!(!needs_mfa("", "admin", false));
    }
}
