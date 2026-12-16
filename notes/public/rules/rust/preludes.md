---
id: rule-rust-preludes
type: rule
title: Rust preludes
created: 2026-12-01
modified: 2026-12-15
author: manual
source_tool: codex
visibility: public
lifecycle: active
tags: [rust, rules]
scope: {languages: [rust]}
summary: Define scoped preludes and preserve contextual exports.
always: false
version: 2
---

Keep implementations in separate, focused files. Each module defines an `__internal::prelude` for the names used
within its scope and a `prelude` for descriptive exports consumed by its parent. Re-export the internal prelude at the
module root; at the crate root, also re-export the public prelude. Keep the original item available through its owning
module. Keep module helper preludes crate-private; re-exporting an internal prelude at its module root does not make
that helper part of the public API. Generated preludes follow the same visibility and export requirements.

As an item moves outward, add the owning module's name and any configured prefix or suffix. Constants use
`SCREAMING_SNAKE_CASE`, types use `PascalCase`, and functions use `snake_case`. For example, with crate prefix `web` and
an `app` suffix `copy`, a constant defined in `content/app.rs` is available at:

```text
content::app::TITLE
content::app::__internal::prelude::TITLE
content::app::prelude::APP_TITLE_COPY
content::__internal::prelude::APP_TITLE_COPY
content::APP_TITLE_COPY
content::prelude::CONTENT_APP_TITLE_COPY
__internal::prelude::CONTENT_APP_TITLE_COPY
prelude::WEB_CONTENT_APP_TITLE_COPY
WEB_CONTENT_APP_TITLE_COPY
```

Apply custom affixes at the configured level; retain the contextual original name at its definition. Avoid alias
collisions, and use conditional exports that match the items they refer to. Keep shared implementation imports in the
crate root's `__internal::prelude`, as described below. Preserve restricted visibility for implementation details.
