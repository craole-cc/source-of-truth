# Dots Rule Sources

The sample vault includes the owner's existing `.dots` guides as rules scoped to the explicit project slug `dots`.
The rule bodies are copied without changes from the tracked `.dots` repository at commit
`318076031f8fee7a57d802d1a81107200bde89cb`. They describe that project and do not apply to other projects. The rule
selector checks the project scope before returning them. Agents should read the published entry; do not rewrite the
guide text for delivery.

| Sample Rule | Source In `.dots` |
|-------------|-------------------|
| `public/rules/nix/dots-index.md` | `Documentation/nix/style/README.md` |
| `public/rules/nix/dots-shared.md` | `Documentation/nix/style/shared.md` |
| `public/rules/nix/dots-libraries.md` | `Documentation/nix/style/libraries.md` |
| `public/rules/nix/dots-modules.md` | `Documentation/nix/style/modules.md` |
| `public/rules/nix/dots-api.md` | `Documentation/nix/style/api.md` |
| `public/rules/shell/dots-style.md` | `Documentation/styleguide_shellscript.md` |

The index's `Documentation/nix/style/` paths name files in the original `.dots` checkout, not files in this sample
vault. Use the table above to locate their corresponding sample rules. The source repository is
[dotDots](https://github.com/craole-cc/dotDots), and the
[original index at the pinned commit](https://github.com/craole-cc/dotDots/blob/318076031f8fee7a57d802d1a81107200bde89cb/Documentation/nix/style/README.md)
retains its original context. The Shell Scripting Style Guide identifies Craig Cole as its author and states its MIT
license. Before updating an imported rule, review the corresponding source and project scope, then update the source
snapshot and body-integrity tests together. This sample does not modify or refresh a selected external vault.
