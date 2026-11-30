use sot_web_topcoat as web;

#[test]
fn error_exports_remain_available() {
  let _: Option<web::error::Error> = None;
  let _: Option<web::error::_prelude::Error> = None;
  let _: Option<web::_prelude::Error> = None;
  let _: Option<web::error::prelude::WebTopcoatError> = None;
  let _: Option<web::prelude::WebTopcoatError> = None;
  let _: Option<web::Error> = None;
}
