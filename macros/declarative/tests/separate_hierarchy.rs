#[sot_macros::exports(prefix = "web", root = "tests/fixtures/separate")]
mod web {
  pub mod content;
}

#[test]
fn separate_files_generate_the_hierarchy() {
  assert_eq!(web::content::app::TITLE, "Source of Truth");
  assert_eq!(web::content::app::__internal::prelude::TITLE, web::content::app::TITLE);
  assert_eq!(web::content::app::prelude::APP_TITLE_COPY, web::content::app::TITLE);
  assert_eq!(
    web::content::__internal::prelude::APP_TITLE_COPY,
    web::content::app::TITLE
  );
  assert_eq!(web::content::prelude::CONTENT_APP_TITLE_COPY, web::content::app::TITLE);
  assert_eq!(
    web::__internal::prelude::CONTENT_APP_TITLE_COPY,
    web::content::app::TITLE
  );
  assert_eq!(web::prelude::WEB_CONTENT_APP_TITLE_COPY, web::content::app::TITLE);
  assert_eq!(web::WEB_CONTENT_APP_TITLE_COPY, web::content::app::TITLE);
  assert_eq!(web::WEB_CONTENT_APP_FROM_FILE_COPY, "separate-file asset\n");
  assert_eq!(web::web_content_app_title_copy(), web::content::app::TITLE);
  let _: web::WebContentAppExampleCopy = web::content::app::Example;
}
