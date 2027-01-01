//! Who may reach what, exercised through the real router: the signed-in owner,
//! and nobody else.
use axum::body::Body;
use axum::http::{Request, StatusCode};
use memview::config::{AuthConfig, Config};
use memview::state::AppState;
use tower::ServiceExt;

/// A server with auth ON — without it every request is the local owner and the
/// distinction under test does not exist.
fn app(dir: &std::path::Path) -> AppState {
    app_at(dir, "https://nextcloud.example")
}

/// The same, signing in against the Nextcloud at `nc`.
fn app_at(dir: &std::path::Path, nc: &str) -> AppState {
    let cfg = Config {
        memory_dir: dir.join("corpus").to_string_lossy().into_owned(),
        bind_addr: "127.0.0.1:0".into(),
        auth: Some(AuthConfig {
            session_secret: "test-secret-not-a-real-key".into(),
            nc_base_url: nc.into(),
            nc_internal_url: None,
            nc_client_id: "id".into(),
            nc_client_secret: "secret".into(),
            nc_redirect_uri: "https://memview.example/auth/callback".into(),
            allowed_users: vec!["user".into()],
        }),
        static_dir: None,
        agents_file: None,
        subjects_file: None,
    };
    AppState::new(cfg, reqwest::Client::new())
}

async fn status(state: &AppState, path: &str, header: Option<(&str, &str)>) -> StatusCode {
    let mut req = Request::builder().uri(path);
    if let Some((name, value)) = header {
        req = req.header(name, value);
    }
    memview::routes::router(state.clone())
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .expect("response")
        .status()
}

/// A corpus of one memory that declares the session which wrote it, plus a
/// roster in which that session is a named agent.
fn corpus_with_an_origin(dir: &std::path::Path) -> String {
    std::fs::create_dir_all(dir.join("corpus")).expect("corpus dir");
    std::fs::write(dir.join("corpus/MEMORY.md"), "# Memory index\n").expect("index");
    std::fs::write(
        dir.join("corpus/project_alpha.md"),
        "---\nname: project_alpha\nmetadata:\n  originSessionId: s1\n---\n\nBody.\n",
    )
    .expect("memory");
    let agents = memview::agents::Agents {
        generated: "2026-08-01T00:00:00Z".into(),
        agents: vec![memview::agents::Agent {
            name: "builder".into(),
            sessions: ["s1".to_string()].into_iter().collect(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let path = dir.join("agents.json");
    agents.save(&path).expect("roster");
    path.to_string_lossy().into_owned()
}

/// The owner's cookie, signed the way the real login does.
fn owner_cookie(secret: &str) -> String {
    let user = memview::session::UserSession {
        user_id: "user".into(),
        display_name: "User".into(),
    };
    format!(
        "{}={}",
        memview::session::COOKIE_NAME,
        memview::session::create_session(secret, &user)
    )
}

async fn body_of(state: &AppState, path: &str, header: (&str, String)) -> String {
    let res = memview::routes::router(state.clone())
        .oneshot(
            Request::builder()
                .uri(path)
                .header(header.0, header.1)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("response");
    assert_eq!(res.status(), StatusCode::OK, "{path}");
    let bytes = axum::body::to_bytes(res.into_body(), 1 << 20)
        .await
        .expect("body");
    String::from_utf8(bytes.to_vec()).expect("utf8")
}

#[tokio::test]
async fn the_owner_sees_which_agent_wrote_a_memory() {
    let dir = tempfile::tempdir().expect("tempdir");
    let agents_file = corpus_with_an_origin(dir.path());
    let mut state = app(dir.path());
    // `app` builds a config with no roster; this test is about resolving one.
    let mut cfg = (*state.cfg).clone();
    cfg.agents_file = Some(agents_file);
    let secret = cfg.auth.as_ref().expect("auth").session_secret.clone();
    state.cfg = std::sync::Arc::new(cfg);

    let owner = body_of(
        &state,
        "/api/memory/project_alpha",
        ("cookie", owner_cookie(&secret)),
    )
    .await;
    // The name is the whole point: a uuid says which session, not which agent.
    assert!(owner.contains(r#""written_by":"builder""#), "{owner}");
}

#[tokio::test]
async fn a_memory_whose_session_has_no_name_is_nobodys() {
    // A memory outlives the transcript that wrote it. An id says nothing to a
    // reader, and crediting whichever agent sorts first would be false.
    let dir = tempfile::tempdir().expect("tempdir");
    corpus_with_an_origin(dir.path());
    std::fs::write(
        dir.path().join("corpus/project_alpha.md"),
        "---\nname: project_alpha\nmetadata:\n  originSessionId: s-pruned\n---\n\nBody.\n",
    )
    .expect("memory");
    let mut state = app(dir.path());
    let mut cfg = (*state.cfg).clone();
    cfg.agents_file = Some(
        dir.path()
            .join("agents.json")
            .to_string_lossy()
            .into_owned(),
    );
    let secret = cfg.auth.as_ref().expect("auth").session_secret.clone();
    state.cfg = std::sync::Arc::new(cfg);

    let owner = body_of(
        &state,
        "/api/memory/project_alpha",
        ("cookie", owner_cookie(&secret)),
    )
    .await;
    assert!(owner.contains(r#""written_by":null"#), "{owner}");
}

#[tokio::test]
async fn no_credential_reaches_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(dir.path().join("corpus")).expect("corpus dir");
    std::fs::write(dir.path().join("corpus/MEMORY.md"), "# Memory index\n").expect("index");
    let state = app(dir.path());

    for path in [
        "/api/me",
        "/api/index",
        "/api/overview",
        "/api/subject/project",
        "/api/memory/project_alpha",
        "/api/search?q=x",
        "/api/session/x",
        "/api/work?q=x",
    ] {
        assert_eq!(
            status(&state, path, None).await,
            StatusCode::UNAUTHORIZED,
            "{path}",
        );
    }
}

/// There is no public share link any more. A link handed out before it went
/// still sends its token, and the token opens nothing.
#[tokio::test]
async fn a_share_token_is_no_credential() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(dir.path().join("corpus")).expect("corpus dir");
    std::fs::write(dir.path().join("corpus/MEMORY.md"), "# Memory index\n").expect("index");
    let state = app(dir.path());

    assert_eq!(
        status(&state, "/api/overview", Some(("X-Share-Token", "a-token"))).await,
        StatusCode::UNAUTHORIZED,
    );
    assert_eq!(
        status(&state, "/api/share", None).await,
        StatusCode::NOT_FOUND,
        "the management endpoint is gone, not merely guarded"
    );
}

/// A callback that a browser is SENT to must answer in HTML.
///
/// `/auth/callback` is a navigation target — nothing calls it as an API — and
/// `AppError` renders as `{"error":"…"}`. In `tasks`, the same code on the same
/// provider put a raw JSON object on a phone screen, and a recoverable "try
/// again" read as the application being broken. The sentence was right the whole
/// time; only its content type was wrong.
#[tokio::test]
async fn a_failed_sign_in_answers_the_browser_in_html_not_json() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(dir.path().join("corpus")).expect("corpus dir");
    std::fs::write(dir.path().join("corpus/MEMORY.md"), "# Memory index\n").expect("index");
    let state = app(dir.path());

    // Neither a URL state nor a pending cookie: the flow cannot be identified,
    // which is exactly what Nextcloud produces when it loses the state and the
    // cookie has expired too.
    let res = memview::routes::router(state)
        .oneshot(
            Request::builder()
                .uri("/auth/callback?code=abc")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("response");

    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    let kind = res
        .headers()
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    assert!(kind.starts_with("text/html"), "answered as {kind:?}");

    let body = axum::body::to_bytes(res.into_body(), 64 * 1024)
        .await
        .expect("body");
    let page = String::from_utf8_lossy(&body);
    // Non-vacuity: an empty 401 would also not be JSON.
    assert!(page.contains("Sign-in did not finish"), "{page}");
    assert!(
        page.contains("/login"),
        "a dead end is not a recovery: {page}"
    );
    assert!(!page.contains("\"error\""), "still JSON-shaped: {page}");
}

/// A whole sign-in, against a stand-in Nextcloud that grants any code. A cookie
/// set at `Path=/` is removed only by a removal at `Path=/`. Without one, the
/// browser scopes the removal to the request's directory — `/auth` for the
/// callback — and the cookie it meant to drop stays.
#[tokio::test]
async fn signing_in_and_out_removes_each_cookie_where_it_was_set() {
    use axum::Json;
    use axum::http::header;
    use axum::response::Response;
    use axum::routing::{get, post};

    let nc = axum::Router::new()
        .route(
            "/index.php/apps/oauth2/api/v1/token",
            post(|| async { Json(serde_json::json!({ "access_token": "token" })) }),
        )
        .route(
            "/ocs/v2.php/cloud/user",
            get(|| async {
                Json(serde_json::json!({ "ocs": { "data": { "id": "user", "displayname": "User" } } }))
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, nc).await.unwrap() });
    let dir = tempfile::tempdir().expect("tempdir");
    let app = memview::routes::router(app_at(dir.path(), &format!("http://{addr}")));
    let send = async |req: Request<Body>| app.clone().oneshot(req).await.unwrap();
    let cookie_line = |res: &Response, name: &str| {
        res.headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|v| v.to_str().unwrap().to_owned())
            .find(|l| l.starts_with(&format!("{name}=")))
            .unwrap_or_else(|| panic!("no Set-Cookie for {name}: {:?}", res.headers()))
    };
    let pair =
        |res: &Response, name: &str| cookie_line(res, name).split(';').next().unwrap().to_owned();
    let assert_removed_at_root = |res: &Response, name: &str| {
        let dropped = cookie_line(res, name);
        assert!(dropped.contains("Max-Age=0"), "{dropped}");
        assert!(
            dropped.contains("Path=/"),
            "removed where it was set: {dropped}"
        );
    };

    let login = send(Request::get("/login").body(Body::empty()).unwrap()).await;
    let signin = pair(&login, "signin");
    let to_nc = login.headers()[header::LOCATION].to_str().unwrap();
    let state = url::Url::parse(to_nc)
        .unwrap()
        .query_pairs()
        .find(|(k, _)| k == "state")
        .map(|(_, v)| v.into_owned())
        .expect("the authorize URL carries a state");

    let back = send(
        Request::get(format!("/auth/callback?code=granted&state={state}"))
            .header(header::COOKIE, &signin)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert!(back.status().is_redirection(), "{}", back.status());
    assert_removed_at_root(&back, "signin");
    let session = pair(&back, memview::session::COOKIE_NAME);

    let out = send(
        Request::post("/logout")
            .header(header::COOKIE, &session)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(out.status(), StatusCode::NO_CONTENT);
    assert_removed_at_root(&out, memview::session::COOKIE_NAME);
}

/// The index as the client reads it: the rendered page and the corpus size.
#[tokio::test]
async fn the_index_answers_its_page_and_the_corpus_size() {
    let dir = tempfile::tempdir().expect("tempdir");
    corpus_with_an_origin(dir.path());
    let state = app(dir.path());
    let secret = state
        .cfg
        .auth
        .as_ref()
        .expect("auth")
        .session_secret
        .clone();

    let body = body_of(&state, "/api/index", ("cookie", owner_cookie(&secret))).await;
    let page: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert!(
        page["html"]
            .as_str()
            .is_some_and(|h| h.contains("Memory index")),
        "{body}"
    );
    assert_eq!(page["count"], 1, "{body}");
}
