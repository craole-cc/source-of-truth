pub mod content;
include!(concat!(env!("OUT_DIR"), "/root.rs"));

#[cfg(test)]
mod tests {
  #[test]
  fn names_follow_separate_files() {
    assert_eq!(crate::content::app::TITLE, "Source of Truth");
    assert_eq!(crate::content::app::prelude::APP_TITLE_COPY, crate::content::app::TITLE);
    assert_eq!(
      crate::content::__internal::prelude::APP_TITLE_COPY,
      crate::content::app::TITLE
    );
    assert_eq!(
      crate::__internal::prelude::CONTENT_APP_TITLE_COPY,
      crate::content::app::TITLE
    );
    assert_eq!(crate::prelude::WEB_CONTENT_APP_TITLE_COPY, crate::content::app::TITLE);
    assert_eq!(crate::WEB_CONTENT_APP_TITLE_COPY, crate::content::app::TITLE);
  }
}
