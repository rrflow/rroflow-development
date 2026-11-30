//! Settings an instance admin changes in the console.
//!
//! [`REGISTRY`] is the one list of them, built from each feature's own group (for example
//! `accounts/settings.rs`). The API and the settings screen are both built from it, so a setting
//! declared there appears in the console with its type, range, default and recommendations, and
//! nothing else needs to know its numbers. The file configuration keeps only what must exist
//! before the service can start, such as the database address.
mod routes;
pub(crate) use routes::routes;

use crate::permissions::{self, Grant, Permission};
use crate::tenancy::signed_in;
use crate::{ApiError, AppState, internal};
use axum::{Json, extract::State, http::HeaderMap};
use rroflow_registry::{Registry, Snapshot};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sqlx::{PgPool, types::Json as SqlJson};

/// Every feature's settings. A feature declares its group in its own `settings.rs`.
pub(crate) const REGISTRY: Registry = Registry(&[crate::accounts::settings::SIGN_IN]);

async fn load(pool: &PgPool) -> Result<(Map<String, Value>, i64), sqlx::Error> {
    let row: Option<(SqlJson<Map<String, Value>>, i64)> =
        sqlx::query_as("SELECT document,revision FROM instance_settings")
            .fetch_optional(pool)
            .await?;
    Ok(row.map_or((Map::new(), 0), |(document, revision)| {
        (document.0, revision)
    }))
}

/// Every setting's current value and why it has it, at one revision. `met` reports whether a
/// requirement such as email delivery is set up.
pub(crate) async fn snapshot(
    pool: &PgPool,
    met: impl Fn(&str) -> bool,
) -> Result<Snapshot, sqlx::Error> {
    let (document, revision) = load(pool).await?;
    Ok(REGISTRY.resolve(&document, revision, met))
}

fn met(st: &AppState) -> impl Fn(&str) -> bool + '_ {
    |id| crate::accounts::settings::met(st.accounts.as_ref().map(|a| &a.cfg), id)
}

pub(crate) async fn is_instance_admin(pool: &PgPool, user: &str) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM instance_admins WHERE user_id=$1)")
        .bind(user)
        .fetch_one(pool)
        .await
}

async fn admin_pool<'a>(
    st: &'a AppState,
    headers: &HeaderMap,
) -> Result<(&'a PgPool, String), ApiError> {
    let (pg, user) = signed_in(st, headers).await?;
    let grant = if is_instance_admin(&pg.pool, &user)
        .await
        .map_err(|e| internal(e.into()))?
    {
        Grant::InstanceAdmin
    } else {
        Grant::InstanceMember
    };
    permissions::require(grant, Permission::InstanceSettings)?;
    Ok((&pg.pool, user))
}

pub(crate) async fn get(
    State(st): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let (pool, _) = admin_pool(&st, &headers).await?;
    let snapshot = snapshot(pool, met(&st))
        .await
        .map_err(|e| internal(e.into()))?;
    Ok(Json(snapshot.view()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Update {
    revision: i64,
    values: Map<String, Value>,
}

pub(crate) async fn update(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<Update>,
) -> Result<Json<Value>, ApiError> {
    let (pool, user) = admin_pool(&st, &headers).await?;
    let refused = |refusal: rroflow_registry::Refusal| ApiError::BadRequest(refusal.message);
    // Refuse a bad change before taking the lock.
    REGISTRY
        .apply(&mut Map::new(), &body.values)
        .map_err(refused)?;
    let db = |e: sqlx::Error| internal(e.into());
    let mut tx = pool.begin().await.map_err(db)?;
    sqlx::query("INSERT INTO instance_settings(singleton) VALUES(true) ON CONFLICT DO NOTHING")
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    let (SqlJson(mut document), revision): (SqlJson<Map<String, Value>>, i64) =
        sqlx::query_as("SELECT document,revision FROM instance_settings FOR UPDATE")
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
    if revision != body.revision {
        return Err(ApiError::SettingsConflict);
    }
    let changed = REGISTRY
        .apply(&mut document, &body.values)
        .map_err(refused)?;
    let revision = revision + 1;
    sqlx::query("UPDATE instance_settings SET document=$1,revision=$2,updated_by=$3,updated_at=clock_timestamp()")
        .bind(SqlJson(&document))
        .bind(revision)
        .bind(&user)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    let audited = sqlx::query("INSERT INTO audit_events(organization_id,actor_user_id,action,target,detail) SELECT id,$1,'instance.settings_changed','instance',$2 FROM organizations WHERE personal AND created_by=$1")
        .bind(&user)
        .bind(SqlJson(json!({"changed": changed})))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    if audited.rows_affected() == 0 {
        return Err(ApiError::Internal);
    }
    tx.commit().await.map_err(db)?;
    Ok(Json(REGISTRY.resolve(&document, revision, met(&st)).view()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::settings::{PASSWORD_MIN_LENGTH, SIGNUP_ENABLED};

    fn document(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn every_declared_setting_is_consistent() {
        assert_eq!(REGISTRY.check(), Vec::<String>::new());
    }

    #[test]
    fn the_password_minimum_starts_low_and_recommends_longer() {
        let snapshot = REGISTRY.resolve(&Map::new(), 0, |_| true);
        assert_eq!(snapshot.integer(PASSWORD_MIN_LENGTH), Ok(8));
        assert_eq!(
            REGISTRY.recommended_range(PASSWORD_MIN_LENGTH),
            Some((15, 18))
        );
    }

    #[test]
    fn a_saved_value_out_of_range_is_reported_with_the_value_in_use() {
        let stored = document(json!({PASSWORD_MIN_LENGTH: 3}));
        let view = REGISTRY.resolve(&stored, 2, |_| true).view();
        let setting = &view["groups"][0]["settings"][0];
        assert_eq!(setting["key"], PASSWORD_MIN_LENGTH);
        assert_eq!(setting["value"], 8);
        assert_eq!(setting["state"], "rejected");
        assert_eq!(setting["stored"], 3);
    }

    #[test]
    fn updates_are_refused_when_unknown_or_out_of_range() {
        for bad in [
            json!({PASSWORD_MIN_LENGTH: 7}),
            json!({PASSWORD_MIN_LENGTH: 19}),
            json!({"nonsense": 1}),
        ] {
            assert!(REGISTRY.apply(&mut Map::new(), &document(bad)).is_err());
        }
        assert!(
            REGISTRY
                .apply(&mut Map::new(), &document(json!({PASSWORD_MIN_LENGTH: 15})))
                .is_ok()
        );
    }

    #[test]
    fn open_signup_is_off_until_email_delivery_is_set_up() {
        let stored = document(json!({SIGNUP_ENABLED: true}));
        let without = REGISTRY.resolve(&stored, 1, |_| false);
        assert_eq!(without.boolean(SIGNUP_ENABLED), Ok(false));
        let with = REGISTRY.resolve(&stored, 1, |_| true);
        assert_eq!(with.boolean(SIGNUP_ENABLED), Ok(true));
    }
}
