use web_topcoat as web;

#[test]
fn server_exports_are_available_at_the_crate_root() {
  let _: fn(Option<String>) -> axum::Router = web::server::router;
  let _: fn(Option<String>) -> axum::Router = web::server::__internal::prelude::router;
  let _: fn(Option<String>) -> axum::Router = web::prelude::web_topcoat_server_router;
  let _: fn(Option<String>) -> axum::Router = web::web_topcoat_server_router;
  let _ = web::server::serve;
  let _ = web::server::serve_on;
  let _ = web::web_topcoat_server_serve;
  let _ = web::web_topcoat_server_serve_on;
}

#[tokio::test]
async fn public_site_serves_developer_pages_and_pdf() {
  use {
    axum::{
      body::{
        Body,
        to_bytes,
      },
      http::{
        Request,
        StatusCode,
        header,
      },
    },
    tower::ServiceExt,
  };
  for (path, content_type, marker) in [
    ("/docs", "text/html", "Developer guide"),
    ("/presentation", "text/html", configuration::APP_NAME),
    ("/presentation.pdf", "application/pdf", "%PDF-"),
    ("/scripts/home-nav.js", "text/javascript", "aria-expanded"),
    ("/scripts/theme-toggle.js", "text/javascript", "data-theme"),
    ("/styles/home.css", "text/css", "--bg-cream"),
    ("/fonts/fraunces-normal.woff2", "font/woff2", "wOF2"),
    ("/fonts/inter-normal.woff2", "font/woff2", "wOF2"),
    ("/fonts/space-grotesk-normal.woff2", "font/woff2", "wOF2"),
    ("/fonts/instrument-serif-italic.woff2", "font/woff2", "wOF2"),
    ("/icons/favicon.svg", "image/svg+xml", "<svg"),
    ("/images/mark-on-light.svg", "image/svg+xml", "<svg"),
    ("/images/mark-on-dark.svg", "image/svg+xml", "<svg"),
    ("/images/lockup-horizontal-on-light.svg", "image/svg+xml", "<svg"),
    ("/images/lockup-horizontal-on-dark.svg", "image/svg+xml", "<svg"),
    ("/images/lockup-stacked-on-light.svg", "image/svg+xml", "<svg"),
    ("/images/lockup-stacked-on-dark.svg", "image/svg+xml", "<svg"),
    ("/images/wordmark-on-light.svg", "image/svg+xml", "<svg"),
    ("/images/wordmark-on-dark.svg", "image/svg+xml", "<svg"),
  ] {
    let response = web::server::router(None)
      .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
      .await
      .unwrap();
    assert_eq!(response.status(), StatusCode::OK, "{path}");
    assert!(
      response.headers()[header::CONTENT_TYPE]
        .to_str()
        .unwrap()
        .starts_with(content_type)
    );
    let body = to_bytes(response.into_body(), 2_000_000).await.unwrap();
    assert!(
      body.windows(marker.len()).any(|window| window == marker.as_bytes()),
      "{path}"
    );
  }
}

#[tokio::test]
async fn public_homepage_links_to_public_resources_without_private_search() {
  use {
    axum::{
      body::{
        Body,
        to_bytes,
      },
      http::{
        Request,
        StatusCode,
      },
    },
    tower::ServiceExt,
  };

  let response = web::server::router(None)
    .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
    .await
    .unwrap();
  assert_eq!(response.status(), StatusCode::OK);
  let html = String::from_utf8(to_bytes(response.into_body(), 2_000_000).await.unwrap().to_vec()).unwrap();

  assert!(html.contains("<main"));
  assert!(html.contains("id=\"menuOpenBtn\""));
  assert!(html.contains("aria-controls=\"mobileDrawer\""));
  assert!(html.contains("aria-expanded=\"false\""));
  assert!(html.contains("src=\"/scripts/home-nav.js\""));
  assert!(html.contains("src=\"/scripts/theme-toggle.js\""));
  assert!(html.contains("id=\"themeToggleBtn\""));
  assert!(html.contains("data-label-light=\"Switch to light theme\""));
  assert!(html.contains("prefers-color-scheme: dark"));
  assert!(html.contains("srcset=\"/images/lockup-horizontal-on-dark.svg\""));
  assert!(html.contains("srcset=\"/images/wordmark-on-dark.svg\""));
  assert!(html.contains("srcset=\"/images/lockup-stacked-on-dark.svg\""));
  assert!(html.contains("The memory layer for tools and teams."));
  assert!(!html.contains("href=\"/docs/connectors\""));
  assert!(html.contains("id=\"anatomy\""));
  assert!(html.contains("id=\"access\""));
  assert!(html.contains("id=\"context-types\""));
  assert!(html.contains("id=\"ledger\""));
  assert!(html.contains("id=\"run\""));
  assert!(html.contains("Say it once."));
  assert!(html.contains("Every chat at zero"));
  assert!(html.contains("NEXT · NOT SHIPPED"));
  assert!(html.contains("notes/internal/memory/decisions/"));
  assert!(!html.contains("If it speaks MCP, it can join."));
  let pipeline = html.split("id=\"pipeline\"").nth(1).expect("pipeline section");
  let pipeline = pipeline.split("</section>").next().expect("pipeline section end");
  assert!(pipeline.contains("data-pipeline-step=\"01\""));
  assert!(html.contains("class=\"nav-cluster\""));
  assert!(html.contains("class=\"topbar\""));
  assert!(html.contains("class=\"drawer-links\""));
  assert!(html.contains("href=\"/docs\""));
  assert!(html.contains("href=\"https://sot.craole.cc/presentation.pdf\""));
  assert!(!html.contains("href=\"/vault\""));
}

#[tokio::test]
async fn footer_links_follow_available_routes() {
  use {
    axum::{
      body::{
        Body,
        to_bytes,
      },
      http::{
        Request,
        StatusCode,
      },
    },
    tower::ServiceExt,
  };
  let router = web::server::router(Some("https://notes.example.test".into()));
  let notes = router
    .clone()
    .oneshot(Request::builder().uri("/notes").body(Body::empty()).unwrap())
    .await
    .unwrap();
  assert_eq!(notes.status(), StatusCode::OK);
  let response = router
    .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
    .await
    .unwrap();
  let html = String::from_utf8(to_bytes(response.into_body(), 2_000_000).await.unwrap().to_vec()).unwrap();
  let footer = html
    .split("<footer class=\"site-footer\"")
    .nth(1)
    .unwrap()
    .split("</footer>")
    .next()
    .unwrap();
  assert!(footer.contains("href=\"/notes\""));
  assert!(!footer.contains("href=\"/vault\""));
  assert!(footer.contains("Written in Rust"));
  if configuration::BUILD_REVISION_SHORT != "unknown" {
    assert!(footer.contains("class=\"footer-revision\""));
    assert!(footer.contains(configuration::BUILD_REVISION_SHORT));
    assert!(footer.contains(&format!("href=\"{}\"", configuration::REPOSITORY_COMMIT_URL)));
  }
  assert!(footer.contains("Rust-driven"));
  assert!(!footer.contains("Rust-powered"));
  assert!(!footer.contains("class=\"footer-email\""));
  assert!(footer.contains("id=\"footer-contact-form\""));
  assert!(footer.contains("data-mailto=\"mailto:hello@sourceoftruth.dev\""));
  assert!(footer.contains("</ul></div></div><div class=\"footer-contact\">"));
  assert!(footer.contains(
    "</form></div><div class=\"footer-social-bar\"><nav class=\"footer-social\" aria-label=\"Social links\""
  ));
  for (id, label) in [
    ("contact-name", "Name"),
    ("contact-email", "Your email"),
    ("contact-message", "Message"),
  ] {
    assert!(footer.contains(&format!("<label for=\"{id}\">{label}</label>")));
    assert!(footer.contains(&format!("id=\"{id}\"")));
  }
  let contact_links = footer
    .split("<nav class=\"footer-social\"")
    .nth(1)
    .unwrap()
    .split("</nav>")
    .next()
    .unwrap();
  assert_eq!(contact_links.matches("class=\"footer-social-btn\"").count(), 3);
  let mut previous = 0;
  for (href, label) in [
    (configuration::REPOSITORY_URL, "GitHub"),
    (configuration::FOOTER_DISCUSSIONS_URL, "Discussions"),
    (configuration::FOOTER_ISSUES_URL, "Report an issue"),
  ] {
    let item = contact_links[previous..].find(&format!("href=\"{href}\"")).unwrap() + previous;
    assert!(contact_links[item..].starts_with(&format!("href=\"{href}\" aria-label=\"{label}\"")));
    previous = item + 1;
  }
  for dead in [
    "#search",
    "#memory",
    "/docs/architecture",
    "/docs/connectors",
    "/changelog",
    "/rss.xml",
    "#x",
    "#discord",
  ] {
    assert!(!footer.contains(&format!("href=\"{dead}\"")), "{dead}");
  }
}
