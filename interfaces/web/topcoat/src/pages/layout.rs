//! Shared page shells and site chrome.
use crate::__internal::prelude::*;

/// Public sign-in state for the header avatar: `Some(SignedInState::In)`
/// signed in, `Some(SignedInState::Out)` signed out (sign-in available
/// on this router), `None` where no sign-in exists (the avatar stays an
/// inert button). The public router's middleware inserts it per
/// request; routers without that layer simply never carry it.
#[derive(Clone, Default)]
pub(crate) struct SignedIn(pub Option<SignedInState>);

/// Who the header avatar represents.
///
/// `In` carries the member's display label; `None` there is the
/// site owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SignedInState {
  /// Signed out: the avatar menu offers Profile, Settings, and
  /// Sign in. The sign-in methods themselves live on `/login`.
  Out,
  /// Signed in: the avatar menu offers Profile, Settings, and
  /// Sign out.
  In(Option<String>),
}

/// The sign-in state carried by a request's extensions, if the public
/// router's middleware inserted one.
pub(crate) fn signed_in_from(extensions: &axum::http::Extensions) -> Option<SignedInState> {
  extensions.get::<SignedIn>().and_then(|signed| signed.0.clone())
}

pub fn layout<'a>(
  cx: &'a Cx,
  title: &'a str,
  description: Option<&'a str>,
  stylesheet: &'a str,
  body_class: &'a str,
  child: impl View + 'a,
) -> impl View + 'a {
  layout_with_refresh(cx, title, description, stylesheet, body_class, None, child)
}

pub fn layout_with_refresh<'a>(
  cx: &'a Cx,
  title: &'a str,
  description: Option<&'a str>,
  stylesheet: &'a str,
  body_class: &'a str,
  refresh_seconds: Option<u16>,
  child: impl View + 'a,
) -> impl View + 'a {
  let child = Child::new(child);
  let browser_title = browser_title(title);
  view! {
      <!DOCTYPE html>
      <html lang="en">
          <head>
              <meta charset="utf-8">
              <meta name="viewport" content="width=device-width, initial-scale=1">
              if let Some(description) = description {
                  <meta name="description" content=(description)>
              }
              if let Some(seconds) = refresh_seconds {
                  <meta http-equiv="refresh" content=(seconds.to_string())>
              }
              <title>(browser_title.as_str())</title>
              <link rel="icon" type="image/svg+xml" href="/icons/favicon.svg">
              <link rel="stylesheet" href=(SHARED_STYLESHEET_ROUTE)>
              <link rel="stylesheet" href=(stylesheet)>
              <link rel="stylesheet" href=(SHARED_TAILWIND_ROUTE)>
              <script src=(SHARED_THEME_SCRIPT_ROUTE)></script>
          </head>
          <body class=(body_class)>(child)</body>
      </html>
  }
}

pub(crate) fn browser_title(title: &str) -> String {
  format!("{} - {title}", configuration::APP_SHORT)
}

pub(crate) fn site_header(cx: &Cx, notes_available: bool, private_session: bool) -> Child<'_> {
  site_header_signed_in(cx, notes_available, private_session, None)
}

pub(crate) fn site_header_signed_in(
  cx: &Cx,
  notes_available: bool,
  private_session: bool,
  signed_in: Option<SignedInState>,
) -> Child<'_> {
  Child::new(view! {
      <header class="topbar">
          <div class="topbar-inner">
              <a class="brand" href="/" aria-label=(home_content::BRAND)>
                  <picture class="brand-desktop">
                      <source
                          data-theme-logo="dark"
                          media="(prefers-color-scheme: dark)"
                          srcset="/images/lockup-horizontal-on-dark.svg"
                      >
                      <img
                          src="/images/lockup-horizontal-on-light.svg"
                          alt=(home_content::BRAND)
                      >
                  </picture>
                  <picture class="brand-mobile">
                      <source
                          data-theme-logo="dark"
                          media="(prefers-color-scheme: dark)"
                          srcset="/images/wordmark-on-dark.svg"
                      >
                      <img
                          src="/images/wordmark-on-light.svg"
                          alt=(home_content::BRAND)
                      >
                  </picture>
              </a>
              (topbar_nav(cx, notes_available, private_session, false, signed_in.clone()))
              <button
                  class="menu-btn"
                  id="menuOpenBtn"
                  type="button"
                  aria-expanded="false"
                  aria-controls="mobileDrawer"
                  aria-label=(home_content::NAV_LABEL_OPEN)
              >
                  <svg viewBox="0 0 20 20" fill="none" aria-hidden="true">
                      <path
                          d="M3.5 5.5H16.5M3.5 10H16.5M3.5 14.5H16.5"
                          stroke="currentColor"
                          stroke-width="1.7"
                          stroke-linecap="round"
                      ></path>
                  </svg>
              </button>
          </div>
          (topbar_nav(cx, notes_available, private_session, true, signed_in))
      </header>
  })
}

fn topbar_private_links(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <a
          class="nav-item"
          href=(vault_search_content::ROUTE)
          aria-label=(home_content::TOPBAR_SEARCH_LABEL)
      >
          <svg viewBox="0 0 20 20" fill="none" aria-hidden="true">
              <circle
                  cx="9"
                  cy="9"
                  r="5.5"
                  stroke="currentColor"
                  stroke-width="1.7"
              ></circle>
              <path
                  d="M13.2 13.2L17 17"
                  stroke="currentColor"
                  stroke-width="1.7"
                  stroke-linecap="round"
              ></path>
          </svg>
          <span>(home_content::TOPBAR_SEARCH_LABEL)</span>
      </a>
      <a
          class="nav-item"
          href="/"
          aria-label=(vault_search_content::HOME_LINK)
      >
          <svg viewBox="0 0 20 20" fill="none" aria-hidden="true">
              <path
                  d="M4 9.5 10 4.5l6 5M5.5 8.5V16h9V8.5"
                  stroke="currentColor"
                  stroke-width="1.6"
                  stroke-linecap="round"
                  stroke-linejoin="round"
              ></path>
          </svg>
          <span>(vault_search_content::HOME_LINK)</span>
      </a>
      <a
          class="nav-item"
          href=(vault_search_content::ADOPT_ROUTE)
          aria-label=(vault_search_content::ADOPT_LABEL)
      >
          <svg viewBox="0 0 20 20" fill="none" aria-hidden="true">
              <path
                  d="M10 3.5V11m0 0 3-3m-3 3-3-3M4.5 13v2.5a1 1 0 0 0 1 1h9a1 1 0 0 0 1-1V13"
                  stroke="currentColor"
                  stroke-width="1.6"
                  stroke-linecap="round"
                  stroke-linejoin="round"
              ></path>
          </svg>
          <span>(vault_search_content::ADOPT_LABEL)</span>
      </a>
      <a
          class="nav-item"
          href=(vault_search_content::CONNECT_ROUTE)
          aria-label=(vault_search_content::CONNECT_LABEL)
      >
          <svg viewBox="0 0 20 20" fill="none" aria-hidden="true">
              <path
                  d="M7 3.5v3.5M13 3.5v3.5M5.5 7h9v2.5a4.5 4.5 0 0 1-9 0zM10 14v2.5"
                  stroke="currentColor"
                  stroke-width="1.6"
                  stroke-linecap="round"
                  stroke-linejoin="round"
              ></path>
          </svg>
          <span>(vault_search_content::CONNECT_LABEL)</span>
      </a>
  })
}

fn topbar_nav(
  cx: &Cx,
  notes_available: bool,
  private_session: bool,
  mobile: bool,
  signed_in: Option<SignedInState>,
) -> Child<'_> {
  let class = if mobile { "mobile-drawer" } else { "nav-cluster" };
  let id = if mobile { "mobileDrawer" } else { "desktopNav" };
  let label = if mobile {
    home_content::DRAWER_NAV_LABEL
  } else {
    home_content::DESKTOP_NAV_LABEL
  };
  Child::new(view! {
      <nav class=(class) id=(id) aria-label=(label)>
          <span class="drawer-links">
              if private_session {
                  (topbar_private_links(cx))
              }
              if !private_session {
                  <a
                      class="nav-item"
                      href="/create-your-vault"
                      aria-label=(home_content::TOPBAR_CREATE_LABEL)
                  >
                      <svg viewBox="0 0 20 20" fill="none" aria-hidden="true">
                          <circle
                              cx="10"
                              cy="10"
                              r="7.5"
                              stroke="currentColor"
                              stroke-width="1.6"
                              stroke-linecap="round"
                          ></circle>
                          <path
                              d="M10 6.5v7M6.5 10h7"
                              stroke="currentColor"
                              stroke-width="1.6"
                              stroke-linecap="round"
                          ></path>
                      </svg>
                      <span>(home_content::TOPBAR_CREATE_LABEL)</span>
                  </a>
              }
              if notes_available {
                  <a
                      class="nav-item"
                      href="/notes"
                      aria-label=(home_content::TOPBAR_MEMORY_LABEL)
                  >
                      <svg viewBox="0 0 20 20" fill="none" aria-hidden="true">
                          <path
                              d="M10 4.2C8.4 2.8 5.6 3.2 4.8 5.1C3.3 5.5 2.5 7 2.9 8.6C2.3 9.7 2.5 11.2 3.5 12C3.3 13.7 4.6 15.3 6.3 15.5C7.1 16.4 8.6 16.6 10 15.8V4.2Z"
                              stroke="currentColor"
                              stroke-width="1.6"
                              stroke-linejoin="round"
                          ></path>
                          <path
                              d="M10 4.2C11.6 2.8 14.4 3.2 15.2 5.1C16.7 5.5 17.5 7 17.1 8.6C17.7 9.7 17.5 11.2 16.5 12C16.7 13.7 15.4 15.3 13.7 15.5C12.9 16.4 11.4 16.6 10 15.8"
                              stroke="currentColor"
                              stroke-width="1.6"
                              stroke-linejoin="round"
                          ></path>
                          <path
                              d="M6.8 7.5C7.5 7.5 8.1 8 8.1 8.7M13.2 7.5C12.5 7.5 11.9 8 11.9 8.7M6.3 11.5C7.1 11.5 7.7 11 8 10.4M13.7 11.5C12.9 11.5 12.3 11 12 10.4"
                              stroke="currentColor"
                              stroke-width="1.5"
                              stroke-linecap="round"
                          ></path>
                      </svg>
                      <span>(home_content::TOPBAR_MEMORY_LABEL)</span>
                  </a>
              }
              <a
                  class="nav-item"
                  href="/docs"
                  aria-label=(home_content::TOPBAR_DOCS_LABEL)
              >
                  <svg viewBox="0 0 20 20" fill="none" aria-hidden="true">
                      <path
                          d="M3.5 4.5C3.5 3.95 3.95 3.5 4.5 3.5H8.5C9.33 3.5 10 4.17 10 5V16.5C10 15.67 9.33 15 8.5 15H4.5C3.95 15 3.5 14.55 3.5 14V4.5Z"
                          stroke="currentColor"
                          stroke-width="1.6"
                          stroke-linejoin="round"
                      ></path>
                      <path
                          d="M16.5 4.5C16.5 3.95 16.05 3.5 15.5 3.5H11.5C10.67 3.5 10 4.17 10 5V16.5C10 15.67 10.67 15 11.5 15H15.5C16.05 15 16.5 14.55 16.5 14V4.5Z"
                          stroke="currentColor"
                          stroke-width="1.6"
                          stroke-linejoin="round"
                      ></path>
                  </svg>
                  <span>(home_content::TOPBAR_DOCS_LABEL)</span>
              </a>
          </span>
          <span class="nav-utilities">(topbar_actions(cx, mobile, signed_in))</span>
      </nav>
  })
}

fn topbar_actions(cx: &Cx, mobile: bool, signed_in: Option<SignedInState>) -> Child<'_> {
  Child::new(view! {
      <span class="nav-divider" aria-hidden="true"></span>
      <a
          class="icon-btn"
          href=(home_content::REPOSITORY_URL)
          aria-label=(home_content::TOPBAR_GITHUB_LABEL)
          title=(home_content::TOPBAR_GITHUB_LABEL)
      >
          <svg viewBox="0 0 20 20" fill="currentColor" aria-hidden="true">
              <path
                  fill-rule="evenodd"
                  clip-rule="evenodd"
                  d="M10 1.8C5.47 1.8 1.8 5.47 1.8 10C1.8 13.62 4.15 16.7 7.41 17.78C7.82 17.85 7.97 17.6 7.97 17.39C7.97 17.2 7.96 16.69 7.96 16.02C5.68 16.51 5.2 14.92 5.2 14.92C4.83 13.97 4.29 13.72 4.29 13.72C3.55 13.21 4.35 13.22 4.35 13.22C5.17 13.28 5.6 14.06 5.6 14.06C6.33 15.31 7.51 14.95 7.99 14.74C8.06 14.21 8.28 13.85 8.51 13.65C6.69 13.44 4.78 12.74 4.78 9.6C4.78 8.7 5.1 7.97 5.63 7.4C5.54 7.19 5.26 6.36 5.71 5.23C5.71 5.23 6.4 5.01 7.96 6.07C8.62 5.89 9.31 5.8 10 5.8C10.69 5.8 11.38 5.89 12.04 6.07C13.6 5.01 14.29 5.23 14.29 5.23C14.74 6.36 14.46 7.19 14.37 7.4C14.9 7.97 15.22 8.7 15.22 9.6C15.22 12.75 13.3 13.44 11.48 13.64C11.77 13.89 12.03 14.39 12.03 15.16C12.03 16.26 12.02 17.14 12.02 17.39C12.02 17.61 12.17 17.86 12.59 17.78C15.85 16.69 18.2 13.62 18.2 10C18.2 5.47 14.53 1.8 10 1.8Z"
              ></path>
          </svg>
      </a>
      (theme_toggle(cx, mobile))
      (avatar_link(cx, signed_in))
  })
}

/// The header avatar menu (public router only).
///
/// Both states offer Profile and Settings; the last item is Sign
/// in when signed out and Sign out when signed in. Signed in also
/// shows who it is (members see their initials and name).
/// Elsewhere it stays an inert button.
fn avatar_link(cx: &Cx, signed_in: Option<SignedInState>) -> Child<'_> {
  match signed_in {
    Some(SignedInState::In(label)) => {
      let member_label = label
        .as_deref()
        .filter(|text| !text.trim().is_empty())
        .map(str::to_owned);
      let name = member_label.clone().unwrap_or_else(|| "Site owner".to_owned());
      let sub = if member_label.is_some() {
        "Member"
      } else {
        "Full vault access"
      };
      let initials = member_label.as_deref().map(avatar_initials);
      Child::new(view! {
          <details class="avatar-menu">
              <summary
                  class="avatar-btn"
                  aria-label=(home_content::TOPBAR_SIGN_OUT_LABEL)
                  title=(home_content::TOPBAR_SIGN_OUT_LABEL)
              >(avatar_face(cx, initials.clone()))</summary>
              <div class="avatar-dropdown" role="menu">
                  <div class="avatar-profile">
                      (avatar_face(cx, initials.clone()))
                      <span>
                          <span class="avatar-profile-name">(name)</span>
                          <span class="avatar-profile-sub">(sub)</span>
                      </span>
                  </div>
                  <a class="avatar-dropdown-item" href="/profile" role="menuitem">"Profile"</a>
                  <a class="avatar-dropdown-item" href="/settings" role="menuitem">"Settings"</a>
                  <a class="avatar-dropdown-item" href="/logout" role="menuitem">"Sign out"</a>
              </div>
          </details>
      })
    }
    Some(SignedInState::Out) => Child::new(view! {
        <details class="avatar-menu">
            <summary
                class="avatar-btn"
                aria-label=(home_content::TOPBAR_ACCOUNT_LABEL)
                title=(home_content::TOPBAR_ACCOUNT_LABEL)
            >(avatar_face(cx, None))</summary>
            <div class="avatar-dropdown" role="menu">
                <a class="avatar-dropdown-item" href="/profile" role="menuitem">"Profile"</a>
                <a class="avatar-dropdown-item" href="/settings" role="menuitem">"Settings"</a>
                <a class="avatar-dropdown-item" href="/login" role="menuitem">"Sign in"</a>
            </div>
        </details>
    }),
    None => Child::new(view! {
        <button
            class="avatar-btn"
            type="button"
            aria-label=(home_content::TOPBAR_ACCOUNT_LABEL)
            title=(home_content::TOPBAR_ACCOUNT_LABEL)
        >(avatar_face(cx, None))</button>
    }),
  }
}

/// The avatar face for precomputed member initials: the initials
/// in a ring, or the plain person glyph when there are none.
fn avatar_face(cx: &Cx, initials: Option<String>) -> Child<'_> {
  match initials {
    Some(text) => Child::new(view! {
        <span class="avatar-ring avatar-initials">(text)</span>
    }),
    None => Child::new(view! {
        <span class="avatar-ring">
            <svg viewBox="0 0 20 20" fill="none" aria-hidden="true">
                <circle
                    cx="10"
                    cy="7.2"
                    r="3.1"
                    stroke="currentColor"
                    stroke-width="1.6"
                ></circle>
                <path
                    d="M4.2 16.4C4.9 13.6 7.2 12.2 10 12.2C12.8 12.2 15.1 13.6 15.8 16.4"
                    stroke="currentColor"
                    stroke-width="1.6"
                    stroke-linecap="round"
                ></path>
            </svg>
        </span>
    }),
  }
}

/// Up to two uppercase initials for a signed-in member's avatar,
/// from their display label: name parts, or the email local part.
fn avatar_initials(label: &str) -> String {
  let who = label.split('@').next().unwrap_or(label);
  let mut initials = String::new();
  for part in who.split(|ch: char| !ch.is_alphanumeric()) {
    if let Some(first) = part.chars().next() {
      initials.extend(first.to_uppercase());
      if initials.chars().count() == 2 {
        break;
      }
    }
  }
  if initials.is_empty() { "?".to_owned() } else { initials }
}

fn theme_toggle(cx: &Cx, mobile: bool) -> Child<'_> {
  let id = if mobile {
    "mobileThemeToggleBtn"
  } else {
    "themeToggleBtn"
  };
  Child::new(view! {
      <button
          class="icon-btn theme-toggle"
          id=(id)
          type="button"
          data-label-dark=(theme_content::SWITCH_TO_DARK_LABEL)
          data-label-light=(theme_content::SWITCH_TO_LIGHT_LABEL)
          aria-label=(theme_content::SWITCH_TO_DARK_LABEL)
          title=(theme_content::SWITCH_TO_DARK_LABEL)
      >
          <svg class="theme-icon-moon" viewBox="0 0 20 20" fill="none" aria-hidden="true">
              <path
                  d="M16.2 12.6A6.5 6.5 0 0 1 7.4 3.8a6.5 6.5 0 1 0 8.8 8.8Z"
                  stroke="currentColor"
                  stroke-width="1.6"
                  stroke-linejoin="round"
              ></path>
          </svg>
          <svg class="theme-icon-sun" viewBox="0 0 20 20" fill="none" aria-hidden="true">
              <circle cx="10" cy="10" r="4" stroke="currentColor" stroke-width="1.6"></circle>
              <path
                  d="M10 2.6V4.4M10 15.6V17.4M2.6 10H4.4M15.6 10H17.4M4.8 4.8L6.1 6.1M13.9 13.9L15.2 15.2M15.2 4.8L13.9 6.1M6.1 13.9L4.8 15.2"
                  stroke="currentColor"
                  stroke-width="1.6"
                  stroke-linecap="round"
              ></path>
          </svg>
      </button>
  })
}

#[allow(clippy::too_many_lines)] // layout declaration; length tracks the design, not logic
pub(crate) fn site_footer(cx: &Cx, notes_available: bool, private_session: bool) -> Child<'_> {
  let revision = home_content::FOOTER_REVISION;
  let revision_known = revision != "unknown";
  let revision_label = format!("{} {revision}", home_content::FOOTER_REVISION_LABEL);
  Child::new(view! {
      <footer class="site-footer">
          <div class="footer-container">
              <div class="footer-main">
                  <div class="footer-brand">
                      <a
                          class="footer-brand-lockup"
                          href="/"
                          aria-label=(home_content::BRAND)
                      >
                          <picture>
                              <source
                                  data-theme-logo="dark"
                                  media="(prefers-color-scheme: dark)"
                                  srcset="/images/lockup-stacked-on-dark.svg"
                              >
                              <img
                                  src="/images/lockup-stacked-on-light.svg"
                                  alt=(home_content::BRAND)
                              >
                          </picture>
                      </a>
                      <p class="footer-tagline">(home_content::FOOTER_BRAND_TAGLINE)</p>
                      <p class="footer-meta">(home_content::FOOTER_BRAND_META)</p>
                  </div>
                  <div class="footer-column">
                      <h2 class="footer-title">(home_content::FOOTER_EXPLORE_LABEL)</h2>
                      <ul class="footer-list">
                          if private_session {
                              <li>
                                  <a class="footer-link" href="/vault">
                                      (home_content::TOPBAR_SEARCH_LABEL)
                                  </a>
                              </li>
                          }
                          if notes_available {
                              <li>
                                  <a class="footer-link" href="/notes">
                                      (home_content::TOPBAR_MEMORY_LABEL)
                                  </a>
                              </li>
                          }
                          for (url, label) in home_content::FOOTER_EXPLORE {
                              <li><a class="footer-link" href=(url)>(label)</a></li>
                          }
                      </ul>
                  </div>
                  <div class="footer-column">
                      <h2 class="footer-title">(home_content::FOOTER_PROJECT_LABEL)</h2>
                      <ul class="footer-list">
                          for (url, label) in home_content::FOOTER_PROJECT {
                              <li><a class="footer-link" href=(url)>(label)</a></li>
                          }
                      </ul>
                  </div>
              </div>
                  <div class="footer-contact">
                      <h2 class="footer-title">(home_content::FOOTER_CONTACT_LABEL)</h2>
                      <p class="footer-contact-note">
                          (home_content::FOOTER_CONTACT_NOTE)
                      </p>
                      <form class="footer-contact-form" id="footer-contact-form" action=(home_content::FOOTER_EMAIL_LINK) method="post" enctype="text/plain" data-mailto=(home_content::FOOTER_EMAIL_LINK) data-subject=(home_content::FOOTER_FORM_SUBJECT)>
                          <label for="contact-name">(home_content::FOOTER_FORM_NAME)</label>
                          <input id="contact-name" name="name" type="text" autocomplete="name" required="">
                          <label for="contact-email">(home_content::FOOTER_FORM_EMAIL)</label>
                          <input id="contact-email" name="email" type="email" autocomplete="email" required="">
                          <label for="contact-message">(home_content::FOOTER_FORM_MESSAGE)</label>
                          <textarea id="contact-message" name="message" rows="3" required=""></textarea>
                          <button type="submit">(home_content::FOOTER_FORM_SUBMIT)</button>
                      </form>
                  </div>
              <div class="footer-social-bar">
                  <nav
                      class="footer-social"
                      aria-label=(home_content::FOOTER_SOCIAL_LABEL)
                  >
                      <a
                          class="footer-social-btn"
                          href=(home_content::REPOSITORY_URL)
                          aria-label=(home_content::FOOTER_GITHUB_LABEL)
                          title=(home_content::FOOTER_GITHUB_LABEL)
                      >
                          <svg viewBox="0 0 20 20" fill="currentColor" aria-hidden="true">
                              <path
                                  fill-rule="evenodd"
                                  clip-rule="evenodd"
                                  d="M10 1.8C5.47 1.8 1.8 5.47 1.8 10C1.8 13.62 4.15 16.7 7.41 17.78C7.82 17.85 7.97 17.6 7.97 17.39C7.97 17.2 7.96 16.69 7.96 16.02C5.68 16.51 5.2 14.92 5.2 14.92C4.83 13.97 4.29 13.72 4.29 13.72C3.55 13.21 4.35 13.22 4.35 13.22C5.17 13.28 5.6 14.06 5.6 14.06C6.33 15.31 7.51 14.95 7.99 14.74C8.06 14.21 8.28 13.85 8.51 13.65C6.69 13.44 4.78 12.74 4.78 9.6C4.78 8.7 5.1 7.97 5.63 7.4C5.54 7.19 5.26 6.36 5.71 5.23C5.71 5.23 6.4 5.01 7.96 6.07C8.62 5.89 9.31 5.8 10 5.8C10.69 5.8 11.38 5.89 12.04 6.07C13.6 5.01 14.29 5.23 14.29 5.23C14.74 6.36 14.46 7.19 14.37 7.4C14.9 7.97 15.22 8.7 15.22 9.6C15.22 12.75 13.3 13.44 11.48 13.64C11.77 13.89 12.03 14.39 12.03 15.16C12.03 16.26 12.02 17.14 12.02 17.39C12.02 17.61 12.17 17.86 12.59 17.78C15.85 16.69 18.2 13.62 18.2 10C18.2 5.47 14.53 1.8 10 1.8Z"
                              ></path>
                          </svg>
                      </a>
                      <a
                          class="footer-social-btn"
                          href=(home_content::FOOTER_DISCUSSIONS_URL)
                          aria-label=(home_content::FOOTER_DISCUSSIONS_ICON_LABEL)
                          title=(home_content::FOOTER_DISCUSSIONS_ICON_LABEL)
                      >
                          <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                              <path d="M3 4.5h14v9H9l-4 3v-3H3z"></path>
                          </svg>
                      </a>
                      <a
                          class="footer-social-btn"
                          href=(home_content::FOOTER_ISSUES_URL)
                          aria-label=(home_content::FOOTER_ISSUES_ICON_LABEL)
                          title=(home_content::FOOTER_ISSUES_ICON_LABEL)
                      >
                          <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                              <circle cx="10" cy="10" r="7"></circle>
                              <path d="M10 6v4.5M10 13.8h.01"></path>
                          </svg>
                      </a>
                  </nav>
                  <p class="footer-legal">
                      <span class="footer-legal-desktop">
                          (home_content::FOOTER_DESKTOP_LEGAL)
                      </span>
                      <span class="footer-legal-mobile">
                          (home_content::FOOTER_MOBILE_LEGAL)
                      </span>
                      if revision_known {
                          " · "
                          <a
                              class="footer-revision"
                              href=(home_content::FOOTER_REVISION_URL)
                              aria-label=(revision_label.as_str())
                              title=(home_content::FOOTER_REVISION_LABEL)
                          >(revision)</a>
                      }
                  </p>
              </div>
          </div>
      </footer>
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn avatar_initials_come_from_names_and_email_local_parts() {
    assert_eq!(avatar_initials("Ada Lovelace"), "AL");
    assert_eq!(avatar_initials("ada@example.com"), "A");
    assert_eq!(avatar_initials("ada_lovelace"), "AL");
    assert_eq!(avatar_initials("  "), "?");
  }

  #[tokio::test]
  async fn header_avatar_links_follow_sign_in_state() {
    let context = Cx::default();
    let signed_out = site_header_signed_in(&context, true, false, Some(SignedInState::Out))
      .single()
      .await
      .expect("signed-out header renders")
      .render(&context);
    assert!(signed_out.contains("href=\"/profile\""), "{signed_out}");
    assert!(signed_out.contains("href=\"/settings\""), "{signed_out}");
    assert!(signed_out.contains("href=\"/login\""), "{signed_out}");
    assert!(signed_out.contains(">Sign in<"), "{signed_out}");
    assert!(signed_out.contains("href=\"/create-your-vault\""), "{signed_out}");
    assert!(!signed_out.contains("href=\"/logout\""), "{signed_out}");
    assert!(!signed_out.contains("/auth/google"), "{signed_out}");
    assert!(!signed_out.contains("/auth/github"), "{signed_out}");
    let signed_in = site_header_signed_in(&context, true, false, Some(SignedInState::In(None)))
      .single()
      .await
      .expect("signed-in header renders")
      .render(&context);
    assert!(signed_in.contains("href=\"/profile\""), "{signed_in}");
    assert!(signed_in.contains("href=\"/settings\""), "{signed_in}");
    assert!(signed_in.contains("href=\"/logout\""));
    assert!(signed_in.contains(">Sign out<"), "{signed_in}");
    assert!(!signed_in.contains("href=\"/login\""), "{signed_in}");
    let inert = site_header_signed_in(&context, true, false, None)
      .single()
      .await
      .expect("stateless header renders")
      .render(&context);
    assert!(inert.contains("avatar-btn"));
    let member = site_header_signed_in(
      &context,
      true,
      false,
      Some(SignedInState::In(Some("Ada Lovelace".to_owned()))),
    )
    .single()
    .await
    .expect("member header renders")
    .render(&context);
    assert!(member.contains("AL"), "{member}");
    assert!(member.contains("Ada Lovelace"), "{member}");
    assert!(member.contains("href=\"/profile\""), "{member}");
    assert!(member.contains("href=\"/settings\""), "{member}");
    assert!(member.contains("href=\"/logout\""), "{member}");
    assert!(!inert.contains("href=\"/profile\""));
    assert!(!inert.contains("href=\"/settings\""));
    assert!(!inert.contains("href=\"/login\""));
    assert!(!inert.contains("href=\"/logout\""));
  }

  #[test]
  fn browser_title_prefixes_each_page_title() {
    assert_eq!(
      browser_title(configuration::APP_NAME),
      format!("{} - {}", configuration::APP_SHORT, configuration::APP_NAME)
    );
    assert_eq!(
      browser_title("Public Notes"),
      format!("{} - Public Notes", configuration::APP_SHORT)
    );
    assert_eq!(
      browser_title("Vault Search"),
      format!("{} - Vault Search", configuration::APP_SHORT)
    );
  }
}
