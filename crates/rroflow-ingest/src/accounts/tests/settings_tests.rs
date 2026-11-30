//! Sign-in settings saved in the panel, and the limits they set.
use super::*;

#[tokio::test]
async fn durable_limits_expiry_origin_binding_and_storage_failure_are_enforced() {
    let Some(mut f) = Fixture::new().await else {
        return;
    };
    f.cfg.accounts.as_mut().unwrap().max_pending_emails = 1;
    f.save(json!({settings::ADDRESS_ATTEMPTS: 2, settings::SESSIONS_PER_PERSON: 1}))
        .await;
    let a = f.accounts();
    let b = f.accounts();
    let p = a.sign_in().await.unwrap();
    let (x, y, z) = tokio::join!(
        a.allow(&p, "login", EMAIL),
        b.allow(&p, "login", EMAIL),
        a.allow(&p, "login", EMAIL)
    );
    assert_eq!(
        [x.unwrap(), y.unwrap(), z.unwrap()]
            .into_iter()
            .filter(|x| *x)
            .count(),
        2
    );
    let token = f.token(&a, EMAIL, Purpose::Register).await;
    assert!(
        a.request(&signin(), "another@example.test", Purpose::Register)
            .await
            .is_err()
    );
    assert!(complete(&a, &token, PASSWORD).await);
    let first = login(&a, EMAIL, PASSWORD).await.unwrap();
    let second = login(&b, EMAIL, PASSWORD).await.unwrap();
    assert!(a.subject(&first).await.unwrap().is_none());
    assert!(a.subject(&second).await.unwrap().is_some());
    let mut moved = a.cfg.clone();
    moved.origin = "https://different.example.test".into();
    assert!(
        Accounts::new(&moved, f.pool.clone())
            .unwrap()
            .subject(&second)
            .await
            .unwrap()
            .is_none()
    );
    sqlx::query("UPDATE native_sessions SET expires_at=clock_timestamp()-interval '1 second'")
        .execute(&f.pool)
        .await
        .unwrap();
    assert!(a.subject(&second).await.unwrap().is_none());
    let app = f.app().await;
    let token = login(&a, EMAIL, PASSWORD).await.unwrap();
    // The app owns an independent pool; explicitly close that pool to prove a storage outage isn't 401.
    let store = Arc::new(f.cfg.open_store().await.unwrap());
    let st = AppState::new(&f.cfg, store).unwrap();
    st.accounts.as_ref().unwrap().pool.close().await;
    let down = crate::router(st, f.cfg.max_body_bytes);
    let cookie = format!("{}={token}", http::COOKIE);
    assert_eq!(
        rpc(&down, "/v1/me", None, Some(&cookie), None).await.0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(
        rpc(
            &down,
            "/auth/logout",
            Some(json!({})),
            Some(&cookie),
            Some(ORIGIN)
        )
        .await
        .0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(
        rpc(&app, "/v1/me", None, Some(&cookie), None).await.0,
        StatusCode::OK
    );
    drop((a, b, app, down));
    f.close().await;
}

#[test]
fn a_file_that_still_sets_a_moved_setting_is_refused_with_where_it_went() {
    let old = "[accounts]\norigin = \"http://localhost:8787\"\nsession_ttl_seconds = 600\nemail_attempts = 3\n";
    let error = Config::parse(old).unwrap_err().to_string();
    assert!(error.contains("/app/settings"), "{error}");
    assert!(
        error.contains("session_ttl_seconds (now \"Stay signed in for\")"),
        "{error}"
    );
    assert!(
        error.contains("email_attempts (now \"Attempts per email address\")"),
        "{error}"
    );
    for (file_key, key) in settings::MOVED_TO_PANEL {
        assert!(
            crate::settings::REGISTRY.definition(key).is_some(),
            "{file_key}"
        );
    }
    let current = "[accounts]\norigin = \"http://localhost:8787\"\nmail_poll_seconds = 9\n";
    let parsed = Config::parse(current).unwrap();
    assert_eq!(parsed.accounts.unwrap().mail_poll_seconds, 9);
}

#[tokio::test]
async fn sign_in_settings_saved_in_the_panel_apply_to_the_next_sign_in() {
    use super::first_run_tests::{SETTINGS, claim_with, session, sign_in};
    let Some(f) = Fixture::new().await else {
        return;
    };
    let a = f.accounts();
    let app = f.app().await;
    let setup = a.issue_setup(false).await.unwrap();
    let cookie = session(&claim_with(&app, &setup, "eight888").await.2);
    let (_, current, _) = rpc(&app, SETTINGS, None, Some(&cookie), Some(ORIGIN)).await;
    let find = |view: &Value, key: &str| {
        view["groups"][0]["settings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["key"] == key)
            .cloned()
            .unwrap()
    };
    let lifetime = find(&current, settings::SESSION_LIFETIME);
    assert_eq!(
        (&lifetime["kind"], &lifetime["value"], &lifetime["state"]),
        (&json!("duration"), &json!(86400), &json!("default"))
    );
    assert_eq!(find(&current, settings::SIGNUP_ENABLED)["state"], "saved");

    let body = json!({"revision": current["revision"], "values": {
        settings::SESSION_LIFETIME: 3600,
        settings::SIGNUP_ENABLED: false,
    }});
    let request = Request::put(SETTINGS)
        .header("cookie", &cookie)
        .header("origin", ORIGIN)
        .header("x-rroflow-request", "dashboard")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let saved: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(find(&saved, settings::SESSION_LIFETIME)["state"], "saved");

    let (code, _, next) = sign_in(&app, "eight888").await;
    assert_eq!(code, StatusCode::OK);
    assert!(
        next.unwrap().contains("Max-Age=3600"),
        "the cookie lasts as long as the session"
    );
    let config = rpc(&app, "/auth/native/config", None, None, None).await.1;
    assert_eq!(config["signup_enabled"], false);
    drop((a, app));
    f.close().await;
}

#[tokio::test]
async fn a_fresh_install_keeps_its_setup_password_until_used_and_says_why_one_is_refused() {
    use super::first_run_tests::claim_with;
    let Some(f) = Fixture::new().await else {
        return;
    };
    let a = f.accounts();
    let app = f.app().await;
    let message = |r: (StatusCode, Value, Option<String>)| {
        assert_eq!(r.0, StatusCode::UNAUTHORIZED);
        r.1["message"].as_str().unwrap_or_default().to_string()
    };
    let unknown = "rrsetup-22222-22222-22222-22222-22222-22222";
    let none = message(claim_with(&app, unknown, "eight888").await);
    assert!(none.contains("No setup password is waiting"), "{none}");

    let older = a.issue_setup(false).await.unwrap();
    let setup = a.issue_setup(false).await.unwrap();
    let replaced = message(claim_with(&app, &older, "eight888").await);
    assert!(replaced.contains("Paste the newest one"), "{replaced}");

    // Hours after it was printed, on an install nobody has claimed, it still works.
    sqlx::query("UPDATE instance_setup SET expires_at=clock_timestamp()-interval '5 hours'")
        .execute(&f.pool)
        .await
        .unwrap();
    let config = rpc(&app, "/auth/native/config", None, None, None).await.1;
    assert_eq!(config["first_run"], true, "the setup form is still offered");
    assert_eq!(claim_with(&app, &setup, "eight888").await.0, StatusCode::OK);

    let used = message(claim_with(&app, &setup, "eight888").await);
    assert!(used.contains("Setup is already finished"), "{used}");
    let stored: String = sqlx::query_scalar("SELECT email FROM native_credentials WHERE email=$1")
        .bind(first_run::ADMIN_LOGIN)
        .fetch_one(&f.pool)
        .await
        .unwrap();
    assert_eq!(
        stored, "admin",
        "the usable-password rule names the built-in admin"
    );
    drop((a, app));
    f.close().await;
}
