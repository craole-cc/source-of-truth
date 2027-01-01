//! Command-line argument parsing.

use crate::__internal::prelude::*;

/// Command-line interface for the vault application.
///
/// With no command, the application runs.
#[derive(Debug, Parser)]
#[command(
  disable_help_subcommand = true,
  about = format!(
    "{}: a Git-backed source of truth for human and agent knowledge.\n\nWith no command, the application runs.",
    configuration::APP_NAME
  )
)]
struct Cli {
  /// Path to the configuration file.
  #[arg(short = 'c', long, global = true, value_name = "FILE")]
  config: Option<PathBuf>,

  #[command(subcommand)]
  command: Option<Command>,
}

#[derive(Clone, Debug, PartialEq, Eq, Subcommand)]
pub enum Command {
  /// Stop the running application.
  #[command(long_flag = "stop")]
  Stop,

  /// Restart the application.
  #[command(long_flag = "restart")]
  Restart,

  /// Interactively set up a vault.
  #[command(long_flag = "setup")]
  Setup {
    /// Seed the vault with starter rules, skills, and help docs.
    #[arg(long, conflicts_with = "no_seed")]
    seed: bool,
    /// Do not seed the vault.
    #[arg(long)]
    no_seed: bool,
  },

  /// Seed the selected vault with starter rules, skills, and help docs.
  #[command(long_flag = "seed")]
  Seed,

  /// Grant or revoke `OpenBot` access.
  #[command(long_flag = "openbot")]
  OpenBot {
    #[arg(value_enum)]
    action: OpenBotAction,
  },

  /// Serve a public-only MCP broker from an explicit configuration file.
  #[cfg(target_os = "linux")]
  #[command(long_flag = "public-broker")]
  PublicBroker {
    /// Public broker configuration (JSON).
    #[arg(value_name = "CONFIG")]
    path: PathBuf,
  },

  /// Run the generated MCP launcher relay for one installed launcher (internal).
  #[cfg(target_os = "linux")]
  #[command(long_flag = "mcp-relay", hide = true)]
  McpRelay {
    /// Installed launcher file.
    #[arg(value_name = "LAUNCHER")]
    path: PathBuf,
  },

  /// Run the bounded public session preparation pipeline (internal).
  #[cfg(target_os = "linux")]
  /// Run the Git-backed public archive verifier (internal).
  #[cfg(target_os = "linux")]
  #[command(long_flag = "public-verifier", hide = true)]
  PublicVerifier {
    /// Arguments forwarded to the verifier entry.
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    argv: Vec<String>,
  },

  #[command(long_flag = "public-session-supervisor", hide = true)]
  PublicSessionSupervisor {
    /// Arguments forwarded to the supervisor entry.
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    argv: Vec<String>,
  },

  /// Run the public session helper launch (internal).
  #[cfg(target_os = "linux")]
  #[command(long_flag = "public-session-helper", hide = true)]
  PublicSessionHelper {
    /// Arguments forwarded to the helper entry.
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    argv: Vec<String>,
  },

  #[command(long_flag = "public-session-preparation", hide = true)]
  PublicSessionPreparation {
    /// Arguments forwarded to the preparation entry.
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    argv: Vec<String>,
  },

  /// Materialize a public skill bundle.
  #[command(long_flag = "materialize-skill")]
  MaterializeSkill {
    name: String,
    #[command(flatten)]
    target: MaterializeTarget,
  },

  /// Materialize an owner skill bundle.
  #[command(long_flag = "materialize-owner-skill")]
  MaterializeOwnerSkill {
    name: String,
    #[arg(long, value_enum)]
    visibility: OwnerSkillVisibility,
    #[command(flatten)]
    target: MaterializeTarget,
  },

  /// Open the application.
  #[command(long_flag = "open")]
  Open {
    /// Restart the application first.
    #[arg(long)]
    restart: bool,
    /// Open in a browser.
    #[arg(long, conflicts_with = "headless")]
    browser: bool,
    /// Run without opening anything.
    #[arg(long)]
    headless: bool,
    /// Expose the application over Tailscale.
    #[arg(long)]
    tailscale: bool,
    /// Internal: hand this process the website's create-vault deep link
    /// (`sourceoftruth://create-vault?...`) so the browser wizard opens
    /// with those choices pre-filled. Set by the desktop scheme handler.
    #[arg(
      long = "create-vault-url",
      hide = true,
      value_name = "URL",
      conflicts_with = "headless"
    )]
    create_vault_url: Option<String>,
  },

  /// Manage personal access tokens (§4.1).
  Token {
    #[command(subcommand)]
    action: TokenAction,
  },

  /// Manage collaborator invites (§5.2).
  Invite {
    #[command(subcommand)]
    action: InviteAction,
  },

  /// Share entries with invited collaborators (§6).
  Grant {
    #[command(subcommand)]
    action: GrantAction,
  },

  /// Read the audit trail of entry operations (§6).
  Audit {
    #[command(subcommand)]
    action: AuditAction,
  },

  /// Manage §8 agent identities for the proposal write path.
  Agent {
    #[command(subcommand)]
    action: AgentAction,
  },

  /// Submit and decide §8 agent proposals.
  Proposal {
    #[command(subcommand)]
    action: ProposalAction,
  },

  /// Connect MCP clients (§4.2).
  Mcp {
    #[command(subcommand)]
    action: McpAction,
  },
}

/// The `agent` subcommands: create, list, and revoke §8 agent
/// identities. An agent credential carries a mode plus visibility
/// and area allowlists; anyone holding its secret acts as it.
#[derive(Clone, Debug, PartialEq, Eq, Subcommand)]
pub enum AgentAction {
  /// Register an agent and print its one-time secret.
  Create {
    /// Agent label (e.g. `researcher`).
    #[arg(long, value_name = "NAME")]
    name: String,
    /// Mode: `read-only`, `propose-only`, or `policy-merge`.
    #[arg(long, value_name = "MODE", default_value = "propose-only")]
    mode: String,
    /// Visibility allowlist, comma-separated (e.g. `internal,public`).
    #[arg(long, value_name = "VISIBILITY", default_value = "internal")]
    visibility: String,
    /// Area allowlist, comma-separated (memory, rules, skills).
    #[arg(long, value_name = "AREA", default_value = "memory")]
    area: String,
  },
  /// List registered agents.
  List,
  /// Revoke an agent; its secret stops working immediately.
  Revoke {
    /// Public id shown by `agent list`.
    #[arg(value_name = "ID")]
    id: String,
  },
}

/// The `proposal` subcommands (§8): agents submit changes into a
/// proposal branch; the owner approves or rejects them.
#[derive(Clone, Debug, PartialEq, Eq, Subcommand)]
pub enum ProposalAction {
  /// Submit a proposal as an authenticated agent.
  Submit {
    /// File holding the agent secret (`v1.<id>.<secret>`).
    #[arg(long, value_name = "PATH")]
    secret_file: Option<String>,
    /// File holding the proposed entry content.
    #[arg(long, value_name = "PATH")]
    file: String,
    /// Vault-relative target path (e.g. `internal/memory/facts/x.md`).
    #[arg(long, value_name = "PATH")]
    target: String,
    /// Idempotency key; retries return the first proposal.
    #[arg(long, value_name = "KEY")]
    idempotency_key: Option<String>,
    /// Session label recorded in the proposal commit trailer.
    #[arg(long, value_name = "LABEL")]
    session: Option<String>,
    /// Task label recorded in the proposal commit trailer.
    #[arg(long, value_name = "LABEL")]
    task: Option<String>,
  },
  /// List proposals with their lifecycle state.
  List,
  /// Show one proposal and the diff approval would land.
  Show {
    /// Public id shown by `proposal list`.
    #[arg(value_name = "ID")]
    id: String,
  },
  /// Approve a pending proposal: cherry-pick it under the agent identity.
  Approve {
    /// Public id shown by `proposal list`.
    #[arg(value_name = "ID")]
    id: String,
  },
  /// Reject a pending proposal; the canonical vault is untouched.
  Reject {
    /// Public id shown by `proposal list`.
    #[arg(value_name = "ID")]
    id: String,
  },
}

/// The `token` subcommands: mint, list, and revoke.
#[derive(Clone, Debug, PartialEq, Eq, Subcommand)]
pub enum TokenAction {
  /// Mint a new bearer token and print its opaque secret.
  Create {
    /// Label identifying the token in `token list`.
    #[arg(long, value_name = "NAME")]
    name: String,
    /// Grant set, e.g. `read:public,write:internal,admin` (§4.1).
    #[arg(long, value_name = "SCOPE")]
    scope: Option<String>,
  },
  /// List the stored tokens.
  List,
  /// Revoke a token by its public id.
  Revoke {
    /// Public id shown by `token list`.
    #[arg(value_name = "ID")]
    id: String,
  },
}

/// The `invite` subcommands: create, list, and revoke collaborator
/// invites (§5.2). An invite link is a single-use credential; whoever
/// redeems it gets a browser session plus a role-scoped token.
#[derive(Clone, Debug, PartialEq, Eq, Subcommand)]
pub enum InviteAction {
  /// Create an invite and print its redeem link.
  Create {
    /// Label shown to the collaborator (e.g. their name).
    #[arg(long, value_name = "LABEL")]
    label: Option<String>,
    /// Role the redeemer receives: `viewer` or `editor` (§5.1).
    #[arg(long, value_name = "ROLE", default_value = "viewer")]
    role: String,
    /// How long the link stays redeemable, e.g. `7d`, `24h`, or `never`.
    #[arg(long, value_name = "DURATION", default_value = "7d")]
    duration: String,
    /// Prefix for the printed link (e.g. `http://vault.example:4261`);
    /// without it only the path is printed.
    #[arg(long, value_name = "BASE_URL")]
    base_url: Option<String>,
  },
  /// List invites with the sessions and token each one bound.
  List,
  /// Revoke an invite; its sessions and token die with it.
  Revoke {
    /// Public id shown by `invite list`.
    #[arg(value_name = "ID")]
    id: String,
  },
}

/// The `grant` subcommands: add, list, and revoke per-entry and
/// per-visibility collaborator grants (§6) — the fine-grained
/// sharing layer above invite roles.
#[derive(Clone, Debug, PartialEq, Eq, Subcommand)]
pub enum GrantAction {
  /// Grant one invite subject access to an entry or a band.
  Add {
    /// Invite id the grant acts under (from `invite list`).
    #[arg(long, value_name = "ID")]
    subject: String,
    /// A single entry id (its vault-relative path).
    #[arg(long, value_name = "PATH", conflicts_with = "visibility")]
    entry: Option<String>,
    /// A whole visibility band: `public`, `internal`, or `private`.
    #[arg(long, value_name = "VISIBILITY")]
    visibility: Option<String>,
    /// Reach of the grant: `read` or `write` (write includes read).
    #[arg(long, value_name = "ACCESS", default_value = "read")]
    access: String,
  },
  /// List every stored grant.
  List,
  /// Revoke a grant by its public id.
  Revoke {
    /// Public id shown by `grant list`.
    #[arg(value_name = "ID")]
    id: String,
  },
}

/// The `audit` subcommands: read the append-only trail of who
/// read/wrote what (§6 Phase 2). The trail itself is written by
/// the app's `Guarded` decorator, never by hand.
#[derive(Clone, Debug, PartialEq, Eq, Subcommand)]
pub enum AuditAction {
  /// List the most recent audit events, oldest first.
  List {
    /// Only events recorded under this invite subject.
    #[arg(long, value_name = "ID")]
    subject: Option<String>,
    /// How many trailing events to show.
    #[arg(long, value_name = "N", default_value = "50")]
    limit: usize,
  },
}

/// The `mcp` subcommands: install and verify client connections (§4.2).
#[derive(Clone, Debug, PartialEq, Eq, Subcommand)]
pub enum McpAction {
  /// Write a client's configuration; `--print` shows the snippet instead.
  Install {
    /// Client to configure; omit with `--print` to print every snippet.
    #[arg(value_name = "CLIENT")]
    client: Option<String>,
    /// Inject this existing token instead of minting one.
    #[arg(long, value_name = "TOKEN", conflicts_with = "scope")]
    token: Option<String>,
    /// Scopes for the minted token (§4.1 grammar).
    #[arg(long, value_name = "SCOPE")]
    scope: Option<String>,
    /// Print the snippet instead of writing anything.
    #[arg(long)]
    print: bool,
  },
  /// Verify that a client's configuration points at the stable launcher.
  Verify {
    /// Client to check.
    #[arg(value_name = "CLIENT")]
    client: String,
  },
}

/// Flags shared by both materialization commands.
#[derive(Args, Clone, Debug, PartialEq, Eq)]
pub struct MaterializeTarget {
  /// Path to the broker launcher.
  #[arg(long, value_name = "PATH")]
  pub launcher: PathBuf,
  /// A new directory to materialize into.
  #[arg(long, value_name = "NEW-DIRECTORY")]
  pub destination: PathBuf,
  /// Replace a previously materialized bundle.
  #[arg(long)]
  pub refresh: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum OpenBotAction {
  Grant,
  Revoke,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum OwnerSkillVisibility {
  Internal,
  Private,
}

impl From<OwnerSkillVisibility> for EngineOwnerSkillVisibility {
  fn from(visibility: OwnerSkillVisibility) -> Self {
    match visibility {
      OwnerSkillVisibility::Internal => Self::Internal,
      OwnerSkillVisibility::Private => Self::Private,
    }
  }
}

/// Parse arguments (without the program name).
///
/// `None` means no command was given, which runs the application.
///
/// # Errors
/// Returns a clap error for invalid arguments, and for `--help`, which the
/// caller should hand to [`clap::Error::exit`].
pub fn parse(
  arguments: impl IntoIterator<Item = String>,
) -> StdResult<(Option<Command>, Option<PathBuf>), clap::Error> {
  let argv = once(env!("CARGO_PKG_NAME").to_owned()).chain(arguments);
  let Cli { config, command } = Cli::try_parse_from(argv)?;
  if config.is_some()
    && let Some(flag) = rejects_config(command.as_ref())
  {
    return Err(Cli::command().error(
      ErrorKind::ArgumentConflict,
      format!("{flag} cannot be combined with --config"),
    ));
  }
  Ok((command, config))
}

/// Commands that must not receive `--config`.
const fn rejects_config(command: Option<&Command>) -> Option<&'static str> {
  match command {
    Some(Command::OpenBot { .. }) => Some("--openbot"),
    #[cfg(target_os = "linux")]
    Some(Command::PublicBroker { .. }) => Some("--public-broker"),
    #[cfg(target_os = "linux")]
    Some(Command::PublicSessionPreparation { .. }) => Some("--public-session-preparation"),
    #[cfg(target_os = "linux")]
    Some(Command::PublicSessionSupervisor { .. }) => Some("--public-session-supervisor"),
    #[cfg(target_os = "linux")]
    Some(Command::PublicVerifier { .. }) => Some("--public-verifier"),
    #[cfg(target_os = "linux")]
    Some(Command::PublicSessionHelper { .. }) => Some("--public-session-helper"),
    _ => None,
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  type Parsed = StdResult<(Option<Command>, Option<PathBuf>), clap::Error>;

  fn parse_args(values: &[&str]) -> Parsed {
    parse(values.iter().map(|value| (*value).to_owned()))
  }

  fn kind(result: Parsed) -> ErrorKind {
    result.expect_err("arguments should be rejected").kind()
  }

  fn target(launcher: &str, destination: &str, refresh: bool) -> MaterializeTarget {
    MaterializeTarget {
      launcher: launcher.into(),
      destination: destination.into(),
      refresh,
    }
  }

  #[test]
  fn no_arguments_runs_the_application() {
    assert_eq!(parse_args(&[]).unwrap(), (None, None));
  }

  #[test]
  fn parses_openbot_access_actions() {
    assert!(matches!(
      parse_args(&["--openbot", "grant"]),
      Ok((
        Some(Command::OpenBot {
          action: OpenBotAction::Grant
        }),
        None
      ))
    ));
    assert!(matches!(
      parse_args(&["--openbot", "revoke"]),
      Ok((
        Some(Command::OpenBot {
          action: OpenBotAction::Revoke
        }),
        None
      ))
    ));
    assert_eq!(kind(parse_args(&["--openbot"])), ErrorKind::MissingRequiredArgument);
    assert_eq!(kind(parse_args(&["--openbot", "other"])), ErrorKind::InvalidValue);
    assert_eq!(
      kind(parse_args(&["--openbot", "grant", "extra"])),
      ErrorKind::UnknownArgument
    );
    assert_eq!(
      kind(parse_args(&["--config", "a", "--openbot", "grant"])),
      ErrorKind::ArgumentConflict
    );
  }

  #[test]
  fn parses_token_subcommands() {
    assert!(matches!(
      parse_args(&["token", "create", "--name", "notebook"]),
      Ok((
        Some(Command::Token {
          action: TokenAction::Create { name, scope: None }
        }),
        None
      )) if name == "notebook"
    ));
    assert!(matches!(
      parse_args(&["token", "create", "--name", "ci", "--scope", "read:public,admin"]),
      Ok((
        Some(Command::Token {
          action: TokenAction::Create {
            name,
            scope: Some(scope)
          }
        }),
        None
      )) if name == "ci" && scope == "read:public,admin"
    ));
    assert!(matches!(
      parse_args(&["token", "list"]),
      Ok((
        Some(Command::Token {
          action: TokenAction::List
        }),
        None
      ))
    ));
    assert!(matches!(
      parse_args(&["token", "revoke", "abc123"]),
      Ok((
        Some(Command::Token {
          action: TokenAction::Revoke { id }
        }),
        None
      )) if id == "abc123"
    ));
  }

  #[test]
  fn parses_invite_subcommands() {
    assert!(matches!(
      parse_args(&["invite", "create"]),
      Ok((
        Some(Command::Invite {
          action: InviteAction::Create { label: None, role, duration, base_url: None }
        }),
        None
      )) if role == "viewer" && duration == "7d"
    ));
    assert!(matches!(
      parse_args(&[
        "invite", "create", "--label", "Alex", "--role", "editor", "--duration", "24h",
        "--base-url", "http://127.0.0.1:4261",
      ]),
      Ok((
        Some(Command::Invite {
          action: InviteAction::Create { label, role, duration, base_url }
        }),
        None
      )) if label.as_deref() == Some("Alex")
        && role == "editor"
        && duration == "24h"
        && base_url.as_deref() == Some("http://127.0.0.1:4261")
    ));
    assert!(matches!(
      parse_args(&["invite", "list"]),
      Ok((
        Some(Command::Invite {
          action: InviteAction::List
        }),
        None
      ))
    ));
    assert!(matches!(
      parse_args(&["invite", "revoke", "abc123"]),
      Ok((
        Some(Command::Invite {
          action: InviteAction::Revoke { id }
        }),
        None
      )) if id == "abc123"
    ));
  }

  #[test]
  fn parses_grant_subcommands() {
    assert!(matches!(
      parse_args(&["grant", "add", "--subject", "inv1", "--entry", "private/plan.md"]),
      Ok((
        Some(Command::Grant {
          action: GrantAction::Add {
            subject,
            entry: Some(entry),
            visibility: None,
            access
          }
        }),
        None
      )) if subject == "inv1" && entry == "private/plan.md" && access == "read"
    ));
    assert!(matches!(
      parse_args(&["grant", "add", "--subject", "inv1", "--visibility", "private", "--access", "write"]),
      Ok((
        Some(Command::Grant {
          action: GrantAction::Add {
            subject,
            entry: None,
            visibility: Some(visibility),
            access
          }
        }),
        None
      )) if subject == "inv1" && visibility == "private" && access == "write"
    ));
    assert!(matches!(
      parse_args(&["grant", "list"]),
      Ok((
        Some(Command::Grant {
          action: GrantAction::List
        }),
        None
      ))
    ));
    assert!(matches!(
      parse_args(&["grant", "revoke", "abc123"]),
      Ok((
        Some(Command::Grant {
          action: GrantAction::Revoke { id }
        }),
        None
      )) if id == "abc123"
    ));
  }

  #[test]
  fn parses_audit_subcommands() {
    assert!(matches!(
      parse_args(&["audit", "list"]),
      Ok((
        Some(Command::Audit {
          action: AuditAction::List { subject: None, limit }
        }),
        None
      )) if limit == 50
    ));
    assert!(matches!(
      parse_args(&["audit", "list", "--subject", "inv1", "--limit", "5"]),
      Ok((
        Some(Command::Audit {
          action: AuditAction::List { subject, limit }
        }),
        None
      )) if subject.as_deref() == Some("inv1") && limit == 5
    ));
  }

  #[test]
  fn invite_subcommands_validate_their_arguments() {
    assert_eq!(
      kind(parse_args(&["invite"])),
      ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    );
    assert_eq!(
      kind(parse_args(&["invite", "create", "--rolee", "viewer"])),
      ErrorKind::UnknownArgument
    );
  }

  #[test]
  fn token_subcommands_validate_their_arguments() {
    // A bare `token` shows the subcommand help (still a non-zero exit)
    // because clap sets `arg_required_else_help` for a required subcommand.
    assert_eq!(
      kind(parse_args(&["token"])),
      ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    );
    assert_eq!(
      kind(parse_args(&["token", "create"])),
      ErrorKind::MissingRequiredArgument
    );
    assert_eq!(
      kind(parse_args(&["token", "revoke"])),
      ErrorKind::MissingRequiredArgument
    );
  }

  #[test]
  fn token_subcommands_accept_config() {
    let (command, config) = parse_args(&["--config", "a.toml", "token", "list"]).expect("parses");
    assert!(matches!(command, Some(Command::Token { .. })));
    assert_eq!(config, Some(PathBuf::from("a.toml")));
  }

  #[test]
  fn mcp_subcommands_validate_their_arguments() {
    // A bare `mcp` shows the subcommand help (still a non-zero exit), like `token`.
    assert_eq!(
      kind(parse_args(&["mcp"])),
      ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    );
    assert_eq!(kind(parse_args(&["mcp", "verify"])), ErrorKind::MissingRequiredArgument);
    // `--token` and `--scope` describe the same credential differently.
    assert_eq!(
      kind(parse_args(&[
        "mcp",
        "install",
        "codex",
        "--token",
        "v1.x.y",
        "--scope",
        "read:public"
      ])),
      ErrorKind::ArgumentConflict
    );
  }

  #[test]
  fn mcp_install_parses_client_flags_and_print_mode() {
    assert!(matches!(
      parse_args(&["mcp", "install", "codex"]),
      Ok((
        Some(Command::Mcp {
          action: McpAction::Install {
            client,
            token: None,
            scope: None,
            print: false
          }
        }),
        None
      )) if client.as_deref() == Some("codex")
    ));
    assert!(matches!(
      parse_args(&["mcp", "install", "--print"]),
      Ok((
        Some(Command::Mcp {
          action: McpAction::Install {
            client: None,
            print: true,
            ..
          }
        }),
        None
      ))
    ));
    assert!(matches!(
      parse_args(&["mcp", "install", "vscode", "--scope", "read:public"]),
      Ok((
        Some(Command::Mcp {
          action: McpAction::Install {
            scope: Some(scope),
            ..
          }
        }),
        None
      )) if scope == "read:public"
    ));
    assert!(matches!(
      parse_args(&["mcp", "verify", "codex"]),
      Ok((
        Some(Command::Mcp {
          action: McpAction::Verify { client }
        }),
        None
      )) if client == "codex"
    ));
  }

  #[test]
  fn parses_seed_options_and_rejects_conflicts() {
    for (args, expected) in [
      (vec!["--seed"], Command::Seed),
      (
        vec!["--setup", "--seed"],
        Command::Setup {
          seed: true,
          no_seed: false,
        },
      ),
      (
        vec!["--setup", "--no-seed"],
        Command::Setup {
          seed: false,
          no_seed: true,
        },
      ),
      (
        vec!["--setup"],
        Command::Setup {
          seed: false,
          no_seed: false,
        },
      ),
    ] {
      assert_eq!(parse_args(&args).unwrap().0, Some(expected));
    }
    assert_eq!(
      kind(parse_args(&["--setup", "--seed", "--no-seed"])),
      ErrorKind::ArgumentConflict
    );
  }

  #[test]
  fn parses_tailscale_with_headless() {
    let (command, config) = parse_args(&["--open", "--headless", "--tailscale"]).unwrap();
    assert_eq!(
      command,
      Some(Command::Open {
        restart: false,
        browser: false,
        headless: true,
        tailscale: true,
        create_vault_url: None,
      })
    );
    assert_eq!(config, None);
  }

  #[test]
  fn accepts_config_before_or_after_command() {
    for args in [
      vec!["-c", "custom.toml", "--open", "--headless"],
      vec!["--open", "--config", "custom.toml", "--headless"],
      vec!["--open", "--headless", "--config=custom.toml"],
    ] {
      let (command, config) = parse_args(&args).unwrap();
      assert_eq!(
        command,
        Some(Command::Open {
          restart: false,
          browser: false,
          headless: true,
          tailscale: false,
          create_vault_url: None,
        })
      );
      assert_eq!(config.as_deref(), Some(Path::new("custom.toml")));
    }
  }

  #[test]
  fn rejects_missing_or_repeated_config() {
    assert_eq!(kind(parse_args(&["-c"])), ErrorKind::InvalidValue);
    assert_eq!(
      kind(parse_args(&["-c", "a", "--config", "b"])),
      ErrorKind::ArgumentConflict
    );
  }

  #[test]
  fn rejects_conflicting_repeated_and_unknown_options() {
    assert_eq!(
      kind(parse_args(&["--open", "--browser", "--headless"])),
      ErrorKind::ArgumentConflict
    );
    assert_eq!(
      kind(parse_args(&["--open", "--restart", "--restart"])),
      ErrorKind::ArgumentConflict
    );
    assert_eq!(kind(parse_args(&["--unknown"])), ErrorKind::UnknownArgument);
  }

  #[test]
  fn help_is_reported_as_a_display_error() {
    for flag in ["--help", "-h"] {
      assert_eq!(kind(parse_args(&[flag])), ErrorKind::DisplayHelp);
    }
  }

  #[test]
  fn error_paths_share_the_same_type() {
    let error: crate::CliError = crate::error::Error::MissingHome;
    let result: crate::prelude::CliResult<()> = Err(error);
    assert!(matches!(result, Err(Error::MissingHome)));
  }

  #[cfg(target_os = "linux")]
  #[test]
  fn public_broker_requires_one_config_path() {
    assert!(matches!(
      parse_args(&["--public-broker", "/tmp/public.json"]),
      Ok((Some(Command::PublicBroker { .. }), None))
    ));
    assert_eq!(
      kind(parse_args(&["--public-broker"])),
      ErrorKind::MissingRequiredArgument
    );
    assert_eq!(
      kind(parse_args(&["--public-broker", "a", "b"])),
      ErrorKind::UnknownArgument
    );
    assert_eq!(
      kind(parse_args(&["--config", "a", "--public-broker", "b"])),
      ErrorKind::ArgumentConflict
    );
  }

  #[test]
  fn parses_public_skill_materialization_arguments() {
    let (command, config) = parse_args(&[
      "--materialize-skill",
      "check-email",
      "--launcher",
      "/state/mcp-client",
      "--destination",
      "/tmp/skills/check-email",
    ])
    .unwrap();
    assert_eq!(
      command,
      Some(Command::MaterializeSkill {
        name: "check-email".into(),
        target: target("/state/mcp-client", "/tmp/skills/check-email", false),
      })
    );
    assert_eq!(config, None);
  }

  #[test]
  fn materialization_requires_both_paths_and_rejects_extra_arguments() {
    for args in [
      vec!["--materialize-skill"],
      vec!["--materialize-skill", "check-email"],
      vec!["--materialize-skill", "check-email", "--launcher", "/state/mcp-client"],
      vec![
        "--materialize-skill",
        "check-email",
        "--launcher",
        "/state/mcp-client",
        "--destination",
        "/tmp/skills/check-email",
        "extra",
      ],
    ] {
      assert!(parse_args(&args).is_err(), "{args:?}");
    }
  }

  #[test]
  fn parses_public_skill_materialization_with_refresh() {
    let (command, _config) = parse_args(&[
      "--materialize-skill",
      "check-email",
      "--launcher",
      "/state/mcp-client",
      "--destination",
      "/tmp/skills/check-email",
      "--refresh",
    ])
    .unwrap();
    assert!(matches!(
      command,
      Some(Command::MaterializeSkill {
        target: MaterializeTarget { refresh: true, .. },
        ..
      })
    ));
  }

  #[test]
  fn parses_owner_skill_materialization_arguments() {
    for (visibility, expected) in [
      ("internal", OwnerSkillVisibility::Internal),
      ("private", OwnerSkillVisibility::Private),
    ] {
      let (command, config) = parse_args(&[
        "--materialize-owner-skill",
        "staff-guide",
        "--visibility",
        visibility,
        "--launcher",
        "/state/mcp-client",
        "--destination",
        "/tmp/skills/staff-guide",
      ])
      .unwrap();
      assert_eq!(
        command,
        Some(Command::MaterializeOwnerSkill {
          name: "staff-guide".into(),
          visibility: expected,
          target: target("/state/mcp-client", "/tmp/skills/staff-guide", false),
        })
      );
      assert_eq!(config, None);
    }
  }

  #[test]
  fn owner_materialization_requires_valid_visibility_and_paths() {
    assert_eq!(
      kind(parse_args(&["--materialize-owner-skill"])),
      ErrorKind::MissingRequiredArgument
    );
    assert_eq!(
      kind(parse_args(&[
        "--materialize-owner-skill",
        "staff-guide",
        "--launcher",
        "x",
        "--destination",
        "y"
      ])),
      ErrorKind::MissingRequiredArgument
    );
    assert_eq!(
      kind(parse_args(&[
        "--materialize-owner-skill",
        "staff-guide",
        "--visibility",
        "public",
        "--launcher",
        "x",
        "--destination",
        "y"
      ])),
      ErrorKind::InvalidValue
    );
    assert_eq!(
      kind(parse_args(&[
        "--materialize-owner-skill",
        "staff-guide",
        "--visibility",
        "private",
        "--launcher",
        "x"
      ])),
      ErrorKind::MissingRequiredArgument
    );
    assert_eq!(
      kind(parse_args(&[
        "--materialize-owner-skill",
        "staff-guide",
        "--visibility",
        "private",
        "--launcher",
        "x",
        "--destination",
        "y",
        "--visibility",
        "internal",
      ])),
      ErrorKind::ArgumentConflict
    );
  }
}
