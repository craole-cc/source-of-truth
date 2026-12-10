use sot_web_topcoat as web;

#[test]
fn error_exports_remain_available() {
  let _: Option<web::error::Error> = None;
  let _: Option<web::prelude::WebTopcoatError> = None;
  let _: Option<web::error::Report<()>> = None;
  let _: Option<web::error::Result<()>> = None;
  let _: Option<web::prelude::WebTopcoatReport<()>> = None;
  let _: Option<web::prelude::WebTopcoatResult<()>> = None;
}
