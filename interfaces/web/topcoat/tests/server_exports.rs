use sot_web_topcoat as web;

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
    ("/presentation", "text/html", "Source of Truth"),
    ("/presentation.pdf", "application/pdf", "%PDF-"),
    ("/scripts/home-nav.js", "text/javascript", "aria-expanded"),
    ("/scripts/theme-toggle.js", "text/javascript", "data-theme"),
    ("/styles/home.css", "text/css", "--bg-cream"),
    ("/fonts/fraunces-normal.woff2", "font/woff2", "wOF2"),
    ("/fonts/inter-normal.woff2", "font/woff2", "wOF2"),
    ("/fonts/space-grotesk-normal.woff2", "font/woff2", "wOF2"),
    ("/fonts/instrument-serif-italic.woff2", "font/woff2", "wOF2"),
    ("/icons/favicon.svg", "image/svg+xml", "<svg"),
    ("/images/sot-mark-on-light.svg", "image/svg+xml", "<svg"),
    ("/images/sot-mark-on-dark.svg", "image/svg+xml", "<svg"),
    ("/images/sot-lockup-horizontal-on-light.svg", "image/svg+xml", "<svg"),
    ("/images/sot-lockup-horizontal-on-dark.svg", "image/svg+xml", "<svg"),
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
  assert!(html.contains("srcset=\"/images/sot-lockup-horizontal-on-dark.svg\""));
  assert!(html.contains("id=\"example\""));
  assert!(html.contains("Say it once."));
  assert!(html.contains("Every conversation starts from zero."));
  assert!(html.contains("NEXT · NOT SHIPPED"));
  assert!(html.contains("library/internal/memory/decisions/"));
  assert!(!html.contains("If it speaks MCP, it can join."));
  let route = html.split("id=\"note-to-tool\"").nth(1).expect("route section");
  let route = route.split("</section>").next().expect("route section end");
  assert!(route.contains("id=\"workflow\""));
  assert!(html.contains("class=\"nav-cluster\""));
  assert!(html.contains("class=\"topbar\""));
  assert!(html.contains("class=\"drawer-links\""));
  assert!(html.contains("href=\"/docs\""));
  assert!(html.contains("href=\"/presentation.pdf\""));
  assert!(!html.contains("href=\"/vault\""));
}
