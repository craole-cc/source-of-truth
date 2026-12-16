use crate::__internal::prelude::*;
export_module!(assets);

//~@ Documentation
pub const PRESENTATION_DOCS_PAGE: &str = include_str!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../documentation/presentation/docs.html"
));
pub const PRESENTATION_PAGE: &str = include_str!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../documentation/presentation/index.html"
));
pub const PRESENTATION_PDF: &[u8] = include_bytes!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../documentation/presentation/export.pdf"
));

//~@ Fonts
pub const FONT_FRAUNCES_NORMAL: &[u8] = include_bytes!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/fonts/fraunces-normal.woff2"
));
pub const FONT_FRAUNCES_ITALIC: &[u8] = include_bytes!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/fonts/fraunces-italic.woff2"
));
pub const FONT_INTER_NORMAL: &[u8] = include_bytes!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/fonts/inter-normal.woff2"
));
pub const FONT_PLUS_JAKARTA_SANS_NORMAL: &[u8] = include_bytes!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/fonts/plus-jakarta-sans-normal.woff2"
));
pub const FONT_LILEX_NORMAL: &[u8] = include_bytes!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/fonts/lilex-normal.woff2"
));
pub const FONT_SPACE_GROTESK_NORMAL: &[u8] = include_bytes!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/fonts/space-grotesk-normal.woff2"
));
pub const FONT_INSTRUMENT_SERIF_ITALIC: &[u8] = include_bytes!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/fonts/instrument-serif-italic.woff2"
));

//~@ Icons
pub const FAVICON: &str = include_str!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/icon/favicon.svg"
));
pub const ICON: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/images/icon/icon.svg"));
pub const ICON_SYMBOLIC: &str = include_str!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/icon/icon-symbolic.svg"
));
pub const FAVICON_ICO: &[u8] = include_bytes!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/icon/favicon.ico"
));
pub const APPLE_TOUCH_ICON: &[u8] = include_bytes!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/icon/apple-touch-icon.png"
));
pub const ICON_192: &[u8] = include_bytes!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/icon/icon-192.png"
));
pub const ICON_512: &[u8] = include_bytes!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/icon/icon-512.png"
));
pub const ICON_1024: &[u8] = include_bytes!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/icon/icon-1024.png"
));
pub const ICON_MASKABLE_512: &[u8] = include_bytes!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/icon/icon-maskable-512.png"
));

//~@ Logos
pub const MARK: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/images/logo/mark.svg"));
pub const MARK_MONO: &str = include_str!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/logo/mark-mono.svg"
));
pub const MARK_ON_LIGHT: &str = include_str!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/logo/mark-on-light.svg"
));
pub const MARK_ON_DARK: &str = include_str!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/logo/mark-on-dark.svg"
));
pub const MARK_LOADING: &str = include_str!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/logo/mark-loading.svg"
));
pub const WORDMARK: &str = include_str!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/logo/wordmark.svg"
));
pub const WORDMARK_MONO: &str = include_str!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/logo/wordmark-mono.svg"
));
pub const WORDMARK_ON_LIGHT: &str = include_str!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/logo/wordmark-on-light.svg"
));
pub const WORDMARK_ON_DARK: &str = include_str!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/logo/wordmark-on-dark.svg"
));
pub const LOCKUP_HORIZONTAL: &str = include_str!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/logo/lockup-horizontal.svg"
));
pub const LOCKUP_HORIZONTAL_MONO: &str = include_str!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/logo/lockup-horizontal-mono.svg"
));
pub const LOCKUP_HORIZONTAL_ON_LIGHT: &str = include_str!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/logo/lockup-horizontal-on-light.svg"
));
pub const LOCKUP_HORIZONTAL_ON_DARK: &str = include_str!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/logo/lockup-horizontal-on-dark.svg"
));
pub const LOCKUP_STACKED: &str = include_str!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/logo/lockup-stacked.svg"
));
pub const LOCKUP_STACKED_MONO: &str = include_str!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/logo/lockup-stacked-mono.svg"
));
pub const LOCKUP_STACKED_ON_LIGHT: &str = include_str!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/logo/lockup-stacked-on-light.svg"
));
pub const LOCKUP_STACKED_ON_DARK: &str = include_str!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/logo/lockup-stacked-on-dark.svg"
));

//~@ Scripts
pub const HOME_NAV_JS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/scripts/home-nav.js"));
pub const THEME_TOGGLE_JS: &str = include_str!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/scripts/theme-toggle.js"
));
pub const VAULT_STATUS_JS: &str = include_str!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/scripts/vault-status.js"
));

//~@ Social
pub const SOCIAL_PREVIEW_SVG: &str = include_str!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/social/social-preview.svg"
));
pub const SOCIAL_PREVIEW_PNG: &[u8] = include_bytes!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/social/social-preview.png"
));
pub const AVATAR: &[u8] = include_bytes!(concat!(
  env!("CARGO_MANIFEST_DIR"),
  "/../assets/images/social/avatar.png"
));

//~@ Styles
pub const APP_CSS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/styles/app.css"));
pub const HOME_CSS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/styles/home.css"));
pub const NOTES_CSS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/styles/notes.css"));
pub const VAULT_CSS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/styles/vault.css"));
