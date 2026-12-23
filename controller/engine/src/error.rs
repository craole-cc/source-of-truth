#[macros::prelude(prefix = "engine_error")]
pub mod definitions {
  use crate::__internal::prelude::*;

  pub type Result<T> = StdResult<T, Error>;
  pub type Report<T> = MietteResult<T>;

  #[derive(Debug, miette::Diagnostic, thiserror::Error)]
  pub enum Error {
    #[error("manifest exceeds the {kind} limit")]
    #[diagnostic(code(engine::manifest_limit))]
    ManifestLimit { kind: &'static str },
    #[error("invalid manifest: {reason}")]
    #[diagnostic(code(engine::manifest_invalid))]
    ManifestInvalid { reason: &'static str },
    #[error("invalid manifest JSON")]
    #[diagnostic(code(engine::manifest_json))]
    ManifestJson {
      #[source]
      source: JsonError,
    },
    #[error("invalid manifest path encoding")]
    #[diagnostic(code(engine::manifest_base64))]
    ManifestBase64 {
      #[source]
      source: Base64DecodeError,
    },
    #[error("vault service is not configured")]
    #[diagnostic(code(engine::vault_service_unavailable), help("Set up a vault first."))]
    VaultServiceUnavailable,
    #[error("the {resource} lock is unavailable")]
    #[diagnostic(code(engine::lock_poisoned), help("Restart the application and retry."))]
    LockPoisoned { resource: &'static str },
    #[error("vault configuration is unavailable")]
    #[diagnostic(
      code(engine::shared_vault_configuration),
      help("Correct the vault configuration and retry.")
    )]
    SharedVaultConfiguration {
      #[source]
      #[diagnostic_source]
      source: Box<dyn Diagnostic + Send + Sync>,
    },
    #[error("invalid vault entry path: {reason}")]
    #[diagnostic(
      code(engine::invalid_entry_path),
      help("Choose a visible Markdown entry inside the vault.")
    )]
    InvalidEntryPath { reason: String },
    #[error("{operation}")]
    #[diagnostic(code(engine::entry_io), help("Check the entry and filesystem permissions."))]
    EntryIo {
      operation: &'static str,
      #[source]
      source: IOError,
    },
    #[error("{operation}")]
    #[diagnostic(
      code(engine::entry_filesystem),
      help("Check the entry and filesystem permissions.")
    )]
    EntryFilesystem {
      operation: &'static str,
      #[source]
      source: Errno,
    },
    #[error("the entry must be a regular Markdown file within the size limit")]
    #[diagnostic(
      code(engine::invalid_entry_file),
      help("Choose a regular Markdown entry within the size limit.")
    )]
    InvalidEntryFile,
    #[error("the Markdown body is too large or contains a NUL byte")]
    #[diagnostic(
      code(engine::invalid_entry_body),
      help("Reduce the body size and remove NUL bytes.")
    )]
    InvalidEntryBody,
    #[error("could not prepare a save")]
    #[diagnostic(code(engine::entry_random), help("Check operating system randomness and retry."))]
    EntryRandom {
      #[source]
      source: RandomError,
    },
    #[error("the entry could not be verified or restored after save; a file remains at {temporary}")]
    #[diagnostic(
      code(engine::entry_save_recovery),
      help("Inspect the recovery file before retrying.")
    )]
    EntrySaveRecovery {
      temporary: String,
      #[related]
      problems: Vec<Self>,
    },
    #[error("the original entry was restored after save verification failed")]
    #[diagnostic(
      code(engine::entry_verification_restored),
      help("Inspect the cause before retrying.")
    )]
    EntryVerificationRestored {
      #[source]
      #[diagnostic_source]
      source: Box<dyn Diagnostic + Send + Sync>,
    },
    #[error("could not remove temporary entry {temporary}; saved: {published}")]
    #[diagnostic(
      code(engine::entry_cleanup),
      help("Inspect the temporary entry before removing it.")
    )]
    EntryCleanup {
      temporary: String,
      published: bool,
      #[source]
      source: Errno,
    },
    #[error("save failed and temporary entry {temporary} could not be removed: {cleanup}")]
    #[diagnostic(
      code(engine::entry_cleanup_after_failure),
      help("Inspect the temporary entry before removing it.")
    )]
    EntryCleanupAfterFailure {
      temporary: String,
      cleanup: Errno,
      #[source]
      #[diagnostic_source]
      source: Box<dyn Diagnostic + Send + Sync>,
    },
    #[error("{task} failed")]
    #[diagnostic(
      code(engine::task_failed),
      help("Inspect the underlying task failure and retry.")
    )]
    TaskFailed {
      task: &'static str,
      #[source]
      source: JoinError,
    },
    #[error("{operation}: {} ({added} entries added)", path.display())]
    #[diagnostic(
      code(engine::seed_io),
      help("Check the path and permissions; existing entries were not replaced.")
    )]
    SeedIo {
      operation: &'static str,
      path: PathBuf,
      added: usize,
      #[source]
      source: IOError,
    },
    #[error("{operation}: {path} ({added} entries added)")]
    #[diagnostic(
      code(engine::seed_filesystem),
      help("Inspect the path and retry; existing entries were not replaced.")
    )]
    SeedFilesystem {
      operation: &'static str,
      path: String,
      added: usize,
      #[source]
      source: Errno,
    },
    #[error("could not prepare a starter entry ({added} entries added)")]
    #[diagnostic(code(engine::seed_random), help("Check operating system randomness and retry."))]
    SeedRandom {
      added: usize,
      #[source]
      source: RandomError,
    },
    #[error("could not remove temporary starter entry {temporary} ({added} entries added)")]
    #[diagnostic(
      code(engine::seed_cleanup),
      help("Inspect the temporary entry before removing it.")
    )]
    SeedCleanup {
      temporary: String,
      added: usize,
      #[source]
      source: Errno,
    },
    #[error(
      "starter operation failed and temporary entry {temporary} could not be removed: {cleanup} ({added} entries added)"
    )]
    #[diagnostic(
      code(engine::seed_cleanup_after_error),
      help("Inspect the temporary entry before removing it.")
    )]
    SeedCleanupAfterError {
      temporary: String,
      added: usize,
      cleanup: Errno,
      #[source]
      #[diagnostic_source]
      source: Box<dyn Diagnostic + Send + Sync>,
    },
    #[error("invalid starter path: {path}")]
    #[diagnostic(code(engine::seed_invalid_path), help("Repair the embedded starter manifest."))]
    SeedInvalidPath { path: String },
    #[error("starter entry {path} has no ID")]
    #[diagnostic(code(engine::seed_missing_id), help("Repair the embedded starter manifest."))]
    SeedMissingId { path: String },
    #[error("starter entry {starter} has ID {id}, already used by {}; no entries were added", existing.display())]
    #[diagnostic(
      code(engine::seed_id_conflict),
      help("Resolve the duplicate ID before retrying.")
    )]
    SeedIdConflict {
      starter: String,
      id: String,
      existing: PathBuf,
    },
    #[error("could not make starter path relative to vault: {}", path.display())]
    #[diagnostic(code(engine::seed_relative_path), help("Check the selected vault directory."))]
    SeedRelativePath {
      path: PathBuf,
      #[source]
      source: StripPrefixError,
    },
    #[error("the private application address is not loopback")]
    #[diagnostic(
      code(engine::openbot_non_loopback),
      help("Start the application on a local address.")
    )]
    OpenbotNonLoopback,
    #[error("{operation}")]
    #[diagnostic(
      code(engine::openbot_http),
      help("Check the running application and inspect its connection status.")
    )]
    OpenbotHttp {
      operation: &'static str,
      #[source]
      source: HttpError,
    },
    #[error("the private application refused the request (HTTP {status})")]
    #[diagnostic(
      code(engine::openbot_request_refused),
      help("Check the application and its access settings.")
    )]
    OpenbotRequestRefused { status: u16 },
    #[error("the application did not confirm the OpenBot access change")]
    #[diagnostic(
      code(engine::openbot_unconfirmed),
      help("Inspect Connect an app for the current status before retrying.")
    )]
    OpenbotUnconfirmed,
    #[error("could not look up the OpenBot account")]
    #[diagnostic(
      code(engine::openbot_account_lookup),
      help("Check that the OpenBot system account exists.")
    )]
    OpenbotAccountLookup {
      #[source]
      source: IOError,
    },
    #[error("the OpenBot system account is unavailable")]
    #[diagnostic(
      code(engine::openbot_account_unavailable),
      help("Create the OpenBot system account and retry.")
    )]
    OpenbotAccountUnavailable,
    #[error("OpenBot account lookup returned invalid text")]
    #[diagnostic(
      code(engine::openbot_account_text),
      help("Check the id command output and retry.")
    )]
    OpenbotAccountText {
      #[source]
      source: Utf8Error,
    },
    #[error("OpenBot account lookup returned an invalid UID")]
    #[diagnostic(
      code(engine::openbot_account_uid),
      help("Check the OpenBot account's UID and retry.")
    )]
    OpenbotAccountUid {
      #[source]
      source: ParseIntError,
    },
    #[error("entry path is invalid")]
    #[diagnostic(
      code(engine::entry_path_invalid),
      help("Choose a visible Markdown entry inside the vault.")
    )]
    EntryPathInvalid,
    #[error("entry path must be a relative vault path")]
    #[diagnostic(
      code(engine::entry_path_not_relative),
      help("Choose a path relative to the vault root.")
    )]
    EntryPathNotRelative,
    #[error("entry path must identify a Markdown file")]
    #[diagnostic(code(engine::entry_path_not_markdown), help("Choose a .md or .markdown file."))]
    EntryPathNotMarkdown,
    #[error("could not list the working vault files")]
    #[diagnostic(
      code(engine::vault_git_list),
      help("Check the vault repository and its permissions, then retry.")
    )]
    VaultGitList {
      #[source]
      source: IOError,
    },
    #[error("Git could not list working vault files.")]
    #[diagnostic(
      code(engine::vault_git_list_failed),
      help("Inspect the Git repository status and retry.")
    )]
    VaultGitListFailed { status: ExitStatus },
    #[error("{operation}: {}", path.display())]
    #[diagnostic(
      code(engine::vault_state_io),
      help("Check the vault state directory and its permissions.")
    )]
    VaultStateIo {
      operation: &'static str,
      path: PathBuf,
      #[source]
      source: IOError,
    },
    #[error("the vault state is invalid: {reason}")]
    #[diagnostic(
      code(engine::vault_state_invalid),
      help("Inspect the vault state directory before retrying.")
    )]
    VaultStateInvalid { reason: &'static str },
    #[error("vault state is already in use")]
    #[diagnostic(
      code(engine::vault_state_locked),
      help("Stop the other {} process and retry.", configuration::APP_NAME)
    )]
    VaultStateLocked {
      #[source]
      source: TryLockError,
    },
    #[error("{detail}")]
    #[diagnostic(
      code(engine::vault_validation_failed),
      help("Correct the reported vault entries and run validation again.")
    )]
    VaultValidationFailed { detail: String },
    #[error("Vault validation failed. Check that Python and the validator dependencies are available.")]
    #[diagnostic(
      code(engine::vault_validation_unavailable),
      help("Install Python and the validator dependencies, then retry.")
    )]
    VaultValidationUnavailable,
    #[error("the OpenBot account must not be the root account")]
    #[diagnostic(
      code(engine::openbot_account_root),
      help("Use a non-root OpenBot system account.")
    )]
    OpenbotAccountRoot,
    #[error("could not create an OpenBot grant nonce")]
    #[diagnostic(
      code(engine::openbot_grant_nonce),
      help("Check the system random source and retry.")
    )]
    OpenbotGrantNonce {
      #[source]
      source: RandomError,
    },
    #[error("{operation} at {}", path.display())]
    #[diagnostic(
      code(engine::openbot_grant_io),
      help("Check the application state directory and its permissions.")
    )]
    OpenbotGrantIo {
      operation: &'static str,
      path: PathBuf,
      #[source]
      source: IOError,
    },
    #[error("refusing to remove an unsafe OpenBot grant")]
    #[diagnostic(
      code(engine::openbot_grant_unsafe),
      help("Inspect the grant file and remove it manually only if it is safe.")
    )]
    OpenbotGrantUnsafe,
    #[error("OpenBot management is not configured")]
    #[diagnostic(
      code(engine::openbot_management_not_configured),
      help("Set {} and retry.", configuration::env_key("OPENBOT_TEAM_ADDRESS"))
    )]
    OpenbotManagementNotConfigured {
      #[source]
      source: VarError,
    },
    #[error("the OpenBot management address is invalid")]
    #[diagnostic(
      code(engine::openbot_management_address),
      help("Set {} to a loopback IP address and port.", configuration::env_key("OPENBOT_TEAM_ADDRESS"))
    )]
    OpenbotManagementAddress {
      #[source]
      source: AddrParseError,
    },
    #[error("OpenBot management must use a loopback address.")]
    #[diagnostic(
      code(engine::openbot_management_non_loopback),
      help("Set {} to a loopback address.", configuration::env_key("OPENBOT_TEAM_ADDRESS"))
    )]
    OpenbotManagementNonLoopback,
    #[error("OpenBot management authentication is not configured.")]
    #[diagnostic(
      code(engine::openbot_management_token_missing),
      help("Set {} and retry.", configuration::env_key("OPENBOT_TEAM_TOKEN_FILE"))
    )]
    OpenbotManagementTokenMissing,
    #[error("could not initialize the OpenBot management client")]
    #[diagnostic(
      code(engine::openbot_management_client),
      help("Check the client configuration and retry.")
    )]
    OpenbotManagementClient {
      #[source]
      source: HttpError,
    },
    #[error("could not reach OpenBot compatibility information")]
    #[diagnostic(
      code(engine::openbot_management_compatibility_request),
      help("Check that OpenBot is running at the configured address.")
    )]
    OpenbotManagementCompatibilityRequest {
      #[source]
      source: HttpError,
    },
    #[error("OpenBot compatibility information is unavailable (HTTP {status})")]
    #[diagnostic(
      code(engine::openbot_management_compatibility_status),
      help("Check the OpenBot version and retry.")
    )]
    OpenbotManagementCompatibilityStatus { status: u16 },
    #[error("OpenBot returned invalid compatibility information")]
    #[diagnostic(
      code(engine::openbot_management_compatibility_response),
      help("Check the OpenBot version and retry.")
    )]
    OpenbotManagementCompatibilityResponse {
      #[source]
      source: HttpError,
    },
    #[error("OpenBot does not support the required management protocol.")]
    #[diagnostic(
      code(engine::openbot_management_protocol),
      help("Upgrade OpenBot to a version that supports MCP server management.")
    )]
    OpenbotManagementProtocolUnsupported,
    #[error("could not reach OpenBot management")]
    #[diagnostic(
      code(engine::openbot_management_request),
      help("Check that OpenBot is running at the configured address.")
    )]
    OpenbotManagementRequest {
      #[source]
      source: HttpError,
    },
    #[error("OpenBot management returned HTTP {status}.")]
    #[diagnostic(
      code(engine::openbot_management_status),
      help("Check the OpenBot status and retry.")
    )]
    OpenbotManagementStatus { status: u16 },
    #[error("OpenBot management returned an invalid response")]
    #[diagnostic(
      code(engine::openbot_management_response),
      help("Check the OpenBot version and retry.")
    )]
    OpenbotManagementResponse {
      #[source]
      source: HttpError,
    },
    #[error("OpenBot returned an invalid server list.")]
    #[diagnostic(
      code(engine::openbot_management_server_list),
      help("Check the OpenBot version and retry.")
    )]
    OpenbotManagementServerList,
    #[error("could not {operation} OpenBot management authentication at {}", path.display())]
    #[diagnostic(
      code(engine::openbot_management_token_io),
      help("Check the authentication file and its permissions.")
    )]
    OpenbotManagementTokenIo {
      operation: &'static str,
      path: PathBuf,
      #[source]
      source: IOError,
    },
    #[error("OpenBot management authentication file is not private and owner-controlled.")]
    #[diagnostic(
      code(engine::openbot_management_token_unsafe),
      help("Use a regular file owned by this user with mode 0600.")
    )]
    OpenbotManagementTokenUnsafe,
    #[error("OpenBot management authentication is invalid.")]
    #[diagnostic(
      code(engine::openbot_management_token_invalid),
      help("Use a token between 20 and 512 URL-safe characters.")
    )]
    OpenbotManagementTokenInvalid,
    #[error("OpenBot returned an invalid server ID.")]
    #[diagnostic(
      code(engine::openbot_management_server_id),
      help("Inspect the OpenBot server list before retrying.")
    )]
    OpenbotManagementServerId,
    #[error("OpenBot did not confirm the server.")]
    #[diagnostic(
      code(engine::openbot_management_unconfirmed),
      help("Inspect the OpenBot server list before retrying.")
    )]
    OpenbotManagementUnconfirmed,
    #[error("OpenBot did not enable the server.")]
    #[diagnostic(
      code(engine::openbot_management_not_enabled),
      help("Inspect the OpenBot server settings before retrying.")
    )]
    OpenbotManagementNotEnabled,
    #[error("OpenBot saved the server, but its connection test failed.")]
    #[diagnostic(
      code(engine::openbot_management_connection_test),
      help("Check the launcher and the OpenBot connection before retrying.")
    )]
    OpenbotManagementConnectionTestFailed,
    #[error("OpenBot did not confirm server removal.")]
    #[diagnostic(
      code(engine::openbot_management_removal),
      help("Inspect the OpenBot server list before retrying.")
    )]
    OpenbotManagementRemovalUnconfirmed,
    #[error("The OpenBot launcher must be an absolute path.")]
    #[diagnostic(
      code(engine::openbot_management_launcher_relative),
      help("Configure an absolute launcher path.")
    )]
    OpenbotManagementLauncherRelative,
    #[error("The OpenBot launcher path is not valid UTF-8.")]
    #[diagnostic(
      code(engine::openbot_management_launcher_encoding),
      help("Configure a launcher path that is valid UTF-8.")
    )]
    OpenbotManagementLauncherEncoding,
    #[error("Multiple {} servers exist in OpenBot; no configuration was changed.", configuration::APP_NAME)]
    #[diagnostic(
      code(engine::openbot_management_ambiguous),
      help("Remove the duplicate OpenBot servers and retry.")
    )]
    OpenbotManagementAmbiguous,
    #[error("OpenBot already has a different {} server; no configuration was changed.", configuration::APP_NAME)]
    #[diagnostic(
      code(engine::openbot_management_foreign),
      help("Inspect the existing OpenBot server before retrying.")
    )]
    OpenbotManagementForeignConfiguration,
    #[error("OpenBot returned a server without an ID; no configuration was changed.")]
    #[diagnostic(
      code(engine::openbot_management_missing_id),
      help("Inspect the OpenBot server list before retrying.")
    )]
    OpenbotManagementMissingId,
    #[error("OpenBot access was granted, but automatic setup failed: {source}")]
    #[diagnostic(
      code(engine::openbot_management_setup_failed),
      help("OpenBot account access is granted; correct the OpenBot management problem and retry setup.")
    )]
    OpenbotManagementSetupFailed {
      #[source]
      source: Box<Self>,
    },
    #[error("OpenBot access was revoked, but automatic removal failed: {source}")]
    #[diagnostic(
      code(engine::openbot_management_removal_failed),
      help("OpenBot account access is revoked; remove the OpenBot server manually.")
    )]
    OpenbotManagementRemovalFailed {
      #[source]
      source: Box<Self>,
    },
    #[error("could not resolve the repository root")]
    #[diagnostic(
      code(engine::vault_root_resolve),
      help("Check that the repository root exists and is readable.")
    )]
    VaultRootResolve {
      #[source]
      source: IOError,
    },
    #[error("could not resolve the current directory")]
    #[diagnostic(
      code(engine::vault_current_directory),
      help("Check that the current working directory still exists.")
    )]
    VaultCurrentDirectory {
      #[source]
      source: IOError,
    },
    #[error("vault state directory must not be a symlink")]
    #[diagnostic(
      code(engine::vault_state_symlink),
      help("Point the vault state directory at a real directory.")
    )]
    VaultStateSymlink,
    #[error("vault state directory must be separate from the working vault and repository metadata")]
    #[diagnostic(
      code(engine::vault_state_overlap),
      help("Choose a vault state directory outside the vault and its .git directory.")
    )]
    VaultStateSeparate,
    #[error("Basic Memory mirror helper is missing: {}", path.display())]
    #[diagnostic(
      code(engine::vault_helper_missing),
      help("Install the Basic Memory mirror helper at the reported path.")
    )]
    VaultHelperMissing { path: PathBuf },
    #[error("could not run the Basic Memory mirror helper")]
    #[diagnostic(
      code(engine::vault_mirror_spawn),
      help("Check that the mirror helper is executable and its interpreter is available.")
    )]
    VaultMirrorSpawn {
      #[source]
      source: IOError,
    },
    #[error("Basic Memory setup exceeded the 20-minute timeout")]
    #[diagnostic(
      code(engine::vault_mirror_timeout),
      help("Check Basic Memory and the mirror helper, then retry.")
    )]
    VaultMirrorTimeout,
    #[error("Basic Memory setup failed: {detail}")]
    #[diagnostic(
      code(engine::vault_mirror_failed),
      help("Inspect the mirror helper output and retry.")
    )]
    VaultMirrorFailed { detail: String },
    #[error("the Basic Memory helper did not report its MCP launcher")]
    #[diagnostic(
      code(engine::vault_mirror_launcher_missing),
      help("Check the mirror helper output and retry.")
    )]
    VaultMirrorLauncherMissing,
    #[error("the Basic Memory launcher does not belong to a prepared vault snapshot")]
    #[diagnostic(
      code(engine::vault_snapshot_unknown_launcher),
      help("Rebuild the vault snapshot and retry.")
    )]
    VaultSnapshotUnknownLauncher,
    #[error("refusing a symlinked temporary launcher pointer")]
    #[diagnostic(
      code(engine::vault_launcher_pointer_symlink),
      help("Remove the temporary launcher pointer and retry.")
    )]
    VaultLauncherPointerSymlink,
    #[error("{operation}: {}", path.display())]
    #[diagnostic(
      code(engine::vault_launcher_pointer_io),
      help("Check the vault state directory and its permissions.")
    )]
    VaultLauncherPointerIo {
      operation: &'static str,
      path: PathBuf,
      #[source]
      source: IOError,
    },
    #[error("could not start the app-managed MCP launcher")]
    #[diagnostic(
      code(engine::vault_mcp_spawn),
      help("Check the app-managed MCP launcher and retry.")
    )]
    VaultMcpSpawn {
      #[source]
      source: IOError,
    },
    #[error("MCP launcher stdin is unavailable")]
    #[diagnostic(code(engine::vault_mcp_stdin), help("Restart the application and retry."))]
    VaultMcpStdinUnavailable,
    #[error("MCP launcher stdout is unavailable")]
    #[diagnostic(code(engine::vault_mcp_stdout), help("Restart the application and retry."))]
    VaultMcpStdoutUnavailable,
    #[error("could not initialize the MCP launcher")]
    #[diagnostic(
      code(engine::vault_mcp_initialize),
      help("Check the app-managed MCP launcher and retry.")
    )]
    VaultMcpInitialize {
      #[source]
      source: IOError,
    },
    #[error("could not encode an MCP check")]
    #[diagnostic(code(engine::vault_mcp_encode), help("Restart the application and retry."))]
    VaultMcpEncode {
      #[source]
      source: JsonError,
    },
    #[error("could not write an MCP check")]
    #[diagnostic(
      code(engine::vault_mcp_write),
      help("Restart the app-managed MCP launcher and retry.")
    )]
    VaultMcpWrite {
      #[source]
      source: IOError,
    },
    #[error("could not read an MCP check")]
    #[diagnostic(
      code(engine::vault_mcp_read),
      help("Restart the app-managed MCP launcher and retry.")
    )]
    VaultMcpRead {
      #[source]
      source: IOError,
    },
    #[error("the MCP launcher closed without replying")]
    #[diagnostic(
      code(engine::vault_mcp_closed),
      help("Restart the app-managed MCP launcher and retry.")
    )]
    VaultMcpClosed,
    #[error("the MCP launcher returned invalid JSON")]
    #[diagnostic(
      code(engine::vault_mcp_invalid_json),
      help("Check the app-managed MCP launcher and retry.")
    )]
    VaultMcpInvalidJson {
      #[source]
      source: JsonError,
    },
    #[error("{detail}")]
    #[diagnostic(
      code(engine::vault_mcp_request_failed),
      help("Check the app-managed MCP launcher and retry.")
    )]
    VaultMcpRequestFailed { detail: String },
    #[error("the MCP launcher did not complete initialization")]
    #[diagnostic(
      code(engine::vault_mcp_initialization),
      help("Restart the app-managed MCP launcher and retry.")
    )]
    VaultMcpInitializationIncomplete,
    #[error("MCP search probe failed")]
    #[diagnostic(
      code(engine::vault_mcp_search_probe),
      help("Check the read-only vault mirror and retry.")
    )]
    VaultMcpSearchProbeFailed,
    #[error("MCP read probe failed")]
    #[diagnostic(
      code(engine::vault_mcp_read_probe),
      help("Check the read-only vault mirror and retry.")
    )]
    VaultMcpReadProbeFailed,
    #[error("could not start the isolated Basic Memory MCP server")]
    #[diagnostic(
      code(engine::mcp_server_spawn_isolated),
      help("Check the MCP server launcher and retry.")
    )]
    McpServerSpawnIsolated {
      #[source]
      source: IOError,
    },
    #[error("could not inspect MCP stdin flags")]
    #[diagnostic(code(engine::mcp_stdin_inspect), help("Restart the application and retry."))]
    McpStdinInspect {
      #[source]
      source: Errno,
    },
    #[error("could not make MCP stdin nonblocking")]
    #[diagnostic(code(engine::mcp_stdin_nonblocking), help("Restart the application and retry."))]
    McpStdinNonblocking {
      #[source]
      source: Errno,
    },
    #[error("MCP {operation} failed")]
    #[diagnostic(code(engine::mcp_exchange), help("Check the MCP server and retry."))]
    McpExchange {
      operation: &'static str,
      #[source]
      #[diagnostic_source]
      source: Box<dyn Diagnostic + Send + Sync>,
    },
    #[error("could not encode MCP request")]
    #[diagnostic(code(engine::mcp_encode_request), help("Restart the application and retry."))]
    McpEncodeRequest {
      #[source]
      source: JsonError,
    },
    #[error("invalid MCP write timeout")]
    #[diagnostic(
      code(engine::mcp_write_timeout_invalid),
      help("Restart the application and retry.")
    )]
    McpWriteTimeoutInvalid {
      #[source]
      source: Box<dyn StdError + Send + Sync>,
    },
    #[error("could not wait for MCP stdin")]
    #[diagnostic(code(engine::mcp_stdin_wait), help("Restart the application and retry."))]
    McpStdinWait {
      #[source]
      source: Errno,
    },
    #[error("could not write MCP request")]
    #[diagnostic(code(engine::mcp_write_request), help("Restart the MCP server and retry."))]
    McpWriteRequest {
      #[source]
      source: IOError,
    },
    #[error("could not read MCP response")]
    #[diagnostic(code(engine::mcp_read_response), help("Restart the MCP server and retry."))]
    McpReadResponse {
      #[source]
      source: IOError,
    },
    #[error("Basic Memory MCP returned invalid UTF-8")]
    #[diagnostic(code(engine::mcp_invalid_utf8), help("Check the MCP server response and retry."))]
    McpInvalidUtf8 {
      #[source]
      source: Utf8Error,
    },
    #[error("could not encode MCP result")]
    #[diagnostic(code(engine::mcp_encode_result), help("Restart the application and retry."))]
    McpEncodeResult {
      #[source]
      source: JsonError,
    },
    #[error("query must contain between 1 and {max} bytes")]
    #[diagnostic(code(engine::search_query_invalid), help("Shorten the query and retry."))]
    SearchQueryInvalid { max: usize },
    #[error("{context}")]
    #[diagnostic(
      code(engine::io),
      help("Check the filesystem or operating-system state, then retry.")
    )]
    Io {
      context: &'static str,
      #[source]
      source: IOError,
    },
    #[error("{context}: {}", path.display())]
    #[diagnostic(code(engine::file), help("Check the file path and permissions, then retry."))]
    File {
      context: &'static str,
      path: PathBuf,
      #[source]
      source: IOError,
    },
    #[error(transparent)]
    #[diagnostic(transparent)]
    Configuration(#[from] ConfigurationError),
    #[error(transparent)]
    #[diagnostic(transparent)]
    Web(#[from] WebError),
    #[error("{} is already running; use --restart", configuration::APP_NAME)]
    #[diagnostic(
      code(engine::already_running),
      help("Use --restart or stop the running application first.")
    )]
    AlreadyRunning,
    #[error("{} is already starting or running", configuration::APP_NAME)]
    #[diagnostic(
      code(engine::already_starting),
      help("Wait for startup to finish or stop the application first.")
    )]
    AlreadyStarting,
    #[error(
      "a running {} is registered, but its private browser session at {address} is not reachable",
      configuration::APP_NAME
    )]
    #[diagnostic(
      code(engine::private_session_unreachable),
      help(
        "It may still be starting, or a headless instance may be running without a browser session. Retry, or use --restart (or --stop) to reset it."
      )
    )]
    PrivateSessionUnreachable {
      address: std::net::SocketAddrV4,
      #[source]
      source: IOError,
    },
    #[error("could not acquire the {} application lock", configuration::APP_NAME)]
    #[diagnostic(
      code(engine::application_lock),
      help("Check the application state directory and its permissions.")
    )]
    ApplicationLock(#[source] IOError),
    #[error("refusing symlinked application lock")]
    #[diagnostic(
      code(engine::symlinked_application_lock),
      help("Remove the symlink and let the application create a real lock file.")
    )]
    SymlinkedApplicationLock,
    #[error("no available web port")]
    #[diagnostic(
      code(engine::no_available_web_port),
      help("Stop another service or choose a free port.")
    )]
    NoAvailableWebPort,
    #[error("could not prepare a browser launch URL")]
    #[diagnostic(
      code(engine::missing_browser_launch_url),
      help("Check the application address and retry.")
    )]
    MissingBrowserLaunchUrl,
    #[error("{} must be 127.0.0.1 in Docker mode", configuration::env_key("LOCAL_ADDRESS"))]
    #[diagnostic(
      code(engine::invalid_docker_local_address),
      help("Set {} to 127.0.0.1.", configuration::env_key("LOCAL_ADDRESS"))
    )]
    InvalidDockerLocalAddress,
    #[error("{} must be a valid non-zero port in Docker mode", configuration::env_key("LOCAL_PORT"))]
    #[diagnostic(
      code(engine::invalid_docker_local_port),
      help("Set {} to a non-zero port number.", configuration::env_key("LOCAL_PORT"))
    )]
    InvalidDockerLocalPort,
    #[error("invalid private browser session record at {}", .0.display())]
    #[diagnostic(
      code(engine::invalid_desktop_session),
      help("Remove the invalid session record and reopen the application.")
    )]
    InvalidDesktopSession(PathBuf),
    #[error("invalid vault setup: {0}")]
    #[diagnostic(
      code(engine::invalid_vault_setup),
      help("Correct the vault setup details and retry.")
    )]
    InvalidVaultSetup(String),
    #[error("skill bundle could not be materialized: {0}")]
    #[diagnostic(code(engine::skill_materialization), help("Inspect the skill bundle and retry."))]
    SkillMaterialization(String),
    #[error("could not read existing skill registration file at {}", path.display())]
    #[diagnostic(
      code(engine::skill_registration_read),
      help("Check the skill registration file and retry.")
    )]
    SkillRegistrationRead {
      path: PathBuf,
      #[source]
      source: IOError,
    },
    #[error("existing skill registration file at {} is invalid JSON", path.display())]
    #[diagnostic(
      code(engine::skill_registration_invalid),
      help("Repair the skill registration file and retry.")
    )]
    SkillRegistrationInvalid {
      path: PathBuf,
      #[source]
      source: JsonError,
    },
    #[error("could not remove stale skill bundle at {} for refresh", path.display())]
    #[diagnostic(
      code(engine::skill_bundle_remove),
      help("Remove the stale skill bundle manually and retry.")
    )]
    SkillBundleRemove {
      path: PathBuf,
      #[source]
      source: IOError,
    },
    #[error("could not determine current snapshot commit")]
    #[diagnostic(
      code(engine::skill_snapshot_commit_missing),
      help("Check the vault snapshot and retry.")
    )]
    SkillSnapshotCommitMissing,
    #[error("vault setup target already exists and is not empty: {}", .0.display())]
    #[diagnostic(
      code(engine::vault_setup_target_exists),
      help("Choose an empty target or open the existing vault.")
    )]
    VaultSetupTargetExists(PathBuf),
    #[error("could not start {command} while setting up the vault at {}", path.display())]
    #[diagnostic(
      code(engine::command_spawn),
      help("Check that the command is installed and can run.")
    )]
    CommandSpawn {
      command: &'static str,
      path: PathBuf,
      #[source]
      source: IOError,
    },
    #[error("{command} failed while setting up the vault at {} ({status}): {output}", path.display())]
    #[diagnostic(code(engine::command_failed), help("Inspect the command output and retry."))]
    CommandFailed {
      command: &'static str,
      path: PathBuf,
      status: ExitStatus,
      output: String,
    },
    #[error("{provider} repository creation failed with HTTP status {status}")]
    #[diagnostic(
      code(engine::vault_setup_provider),
      help("Check the provider status and credentials, then retry.")
    )]
    VaultSetupProvider { provider: &'static str, status: u16 },
    #[error("{provider} may have created repository {remote_url}, but its response could not be read (HTTP {status})")]
    #[diagnostic(
      code(engine::vault_setup_provider_created),
      help("Check the provider before retrying; the repository may already exist.")
    )]
    VaultSetupProviderCreated {
      provider: &'static str,
      remote_url: String,
      status: u16,
    },
    #[error("{provider} created repository {remote_url}, but local setup did not finish")]
    #[diagnostic(
      code(engine::remote_created_local_setup),
      help("Finish setup for the created repository before retrying.")
    )]
    RemoteCreatedLocalSetupFailed {
      provider: &'static str,
      remote_url: String,
      #[source]
      #[diagnostic_source]
      source: Box<dyn Diagnostic + Send + Sync>,
    },
    #[error("set {name} to create a hosted vault repository")]
    #[diagnostic(
      code(engine::vault_setup_missing_credential),
      help("Set the named credential and retry.")
    )]
    VaultSetupMissingCredential {
      name: &'static str,
      #[source]
      source: VarError,
    },
    #[error("{provider} {operation} response could not be read")]
    #[diagnostic(
      code(engine::vault_setup_provider_response),
      help("Check the provider response and retry.")
    )]
    VaultSetupProviderResponse {
      provider: &'static str,
      operation: &'static str,
      #[source]
      source: HttpError,
    },
    #[error("could not build the HTTP client for vault setup")]
    #[diagnostic(
      code(engine::vault_setup_http_client),
      help("Check the HTTP client configuration and retry.")
    )]
    VaultSetupHttpClient {
      #[source]
      source: HttpError,
    },
    #[error("preview this repository before confirming adoption")]
    #[diagnostic(
      code(engine::vault_adoption_preview_required),
      help("Preview the repository first, then confirm adoption.")
    )]
    VaultAdoptionPreviewRequired,
    #[error("{path} changed since it was previewed; preview it again before confirming adoption")]
    #[diagnostic(
      code(engine::vault_adoption_preview_changed),
      help("Preview the repository again before confirming adoption.")
    )]
    VaultAdoptionPreviewChanged { path: PathBuf },
    #[error("vault setup is only available when the selected vault is missing")]
    #[diagnostic(
      code(engine::vault_setup_not_missing),
      help("Open the existing vault or choose a missing vault to set up.")
    )]
    VaultSetupNotMissing,
    #[error(
      "a vault was already created at {path}; retry with the same name and path to finish saving its configuration"
    )]
    #[diagnostic(
      code(engine::vault_setup_pending_mismatch),
      help("Retry with the same name and path to finish saving the configuration.")
    )]
    VaultSetupPendingMismatch { path: PathBuf },
    #[error("vault was prepared at {path} but starter entries could not be installed: {source}")]
    #[diagnostic(
      code(engine::vault_setup_seed_failed),
      help("Retry setup with the same name and path after fixing the starter entries.")
    )]
    VaultSetupSeedFailed {
      path: PathBuf,
      #[source]
      #[diagnostic_source]
      source: Box<dyn Diagnostic + Send + Sync>,
    },
    #[error(
      "vault was created at {path} but its configuration could not be saved: {source}. Retry with the same name and path after fixing the error."
    )]
    #[diagnostic(
      code(engine::vault_setup_config_save_failed),
      help("Fix the configuration error and retry with the same name and path.")
    )]
    VaultSetupConfigSaveFailed {
      path: PathBuf,
      remote_url: Option<String>,
      #[source]
      #[diagnostic_source]
      source: Box<dyn Diagnostic + Send + Sync>,
    },
    #[error(
      "starter entries were installed ({added} added, {existing} existing paths kept), but refresh failed: {detail}"
    )]
    #[diagnostic(
      code(engine::vault_seed_refresh_failed),
      help("Refresh the vault to see the installed starter entries.")
    )]
    VaultSeedRefreshFailed {
      added: usize,
      existing: usize,
      detail: String,
    },
    #[error("the vault configuration is not valid UTF-8")]
    #[diagnostic(
      code(engine::vault_config_encoding),
      help("Save the vault configuration as UTF-8.")
    )]
    VaultConfigEncoding {
      #[source]
      source: Utf8Error,
    },
    #[error("the vault configuration is not valid TOML")]
    #[diagnostic(code(engine::vault_config_toml), help("Correct the vault configuration TOML."))]
    VaultConfigToml {
      #[source]
      source: TomlError,
    },
    #[error("could not start xdg-open for {}", configuration::APP_NAME)]
    #[diagnostic(
      code(engine::browser_opener),
      help("Install xdg-open or open the printed address in a browser.")
    )]
    BrowserOpener(#[source] IOError),
    #[error("{0}")]
    #[diagnostic(
      code(engine::browser_launch_failed),
      help("Open the printed address in a browser.")
    )]
    BrowserLaunchFailed(String),
    #[error("cannot identify {process} process")]
    #[diagnostic(
      code(engine::cannot_identify_process),
      help("Check the process state and stop it before retrying.")
    )]
    CannotIdentifyProcess { process: &'static str },
    #[error("could not read notes command")]
    #[diagnostic(
      code(engine::cannot_read_notes_command),
      help("Check the notes command and its permissions.")
    )]
    CannotReadNotesCommand,
    #[error("notes URL missing")]
    #[diagnostic(
      code(engine::missing_notes_url),
      help("Set {} or enter the development shell.", configuration::env_key("NOTES_URL"))
    )]
    MissingNotesUrl,
    #[error("invalid notes URL")]
    #[diagnostic(code(engine::invalid_notes_url), help("Set {} to a valid URL.", configuration::env_key("NOTES_URL")))]
    InvalidNotesUrl,
    #[error("the running NoteDiscovery service cannot be verified for the selected vault; stop it before starting the app")]
    #[diagnostic(
      code(engine::existing_notes_vault_mismatch),
      help("Stop the running NoteDiscovery service before starting {}.", configuration::APP_NAME)
    )]
    ExistingNotesVaultMismatch,
    #[error("refusing symlinked notes environment file")]
    #[diagnostic(
      code(engine::symlinked_notes_environment),
      help("Remove the symlink and let {} write the environment file.", configuration::APP_NAME)
    )]
    SymlinkedNotesEnvironment,
    #[error("public notes directory must not be a symlink")]
    #[diagnostic(
      code(engine::symlinked_public_notes),
      help("Choose a real directory for public notes.")
    )]
    SymlinkedPublicNotes,
    #[error("notes state must be outside the repository")]
    #[diagnostic(
      code(engine::notes_state_inside_repository),
      help("Move the notes state outside the repository.")
    )]
    NotesStateInsideRepository,
    #[error("notes plugins must be outside the repository")]
    #[diagnostic(
      code(engine::notes_plugins_inside_repository),
      help("Move the notes plugins outside the repository.")
    )]
    NotesPluginsInsideRepository,
    #[error("set AUTHENTICATION_PASSWORD before enabling notes authentication")]
    #[diagnostic(
      code(engine::missing_authentication_password),
      help("Set AUTHENTICATION_PASSWORD or disable notes authentication.")
    )]
    MissingAuthenticationPassword,
    #[error("refusing symlinked notes config")]
    #[diagnostic(
      code(engine::symlinked_notes_config),
      help("Remove the symlink and let {} write the notes config.", configuration::APP_NAME)
    )]
    SymlinkedNotesConfig,
    #[error("the unified notes service currently supports only a loopback HOST")]
    #[diagnostic(
      code(engine::non_loopback_host),
      help("Set the notes HOST to a loopback address.")
    )]
    NonLoopbackHost,
    #[error("NOTEDISCOVERY_SRC is required; enter the Nix development shell or set {}", configuration::env_key("NOTES_URL"))]
    #[diagnostic(
      code(engine::missing_notes_source),
      help("Enter the Nix development shell or set {}.", configuration::env_key("NOTES_URL"))
    )]
    MissingNotesSource,
    #[error("NoteDiscovery source is missing {0}/")]
    #[diagnostic(
      code(engine::notes_source_missing),
      help("Restore NoteDiscovery in the development shell or set {}.", configuration::env_key("NOTES_URL"))
    )]
    NotesSourceMissing(&'static str),
    #[error("HOME is not set")]
    #[diagnostic(code(engine::missing_home), help("Set HOME and retry."))]
    MissingHome,
    #[error("no free notes port between {first} and {last}")]
    #[diagnostic(
      code(engine::no_free_notes_port),
      help("Stop another service or widen the notes port range.")
    )]
    NoFreeNotesPort { first: u16, last: u16 },
    #[error("notes process has no PID")]
    #[diagnostic(
      code(engine::notes_process_has_no_pid),
      help("Stop the existing notes process and start it again.")
    )]
    NotesProcessHasNoPid,
    #[error("NoteDiscovery did not start within {0} ms")]
    #[diagnostic(
      code(engine::notes_startup_timeout),
      help("Inspect the NoteDiscovery log and retry.")
    )]
    NotesStartupTimeout(u64),
    #[error("NoteDiscovery stopped unexpectedly: {0}")]
    #[diagnostic(
      code(engine::notes_stopped),
      help("Inspect the NoteDiscovery log and restart the service.")
    )]
    NotesStopped(ExitStatus),
    #[error("could not wait for NoteDiscovery")]
    #[diagnostic(code(engine::notes_wait), help("Inspect the NoteDiscovery process and retry."))]
    NotesWait(#[source] IOError),
    #[error("could not read {name} environment variable")]
    #[diagnostic(
      code(engine::environment_variable),
      help("Set the named environment variable and retry.")
    )]
    EnvironmentVariable {
      name: String,
      #[source]
      source: VarError,
    },
    #[error("failed to stop previous web server")]
    #[diagnostic(
      code(engine::failed_to_stop_legacy_web),
      help("Stop the previous web server manually and retry.")
    )]
    FailedToStopLegacyWeb,
    #[error("previous web server did not stop")]
    #[diagnostic(
      code(engine::legacy_web_did_not_stop),
      help("Stop the previous web server manually and retry.")
    )]
    LegacyWebDidNotStop,
    #[error("failed to stop previous notes server")]
    #[diagnostic(
      code(engine::failed_to_stop_legacy_notes),
      help("Stop the previous notes server manually and retry.")
    )]
    FailedToStopLegacyNotes,
    #[error("application did not stop")]
    #[diagnostic(
      code(engine::application_did_not_stop),
      help("Stop the application manually and retry.")
    )]
    ApplicationDidNotStop,
    #[error("NoteDiscovery exited during startup: {0}")]
    #[diagnostic(code(engine::notes_exited), help("Inspect the NoteDiscovery log and retry."))]
    NotesExited(ExitStatus),
    #[error("could not signal process {pid}")]
    #[diagnostic(code(engine::run_signal), help("Check the process permissions and state."))]
    RunSignal {
      pid: u32,
      #[source]
      source: IOError,
    },
    #[error("failed to stop process {pid}")]
    #[diagnostic(code(engine::signal_failed), help("Stop the process manually and retry."))]
    SignalFailed { pid: u32 },
    #[error("public archive verification failed: {detail}")]
    #[diagnostic(
      code(engine::public_archive_verification),
      help("Inspect the public archive verification details and retry.")
    )]
    PublicArchiveVerification { detail: String },
    #[error("could not inspect public archive verifier process status")]
    #[diagnostic(
      code(engine::public_archive_wait),
      help("Inspect the verifier process and retry.")
    )]
    PublicArchiveWait(#[source] Errno),
    #[error("could not terminate public archive verifier process group")]
    #[diagnostic(
      code(engine::public_archive_signal),
      help("Stop the verifier process manually and retry.")
    )]
    PublicArchiveSignal(#[source] Errno),
    #[error("rule selector is unavailable")]
    #[diagnostic(
      code(engine::rule_selector_spawn),
      help("Check that the rule selector is available and executable.")
    )]
    RuleSelectorSpawn {
      #[source]
      source: IOError,
    },
    #[error("could not read rule selector output")]
    #[diagnostic(
      code(engine::rule_selector_read),
      help("Check the rule selector output and retry.")
    )]
    RuleSelectorRead {
      #[source]
      source: IOError,
    },
    #[error("rule selection could not collect its result")]
    #[diagnostic(
      code(engine::rule_selector_wait),
      help("Check the rule selector process and retry.")
    )]
    RuleSelectorWait {
      #[source]
      source: IOError,
    },
    #[error("rule selection output reader failed")]
    #[diagnostic(
      code(engine::rule_selector_output_panicked),
      help("Restart the application and retry.")
    )]
    RuleSelectorOutputPanicked,
    #[error("invalid rule source encoding")]
    #[diagnostic(
      code(engine::rule_source_encoding),
      help("Check the rule source encoding and retry.")
    )]
    RuleSourceEncoding {
      #[source]
      source: Base64DecodeError,
    },
    #[error("could not encode rule summaries")]
    #[diagnostic(code(engine::rule_encode_summaries), help("Check the rule summaries and retry."))]
    RuleEncodeSummaries {
      #[source]
      source: JsonError,
    },
    #[error("rule selection returned an invalid result")]
    #[diagnostic(
      code(engine::rule_invalid_result),
      help("Check the rule selector output and retry.")
    )]
    RuleInvalidResult {
      #[source]
      source: JsonError,
    },
    #[error("{message}")]
    #[diagnostic(
      code(engine::rule_selection_invalid),
      help("Correct the rule selection arguments and retry.")
    )]
    RuleSelectionInvalid { message: String },
    #[error("rule scope matching failed")]
    #[diagnostic(code(engine::rule_scope_match), help("Check the rule scope and retry."))]
    RuleScopeMatch {
      #[source]
      source: selectors::Error,
    },
    #[error("rule scope pattern exceeds its length limit")]
    #[diagnostic(
      code(engine::rule_pattern_too_long),
      help("Shorten the rule scope pattern and retry.")
    )]
    RulePatternTooLong,
    #[error("rule selection exceeds its matching budget")]
    #[diagnostic(
      code(engine::rule_matching_budget_exceeded),
      help("Narrow the rule selection scope and retry.")
    )]
    RuleMatchingBudgetExceeded,
    #[error("more than 50 rules match; narrow the project, language, path, or task scope")]
    #[diagnostic(
      code(engine::rule_too_many_matches),
      help("Narrow the project, language, path, or task scope.")
    )]
    RuleTooManyMatches,
    #[error("rule selector returned a summary without required fields")]
    #[diagnostic(
      code(engine::rule_summary_missing_fields),
      help("Check the rule selector output and retry.")
    )]
    RuleSummaryMissingFields,
    #[error("{name} must be a string")]
    #[diagnostic(
      code(engine::rule_argument_not_string),
      help("Provide the argument as a string.")
    )]
    RuleArgumentNotString { name: String },
    #[error("{name} is invalid")]
    #[diagnostic(
      code(engine::rule_argument_invalid),
      help("Correct the argument value and retry.")
    )]
    RuleArgumentInvalid { name: String },
    #[error("could not update desktop autostart")]
    #[diagnostic(
      code(engine::desktop_autostart_update),
      help("Check the desktop autostart configuration and retry.")
    )]
    DesktopAutostartUpdate {
      #[source]
      source: IOError,
    },
    #[error("could not inspect Hermes ownership marker at {}", path.display())]
    #[diagnostic(
      code(engine::hermes_marker_inspect),
      help("Check the Hermes ownership marker and retry.")
    )]
    HermesMarkerInspect {
      path: PathBuf,
      #[source]
      source: IOError,
    },
    #[error("could not read Hermes ownership marker at {}", path.display())]
    #[diagnostic(
      code(engine::hermes_marker_read),
      help("Check the Hermes ownership marker and retry.")
    )]
    HermesMarkerRead {
      path: PathBuf,
      #[source]
      source: IOError,
    },
    #[error("could not inspect Hermes configuration at {}", path.display())]
    #[diagnostic(
      code(engine::hermes_config_inspect),
      help("Check the Hermes configuration and retry.")
    )]
    HermesConfigInspect {
      path: PathBuf,
      #[source]
      source: IOError,
    },
    #[error("Hermes returned invalid JSON configuration at {}", path.display())]
    #[diagnostic(
      code(engine::hermes_config_invalid_json),
      help("Repair the Hermes configuration JSON and retry.")
    )]
    HermesConfigInvalidJson {
      path: PathBuf,
      #[source]
      source: JsonError,
    },
    #[error("configuration at {} contains invalid JSON", path.display())]
    #[diagnostic(
      code(engine::client_config_invalid_json),
      help("Repair the client configuration JSON and retry.")
    )]
    ClientConfigInvalidJson {
      path: PathBuf,
      #[source]
      source: JsonError,
    },
    #[error("configuration at {} contains invalid TOML", path.display())]
    #[diagnostic(
      code(engine::client_config_invalid_toml),
      help("Repair the client configuration TOML and retry.")
    )]
    ClientConfigInvalidToml {
      path: PathBuf,
      #[source]
      source: TomlError,
    },
    #[error("configuration at {} is not valid UTF-8", path.display())]
    #[diagnostic(
      code(engine::client_config_invalid_utf8),
      help("Save the client configuration as UTF-8.")
    )]
    ClientConfigInvalidUtf8 {
      path: PathBuf,
      #[source]
      source: Utf8Error,
    },
    #[error("could not read configuration at {}", path.display())]
    #[diagnostic(
      code(engine::client_config_read),
      help("Check the configuration file and retry.")
    )]
    ClientConfigRead {
      path: PathBuf,
      #[source]
      source: IOError,
    },
    #[error("could not inspect configuration at {}", path.display())]
    #[diagnostic(
      code(engine::client_config_inspect),
      help("Check the configuration path and retry.")
    )]
    ClientConfigInspect {
      path: PathBuf,
      #[source]
      source: IOError,
    },
    #[error("could not inspect configuration directory at {}", path.display())]
    #[diagnostic(
      code(engine::client_config_dir_inspect),
      help("Check the configuration directory and retry.")
    )]
    ClientConfigDirInspect {
      path: PathBuf,
      #[source]
      source: IOError,
    },
    #[error("could not encode configuration for {}", path.display())]
    #[diagnostic(
      code(engine::client_config_encode),
      help("Check the configuration value and retry.")
    )]
    ClientConfigEncode {
      path: PathBuf,
      #[source]
      source: JsonError,
    },
    #[error("could not create configuration directory at {}", path.display())]
    #[diagnostic(
      code(engine::client_config_dir_create),
      help("Check the configuration directory permissions and retry.")
    )]
    ClientConfigDirCreate {
      path: PathBuf,
      #[source]
      source: IOError,
    },
    #[error("could not secure configuration directory at {}", path.display())]
    #[diagnostic(
      code(engine::client_config_dir_secure),
      help("Check the configuration directory permissions and retry.")
    )]
    ClientConfigDirSecure {
      path: PathBuf,
      #[source]
      source: IOError,
    },
    #[error("could not create secure temporary configuration for {}", path.display())]
    #[diagnostic(
      code(engine::client_config_temp_create),
      help("Check the configuration directory and retry.")
    )]
    ClientConfigTempCreate {
      path: PathBuf,
      #[source]
      source: IOError,
    },
    #[error("could not write configuration to {}", path.display())]
    #[diagnostic(
      code(engine::client_config_write),
      help("Check the configuration file and retry.")
    )]
    ClientConfigWrite {
      path: PathBuf,
      #[source]
      source: IOError,
    },
    #[error("could not activate configuration at {}", path.display())]
    #[diagnostic(
      code(engine::client_config_activate),
      help("Check the configuration file and retry.")
    )]
    ClientConfigActivate {
      path: PathBuf,
      #[source]
      source: IOError,
    },
    #[error("could not ask Hermes for its active config path")]
    #[diagnostic(
      code(engine::hermes_config_path_query),
      help("Check the Hermes client and retry.")
    )]
    HermesConfigPathQuery {
      #[source]
      #[diagnostic_source]
      source: Box<dyn Diagnostic + Send + Sync>,
    },
    #[error("client configuration lock is unavailable")]
    #[diagnostic(code(engine::client_config_lock), help("Restart the application and retry."))]
    ClientConfigLock,
  }

  impl Error {
    pub(crate) fn file(context: &'static str, path: &Path, source: IOError) -> Self {
      Self::File {
        context,
        path: path.to_path_buf(),
        source,
      }
    }

    pub(crate) const fn io(context: &'static str, source: IOError) -> Self {
      Self::Io { context, source }
    }

    /// Renders the owner-facing message for the web trait, whose methods still
    /// return `String` errors.
    ///
    /// This is the single conversion point at that boundary; engine code
    /// keeps the typed error and its source chain.
    pub(crate) fn web_message(&self) -> String {
      self.to_string()
    }

    /// Temporary bridge for `?` on a raw `IOError` in modules not yet migrated.
    ///
    /// Delete this function and the `From<IOError>` impl below in step 8
    /// (search for `TEMPORARY_IO_BRIDGE`).
    pub(crate) const fn temporary_io_bridge(source: IOError) -> Self {
      Self::io("engine I/O failed", source)
    }
  }

  // TEMPORARY_IO_BRIDGE: keep unmigrated modules compiling until step 6 lands.
  impl From<IOError> for Error {
    fn from(source: IOError) -> Self {
      Self::temporary_io_bridge(source)
    }
  }
}

pub use definitions::{
  Error,
  Report,
  Result,
  prelude,
};
