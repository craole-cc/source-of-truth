//! Exercise Basic Memory with only explicitly enumerated Nix store objects.
//!
//! Rust port of the former `tests/basic-memory-enumerated-closure-probe.py`.
//! The sandbox mounts exactly the paths listed in the closure manifest
//! (plus `/tmp`, `/proc`, `/dev` and the fixture binds), clears the
//! environment to an explicit allowlist, and the probe proves the child
//! sees exactly the manifest's store entries — while indexing and MCP
//! reads still work with the pinned offline model, and omitting either
//! the runtime root or the model root fails in the expected way.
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
    search_entries,
    temp_root,
    text_content,
    write_text,
  },
  serde_json::json,
  std::{
    collections::HashSet,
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

const PROJECT_NAME: &str = "sot-enumerated-closure-fixture";
const PUBLIC_NOTE: &str = "synthetic-public-note.md";
const PRIVATE_NOTE: &str = "private-canary.md";
const PRINT_SANDBOX_VIEW: &str = "--sot-print-sandbox-view";

struct Arguments {
  runtime_python: PathBuf,
  bubblewrap: PathBuf,
  model_cache: PathBuf,
  closure_paths: PathBuf,
  required_roots: Vec<PathBuf>,
}

fn parse_arguments() -> Result<Arguments> {
  let mut runtime_python: Option<PathBuf> = None;
  let mut bubblewrap: Option<PathBuf> = None;
  let mut model_cache: Option<PathBuf> = None;
  let mut closure_paths: Option<PathBuf> = None;
  let mut required_roots: Vec<PathBuf> = Vec::new();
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
      "--closure-paths" => {
        closure_paths = Some(PathBuf::from(args.next().ok_or("--closure-paths needs a value")?));
      }
      "--required-root" => {
        required_roots.push(PathBuf::from(args.next().ok_or("--required-root needs a value")?));
      }
      other => {
        return Err(format!("unexpected argument {other}").into());
      }
    }
  }
  if required_roots.is_empty() {
    return Err("missing --required-root".into());
  }
  Ok(Arguments {
    runtime_python: runtime_python.ok_or("missing --runtime-python")?,
    bubblewrap: bubblewrap.ok_or("missing --bubblewrap")?,
    model_cache: model_cache.ok_or("missing --model-cache")?,
    closure_paths: closure_paths.ok_or("missing --closure-paths")?,
    required_roots,
  })
}

fn read_closure(paths_file: &Path, required_roots: &[PathBuf]) -> Result<Vec<PathBuf>> {
  let text = fs::read_to_string(paths_file)?;
  let paths: Vec<PathBuf> = text
    .lines()
    .filter(|line| !line.is_empty())
    .map(PathBuf::from)
    .collect();
  let path_set: HashSet<&PathBuf> = paths.iter().collect();
  if path_set.len() != paths.len() {
    return Err("Nix closure manifest contains duplicate paths".into());
  }
  for path in &paths {
    if path.parent() != Some(Path::new("/nix/store")) || !path.exists() {
      return Err(format!("invalid or unavailable Nix closure path: {}", path.display()).into());
    }
  }
  let missing_roots: Vec<String> = required_roots
    .iter()
    .filter(|root| !path_set.contains(root))
    .map(|root| root.to_string_lossy().into_owned())
    .collect();
  if !missing_roots.is_empty() {
    return Err(format!("Nix closure manifest omitted required roots: {missing_roots:?}").into());
  }
  let mut sorted = paths;
  sorted.sort_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));
  Ok(sorted)
}

fn environment_arguments(runtime_python: &Path, model_cache: &Path) -> Vec<String> {
  let runtime_bin = runtime_python
    .parent()
    .map(|parent| parent.to_string_lossy().into_owned())
    .unwrap_or_default();
  let entries: Vec<(&str, String)> = vec![
    ("PATH", runtime_bin),
    ("LC_ALL", "C".into()),
    ("HOME", "/state/home".into()),
    ("PWD", "/".into()),
    ("BASIC_MEMORY_CONFIG_DIR", "/state/config".into()),
    ("BASIC_MEMORY_FORCE_LOCAL", "true".into()),
    ("BASIC_MEMORY_CLOUD_MODE", "0".into()),
    ("BASIC_MEMORY_AUTO_UPDATE", "false".into()),
    ("XDG_CACHE_HOME", "/state/cache".into()),
    ("FASTEMBED_CACHE_PATH", model_cache.to_string_lossy().into_owned()),
    ("HF_HUB_OFFLINE", "1".into()),
    ("TRANSFORMERS_OFFLINE", "1".into()),
    ("HF_HUB_DISABLE_TELEMETRY", "1".into()),
    ("TOKENIZERS_PARALLELISM", "false".into()),
    ("PYTHONDONTWRITEBYTECODE", "1".into()),
    ("TMPDIR", "/tmp".into()),
  ];
  let mut out = Vec::with_capacity(entries.len() * 3);
  for (key, value) in entries {
    out.push("--setenv".into());
    out.push(key.into());
    out.push(value);
  }
  out
}

fn sandbox_command(
  arguments: &Arguments,
  closure_paths: &[PathBuf],
  omitted_roots: &HashSet<PathBuf>,
  mirror: Option<(&Path, bool)>,
  state: Option<&Path>,
  command: &[String],
) -> Vec<String> {
  let mut result: Vec<String> = vec![
    arguments.bubblewrap.to_string_lossy().into_owned(),
    "--dir".into(),
    "/nix".into(),
    "--tmpfs".into(),
    "/nix/store".into(),
  ];
  for path in closure_paths {
    if omitted_roots.contains(path) {
      continue;
    }
    result.push("--ro-bind".into());
    result.push(path.to_string_lossy().into_owned());
    result.push(path.to_string_lossy().into_owned());
  }
  if let Some((mirror, mirror_read_only)) = mirror {
    result.push(if mirror_read_only {
      "--ro-bind".into()
    } else {
      "--bind".into()
    });
    result.push(mirror.to_string_lossy().into_owned());
    result.push("/public".into());
  }
  if let Some(state) = state {
    result.push("--bind".into());
    result.push(state.to_string_lossy().into_owned());
    result.push("/state".into());
  }
  result.extend(
    [
      "--tmpfs",
      "/tmp",
      "--proc",
      "/proc",
      "--dev",
      "/dev",
      "--unshare-net",
      "--unshare-pid",
      "--die-with-parent",
      "--new-session",
      "--chdir",
      "/",
      "--clearenv",
    ]
    .iter()
    .map(|s| (*s).to_owned()),
  );
  result.extend(environment_arguments(&arguments.runtime_python, &arguments.model_cache));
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

fn check_runtime_omission(arguments: &Arguments, closure_paths: &[PathBuf], runtime_root: &Path) -> Result<()> {
  let omitted: HashSet<PathBuf> = [runtime_root.to_path_buf()].into_iter().collect();
  let command = vec![
    arguments.runtime_python.to_string_lossy().into_owned(),
    "--version".into(),
  ];
  let captured = run_capture(
    &sandbox_command(arguments, closure_paths, &omitted, None, None, &command),
    Duration::from_secs(30),
  )?;
  let expected = format!(
    "execvp {}: No such file or directory",
    arguments.runtime_python.display()
  );
  if captured.status == 0 || !captured.combined().contains(&expected) {
    return Err(format!(
      "omitting the required runtime root did not fail at the expected executable:\nstatus={}\nstdout:\n{}\nstderr:\n{}",
      captured.status, captured.stdout, captured.stderr
    )
    .into());
  }
  Ok(())
}

fn check_namespace_and_store_view(arguments: &Arguments, closure_paths: &[PathBuf]) -> Result<()> {
  let exe = env::current_exe()?;
  let command = vec![exe.to_string_lossy().into_owned(), PRINT_SANDBOX_VIEW.into()];
  let captured = run_checked(
    &sandbox_command(arguments, closure_paths, &HashSet::new(), None, None, &command),
    "enumerated store and namespace probe",
    default_timeout(),
  )?;
  let child: serde_json::Value = serde_json::from_str(captured.stdout.trim())
    .map_err(|error| format!("namespace probe returned invalid JSON ({error}): {:?}", captured.stdout))?;
  let store: Vec<String> = child
    .get("store")
    .and_then(serde_json::Value::as_array)
    .map(|items| {
      items
        .iter()
        .filter_map(serde_json::Value::as_str)
        .map(ToOwned::to_owned)
        .collect()
    })
    .unwrap_or_default();
  let expected_names: Vec<String> = {
    let mut names: Vec<String> = closure_paths
      .iter()
      .filter_map(|path| path.file_name().map(|n| n.to_string_lossy().into_owned()))
      .collect();
    names.sort();
    names
  };
  if store != expected_names {
    return Err(format!("runtime-visible store entries differed from the closure manifest: {store:?}").into());
  }
  let (host_network, host_process) = namespace_inodes()?;
  if child.get("network").and_then(serde_json::Value::as_u64) == Some(host_network) {
    return Err("serving namespace probe did not get a distinct network namespace".into());
  }
  if child.get("process").and_then(serde_json::Value::as_u64) == Some(host_process) {
    return Err("serving namespace probe did not get a distinct process namespace".into());
  }
  let environment: Vec<String> = child
    .get("environment")
    .and_then(serde_json::Value::as_array)
    .map(|items| {
      items
        .iter()
        .filter_map(serde_json::Value::as_str)
        .map(ToOwned::to_owned)
        .collect()
    })
    .unwrap_or_default();
  let expected_environment: Vec<String> = {
    let mut keys = environment_arguments(&arguments.runtime_python, &arguments.model_cache)
      .chunks(3)
      .map(|triple| triple[1].clone())
      .collect::<Vec<_>>();
    keys.sort();
    keys
  };
  if environment != expected_environment {
    return Err(format!("runtime inherited unexpected environment keys: {environment:?}").into());
  }
  Ok(())
}

fn write_fixture(root: &Path, public_marker: &str, private_marker: &str) -> Result<(PathBuf, PathBuf)> {
  let mirror = root.join("public-project");
  create_dir_all(&mirror)?;
  write_text(
    &mirror.join(PUBLIC_NOTE),
    &format!("# Synthetic Public Note\n\nPublic offline indexing marker: {public_marker}\n"),
  )?;
  let private_dir = root.join("not-mounted");
  create_dir_all(&private_dir)?;
  write_text(
    &private_dir.join(PRIVATE_NOTE),
    &format!("# Synthetic Private Canary\n\nThis file must remain outside the project: {private_marker}\n"),
  )?;
  Ok((mirror, private_dir))
}

fn create_state(root: &Path, label: &str) -> Result<PathBuf> {
  let state = root.join(label);
  for directory in ["home", "config", "cache"] {
    create_dir_all(&state.join(directory))?;
  }
  Ok(state)
}

fn prepare_project(arguments: &Arguments, closure_paths: &[PathBuf], mirror: &Path, state: &Path) -> Result<String> {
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
      closure_paths,
      &HashSet::new(),
      Some((mirror, false)),
      Some(state),
      &add,
    ),
    "enumerated-closure project registration",
    default_timeout(),
  )?;
  let index = vec![
    cli.to_string_lossy().into_owned(),
    "project".into(),
    "index".into(),
    PROJECT_NAME.into(),
  ];
  let captured = run_checked(
    &sandbox_command(
      arguments,
      closure_paths,
      &HashSet::new(),
      Some((mirror, false)),
      Some(state),
      &index,
    ),
    "enumerated-closure project indexing",
    index_timeout(),
  )?;
  Ok(captured.stdout)
}

fn check_missing_model_fails(
  arguments: &Arguments,
  closure_paths: &[PathBuf],
  mirror: &Path,
  state: &Path,
  model_root: &Path,
) -> Result<()> {
  if !closure_paths.iter().any(|path| path == model_root) {
    return Err("the pinned model root is not in the complete closure manifest".into());
  }
  let cli = basic_memory_cli(arguments);
  let omitted: HashSet<PathBuf> = [model_root.to_path_buf()].into_iter().collect();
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
      closure_paths,
      &omitted,
      Some((mirror, false)),
      Some(state),
      &add,
    ),
    "project registration without the model closure root",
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
      closure_paths,
      &omitted,
      Some((mirror, false)),
      Some(state),
      &index,
    ),
    index_timeout(),
  )?;
  let expected = "Could not load model BAAI/bge-small-en-v1.5 from any source.";
  if captured.status == 0 || !captured.normalized().contains(expected) {
    return Err(format!(
      "omitting the required model cache root did not fail with the missing-model diagnostic:\nstatus={}\nstdout:\n{}\nstderr:\n{}",
      captured.status, captured.stdout, captured.stderr
    )
    .into());
  }
  Ok(())
}

fn check_mcp(
  arguments: &Arguments,
  closure_paths: &[PathBuf],
  mirror: &Path,
  state: &Path,
  public_marker: &str,
  private_marker: &str,
) -> Result<()> {
  let cli = basic_memory_cli(arguments);
  let mcp_command = vec![
    cli.to_string_lossy().into_owned(),
    "mcp".into(),
    "--transport".into(),
    "stdio".into(),
    "--project".into(),
    PROJECT_NAME.into(),
  ];
  let command = sandbox_command(
    arguments,
    closure_paths,
    &HashSet::new(),
    Some((mirror, true)),
    Some(state),
    &mcp_command,
  );
  let mut client = McpClient::spawn(&command)?;
  let outcome = check_mcp_session(&mut client, public_marker, private_marker);
  client.close();
  outcome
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
    return Err(format!("Basic Memory omitted expected tools: {tools:?}").into());
  }

  let public_search = client.call_tool(
    "bm_search",
    json!({
      "query": public_marker,
      "mode": "semantic",
      "project": PROJECT_NAME,
      "page_size": 10
    }),
  )?;
  if is_error(&public_search) || !result_json(&public_search).contains(PUBLIC_NOTE) {
    return Err(
      format!(
        "semantic search omitted the public fixture path: {}",
        result_json(&public_search)
      )
      .into(),
    );
  }

  let public_read = client.call_tool("bm_read", json!({"identifier": PUBLIC_NOTE, "project": PROJECT_NAME}))?;
  if is_error(&public_read) || !text_content(&public_read).contains(public_marker) {
    return Err(format!("read omitted the public fixture canary: {}", result_json(&public_read)).into());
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
    return Err(format!("private search failed unexpectedly: {private_search_result}").into());
  }
  if private_search_result.contains(PRIVATE_NOTE) || private_search_result.contains(private_marker) {
    return Err(format!("search exposed private fixture path/body: {private_search_result}").into());
  }

  let unique_private_search = client.call_tool(
    "bm_search",
    json!({
      "query": private_marker,
      "mode": "text",
      "project": PROJECT_NAME,
      "page_size": 10,
      "output_format": "json"
    }),
  )?;
  if is_error(&unique_private_search) {
    return Err(
      format!(
        "unique private-marker search errored instead of returning entries: {}",
        result_json(&unique_private_search)
      )
      .into(),
    );
  }
  let unique_entries = search_entries(&unique_private_search)?;
  if !unique_entries.is_empty() {
    let serialized_entries = serde_json::to_string(&unique_entries).unwrap_or_default();
    let marker_in_entries = serialized_entries.contains(private_marker);
    let path_in_entries = serialized_entries.contains(PRIVATE_NOTE);
    if path_in_entries || marker_in_entries {
      return Err(format!(
        "unique private-marker search returned private fixture data (path={path_in_entries}, body_marker={marker_in_entries}): {serialized_entries}"
      )
      .into());
    }
  }

  let private_read = client.call_tool("bm_read", json!({"identifier": PRIVATE_NOTE, "project": PROJECT_NAME}))?;
  let private_read_result = result_json(&private_read);
  if !is_error(&private_read) || !text_content(&private_read).contains("NOT_FOUND") {
    return Err(format!("private read did not return the missing-note result: {private_read_result}").into());
  }
  if private_read_result.contains(private_marker) {
    return Err(format!("private read exposed the unmounted file body: {private_read_result}").into());
  }
  Ok(())
}

fn run_checks(
  arguments: &Arguments,
  closure_paths: &[PathBuf],
  root: &Path,
  public_marker: &str,
  private_marker: &str,
) -> Result<()> {
  let (mirror, _private_dir) = write_fixture(root, public_marker, private_marker)?;
  let state = create_state(root, "public-state")?;
  let index_output = prepare_project(arguments, closure_paths, &mirror, &state)?;
  if !index_output.contains("Embeddings complete") {
    return Err(format!("index output omitted model-backed embedding completion: {index_output:?}").into());
  }
  let missing_model_mirror = root.join("missing-model-project");
  create_dir_all(&missing_model_mirror)?;
  write_text(
    &missing_model_mirror.join(PUBLIC_NOTE),
    &format!("# Synthetic note\n\n{public_marker}\n"),
  )?;
  let missing_model_state = create_state(root, "missing-model-state")?;
  check_missing_model_fails(
    arguments,
    closure_paths,
    &missing_model_mirror,
    &missing_model_state,
    &arguments.model_cache,
  )?;
  check_mcp(arguments, closure_paths, &mirror, &state, public_marker, private_marker)?;
  assert_canary_absent(&state, private_marker)
}

fn run(arguments: &Arguments) -> Result<()> {
  let closure_paths = read_closure(&arguments.closure_paths, &arguments.required_roots)?;
  if !arguments.runtime_python.is_file() || !arguments.bubblewrap.is_file() {
    return Err("the pinned Python or Bubblewrap executable is missing".into());
  }
  if !arguments.model_cache.is_dir() {
    return Err(format!("the pinned model cache is missing: {}", arguments.model_cache.display()).into());
  }
  let runtime_root = arguments
    .runtime_python
    .parent()
    .and_then(Path::parent)
    .map(Path::to_path_buf)
    .unwrap_or_default();
  check_runtime_omission(arguments, &closure_paths, &runtime_root)?;
  check_namespace_and_store_view(arguments, &closure_paths)?;
  let public_marker = random_marker("public-enumerated-canary-")?;
  let private_marker = random_marker("private-orchid-token-")?;
  let root = temp_root("basic-memory-enumerated-closure-")?;
  let outcome = run_checks(arguments, &closure_paths, &root, &public_marker, &private_marker);
  let _ = fs::remove_dir_all(&root);
  outcome?;
  println!("Basic Memory indexed and embedded a synthetic note using only the enumerated Nix closure.");
  println!("MCP initialize, semantic search, and public read passed.");
  println!("Generic and unique-marker private searches exposed no private path/body; private read returned NOT_FOUND.");
  println!("The child saw exactly the closure store entries and a cleared, explicit environment.");
  println!("Omitting the runtime root prevented interpreter startup; omitting the model root failed indexing.");
  println!("The private body canary was absent from search results and dedicated Basic Memory state.");
  Ok(())
}

fn print_sandbox_view() -> ExitCode {
  let view_result = (|| -> Result<()> {
    let mut names: Vec<String> = Vec::new();
    for entry in fs::read_dir("/nix/store")? {
      names.push(entry?.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    let (network, process) = namespace_inodes()?;
    let mut environment: Vec<String> = env::vars_os()
      .map(|(key, _)| key.to_string_lossy().into_owned())
      .collect();
    environment.sort();
    println!(
      "{}",
      json!({
        "store": names,
        "network": network,
        "process": process,
        "environment": environment
      })
    );
    Ok(())
  })();
  match view_result {
    Ok(()) => ExitCode::SUCCESS,
    Err(error) => {
      eprintln!("error: {error}");
      ExitCode::FAILURE
    }
  }
}

fn main() -> ExitCode {
  let mut args = env::args();
  let _ = args.next();
  if args.next().as_deref() == Some(PRINT_SANDBOX_VIEW) {
    return print_sandbox_view();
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
