use sot_native_consumer_fixture as web;

#[test]
fn consumer_sees_all_scopes() {
  assert_eq!(web::content::app::TITLE, "Source of Truth");
  assert_eq!(web::content::app::__internal::prelude::TITLE, web::content::app::TITLE);
  assert_eq!(web::content::app::prelude::APP_TITLE_COPY, web::content::app::TITLE);
  assert_eq!(
    web::content::__internal::prelude::APP_TITLE_COPY,
    web::content::app::TITLE
  );
  assert_eq!(web::content::APP_TITLE_COPY, web::content::app::TITLE);
  assert_eq!(web::content::prelude::CONTENT_APP_TITLE_COPY, web::content::app::TITLE);
  assert_eq!(
    web::__internal::prelude::CONTENT_APP_TITLE_COPY,
    web::content::app::TITLE
  );
  assert_eq!(web::CONTENT_APP_TITLE_COPY, web::content::app::TITLE);
  assert_eq!(web::prelude::WEB_CONTENT_APP_TITLE_COPY, web::content::app::TITLE);
  assert_eq!(web::WEB_CONTENT_APP_TITLE_COPY, web::content::app::TITLE);
  assert_eq!(web::WEB_CONTENT_LABEL, "parent");
  assert_eq!(web::WEB_CONTENT_APP_FROM_FILE_COPY, "native asset\n");
  assert_eq!(web::web_content_app_title_copy(), "Source of Truth");
}
