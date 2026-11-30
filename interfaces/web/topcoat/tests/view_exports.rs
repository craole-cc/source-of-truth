use sot_web_topcoat as web;

#[test]
fn view_hierarchy_preserves_shared_content_and_module_aliases() {
  let home = web::pages::home::TITLE;
  assert_eq!(web::pages::home::__internal::prelude::TITLE, home);
  assert_eq!(web::pages::home::prelude::HOME_TITLE, home);
  assert_eq!(web::_prelude::home::TITLE, home);
  assert_eq!(web::_prelude::web_topcoat_home::TITLE, home);
  assert_eq!(web::web_topcoat_home::TITLE, home);
  assert_eq!(web::prelude::web_topcoat_home::TITLE, home);
  assert_eq!(web::web_topcoat_notes::TITLE, web::pages::notes::TITLE);
  assert_eq!(web::pages::notes::prelude::NOTES_TITLE, web::pages::notes::TITLE);
  assert_eq!(
    web::web_topcoat_shared::ROUTE_STYLESHEET,
    web::pages::shared::ROUTE_STYLESHEET
  );
}

#[test]
fn view_hierarchy_exports_topcoat_definitions() {
  let route = web::pages::shared::ROUTE_TAILWIND;
  assert_eq!(web::pages::shared::__internal::prelude::ROUTE_TAILWIND, route);
  assert_eq!(web::pages::shared::prelude::SHARED_ROUTE_TAILWIND, route);
  assert_eq!(web::__internal::prelude::PAGES_SHARED_ROUTE_TAILWIND, route);
  assert_eq!(web::prelude::WEB_TOPCOAT_PAGES_SHARED_ROUTE_TAILWIND, route);
  assert_eq!(web::WEB_TOPCOAT_PAGES_SHARED_ROUTE_TAILWIND, route);
  let _ = web::pages::home::prelude::home_view;
  let _ = web::web_topcoat_pages_home_view;
  let _ = web::web_topcoat_pages_notes_view;
}
