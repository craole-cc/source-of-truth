//! Development-environment initializer (replaces `build/env.sh`).
//!
//! Apply mode (no arguments) prints the `PRJ_*` exports and the
//! adjusted `PATH` for the caller (direnv via `.envrc`, or the Nix
//! shell hook via `build/dev-shell.sh`) to evaluate, regenerates the
//! command wrappers in `.cache/bin`, and reports on stderr when the
//! wrappers changed. The remaining subcommands mirror the functions
//! the shell script defined: `metadata`, `toolchain`, `commands`
//! (`--description`/`--rows`/`--write`/`--generate`), `generate`, and
//! `help`. Output styling follows `build/print.sh`: `gum style` when
//! gum is available, plain text otherwise.

use std::{
  collections::HashSet,
  env,
  fs,
  io::Write as _,
  path::{
    Path,
    PathBuf,
  },
  process::{
    Command,
    ExitCode,
    Stdio,
  },
};

type Result<T> = std::result::Result<T, String>;

#[derive(Clone)]
struct ProjectEnv {
  root: String,
  scripts: String,
  commands: String,
  prefix: String,
}

fn env_var(name: &str) -> String {
  env::var(name).unwrap_or_default()
}

fn env_nonempty(name: &str) -> Option<String> {
  env::var(name).ok().filter(|value| !value.is_empty())
}

fn resolve_root() -> String {
  if let Some(root) = env_nonempty("PRJ_ROOT") {
    return root;
  }
  if let Ok(output) = Command::new("git").args(["rev-parse", "--show-toplevel"]).output() {
    if output.status.success() {
      let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
      if !text.is_empty() {
        return text;
      }
    }
  }
  env::current_dir()
    .map(|path| path.to_string_lossy().into_owned())
    .unwrap_or_default()
}

fn resolve() -> ProjectEnv {
  let root = resolve_root();
  let scripts = env_nonempty("PRJ_SCRIPTS")
    .or_else(|| env_nonempty("PRJ_BUILDIR"))
    .unwrap_or_else(|| format!("{root}/build"));
  let commands = env_nonempty("PRJ_COMMANDS").unwrap_or_else(|| format!("{root}/.cache/bin"));
  let prefix = env_var("PRJ_PREFIX").to_ascii_lowercase();
  ProjectEnv {
    root,
    scripts,
    commands,
    prefix,
  }
}

fn required(name: &str) -> Result<String> {
  env_nonempty(name).ok_or_else(|| format!("{name}: parameter not set"))
}

fn shell_quote(value: &str) -> String {
  format!("'{}'", value.replace('\'', "'\\''"))
}

fn path_has_executable(name: &str) -> bool {
  let Some(path) = env::var_os("PATH") else {
    return false;
  };
  env::split_paths(&path).any(|dir| {
    let candidate = dir.join(name);
    #[cfg(unix)]
    {
      use std::os::unix::fs::PermissionsExt;
      candidate
        .metadata()
        .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
      candidate.is_file()
    }
  })
}

fn write_to(stderr: bool, bytes: &[u8]) {
  if stderr {
    let _ = std::io::stderr().write_all(bytes);
  } else {
    let _ = std::io::stdout().write_all(bytes);
  }
}

/// Mirrors `print MODE...` from print.sh for the modes env.sh used.
fn emit(text: &str, gum_args: &[&str], stderr: bool) {
  if path_has_executable("gum") {
    if let Ok(output) = Command::new("gum")
      .arg("style")
      .args(gum_args)
      .arg("--")
      .arg(text)
      .output()
    {
      write_to(stderr, &output.stdout);
      return;
    }
  }
  write_to(stderr, format!("{text}\n").as_bytes());
}

fn emit_error(text: &str) {
  emit(text, &["--foreground", "1"], true);
}

fn term_width() -> usize {
  if let Some(columns) = env_nonempty("COLUMNS") {
    return columns.trim().parse().unwrap_or(0);
  }
  if path_has_executable("tput") {
    if let Ok(output) = Command::new("tput").arg("cols").output() {
      if output.status.success() {
        let text = String::from_utf8_lossy(&output.stdout);
        if let Ok(width) = text.trim().parse::<usize>() {
          return width;
        }
      }
    }
  }
  80
}

fn compute_path(project: &ProjectEnv) -> String {
  let home = env_var("HOME");
  let cargo_bin = format!("{home}/.cargo/bin");
  let local_bin = format!("{home}/.local/bin");
  let mut seen: HashSet<String> = HashSet::new();
  let mut parts: Vec<&str> = Vec::new();
  let path_value = env_var("PATH");
  for entry in path_value.split(':') {
    if entry != cargo_bin && entry != local_bin && seen.insert(entry.to_owned()) {
      parts.push(entry);
    }
  }
  parts.push(&cargo_bin);
  parts.push(&local_bin);
  let mut joined = parts.join(":");
  for extra in [&project.scripts, &project.commands] {
    if !joined.split(':').any(|entry| entry == extra.as_str()) {
      joined = format!("{extra}:{joined}");
    }
  }
  joined
}

fn table_min_width() -> usize {
  match env_nonempty("TABLE_FIRST_COL_WIDTH") {
    Some(value) => value.trim().parse().unwrap_or(0),
    None => 16,
  }
}

fn trim_field(field: &str) -> &str {
  field.trim_matches([' ', '\t'])
}

fn print_table(header: &str, separator: char, rows: &[String], stderr: bool) {
  let headings: Vec<String> = header.split(',').map(|field| trim_field(field).to_owned()).collect();
  let records: Vec<Vec<String>> = rows
    .iter()
    .map(|row| row.split(separator).map(|field| trim_field(field).to_owned()).collect())
    .collect();
  let separator_text = separator.to_string();
  if path_has_executable("gum") {
    let width = table_min_width();
    let mut input = String::new();
    for record in &records {
      for (index, field) in record.iter().enumerate() {
        if index == 0 {
          input.push_str(&format!("{field:<width$}"));
        } else {
          input.push_str(&separator_text);
          input.push_str(field);
        }
      }
      input.push('\n');
    }
    let columns = headings.join(",");
    let mut command = Command::new("gum");
    command
      .args(["table", "--print", "--separator", &separator_text, "--columns"])
      .arg(&columns)
      .stdin(Stdio::piped())
      .stdout(Stdio::piped());
    for (name, fallback) in [
      ("GUM_TABLE_BORDER_FOREGROUND", "212"),
      ("GUM_TABLE_HEADER_FOREGROUND", "212"),
      ("GUM_TABLE_CELL_FOREGROUND", "255"),
      ("GUM_TABLE_SELECTED_FOREGROUND", "255"),
    ] {
      if env::var_os(name).is_none() {
        command.env(name, fallback);
      }
    }
    if let Ok(mut child) = command.spawn() {
      if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
      }
      if let Ok(output) = child.wait_with_output() {
        write_to(stderr, &output.stdout);
      }
    }
  } else {
    let column_count = headings.len().max(records.iter().map(Vec::len).max().unwrap_or(0));
    let mut widths = vec![0usize; column_count];
    for (index, heading) in headings.iter().enumerate() {
      widths[index] = widths[index].max(heading.chars().count());
    }
    for record in &records {
      for (index, field) in record.iter().enumerate() {
        widths[index] = widths[index].max(field.chars().count());
      }
    }
    if let Some(first) = widths.first_mut() {
      *first = (*first).max(table_min_width());
    }
    let render = |cells: &[String]| -> String {
      let mut line = String::new();
      for (index, width) in widths.iter().enumerate() {
        if index > 0 {
          line.push_str("  ");
        }
        let cell: &str = cells.get(index).map(String::as_str).unwrap_or("");
        line.push_str(&format!("{cell:<width$}"));
      }
      line
    };
    let mut text = render(&headings);
    text.push('\n');
    for (index, width) in widths.iter().enumerate() {
      if index > 0 {
        text.push_str("  ");
      }
      text.push_str(&"-".repeat(*width));
    }
    text.push('\n');
    for record in &records {
      text.push_str(&render(record));
      text.push('\n');
    }
    write_to(stderr, text.as_bytes());
  }
  write_to(stderr, b"\n");
}

fn metadata_rows() -> Result<Vec<String>> {
  let mut rows = Vec::new();
  for (label, variable) in [
    ("Title", "PRJ_TITLE"),
    ("Name", "PRJ_NAME"),
    ("Version", "PRJ_VERSION"),
    ("Description", "PRJ_DESCRIPTION"),
    ("Repository", "PRJ_REPOSITORY"),
  ] {
    rows.push(format!("{label},{}", required(variable)?));
  }
  Ok(rows)
}

fn probe_version(argv: &[String]) -> String {
  let text = match Command::new(&argv[0]).args(&argv[1..]).stderr(Stdio::null()).output() {
    Ok(output) if output.status.success() => String::from_utf8_lossy(&output.stdout).into_owned(),
    _ => return "-".to_owned(),
  };
  for line in text.lines() {
    let fields: Vec<&str> = line.split_whitespace().collect();
    if fields.is_empty() {
      continue;
    }
    let second = fields
      .get(1)
      .map(|field| field.strip_prefix('v').unwrap_or(field))
      .unwrap_or("");
    if !second.is_empty() {
      return second.to_owned();
    }
    return fields[0].to_owned();
  }
  String::new()
}

fn probe_cell<S: AsRef<str>>(name: &str, argv: &[S]) -> String {
  let argv: Vec<String> = argv.iter().map(|arg| arg.as_ref().to_owned()).collect();
  let version = probe_version(&argv);
  let version = if version.is_empty() { "?" } else { &version };
  format!("{name},{version}")
}

fn tailwind_version() -> String {
  let Ok(output) = Command::new("tailwindcss").arg("--help").output() else {
    return "-".to_owned();
  };
  let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
  text.push_str(&String::from_utf8_lossy(&output.stderr));
  for line in text.lines() {
    for field in line.split_whitespace() {
      if field.len() > 1 && field.starts_with('v') && field[1..].starts_with(|ch: char| ch.is_ascii_digit()) {
        return field[1..].to_owned();
      }
    }
  }
  "-".to_owned()
}

fn toolchain_rows() -> Vec<String> {
  let rust = env_nonempty("PRJ_VERSION_RUST").unwrap_or_else(|| "?".to_owned());
  vec![
    format!("rust,{rust}"),
    probe_cell("cargo", &["cargo", "--version"]),
    probe_cell("treefmt", &["treefmt", "--version"]),
    format!("tailwindcss,{}", tailwind_version()),
    probe_cell("uv", &["uv", "--version"]),
    probe_cell("topcoat-cli", &["topcoat", "--version"]),
    {
      let python = env_nonempty("NOTEDISCOVERY_PYTHON").unwrap_or_else(|| "python3".to_owned());
      probe_cell("notediscovery-python", &[python.as_str(), "--version"])
    },
  ]
}

fn doc_description(path: &Path) -> std::io::Result<Option<String>> {
  let text = fs::read_to_string(path)?;
  for line in text.lines() {
    if let Some(rest) = line.strip_prefix("#DOC") {
      if rest.starts_with(' ') || rest.starts_with('\t') {
        return Ok(Some(rest.trim_start_matches([' ', '\t']).to_owned()));
      }
    }
  }
  Ok(None)
}

fn script_files(scripts: &str) -> Vec<PathBuf> {
  let mut files: Vec<PathBuf> = match fs::read_dir(scripts) {
    Ok(entries) => entries
      .flatten()
      .map(|entry| entry.path())
      .filter(|path| path.extension().is_some_and(|ext| ext == "sh") && path.is_file())
      .collect(),
    Err(_) => Vec::new(),
  };
  files.sort_by_key(|path| {
    path
      .file_name()
      .map(|name| name.to_string_lossy().into_owned())
      .unwrap_or_default()
  });
  files
}

fn script_name(path: &Path) -> String {
  path
    .file_stem()
    .map(|stem| stem.to_string_lossy().into_owned())
    .unwrap_or_default()
}

fn commands_rows(project: &ProjectEnv) -> Vec<String> {
  let prefix = &project.prefix;
  let mut rows = vec![
    format!(".help | {prefix}-help\tShow the full project environment summary"),
    format!(".serve | {prefix}-serve\tStart or restart the app and its services"),
    format!(".test | {prefix}-test\tRun the regression suites (exports and pushes results by default)"),
  ];
  for path in script_files(&project.scripts) {
    if let Ok(Some(description)) = doc_description(&path) {
      if !description.is_empty() {
        let name = script_name(&path);
        rows.push(format!(".{name} | {prefix}-{name}\t{description}"));
      }
    }
  }
  rows
}

fn wrapper_content(_project: &ProjectEnv, target: &str) -> String {
  let mut content = String::from("#!/bin/sh\n# Generated by project command initialization.\n");
  if target == "help" {
    content.push_str(
      "exec cargo run -q --locked --manifest-path \"${PRJ_ROOT}/Cargo.toml\" \
       -p xtask --bin dev-env -- help \"$@\"\n",
    );
  } else if target == "test" {
    content.push_str(
      "exec cargo run -q --locked --manifest-path \"${PRJ_ROOT}/Cargo.toml\" \
       -p xtask --bin run-tests -- \"$@\"\n",
    );
  } else {
    // Literal $PRJ_SCRIPTS, expanded when the wrapper runs (as in
    // the shell generator, whose printf format was single-quoted).
    content.push_str(&format!("exec \"$PRJ_SCRIPTS/{target}.sh\" \"$@\"\n"));
  }
  content
}

fn write_wrapper(dest: &Path, content: &str) -> Result<bool> {
  let tmp = PathBuf::from(format!("{}.{}.tmp", dest.to_string_lossy(), std::process::id()));
  fs::write(&tmp, content).map_err(|error| format!("writing {} failed: {error}", tmp.display()))?;
  let changed = match fs::read(dest) {
    Ok(existing) => existing != content.as_bytes(),
    Err(_) => true,
  };
  if changed {
    fs::rename(&tmp, dest).map_err(|error| format!("installing {} failed: {error}", dest.display()))?;
  } else {
    let _ = fs::remove_file(&tmp);
  }
  #[cfg(unix)]
  {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(metadata) = fs::metadata(dest) {
      let mode = metadata.permissions().mode() | 0o100;
      let _ = fs::set_permissions(dest, fs::Permissions::from_mode(mode));
    }
  }
  Ok(changed)
}

fn generate(project: &ProjectEnv) -> Result<bool> {
  fs::create_dir_all(&project.commands).map_err(|error| format!("creating {} failed: {error}", project.commands))?;
  let dest = |name: &str| Path::new(&project.commands).join(name);
  let prefix = &project.prefix;
  let mut changed = false;
  changed |= write_wrapper(&dest(".help"), &wrapper_content(project, "help"))?;
  changed |= write_wrapper(&dest(&format!("{prefix}-help")), &wrapper_content(project, "help"))?;

  // Remove only wrappers generated here when their source is no
  // longer exposed (deleted, or its #DOC line removed).
  let mut entries: Vec<PathBuf> = fs::read_dir(&project.commands)
    .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
    .unwrap_or_default();
  entries.sort();
  let prefixed = format!("{prefix}-");
  for path in entries {
    if !path.is_file() {
      continue;
    }
    let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
      continue;
    };
    if !name.starts_with('.') && !name.starts_with(&prefixed) {
      continue;
    }
    let generated = fs::read_to_string(&path)
      .map(|text| text.lines().nth(1) == Some("# Generated by project command initialization."))
      .unwrap_or(false);
    if !generated {
      continue;
    }
    let source_name: String =
      if name == ".help" || name == format!("{prefix}-help") || name == ".test" || name == format!("{prefix}-test") {
        continue;
      } else if name == ".serve" || name == format!("{prefix}-serve") {
        "web".to_owned()
      } else if let Some(stripped) = name.strip_prefix('.') {
        stripped.to_owned()
      } else if let Some(stripped) = name.strip_prefix(&prefixed) {
        stripped.to_owned()
      } else {
        continue;
      };
    let source = Path::new(&project.scripts).join(format!("{source_name}.sh"));
    let exposed = if !source.exists() {
      false
    } else {
      match doc_description(&source) {
        Ok(Some(description)) => !description.is_empty(),
        Ok(None) => false,
        Err(error) => return Err(format!("reading {} failed: {error}", source.display())),
      }
    };
    if !exposed {
      fs::remove_file(&path).map_err(|error| format!("removing {} failed: {error}", path.display()))?;
      changed = true;
    }
  }

  changed |= write_wrapper(&dest(".serve"), &wrapper_content(project, "web"))?;
  changed |= write_wrapper(&dest(&format!("{prefix}-serve")), &wrapper_content(project, "web"))?;
  changed |= write_wrapper(&dest(".test"), &wrapper_content(project, "test"))?;
  changed |= write_wrapper(&dest(&format!("{prefix}-test")), &wrapper_content(project, "test"))?;

  for path in script_files(&project.scripts) {
    let description = doc_description(&path).map_err(|error| format!("reading {} failed: {error}", path.display()))?;
    if let Some(description) = description {
      if !description.is_empty() {
        let name = script_name(&path);
        changed |= write_wrapper(&dest(&format!(".{name}")), &wrapper_content(project, &name))?;
        changed |= write_wrapper(&dest(&format!("{prefix}-{name}")), &wrapper_content(project, &name))?;
      }
    }
  }
  Ok(changed)
}

fn help_text(stderr: bool) -> Result<()> {
  let project = resolve();
  let metadata = metadata_rows()?;
  let toolchain = toolchain_rows();
  let commands = commands_rows(&project);

  let block1 = metadata
    .iter()
    .chain(toolchain.iter())
    .map(|line| {
      let mut split = line.splitn(2, ',');
      let key = split.next().unwrap_or("");
      let rest = split.next().unwrap_or("");
      key.chars().count() + rest.chars().count() + 7
    })
    .max()
    .unwrap_or(0)
    + 16;
  let block2 = commands
    .iter()
    .map(|line| {
      let mut split = line.splitn(2, '\t');
      let key = split.next().unwrap_or("");
      let rest = split.next().unwrap_or("");
      key.chars().count() + rest.chars().count() + 7
    })
    .max()
    .unwrap_or(0);
  let required_width = block1.max(block2);

  if term_width() >= required_width {
    print_table("Project,Info", ',', &metadata, stderr);
    print_table("Tool,Version", ',', &toolchain, stderr);
    print_table("Command,Description", '\t', &commands, stderr);
  } else {
    let heading = |text: &str| emit(text, &["--bold"], stderr);
    let plain = |text: &str| emit(text, &[], stderr);
    heading(&format!(
      "{} ({} v{})",
      required("PRJ_TITLE")?,
      required("PRJ_NAME")?,
      required("PRJ_VERSION")?
    ));
    plain(&required("PRJ_DESCRIPTION")?);
    heading("Repository");
    plain(&required("PRJ_REPOSITORY")?);
    write_to(stderr, b"\n");
    heading("Toolchain");
    for row in &toolchain {
      let mut split = row.splitn(2, ',');
      let label = split.next().unwrap_or("");
      let value = split.next().unwrap_or("");
      write_to(stderr, format!("{label}: {value}\n").as_bytes());
    }
    write_to(stderr, b"\n");
    heading("Commands");
    for row in &commands {
      let mut split = row.splitn(2, '\t');
      let left = split.next().unwrap_or("");
      let right = split.next().unwrap_or("");
      write_to(stderr, format!("{left}\n  {right}\n").as_bytes());
    }
  }
  Ok(())
}

fn apply() -> Result<u8> {
  let project = resolve();
  let mut exports = String::new();
  exports.push_str(&format!("export PRJ_ROOT={}\n", shell_quote(&project.root)));
  exports.push_str(&format!("export PRJ_SCRIPTS={}\n", shell_quote(&project.scripts)));
  exports.push_str(&format!("export PRJ_BUILDIR={}\n", shell_quote(&project.scripts)));
  exports.push_str(&format!("export PRJ_COMMANDS={}\n", shell_quote(&project.commands)));
  exports.push_str(&format!("export PATH={}\n", shell_quote(&compute_path(&project))));
  print!("{exports}");
  let _ = std::io::stdout().flush();

  if project.prefix.is_empty() {
    emit(
      "Project shortcuts require metadata from the Nix development shell",
      &["--foreground", "4"],
      true,
    );
    return Ok(0);
  }

  let changed = generate(&project)?;
  if env_var("PRJ_ENV_QUIET") != "1" && changed {
    emit(
      &format!("{} Development Environment", required("PRJ_TITLE")?),
      &["--bold", "--foreground", "212"],
      true,
    );
    help_text(true)?;
    emit(
      "Development environment loaded successfully",
      &["--foreground", "2"],
      true,
    );
  }
  Ok(0)
}

fn run_toolchain(args: &[String]) -> Result<u8> {
  match args.first().map(String::as_str) {
    Some("--rows") => {
      for row in toolchain_rows() {
        println!("{row}");
      }
      Ok(0)
    }
    Some("--version") if args.len() >= 3 => {
      println!("{}", probe_cell(&args[1], &args[2..]));
      Ok(0)
    }
    _ => {
      emit_error("toolchain /> Expected --version or --rows");
      Ok(1)
    }
  }
}

fn run_commands(project: &ProjectEnv, args: &[String]) -> Result<u8> {
  match args.first().map(String::as_str) {
    Some("--description") if args.len() == 2 => match doc_description(Path::new(&args[1])) {
      Ok(Some(description)) => {
        println!("{description}");
        Ok(0)
      }
      Ok(None) => Ok(0),
      Err(error) => Err(format!("reading {} failed: {error}", args[1])),
    },
    Some("--rows") => {
      for row in commands_rows(project) {
        println!("{row}");
      }
      Ok(0)
    }
    Some("--write") if args.len() == 3 => {
      write_wrapper(Path::new(&args[1]), &wrapper_content(project, &args[2]))?;
      Ok(0)
    }
    Some("--generate") if args.len() == 1 => {
      generate(project)?;
      Ok(0)
    }
    _ => {
      emit_error("commands /> Expected --description, --rows, --write, or --generate");
      Ok(1)
    }
  }
}

fn run(args: &[String]) -> Result<u8> {
  match args.first().map(String::as_str) {
    None => apply(),
    Some("metadata") => {
      for row in metadata_rows()? {
        println!("{row}");
      }
      Ok(0)
    }
    Some("toolchain") => run_toolchain(&args[1..]),
    Some("commands") => run_commands(&resolve(), &args[1..]),
    Some("generate") => {
      generate(&resolve())?;
      Ok(0)
    }
    Some("help") => {
      // Arguments are accepted and ignored, matching help() in env.sh.
      help_text(false)?;
      Ok(0)
    }
    Some(other) => {
      emit_error(&format!(
        "dev-env /> Unknown subcommand: {other} (expected apply, metadata, toolchain, commands, generate, or help)"
      ));
      Ok(1)
    }
  }
}

fn main() -> ExitCode {
  let args: Vec<String> = env::args().skip(1).collect();
  match run(&args) {
    Ok(code) => ExitCode::from(code),
    Err(error) => {
      eprintln!("dev-env: {error}");
      ExitCode::from(1)
    }
  }
}
