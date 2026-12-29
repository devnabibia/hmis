use axum::{extract::{Path, State}, http::{HeaderMap, StatusCode}, routing::{get, post}, Json, Router};
use axum::{extract::Request, middleware::{self, Next}, response::Response};
use serde::Deserialize;
use serde_json::Value;
use sqlx::{postgres::PgPoolOptions, PgPool};

type Res = Result<Json<Value>, (StatusCode, String)>;

fn db_err(e: sqlx::Error) -> (StatusCode, String) {
    eprintln!("{e}");
    (StatusCode::BAD_REQUEST, "request failed".into())
}

async fn user(db: &PgPool, h: &HeaderMap) -> Option<(String, String, bool)> {
    let token = h.get("authorization")?.to_str().ok()?.strip_prefix("Bearer ")?;
    sqlx::query_as("SELECT u.username,u.role,u.totp_enabled FROM sessions s JOIN users u ON u.id=s.user_id WHERE s.token_hash=encode(digest($1,'sha256'),'hex') AND s.expires>now() AND u.active")
        .bind(token).fetch_optional(db).await.ok()?
}

// Same rule as the Go API: listed roles must have two-step sign-in on.
fn needs_mfa(required: &str, role: &str, enabled: bool) -> bool {
    !enabled && required.split(',').any(|r| r == role)
}

async fn auth(db: &PgPool, h: &HeaderMap, roles: &[&str]) -> Result<(), (StatusCode, String)> {
    match user(db, h).await {
        Some((_, r, on)) if needs_mfa(&std::env::var("MFA_REQUIRED_ROLES").unwrap_or_default(), &r, on) => {
            Err((StatusCode::FORBIDDEN, "set up two-step sign-in first".into()))
        }
        Some((_, r, _)) if r == "admin" || roles.contains(&r.as_str()) => Ok(()),
        _ => Err((StatusCode::FORBIDDEN, "sign in with an account that can do this".into())),
    }
}

async fn audit(State(db): State<PgPool>, req: Request, next: Next) -> Response {
    let (method, path) = (req.method().to_string(), req.uri().path().to_string());
    let who = user(&db, req.headers()).await;
    let res = next.run(req).await;
    {
        let name = who.map(|w| w.0).unwrap_or_default();
        if let Err(e) = sqlx::query("INSERT INTO audit(username,method,path,status) VALUES($1,$2,$3,$4)")
            .bind(name).bind(method).bind(path).bind(i32::from(res.status().as_u16())).execute(&db).await {
            eprintln!("audit failed: {e}");
        }
    }
    res
}

async fn rows(db: &PgPool, q: &str, id: Option<i32>) -> Res {
    let sql = format!("SELECT coalesce(json_agg(t),'[]')::text FROM ({q}) t");
    let mut query = sqlx::query_scalar::<_, String>(&sql);
    if let Some(id) = id { query = query.bind(id); }
    let s = query.fetch_one(db).await.map_err(db_err)?;
    Ok(Json(serde_json::from_str(&s).unwrap_or(Value::Null)))
}

async fn drugs(State(db): State<PgPool>, h: HeaderMap) -> Res {
    auth(&db, &h, &["pharmacist", "clinician"]).await?;
    rows(&db, "SELECT * FROM drugs ORDER BY name", None).await
}

async fn pending(State(db): State<PgPool>, h: HeaderMap) -> Res {
    auth(&db, &h, &["pharmacist"]).await?;
    rows(&db, "SELECT p.id,p.visit_id,pt.name AS patient,d.name,p.qty,p.instructions FROM prescriptions p JOIN drugs d ON d.id=p.drug_id JOIN visits v ON v.id=p.visit_id JOIN patients pt ON pt.id=v.patient_id WHERE NOT p.dispensed ORDER BY p.id", None).await
}

// One transaction: a prescription is dispensed once, and stock never goes negative.
async fn dispense(State(db): State<PgPool>, h: HeaderMap, Path(id): Path<i32>) -> Res {
    auth(&db, &h, &["pharmacist"]).await?;
    let mut tx = db.begin().await.map_err(db_err)?;
    let (visit, drug, qty): (i32, i32, i32) = sqlx::query_as("UPDATE prescriptions SET dispensed=true WHERE id=$1 AND NOT dispensed RETURNING visit_id,drug_id,qty")
        .bind(id).fetch_optional(&mut *tx).await.map_err(db_err)?
        .ok_or((StatusCode::CONFLICT, "already dispensed or not found".to_string()))?;
    let (name, price): (String, i64) = sqlx::query_as("UPDATE drugs SET stock=stock-$1 WHERE id=$2 AND stock>=$1 RETURNING name,price_cents")
        .bind(qty).bind(drug).fetch_optional(&mut *tx).await.map_err(db_err)?
        .ok_or((StatusCode::CONFLICT, "not enough stock".to_string()))?;
    sqlx::query("INSERT INTO charges(visit_id,item,cents) VALUES($1,$2,$3)")
        .bind(visit).bind(format!("{name} x{qty}")).bind(price * i64::from(qty))
        .execute(&mut *tx).await.map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    Ok(Json(serde_json::json!({"ok": true})))
}

async fn bill(State(db): State<PgPool>, h: HeaderMap, Path(id): Path<i32>) -> Res {
    auth(&db, &h, &["cashier"]).await?;
    rows(&db, "SELECT item,cents FROM charges WHERE visit_id=$1 UNION ALL SELECT 'Paid ('||method||')',-cents FROM payments WHERE visit_id=$1", Some(id)).await
}

#[derive(Deserialize)]
struct Pay { cents: i64, method: String }

async fn pay(State(db): State<PgPool>, h: HeaderMap, Path(id): Path<i32>, Json(p): Json<Pay>) -> Res {
    auth(&db, &h, &["cashier"]).await?;
    if !["cash", "mobile", "insurance"].contains(&p.method.as_str()) {
        return Err((StatusCode::BAD_REQUEST, "method must be cash, mobile or insurance".into()));
    }
    let mut tx = db.begin().await.map_err(db_err)?;
    // Lock the visit so two cashiers cannot both pay the same balance.
    sqlx::query("SELECT id FROM visits WHERE id=$1 FOR UPDATE").bind(id).execute(&mut *tx).await.map_err(db_err)?;
    let due: i64 = sqlx::query_scalar("SELECT (coalesce((SELECT sum(cents) FROM charges WHERE visit_id=$1),0)-coalesce((SELECT sum(cents) FROM payments WHERE visit_id=$1),0))::bigint")
        .bind(id).fetch_one(&mut *tx).await.map_err(db_err)?;
    if p.cents <= 0 || p.cents > due {
        return Err((StatusCode::CONFLICT, format!("balance is {due} cents")));
    }
    sqlx::query("INSERT INTO payments(visit_id,cents,method) VALUES($1,$2,$3)")
        .bind(id).bind(p.cents).bind(p.method).execute(&mut *tx).await.map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    Ok(Json(serde_json::json!({"balance_cents": due - p.cents})))
}

#[tokio::main]
async fn main() {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
    let db = PgPoolOptions::new().connect(&url).await.expect("database");
    let app = Router::new()
        .route("/api/rx/drugs", get(drugs))
        .route("/api/rx/pending", get(pending))
        .route("/api/rx/:id/dispense", post(dispense))
        .route("/api/bill/:id", get(bill))
        .route("/api/bill/:id/pay", post(pay))
        .layer(middleware::from_fn_with_state(db.clone(), audit))
        .with_state(db);
    let l = tokio::net::TcpListener::bind("0.0.0.0:8081").await.expect("port");
    axum::serve(l, app).await.expect("server");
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
