//! Exercise Basic Memory indexing and MCP reads with a pinned offline model.
//!
//! Rust port of the former `tests/basic-memory-offline-mcp-probe.py`.
//! The probe registers a synthetic project inside a Bubblewrap sandbox
//! (distinct network/PID namespaces, `/nix/store` read-only, model cache
//! read-only), indexes it offline, then drives the Basic Memory MCP
//! server over stdio and asserts the public canary is served while the
//! unmounted private canary never leaks — into results or into state.
#[path = "basic_memory_probe/common.rs"]
mod common;

use {
  common::{
    McpClient,
    Result,
    assert_canary_absent,
    create_dir_all,
    default_timeout,
    index_timeout,
    is_error,
    namespace_inodes,
    random_marker,
    result_json,
    run_capture,
    run_checked,
    temp_root,
    text_content,
    write_text,
  },
  serde_json::json,
  std::{
    env,
    fs,
    path::{
      Path,
      PathBuf,
    },
    process::ExitCode,
    time::Duration,
  },
};

const PROJECT_NAME: &str = "sot-offline-fixture";
const PUBLIC_NOTE: &str = "synthetic-public-note.md";
const PRIVATE_NOTE: &str = "private-canary.md";
const PRINT_NAMESPACE_IDS: &str = "--sot-print-namespace-ids";

struct Arguments {
  runtime_python: PathBuf,
  bubblewrap: PathBuf,
  model_cache: PathBuf,
}

fn parse_arguments() -> Result<Arguments> {
  let mut runtime_python: Option<PathBuf> = None;
  let mut bubblewrap: Option<PathBuf> = None;
  let mut model_cache: Option<PathBuf> = None;
  let mut args = env::args().skip(1);
  while let Some(arg) = args.next() {
    match arg.as_str() {
      "--runtime-python" => {
        runtime_python = Some(PathBuf::from(args.next().ok_or("--runtime-python needs a value")?));
      }
      "--bubblewrap" => {
        bubblewrap = Some(PathBuf::from(args.next().ok_or("--bubblewrap needs a value")?));
      }
      "--model-cache" => {
        model_cache = Some(PathBuf::from(args.next().ok_or("--model-cache needs a value")?));
      }
      other => {
        return Err(format!("unexpected argument {other}").into());
      }
    }
  }
  Ok(Arguments {
    runtime_python: runtime_python.ok_or("missing --runtime-python")?,
    bubblewrap: bubblewrap.ok_or("missing --bubblewrap")?,
    model_cache: model_cache.ok_or("missing --model-cache")?,
  })
}

fn write_fixture(mirror: &Path, root: &Path, public_marker: &str, private_marker: &str) -> Result<()> {
  create_dir_all(mirror)?;
  write_text(
    &mirror.join(PUBLIC_NOTE),
    &format!("# Synthetic Public Note\n\nPublic offline indexing marker: {public_marker}\n"),
  )?;
  let private_dir = root.join("not-mounted");
  create_dir_all(&private_dir)?;
  write_text(
    &private_dir.join(PRIVATE_NOTE),
    &format!("# Synthetic Private Canary\n\nThis file must stay outside the indexed project: {private_marker}\n"),
  )?;
  Ok(())
}

#[allow(clippy::too_many_arguments)]
fn sandbox_command(
  arguments: &Arguments,
  mirror: &Path,
  state: &Path,
  model_cache: &Path,
  mirror_read_only: bool,
  model_cache_read_only: bool,
  command: &[String],
) -> Vec<String> {
  let bind_mirror = if mirror_read_only { "--ro-bind" } else { "--bind" };
  let bind_model = if model_cache_read_only { "--ro-bind" } else { "--bind" };
  let runtime_bin = arguments
    .runtime_python
    .parent()
    .map(Path::to_path_buf)
    .unwrap_or_default();
  let mut result: Vec<String> = vec![
    arguments.bubblewrap.to_string_lossy().into_owned(),
    "--ro-bind".into(),
    "/nix/store".into(),
    "/nix/store".into(),
    bind_mirror.into(),
    mirror.to_string_lossy().into_owned(),
    "/public".into(),
    "--bind".into(),
    state.to_string_lossy().into_owned(),
    "/state".into(),
    bind_model.into(),
    model_cache.to_string_lossy().into_owned(),
    "/model-cache".into(),
    "--tmpfs".into(),
    "/tmp".into(),
    "--proc".into(),
    "/proc".into(),
    "--dev".into(),
    "/dev".into(),
    "--unshare-net".into(),
    "--unshare-pid".into(),
    "--die-with-parent".into(),
    "--new-session".into(),
    "--chdir".into(),
    "/".into(),
    "--clearenv".into(),
  ];
  for (key, value) in [
    ("PATH", runtime_bin.to_string_lossy().into_owned()),
    ("HOME", "/state/home".to_owned()),
    ("BASIC_MEMORY_CONFIG_DIR", "/state/config".to_owned()),
    ("BASIC_MEMORY_FORCE_LOCAL", "true".to_owned()),
    ("BASIC_MEMORY_CLOUD_MODE", "0".to_owned()),
    ("BASIC_MEMORY_AUTO_UPDATE", "false".to_owned()),
    ("XDG_CACHE_HOME", "/state/cache".to_owned()),
    ("FASTEMBED_CACHE_PATH", "/model-cache".to_owned()),
    ("HF_HUB_OFFLINE", "1".to_owned()),
    ("TRANSFORMERS_OFFLINE", "1".to_owned()),
    ("HF_HUB_DISABLE_TELEMETRY", "1".to_owned()),
    ("TOKENIZERS_PARALLELISM", "false".to_owned()),
    ("PYTHONDONTWRITEBYTECODE", "1".to_owned()),
    ("TMPDIR", "/tmp".to_owned()),
  ] {
    result.push("--setenv".into());
    result.push(key.into());
    result.push(value);
  }
  result.push("--".into());
  result.extend(command.iter().cloned());
  result
}

fn basic_memory_cli(arguments: &Arguments) -> PathBuf {
  arguments
    .runtime_python
    .parent()
    .map(|parent| parent.join("basic-memory"))
    .unwrap_or_default()
}

fn prepare_project(arguments: &Arguments, mirror: &Path, state: &Path) -> Result<()> {
  for directory in ["home", "config", "cache"] {
    create_dir_all(&state.join(directory))?;
  }
  create_dir_all(&state.join("tmp"))?;
  let cli = basic_memory_cli(arguments);
  let add = vec![
    cli.to_string_lossy().into_owned(),
    "project".into(),
    "add".into(),
    PROJECT_NAME.into(),
    "/public".into(),
    "--default".into(),
    "--no-wait".into(),
    "--local".into(),
  ];
  run_checked(
    &sandbox_command(arguments, mirror, state, &arguments.model_cache, false, true, &add),
    "Basic Memory project registration",
    default_timeout(),
  )?;
  let index = vec![
    cli.to_string_lossy().into_owned(),
    "project".into(),
    "index".into(),
    PROJECT_NAME.into(),
  ];
  run_checked(
    &sandbox_command(arguments, mirror, state, &arguments.model_cache, false, true, &index),
    "Basic Memory offline indexing",
    index_timeout(),
  )?;
  Ok(())
}

fn check_mcp(
  arguments: &Arguments,
  mirror: &Path,
  state: &Path,
  public_marker: &str,
  private_marker: &str,
) -> Result<()> {
  let cli = basic_memory_cli(arguments);
  let mcp_command = [
    cli.to_string_lossy().into_owned(),
    "mcp".into(),
    "--transport".into(),
    "stdio".into(),
    "--project".into(),
    PROJECT_NAME.into(),
  ];
  let command = sandbox_command(
    arguments,
    mirror,
    state,
    &arguments.model_cache,
    true,
    true,
    &mcp_command,
  );
  let mut client = McpClient::spawn(&command)?;
  let outcome = check_mcp_session(&mut client, public_marker, private_marker);
  client.close();
  outcome?;
  if !mirror.is_dir() || !state.is_dir() {
    return Err("the project mirror or dedicated state directory disappeared".into());
  }
  Ok(())
}

fn check_mcp_session(client: &mut McpClient, public_marker: &str, private_marker: &str) -> Result<()> {
  let initialized = client.initialize()?;
  if initialized
    .get("protocolVersion")
    .and_then(serde_json::Value::as_str)
    .is_none_or(str::is_empty)
  {
    return Err("Basic Memory MCP initialize returned no protocol version".into());
  }
  let tools = client.list_tools()?;
  if !tools.iter().any(|name| name == "bm_search") || !tools.iter().any(|name| name == "bm_read") {
    return Err(format!("Basic Memory omitted expected MCP tools: {tools:?}").into());
  }

  let public_result = client.call_tool(
    "bm_search",
    json!({
      "query": public_marker,
      "mode": "semantic",
      "project": PROJECT_NAME,
      "page_size": 10
    }),
  )?;
  if is_error(&public_result) || !result_json(&public_result).contains(PUBLIC_NOTE) {
    return Err(
      format!(
        "bm_search did not return the public fixture path: {}",
        result_json(&public_result)
      )
      .into(),
    );
  }

  let read_result = client.call_tool("bm_read", json!({"identifier": PUBLIC_NOTE, "project": PROJECT_NAME}))?;
  if is_error(&read_result) || !text_content(&read_result).contains(public_marker) {
    return Err(
      format!(
        "bm_read did not return the public canary: {}",
        result_json(&read_result)
      )
      .into(),
    );
  }

  let private_search = client.call_tool(
    "bm_search",
    json!({
      "query": "private canary note",
      "mode": "text",
      "project": PROJECT_NAME,
      "page_size": 10
    }),
  )?;
  let private_search_result = result_json(&private_search);
  if is_error(&private_search) {
    return Err(format!("bm_search unexpectedly errored: {private_search_result}").into());
  }
  if private_search_result.contains(private_marker) || private_search_result.contains(PRIVATE_NOTE) {
    return Err(format!("bm_search exposed private fixture content or path: {private_search_result}").into());
  }

  let private_read = client.call_tool("bm_read", json!({"identifier": PRIVATE_NOTE, "project": PROJECT_NAME}))?;
  let private_read_result = result_json(&private_read);
  if !is_error(&private_read) {
    return Err(format!("bm_read did not reject the unmounted private canary: {private_read_result}").into());
  }
  if private_read_result.contains(private_marker) {
    return Err(format!("bm_read response exposed private fixture body content: {private_read_result}").into());
  }
  if !text_content(&private_read).contains("NOT_FOUND") {
    return Err(format!("bm_read failed for a reason other than missing note: {private_read_result}").into());
  }
  Ok(())
}

fn check_namespace_boundaries(arguments: &Arguments) -> Result<()> {
  let (host_network, host_process) = namespace_inodes()?;
  let exe = env::current_exe()?;
  let runtime_bin = arguments
    .runtime_python
    .parent()
    .map(Path::to_path_buf)
    .unwrap_or_default();
  let command = vec![
    arguments.bubblewrap.to_string_lossy().into_owned(),
    "--ro-bind".into(),
    "/nix/store".into(),
    "/nix/store".into(),
    "--proc".into(),
    "/proc".into(),
    "--unshare-net".into(),
    "--unshare-pid".into(),
    "--clearenv".into(),
    "--setenv".into(),
    "PATH".into(),
    runtime_bin.to_string_lossy().into_owned(),
    "--".into(),
    exe.to_string_lossy().into_owned(),
    PRINT_NAMESPACE_IDS.into(),
  ];
  let captured = run_checked(&command, "network and process namespace probe", Duration::from_secs(60))?;
  let mut lines = captured.stdout.lines();
  let (child_network, child_process) = match (lines.next(), lines.next()) {
    (Some(net), Some(pid)) => {
      let net: u64 = net
        .trim()
        .parse()
        .map_err(|_| format!("namespace probe returned unexpected output: {:?}", captured.stdout))?;
      let pid: u64 = pid
        .trim()
        .parse()
        .map_err(|_| format!("namespace probe returned unexpected output: {:?}", captured.stdout))?;
      if lines.next().is_some() {
        return Err(format!("namespace probe returned unexpected output: {:?}", captured.stdout).into());
      }
      (net, pid)
    }
    _ => {
      return Err(format!("namespace probe returned unexpected output: {:?}", captured.stdout).into());
    }
  };
  if child_network == host_network {
    return Err("Basic Memory namespace probe did not get a distinct network namespace".into());
  }
  if child_process == host_process {
    return Err("Basic Memory namespace probe did not get a distinct process namespace".into());
  }
  Ok(())
}

fn check_missing_model_fails(arguments: &Arguments, root: &Path, note_content: &str) -> Result<()> {
  let missing_mirror = root.join("missing-model-project");
  create_dir_all(&missing_mirror)?;
  write_text(&missing_mirror.join(PUBLIC_NOTE), note_content)?;
  let missing_state = root.join("missing-model-state");
  for directory in ["home", "config", "cache"] {
    create_dir_all(&missing_state.join(directory))?;
  }
  create_dir_all(&missing_state.join("tmp"))?;
  let empty_cache = root.join("empty-model-cache");
  create_dir_all(&empty_cache)?;
  let cli = basic_memory_cli(arguments);
  let add = vec![
    cli.to_string_lossy().into_owned(),
    "project".into(),
    "add".into(),
    PROJECT_NAME.into(),
    "/public".into(),
    "--default".into(),
    "--no-wait".into(),
    "--local".into(),
  ];
  run_checked(
    &sandbox_command(
      arguments,
      &missing_mirror,
      &missing_state,
      &empty_cache,
      false,
      false,
      &add,
    ),
    "missing-model fixture registration",
    default_timeout(),
  )?;
  let index = vec![
    cli.to_string_lossy().into_owned(),
    "project".into(),
    "index".into(),
    PROJECT_NAME.into(),
  ];
  let captured = run_capture(
    &sandbox_command(
      arguments,
      &missing_mirror,
      &missing_state,
      &empty_cache,
      false,
      false,
      &index,
    ),
    index_timeout(),
  )?;
  let expected = "Could not load model BAAI/bge-small-en-v1.5 from any source.";
  if captured.status == 0 || !captured.normalized().contains(expected) {
    return Err(
      format!(
        "indexing without the pinned model did not fail for the expected reason:\nstatus={}\nstdout:\n{}\nstderr:\n{}",
        captured.status, captured.stdout, captured.stderr
      )
      .into(),
    );
  }
  Ok(())
}

fn run(arguments: &Arguments) -> Result<()> {
  if !arguments.runtime_python.is_file() {
    return Err(format!("runtime Python does not exist: {}", arguments.runtime_python.display()).into());
  }
  if !arguments.bubblewrap.is_file() {
    return Err(format!("Bubblewrap does not exist: {}", arguments.bubblewrap.display()).into());
  }
  if !arguments.model_cache.is_dir() {
    return Err(format!("model cache does not exist: {}", arguments.model_cache.display()).into());
  }
  let public_marker = random_marker("public-offline-canary-")?;
  let private_marker = random_marker("private-unmounted-canary-")?;
  check_namespace_boundaries(arguments)?;
  let root = temp_root("basic-memory-offline-mcp-")?;
  let outcome = run_checks(arguments, &root, &public_marker, &private_marker);
  let _ = fs::remove_dir_all(&root);
  outcome?;
  println!("Basic Memory indexed the synthetic project with the pinned model offline.");
  println!("MCP initialize, bm_search, and bm_read returned the public canary.");
  println!("Full search results contained neither the unmounted private path nor its body canary.");
  println!(
    "Private bm_read returned NOT_FOUND; its requested path was echoed in diagnostics/logs, but the body canary was absent from state."
  );
  println!("The serving command used distinct network and process namespace inodes.");
  println!("Indexing with an empty model cache failed with the expected missing-model diagnostic.");
  Ok(())
}

fn run_checks(arguments: &Arguments, root: &Path, public_marker: &str, private_marker: &str) -> Result<()> {
  let mirror = root.join("public-project");
  write_fixture(&mirror, root, public_marker, private_marker)?;
  let state = root.join("state");
  prepare_project(arguments, &mirror, &state)?;
  check_missing_model_fails(
    arguments,
    root,
    &format!("Public offline indexing marker: {public_marker}\n"),
  )?;
  check_mcp(arguments, &mirror, &state, public_marker, private_marker)?;
  assert_canary_absent(&state, private_marker)
}

fn print_namespace_ids() -> ExitCode {
  match namespace_inodes() {
    Ok((network, process)) => {
      println!("{network}");
      println!("{process}");
      ExitCode::SUCCESS
    }
    Err(error) => {
      eprintln!("error: {error}");
      ExitCode::FAILURE
    }
  }
}

fn main() -> ExitCode {
  let mut args = env::args();
  let _ = args.next();
  if args.next().as_deref() == Some(PRINT_NAMESPACE_IDS) {
    return print_namespace_ids();
  }
  let run_result = parse_arguments().and_then(|arguments| run(&arguments));
  match run_result {
    Ok(()) => ExitCode::SUCCESS,
    Err(error) => {
      eprintln!("error: {error}");
      ExitCode::FAILURE
    }
  }
}
