//! Request and reply helpers shared by all routes.
use axum::body::Bytes;
use axum::extract::{FromRequest, Request};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use sqlx::postgres::{PgArguments, Postgres};
use sqlx::{query::Query, PgPool};

pub struct Fail(pub StatusCode, pub &'static str);
pub type Reply = Result<Response, Fail>;

impl IntoResponse for Fail {
    fn into_response(self) -> Response {
        (self.0, self.1).into_response()
    }
}

pub const BAD: Fail = Fail(StatusCode::BAD_REQUEST, "request failed, check the values");

impl From<sqlx::Error> for Fail {
    fn from(e: sqlx::Error) -> Self {
        eprintln!("{e}");
        BAD
    }
}

pub fn ok() -> Reply {
    Ok(json_text(r#"{"ok":true}"#.into()))
}

pub fn json_text(body: String) -> Response {
    ([(header::CONTENT_TYPE, "application/json")], body).into_response()
}

/// Every field any route accepts. Missing fields are empty.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct In {
    pub username: String,
    pub password: String,
    pub new_password: String,
    pub role: String,
    pub code: String,
    pub name: String,
    pub phone: String,
    pub sex: String,
    pub dob: String,
    pub bp: String,
    pub notes: String,
    pub diagnosis: String,
    pub instructions: String,
    pub at: String,
    pub reason: String,
    pub result: String,
    pub summary: String,
    pub note: String,
    pub ward: String,
    pub label: String,
    pub member_no: String,
    pub icd11: String,
    pub purpose: String,
    pub given: String,
    pub method: String,
    pub patient_id: i32,
    pub visit_id: i32,
    pub test_id: i32,
    pub drug_id: i32,
    pub bed_id: i32,
    pub payer_id: i32,
    pub admission_id: i32,
    pub qty: i32,
    pub temp_c: f64,
    pub weight_kg: f64,
    pub cents: Option<i64>,
}

/// JSON body, read whatever the Content-Type says.
pub struct Body(pub In);

#[axum::async_trait]
impl<S: Send + Sync> FromRequest<S> for Body {
    type Rejection = Fail;
    async fn from_request(req: Request, state: &S) -> Result<Self, Fail> {
        let bytes = Bytes::from_request(req, state).await.map_err(|_| BAD)?;
        serde_json::from_slice(&bytes).map(Body).map_err(|_| BAD)
    }
}

/// Runs a change that must touch at least one row.
pub async fn exec<'q>(db: &PgPool, q: Query<'q, Postgres, PgArguments>) -> Reply {
    if q.execute(db).await?.rows_affected() == 0 {
        return Err(Fail(StatusCode::CONFLICT, "nothing changed, check the values"));
    }
    ok()
}

/// Returns the rows of a fixed SELECT as a JSON array.
pub async fn list(db: &PgPool, q: &str, binds: &[&str]) -> Reply {
    let sql = format!("SELECT coalesce(json_agg(t),'[]')::text FROM ({q}) t");
    let mut query = sqlx::query_scalar::<_, String>(&sql);
    for b in binds {
        query = query.bind(*b);
    }
    Ok(json_text(query.fetch_one(db).await?))
}
