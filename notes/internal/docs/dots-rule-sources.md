---
id: fact-dots-rule-sources
type: fact
title: Dots Rule Sources
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Dots Rule Sources

The sample vault includes public Nix and shell guidance imported from the owner's dotDots guides. The entries no
longer use a `dots-` prefix. Their current frontmatter defines language scopes; the Nix API, library, and module rules
also name paths. Read each published entry for its scope and text.

| Sample Rule | Source In `.dots` |
|-------------|-------------------|
| `public/rules/nix/index.md` | `Documentation/nix/style/README.md` |
| `public/rules/nix/shared.md` | `Documentation/nix/style/shared.md` |
| `public/rules/nix/libraries.md` | `Documentation/nix/style/libraries.md` |
| `public/rules/nix/modules.md` | `Documentation/nix/style/modules.md` |
| `public/rules/nix/api.md` | `Documentation/nix/style/api.md` |
| `public/rules/shell/style.md` | `Documentation/styleguide_shellscript.md` |

The index's `Documentation/nix/style/` paths name files in the original `.dots` checkout, not files in this sample
vault. Use the table above to locate their corresponding sample rules. The source repository is
[dotDots](https://github.com/craole-cc/dotDots), and the
[original index at the pinned commit](https://github.com/craole-cc/dotDots/blob/318076031f8fee7a57d802d1a81107200bde89cb/Documentation/nix/style/README.md)
retains its original context. The Shell Scripting Style Guide identifies Craig Cole as its author and states its MIT
license. Changes to vault rules and their scopes are the owner's decision. This sample does not modify or refresh a
selected external vault.
