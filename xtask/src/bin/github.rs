//! GitHub REST and GraphQL operations for the issue, pull-request, milestone,
//! and Projects v2 workflow.
//!
//! This is the sanctioned replacement for one-shot Python or POSIX scripts in
//! this project: automation that touches GitHub runs here, as a `cargo xtask`
//! subcommand (`cargo run -p xtask --bin github -- <command>`). The token comes
//! from `GITHUB_TOKEN` or the fine-grained PAT in `~/.git-credentials` and is
//! never printed; `--dry-run` prints the request instead of sending it.
#![allow(clippy::large_unopt_stack_frames)] // clap derive generates large parsing frames; accepted in this CLI bin
use {
  clap::{
    Parser,
    Subcommand,
  },
  regex::Regex,
  serde_json::{
    Value,
    json,
  },
  std::{
    env,
    fs,
    path::{
      Path,
      PathBuf,
    },
    process::{
      Command as ProcessCommand,
      ExitCode,
    },
  },
};

const API: &str = "https://api.github.com";
const API_VERSION: &str = "2022-11-28";
const USER_AGENT: &str = "xtask-github";

#[derive(Parser)]
#[command(about = "Issue, pull-request, milestone, and Projects-v2 operations over the GitHub API")]
struct Cli {
  #[command(subcommand)]
  command: Command,
}

#[derive(Subcommand)]
enum Command {
  /// List issues in the repository (pull requests are excluded)
  IssueList {
    /// State filter: open, closed, or all
    #[arg(long, default_value = "open")]
    state: String,
    /// Print the request instead of sending it
    #[arg(long)]
    dry_run: bool,
  },
  /// Create an issue and print its URL
  IssueCreate {
    #[arg(long)]
    title: String,
    /// Markdown body read from this file
    #[arg(long)]
    body_file: PathBuf,
    /// Repeatable label; pass once per label
    #[arg(long = "label")]
    labels: Vec<String>,
    /// Print the request instead of sending it
    #[arg(long)]
    dry_run: bool,
  },
  /// Comment on an issue and print the comment URL
  IssueComment {
    /// The issue number, not the pull-request id
    number: u64,
    /// Markdown body read from this file
    #[arg(long)]
    body_file: PathBuf,
    /// Print the request instead of sending it
    #[arg(long)]
    dry_run: bool,
  },
  /// Open a pull request from the current branch and print its URL
  PrCreate {
    #[arg(long)]
    title: String,
    /// Markdown body read from this file
    #[arg(long)]
    body_file: PathBuf,
    /// Branch to merge into
    #[arg(long, default_value = "main")]
    base: String,
    /// Head branch; defaults to the current branch
    #[arg(long)]
    head: Option<String>,
    /// Print the request instead of sending it
    #[arg(long)]
    dry_run: bool,
  },
  /// Show a pull request: number, state, branches, title, and body
  PrView {
    /// The pull request number
    number: u64,
  },
  /// Squash-merge a pull request and print the merge commit sha
  PrMerge {
    /// The pull request number
    number: u64,
    /// Squash commit title
    #[arg(long)]
    title: String,
    /// Squash commit body read from this file
    #[arg(long)]
    message_file: PathBuf,
    /// Print the request instead of sending it
    #[arg(long)]
    dry_run: bool,
  },
  /// List pull requests in the repository
  PrList {
    /// State filter: open, closed, or all
    #[arg(long, default_value = "all")]
    state: String,
    /// Print the request instead of sending it
    #[arg(long)]
    dry_run: bool,
  },
  /// List milestones
  MilestoneList {
    /// State filter: open, closed, or all
    #[arg(long, default_value = "all")]
    state: String,
    /// Print the request instead of sending it
    #[arg(long)]
    dry_run: bool,
  },
  /// Create a milestone and print its URL
  MilestoneCreate {
    #[arg(long)]
    title: String,
    /// Short description
    #[arg(long)]
    description: Option<String>,
    /// open or closed; a closed milestone records a finished phase
    #[arg(long, default_value = "open")]
    state: String,
    /// Print the request instead of sending it
    #[arg(long)]
    dry_run: bool,
  },
  /// Edit a milestone: title, description, or state
  MilestoneEdit {
    /// The milestone number
    number: u64,
    #[arg(long)]
    title: Option<String>,
    #[arg(long)]
    description: Option<String>,
    /// open or closed
    #[arg(long)]
    state: Option<String>,
    /// Print the request instead of sending it
    #[arg(long)]
    dry_run: bool,
  },
  /// Set an issue's (or pull request's) milestone or state
  IssueEdit {
    /// The issue or pull-request number
    number: u64,
    /// Milestone number or title; the title is resolved through the list
    #[arg(long)]
    milestone: Option<String>,
    /// open or closed
    #[arg(long)]
    state: Option<String>,
    /// Print the request instead of sending it
    #[arg(long)]
    dry_run: bool,
  },
  /// Create a Projects v2 board under the authenticated user
  ProjectCreate {
    #[arg(long)]
    title: String,
    /// Print the request instead of sending it
    #[arg(long)]
    dry_run: bool,
  },
  /// Link a Projects v2 board to this repository
  ProjectLink {
    /// The project node id (PVT_…) from project-create
    #[arg(long)]
    project_id: String,
    /// Print the request instead of sending it
    #[arg(long)]
    dry_run: bool,
  },
  /// Create a single-select field on a Projects v2 board
  ProjectFieldCreate {
    #[arg(long)]
    project_id: String,
    #[arg(long)]
    name: String,
    /// Comma-separated option names
    #[arg(long)]
    options: String,
    /// Print the request instead of sending it
    #[arg(long)]
    dry_run: bool,
  },
  /// List the fields of a Projects v2 board
  ProjectFieldList {
    #[arg(long)]
    project_id: String,
    /// Print the request instead of sending it
    #[arg(long)]
    dry_run: bool,
  },
  /// Add an issue or pull request to a Projects v2 board, optionally setting fields
  ProjectItemAdd {
    #[arg(long)]
    project_id: String,
    /// The issue or pull-request number
    number: u64,
    /// Repeatable `Field=Value` assignment; single-select fields take an option name
    #[arg(long = "set")]
    sets: Vec<String>,
    /// Print the request instead of sending it
    #[arg(long)]
    dry_run: bool,
  },
  /// Set one field on a Projects v2 item
  ProjectItemSet {
    #[arg(long)]
    project_id: String,
    /// The item node id (PVTI_…) from project-item-add
    #[arg(long)]
    item_id: String,
    #[arg(long)]
    field: String,
    #[arg(long)]
    value: String,
    /// Print the request instead of sending it
    #[arg(long)]
    dry_run: bool,
  },
}

/// Failures surfaced to the operator. The token is never part of any variant.
#[derive(Debug, thiserror::Error)]
enum Error {
  /// Missing or unparsable local setup (credentials, remotes, files).
  #[error("{0}")]
  Setup(String),
  /// A non-success response from the GitHub API.
  #[error("GitHub API responded {status}: {message}")]
  Api { status: u16, message: String },
  /// Transport failure while talking to the API.
  #[error(transparent)]
  Http(#[from] reqwest::Error),
}

type Result<T> = std::result::Result<T, Error>;

fn main() -> ExitCode {
  let cli = Cli::parse();
  match run(cli.command) {
    Ok(()) => ExitCode::SUCCESS,
    Err(error) => {
      eprintln!("{error}");
      ExitCode::FAILURE
    }
  }
}

fn run(command: Command) -> Result<()> {
  let token = token()?;
  let repo = repo()?;
  let context = Context {
    client: reqwest::blocking::Client::builder()
      .user_agent(USER_AGENT)
      .build()
      .map_err(Error::Http)?,
    token,
    repo,
  };

  match command {
    Command::IssueList { state, dry_run } => issue_list(&context, &state, dry_run),
    Command::IssueCreate {
      title,
      body_file,
      labels,
      dry_run,
    } => issue_create(&context, &title, &body_file, &labels, dry_run),
    Command::IssueComment {
      number,
      body_file,
      dry_run,
    } => issue_comment(&context, number, &body_file, dry_run),
    Command::PrCreate {
      title,
      body_file,
      base,
      head,
      dry_run,
    } => pr_create(&context, &title, &body_file, &base, head.as_deref(), dry_run),
    Command::PrView { number } => pr_view(&context, number),
    Command::PrMerge {
      number,
      title,
      message_file,
      dry_run,
    } => pr_merge(&context, number, &title, &message_file, dry_run),
    Command::PrList { state, dry_run } => pr_list(&context, &state, dry_run),
    Command::MilestoneList { state, dry_run } => milestone_list(&context, &state, dry_run),
    Command::MilestoneCreate {
      title,
      description,
      state,
      dry_run,
    } => milestone_create(&context, &title, description.as_deref(), &state, dry_run),
    Command::MilestoneEdit {
      number,
      title,
      description,
      state,
      dry_run,
    } => milestone_edit(
      &context,
      number,
      title.as_deref(),
      description.as_deref(),
      state.as_deref(),
      dry_run,
    ),
    Command::IssueEdit {
      number,
      milestone,
      state,
      dry_run,
    } => issue_edit(&context, number, milestone.as_deref(), state.as_deref(), dry_run),
    Command::ProjectCreate { title, dry_run } => project_create(&context, &title, dry_run),
    Command::ProjectLink { project_id, dry_run } => project_link(&context, &project_id, dry_run),
    Command::ProjectFieldCreate {
      project_id,
      name,
      options,
      dry_run,
    } => project_field_create(&context, &project_id, &name, &options, dry_run),
    Command::ProjectFieldList { project_id, dry_run } => project_field_list(&context, &project_id, dry_run),
    Command::ProjectItemAdd {
      project_id,
      number,
      sets,
      dry_run,
    } => project_item_add(&context, &project_id, number, &sets, dry_run),
    Command::ProjectItemSet {
      project_id,
      item_id,
      field,
      value,
      dry_run,
    } => project_item_set(&context, &project_id, &item_id, &field, &value, dry_run),
  }
}

/// The authenticated connection shared by every command.
struct Context {
  client: reqwest::blocking::Client,
  token: String,
  repo: String,
}

fn issue_list(context: &Context, state: &str, dry_run: bool) -> Result<()> {
  let Context { client, token, repo } = context;
  let url = format!("{API}/repos/{repo}/issues?state={state}&per_page=100");
  if dry_run {
    show("GET", &url, None);
    return Ok(());
  }
  let issues = get_text(client, token, &url)?;
  let issues: Vec<Value> =
    serde_json::from_str(&issues).map_err(|error| Error::Setup(format!("decode issue list: {error}")))?;
  for issue in issues {
    // The issues endpoint also returns pull requests; skip those.
    if issue.get("pull_request").is_some() {
      continue;
    }
    let number = issue.get("number").and_then(Value::as_u64).unwrap_or(0);
    let state = issue.get("state").and_then(Value::as_str).unwrap_or("?");
    let title = issue.get("title").and_then(Value::as_str).unwrap_or("");
    println!("#{number} [{state}] {title}");
  }
  Ok(())
}

fn issue_create(context: &Context, title: &str, body_file: &Path, labels: &[String], dry_run: bool) -> Result<()> {
  let Context { client, token, repo } = context;
  let payload = issue_payload(title, &read_body(body_file)?, labels);
  let url = format!("{API}/repos/{repo}/issues");
  if dry_run {
    show("POST", &url, Some(&payload));
    return Ok(());
  }
  let created = post_json(client, token, &url, &payload)?;
  print_url(&created, "issue")
}

fn issue_comment(context: &Context, number: u64, body_file: &Path, dry_run: bool) -> Result<()> {
  let Context { client, token, repo } = context;
  let payload = json!({ "body": read_body(body_file)? });
  let url = format!("{API}/repos/{repo}/issues/{number}/comments");
  if dry_run {
    show("POST", &url, Some(&payload));
    return Ok(());
  }
  let created = post_json(client, token, &url, &payload)?;
  print_url(&created, "comment")
}

fn pr_create(
  context: &Context,
  title: &str,
  body_file: &Path,
  base: &str,
  head: Option<&str>,
  dry_run: bool,
) -> Result<()> {
  let Context { client, token, repo } = context;
  let head = match head {
    Some(head) => head.to_string(),
    None => current_branch()?,
  };
  if head == base {
    return Err(Error::Setup(format!("head and base are both `{base}`")));
  }
  let payload = json!({
    "title": title,
    "body": read_body(body_file)?,
    "base": base,
    "head": head,
  });
  let url = format!("{API}/repos/{repo}/pulls");
  if dry_run {
    show("POST", &url, Some(&payload));
    return Ok(());
  }
  let created = post_json(client, token, &url, &payload)?;
  print_url(&created, "pull request")
}

fn pr_view(context: &Context, number: u64) -> Result<()> {
  let Context { client, token, repo } = context;
  let url = format!("{API}/repos/{repo}/pulls/{number}");
  let text = get_text(client, token, &url)?;
  let value: Value =
    serde_json::from_str(&text).map_err(|error| Error::Setup(format!("decode pull request: {error}")))?;
  let state = value.get("state").and_then(Value::as_str).unwrap_or("?");
  let merged = value.get("merged").and_then(Value::as_bool).unwrap_or(false);
  let title = value.get("title").and_then(Value::as_str).unwrap_or("");
  let base = value.pointer("/base/ref").and_then(Value::as_str).unwrap_or("?");
  let head = value.pointer("/head/ref").and_then(Value::as_str).unwrap_or("?");
  let body = value.get("body").and_then(Value::as_str).unwrap_or("");
  let merged_mark = if merged { ", merged" } else { "" };
  println!("#{number} [{state}{merged_mark}] {title}");
  println!("base {base} <- head {head}");
  println!("body:\n{body}");
  Ok(())
}

fn pr_merge(context: &Context, number: u64, title: &str, message_file: &Path, dry_run: bool) -> Result<()> {
  let Context { client, token, repo } = context;
  let payload = merge_payload(title, &read_body(message_file)?);
  let url = format!("{API}/repos/{repo}/pulls/{number}/merge");
  if dry_run {
    show("PUT", &url, Some(&payload));
    return Ok(());
  }
  let merged = put_json(client, token, &url, &payload)?;
  let value: Value =
    serde_json::from_str(&merged).map_err(|error| Error::Setup(format!("decode merge result: {error}")))?;
  let sha = value.get("sha").and_then(Value::as_str).unwrap_or("?");
  println!("merged #{number} as {sha}");
  Ok(())
}

fn pr_list(context: &Context, state: &str, dry_run: bool) -> Result<()> {
  let Context { client, token, repo } = context;
  let url = format!("{API}/repos/{repo}/pulls?state={state}&per_page=100");
  if dry_run {
    show("GET", &url, None);
    return Ok(());
  }
  let text = get_text(client, token, &url)?;
  let pulls: Vec<Value> =
    serde_json::from_str(&text).map_err(|error| Error::Setup(format!("decode pull list: {error}")))?;
  for pull in pulls {
    let number = pull.get("number").and_then(Value::as_u64).unwrap_or(0);
    let state = pull.get("state").and_then(Value::as_str).unwrap_or("?");
    let merged = pull.get("merged_at").and_then(Value::as_str).is_some();
    let title = pull.get("title").and_then(Value::as_str).unwrap_or("");
    let merged_mark = if merged { ", merged" } else { "" };
    println!("#{number} [{state}{merged_mark}] {title}");
  }
  Ok(())
}

fn milestone_list(context: &Context, state: &str, dry_run: bool) -> Result<()> {
  let Context { repo, .. } = context;
  let url = format!("{API}/repos/{repo}/milestones?state={state}&per_page=100");
  if dry_run {
    show("GET", &url, None);
    return Ok(());
  }
  for milestone in fetch_milestones(context, state)? {
    let number = milestone.get("number").and_then(Value::as_u64).unwrap_or(0);
    let state = milestone.get("state").and_then(Value::as_str).unwrap_or("?");
    let title = milestone.get("title").and_then(Value::as_str).unwrap_or("");
    let open = milestone.get("open_issues").and_then(Value::as_u64).unwrap_or(0);
    let closed = milestone.get("closed_issues").and_then(Value::as_u64).unwrap_or(0);
    println!("#{number} [{state}] {title} (open: {open}, closed: {closed})");
  }
  Ok(())
}

fn milestone_create(
  context: &Context,
  title: &str,
  description: Option<&str>,
  state: &str,
  dry_run: bool,
) -> Result<()> {
  let Context { client, token, repo } = context;
  let payload = json!({ "title": title, "description": description.unwrap_or(""), "state": state });
  let url = format!("{API}/repos/{repo}/milestones");
  if dry_run {
    show("POST", &url, Some(&payload));
    return Ok(());
  }
  let created = post_json(client, token, &url, &payload)?;
  print_url(&created, "milestone")
}

fn milestone_edit(
  context: &Context,
  number: u64,
  title: Option<&str>,
  description: Option<&str>,
  state: Option<&str>,
  dry_run: bool,
) -> Result<()> {
  let Context { client, token, repo } = context;
  let mut payload = serde_json::Map::new();
  if let Some(title) = title {
    payload.insert("title".into(), json!(title));
  }
  if let Some(description) = description {
    payload.insert("description".into(), json!(description));
  }
  if let Some(state) = state {
    payload.insert("state".into(), json!(state));
  }
  if payload.is_empty() {
    return Err(Error::Setup(
      "milestone-edit needs at least one of --title, --description, --state".into(),
    ));
  }
  let payload = Value::Object(payload);
  let url = format!("{API}/repos/{repo}/milestones/{number}");
  if dry_run {
    show("PATCH", &url, Some(&payload));
    return Ok(());
  }
  let edited = patch_json(client, token, &url, &payload)?;
  print_url(&edited, "milestone")
}

fn issue_edit(
  context: &Context,
  number: u64,
  milestone: Option<&str>,
  state: Option<&str>,
  dry_run: bool,
) -> Result<()> {
  let Context { client, token, repo } = context;
  let mut payload = serde_json::Map::new();
  if let Some(reference) = milestone {
    payload.insert("milestone".into(), json!(milestone_number(context, reference)?));
  }
  if let Some(state) = state {
    payload.insert("state".into(), json!(state));
  }
  if payload.is_empty() {
    return Err(Error::Setup(
      "issue-edit needs at least one of --milestone, --state".into(),
    ));
  }
  let payload = Value::Object(payload);
  let url = format!("{API}/repos/{repo}/issues/{number}");
  if dry_run {
    show("PATCH", &url, Some(&payload));
    return Ok(());
  }
  let edited = patch_json(client, token, &url, &payload)?;
  print_url(&edited, "issue")
}

fn fetch_milestones(context: &Context, state: &str) -> Result<Vec<Value>> {
  let Context { client, token, repo } = context;
  let url = format!("{API}/repos/{repo}/milestones?state={state}&per_page=100");
  let text = get_text(client, token, &url)?;
  serde_json::from_str(&text).map_err(|error| Error::Setup(format!("decode milestone list: {error}")))
}

/// Resolve a milestone reference: the number itself, or an exact title match.
fn milestone_number(context: &Context, reference: &str) -> Result<u64> {
  if let Ok(number) = reference.parse::<u64>() {
    return Ok(number);
  }
  fetch_milestones(context, "all")?
    .into_iter()
    .find(|milestone| milestone.get("title").and_then(Value::as_str) == Some(reference))
    .and_then(|milestone| milestone.get("number").and_then(Value::as_u64))
    .ok_or_else(|| Error::Setup(format!("no milestone titled `{reference}`")))
}

/// GraphQL against the same token. Returns `data`; `errors` become API errors.
fn graphql(context: &Context, query: &str, variables: &Value, dry_run: bool) -> Result<Value> {
  let Context { client, token, .. } = context;
  let payload = json!({ "query": query, "variables": variables });
  let url = format!("{API}/graphql");
  if dry_run {
    show("POST", &url, Some(&payload));
    return Ok(Value::Null);
  }
  let response = client
    .post(&url)
    .bearer_auth(token)
    .header("Accept", "application/vnd.github+json")
    .header("X-GitHub-Api-Version", API_VERSION)
    .json(&payload)
    .send()
    .map_err(Error::Http)?;
  let body = expect_success(response)?.text()?;
  let value: Value =
    serde_json::from_str(&body).map_err(|error| Error::Setup(format!("decode graphql response: {error}")))?;
  if let Some(errors) = value
    .get("errors")
    .and_then(Value::as_array)
    .filter(|errors| !errors.is_empty())
  {
    let message = errors
      .iter()
      .filter_map(|entry| entry.get("message").and_then(Value::as_str))
      .collect::<Vec<_>>()
      .join("; ");
    return Err(Error::Api { status: 200, message });
  }
  Ok(value.get("data").cloned().unwrap_or(Value::Null))
}

fn viewer_id(context: &Context) -> Result<String> {
  let data = graphql(context, "query { viewer { id } }", &json!({}), false)?;
  data
    .pointer("/viewer/id")
    .and_then(Value::as_str)
    .map(str::to_string)
    .ok_or_else(|| Error::Setup("graphql viewer has no id".into()))
}

fn repository_id(context: &Context) -> Result<String> {
  let Context { repo, .. } = context;
  let (owner, name) = repo
    .split_once('/')
    .ok_or_else(|| Error::Setup(format!("repository {repo} is not owner/name")))?;
  let data = graphql(
    context,
    "query($owner: String!, $name: String!) { repository(owner: $owner, name: $name) { id } }",
    &json!({ "owner": owner, "name": name }),
    false,
  )?;
  data
    .pointer("/repository/id")
    .and_then(Value::as_str)
    .map(str::to_string)
    .ok_or_else(|| Error::Setup("graphql repository has no id".into()))
}

fn project_create(context: &Context, title: &str, dry_run: bool) -> Result<()> {
  let owner = viewer_id(context)?;
  let data = graphql(
    context,
    "mutation($owner: ID!, $title: String!) {
       createProjectV2(input: { ownerId: $owner, title: $title }) {
         projectV2 { id number url }
       }
     }",
    &json!({ "owner": owner, "title": title }),
    dry_run,
  )?;
  if dry_run {
    return Ok(());
  }
  let project = data
    .pointer("/createProjectV2/projectV2")
    .ok_or_else(|| Error::Setup("createProjectV2 returned no project".into()))?;
  println!(
    "{} {}",
    project.get("id").and_then(Value::as_str).unwrap_or("?"),
    project.get("url").and_then(Value::as_str).unwrap_or("?")
  );
  Ok(())
}

fn project_link(context: &Context, project_id: &str, dry_run: bool) -> Result<()> {
  let repository = repository_id(context)?;
  graphql(
    context,
    "mutation($project: ID!, $repository: ID!) {
       linkProjectV2ToRepository(input: { projectId: $project, repositoryId: $repository }) {
         projectV2 { id }
       }
     }",
    &json!({ "project": project_id, "repository": repository }),
    dry_run,
  )?;
  if !dry_run {
    println!("linked {project_id}");
  }
  Ok(())
}

fn project_field_create(context: &Context, project_id: &str, name: &str, options: &str, dry_run: bool) -> Result<()> {
  let options: Vec<Value> = options
    .split(',')
    .map(str::trim)
    .filter(|option| !option.is_empty())
    .map(|option| json!({ "name": option }))
    .collect();
  if options.is_empty() {
    return Err(Error::Setup("project-field-create needs at least one option".into()));
  }
  let data = graphql(
    context,
    "mutation($project: ID!, $name: String!, $options: [ProjectV2SingleSelectOptionInput!]!) {
       createProjectV2Field(
         input: { projectId: $project, name: $name, dataType: SINGLE_SELECT, singleSelectOptions: $options }
       ) {
         projectV2Field { ... on ProjectV2SingleSelectField { id name } }
       }
     }",
    &json!({ "project": project_id, "name": name, "options": options }),
    dry_run,
  )?;
  if dry_run {
    return Ok(());
  }
  let field = data
    .pointer("/createProjectV2Field/projectV2Field")
    .ok_or_else(|| Error::Setup("createProjectV2Field returned no field".into()))?;
  println!(
    "{} {}",
    field.get("id").and_then(Value::as_str).unwrap_or("?"),
    field.get("name").and_then(Value::as_str).unwrap_or("?")
  );
  Ok(())
}

fn project_field_list(context: &Context, project_id: &str, dry_run: bool) -> Result<()> {
  for field in project_fields(context, project_id, dry_run)? {
    let name = field.get("name").and_then(Value::as_str).unwrap_or("?");
    let kind = field.get("dataType").and_then(Value::as_str).unwrap_or("?");
    let id = field.get("id").and_then(Value::as_str).unwrap_or("?");
    println!("{name} [{kind}] {id}");
    if let Some(options) = field.get("options").and_then(Value::as_array) {
      for option in options {
        println!(
          "  {} {}",
          option.get("name").and_then(Value::as_str).unwrap_or("?"),
          option.get("id").and_then(Value::as_str).unwrap_or("?")
        );
      }
    }
  }
  Ok(())
}

/// The board's field nodes (id, name, dataType, options).
fn project_fields(context: &Context, project_id: &str, dry_run: bool) -> Result<Vec<Value>> {
  if dry_run {
    graphql(
      context,
      "query($project: ID!) { node(id: $project) { ... on ProjectV2 {
        fields(first: 50) { nodes { ... on ProjectV2Field { id name dataType }
          ... on ProjectV2SingleSelectField { id name dataType options { id name } } } } } } }",
      &json!({ "project": project_id }),
      true,
    )?;
    return Ok(Vec::new());
  }
  let data = graphql(
    context,
    "query($project: ID!) { node(id: $project) { ... on ProjectV2 {
      fields(first: 50) { nodes { ... on ProjectV2Field { id name dataType }
        ... on ProjectV2SingleSelectField { id name dataType options { id name } } } } } } }",
    &json!({ "project": project_id }),
    false,
  )?;
  data
    .pointer("/node/fields/nodes")
    .and_then(Value::as_array)
    .cloned()
    .ok_or_else(|| Error::Setup("project has no fields".into()))
}

fn find_field<'a>(fields: &'a [Value], name: &str) -> Result<&'a Value> {
  fields
    .iter()
    .find(|field| field.get("name").and_then(Value::as_str) == Some(name))
    .ok_or_else(|| Error::Setup(format!("project has no field named `{name}`")))
}

/// Split one `Field=Value` assignment.
fn split_assignment(spec: &str) -> Result<(&str, &str)> {
  let (name, value) = spec
    .split_once('=')
    .ok_or_else(|| Error::Setup(format!("assignment `{spec}` is not Field=Value")))?;
  let (name, value) = (name.trim(), value.trim());
  if name.is_empty() || value.is_empty() {
    return Err(Error::Setup(format!("assignment `{spec}` has an empty side")));
  }
  Ok((name, value))
}

/// Set one field value against its field node (single-select by option name).
fn set_item_field(context: &Context, project_id: &str, item_id: &str, field: &Value, value: &str) -> Result<()> {
  let field_id = field
    .get("id")
    .and_then(Value::as_str)
    .ok_or_else(|| Error::Setup("field has no id".into()))?;
  let kind = field.get("dataType").and_then(Value::as_str).unwrap_or("");
  let encoded = match kind {
    "SINGLE_SELECT" => {
      let option = field
        .get("options")
        .and_then(Value::as_array)
        .and_then(|options| {
          options
            .iter()
            .find(|option| option.get("name").and_then(Value::as_str) == Some(value))
        })
        .and_then(|option| option.get("id").and_then(Value::as_str))
        .ok_or_else(|| Error::Setup(format!("field `{}` has no option named `{value}`", field_name(field))))?;
      json!({ "singleSelectOptionId": option })
    }
    "TEXT" => json!({ "text": value }),
    "NUMBER" => {
      let number: f64 = value
        .parse()
        .map_err(|error| Error::Setup(format!("`{value}` is not a number: {error}")))?;
      json!({ "number": number })
    }
    "DATE" => json!({ "date": value }),
    other => {
      return Err(Error::Setup(format!(
        "field `{}` is a {other} field; only single-select, text, number, and date are supported",
        field_name(field)
      )));
    }
  };
  graphql(
    context,
    "mutation($project: ID!, $item: ID!, $field: ID!, $value: ProjectV2FieldValue!) {
       updateProjectV2ItemFieldValue(input: { projectId: $project, itemId: $item, fieldId: $field, value: $value }) {
         projectV2Item { id }
       }
     }",
    &json!({ "project": project_id, "item": item_id, "field": field_id, "value": encoded }),
    false,
  )?;
  Ok(())
}

fn field_name(field: &Value) -> String {
  field.get("name").and_then(Value::as_str).unwrap_or("?").to_string()
}

fn project_item_add(context: &Context, project_id: &str, number: u64, sets: &[String], dry_run: bool) -> Result<()> {
  let Context { repo, .. } = context;
  let (owner, name) = repo
    .split_once('/')
    .ok_or_else(|| Error::Setup(format!("repository {repo} is not owner/name")))?;
  let data = graphql(
    context,
    "query($owner: String!, $name: String!, $number: Int!) {
       repository(owner: $owner, name: $name) {
         issue(number: $number) { id }
         pullRequest(number: $number) { id }
       }
     }",
    &json!({ "owner": owner, "name": name, "number": number }),
    dry_run,
  )?;
  if dry_run {
    return Ok(());
  }
  let node = data
    .pointer("/repository/issue/id")
    .or_else(|| data.pointer("/repository/pullRequest/id"));
  let content_id = node
    .and_then(Value::as_str)
    .ok_or_else(|| Error::Setup(format!("no issue or pull request #{number}")))?
    .to_string();
  let data = graphql(
    context,
    "mutation($project: ID!, $content: ID!) {
       addProjectV2ItemById(input: { projectId: $project, contentId: $content }) {
         projectV2Item { id }
       }
     }",
    &json!({ "project": project_id, "content": content_id }),
    false,
  )?;
  let item = data
    .pointer("/addProjectV2ItemById/projectV2Item/id")
    .and_then(Value::as_str)
    .ok_or_else(|| Error::Setup("addProjectV2ItemById returned no item".into()))?
    .to_string();
  if !sets.is_empty() {
    let fields = project_fields(context, project_id, false)?;
    for spec in sets {
      let (name, value) = split_assignment(spec)?;
      let field = find_field(&fields, name)?;
      set_item_field(context, project_id, &item, field, value)?;
    }
  }
  println!("{item}");
  Ok(())
}

fn project_item_set(
  context: &Context,
  project_id: &str,
  item_id: &str,
  field_name: &str,
  value: &str,
  dry_run: bool,
) -> Result<()> {
  let fields = project_fields(context, project_id, dry_run)?;
  if dry_run {
    return Ok(());
  }
  let field = find_field(&fields, field_name)?;
  set_item_field(context, project_id, item_id, field, value)?;
  println!("{item_id}");
  Ok(())
}

/// The API token: `GITHUB_TOKEN` first, then the PAT in `~/.git-credentials`.
fn token() -> Result<String> {
  if let Some(token) = env::var("GITHUB_TOKEN").ok().filter(|value| !value.is_empty()) {
    return Ok(token);
  }
  let home = env::var_os("HOME")
    .map(PathBuf::from)
    .ok_or_else(|| Error::Setup("HOME is not set; cannot read ~/.git-credentials".to_string()))?;
  let path = home.join(".git-credentials");
  let contents =
    fs::read_to_string(&path).map_err(|error| Error::Setup(format!("read {}: {error}", path.display())))?;
  find_pat(&contents)
    .map(str::to_string)
    .ok_or_else(|| Error::Setup(format!("no GitHub PAT in {}", path.display())))
}

/// Extract a token from credential-file contents. The result is never logged.
fn find_pat(contents: &str) -> Option<&str> {
  let pattern = Regex::new(r"github_pat_[A-Za-z0-9_]+|ghp_[A-Za-z0-9]+").expect("credential pattern compiles");
  pattern.find(contents).map(|found| found.as_str())
}

/// `owner/name` parsed from the checkout's `origin` remote.
fn repo() -> Result<String> {
  let output = ProcessCommand::new("git")
    .args(["remote", "get-url", "origin"])
    .output()
    .map_err(|error| Error::Setup(format!("run git remote get-url origin: {error}")))?;
  if !output.status.success() {
    return Err(Error::Setup(format!(
      "git remote get-url origin failed: {}",
      String::from_utf8_lossy(&output.stderr).trim()
    )));
  }
  let url = String::from_utf8_lossy(&output.stdout);
  parse_origin(url.trim()).ok_or_else(|| Error::Setup(format!("origin {url} is not a github.com remote")))
}

/// Parse `owner/name` from SSH, HTTPS, or `ssh://` forms of a github.com remote.
fn parse_origin(url: &str) -> Option<String> {
  let rest = url.split("github.com").nth(1)?;
  let rest = rest.trim_start_matches([':', '/']);
  let rest = rest.strip_suffix(".git").unwrap_or(rest);
  let mut parts = rest.split('/');
  let owner = parts.next()?;
  let name = parts.next()?;
  if owner.is_empty() || name.is_empty() || owner.contains(char::is_whitespace) {
    return None;
  }
  Some(format!("{owner}/{name}"))
}

/// The checked-out branch, used as the pull-request head when `--head` is absent.
fn current_branch() -> Result<String> {
  let output = ProcessCommand::new("git")
    .args(["branch", "--show-current"])
    .output()
    .map_err(|error| Error::Setup(format!("run git branch --show-current: {error}")))?;
  if !output.status.success() {
    return Err(Error::Setup("git branch --show-current failed".to_string()));
  }
  let branch = String::from_utf8_lossy(&output.stdout).trim().to_string();
  if branch.is_empty() {
    Err(Error::Setup("HEAD is detached; pass --head explicitly".to_string()))
  } else {
    Ok(branch)
  }
}

fn read_body(path: &Path) -> Result<String> {
  fs::read_to_string(path).map_err(|error| Error::Setup(format!("read body {}: {error}", path.display())))
}

fn issue_payload(title: &str, body: &str, labels: &[String]) -> Value {
  json!({ "title": title, "body": body, "labels": labels })
}

/// The merge request. Squash is this repository's only merge method.
fn merge_payload(title: &str, message: &str) -> Value {
  json!({
    "merge_method": "squash",
    "commit_title": title,
    "commit_message": message,
  })
}

fn show(method: &str, url: &str, payload: Option<&Value>) {
  println!("{method} {url}");
  if let Some(payload) = payload {
    println!(
      "{}",
      serde_json::to_string_pretty(payload).expect("json value serializes")
    );
  }
}

fn get_text(client: &reqwest::blocking::Client, token: &str, url: &str) -> Result<String> {
  let response = client
    .get(url)
    .bearer_auth(token)
    .header("Accept", "application/vnd.github+json")
    .header("X-GitHub-Api-Version", API_VERSION)
    .send()
    .map_err(Error::Http)?;
  Ok(expect_success(response)?.text()?)
}

fn post_json(client: &reqwest::blocking::Client, token: &str, url: &str, payload: &Value) -> Result<String> {
  let response = client
    .post(url)
    .bearer_auth(token)
    .header("Accept", "application/vnd.github+json")
    .header("X-GitHub-Api-Version", API_VERSION)
    .json(payload)
    .send()
    .map_err(Error::Http)?;
  Ok(expect_success(response)?.text()?)
}

fn put_json(client: &reqwest::blocking::Client, token: &str, url: &str, payload: &Value) -> Result<String> {
  let response = client
    .put(url)
    .bearer_auth(token)
    .header("Accept", "application/vnd.github+json")
    .header("X-GitHub-Api-Version", API_VERSION)
    .json(payload)
    .send()
    .map_err(Error::Http)?;
  Ok(expect_success(response)?.text()?)
}

fn patch_json(client: &reqwest::blocking::Client, token: &str, url: &str, payload: &Value) -> Result<String> {
  let response = client
    .patch(url)
    .bearer_auth(token)
    .header("Accept", "application/vnd.github+json")
    .header("X-GitHub-Api-Version", API_VERSION)
    .json(payload)
    .send()
    .map_err(Error::Http)?;
  Ok(expect_success(response)?.text()?)
}

fn expect_success(response: reqwest::blocking::Response) -> Result<reqwest::blocking::Response> {
  let status = response.status();
  if status.is_success() {
    return Ok(response);
  }
  let status = status.as_u16();
  let body = response.text().unwrap_or_default();
  let message = serde_json::from_str::<Value>(&body)
    .ok()
    .map_or_else(|| body.chars().take(300).collect(), |value| api_message(&value, &body));
  Err(Error::Api { status, message })
}

/// GitHub's `message`, plus any per-field `errors` entries when present.
fn api_message(value: &Value, fallback: &str) -> String {
  let message = value
    .get("message")
    .and_then(Value::as_str)
    .map_or_else(|| fallback.chars().take(300).collect(), str::to_string);
  let details = value
    .get("errors")
    .and_then(Value::as_array)
    .map_or_else(String::new, |entries| {
      entries
        .iter()
        .filter_map(|entry| entry.get("message").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("; ")
    });
  if details.is_empty() {
    message
  } else {
    format!("{message}: {details}")
  }
}

fn print_url(created: &str, kind: &str) -> Result<()> {
  let value: Value =
    serde_json::from_str(created).map_err(|error| Error::Setup(format!("decode created {kind}: {error}")))?;
  let url = value
    .get("html_url")
    .and_then(Value::as_str)
    .ok_or_else(|| Error::Setup(format!("created {kind} has no html_url")))?;
  println!("{url}");
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn parses_ssh_origin() {
    assert_eq!(
      parse_origin("git@github.com:craole-cc/example-repo.git").as_deref(),
      Some("craole-cc/example-repo")
    );
  }

  #[test]
  fn parses_https_origin() {
    assert_eq!(
      parse_origin("https://github.com/craole-cc/example-repo.git").as_deref(),
      Some("craole-cc/example-repo")
    );
  }

  #[test]
  fn parses_ssh_scheme_origin() {
    assert_eq!(
      parse_origin("ssh://git@github.com/craole-cc/example-repo").as_deref(),
      Some("craole-cc/example-repo")
    );
  }

  #[test]
  fn rejects_non_github_origin() {
    assert!(parse_origin("https://gitlab.com/craole/example-repo.git").is_none());
  }

  #[test]
  fn finds_fine_grained_pat() {
    let fixture = "https://alice:github_pat_FAKE123_TOKEN@github.com\nhttps://bob@github.com\n";
    assert_eq!(find_pat(fixture), Some("github_pat_FAKE123_TOKEN"));
  }

  #[test]
  fn finds_classic_pat() {
    assert_eq!(find_pat("https://alice:ghp_FAKE1234@github.com"), Some("ghp_FAKE1234"));
  }

  #[test]
  fn absent_pat_is_none() {
    assert_eq!(find_pat("https://github.com\n"), None);
  }

  #[test]
  fn issue_payload_carries_fields() {
    let payload = issue_payload("Title", "Body", &["bug".to_string()]);
    assert_eq!(payload["title"], "Title");
    assert_eq!(payload["body"], "Body");
    assert_eq!(payload["labels"][0], "bug");
  }

  #[test]
  fn merge_payload_is_squash() {
    let payload = merge_payload("Title", "Body");
    assert_eq!(payload["merge_method"], "squash");
    assert_eq!(payload["commit_title"], "Title");
    assert_eq!(payload["commit_message"], "Body");
  }

  #[test]
  fn splits_field_assignments() {
    assert_eq!(split_assignment("Status=Done").expect("parses"), ("Status", "Done"));
    assert_eq!(
      split_assignment("Phase = Phase 4: Baseline").expect("parses"),
      ("Phase", "Phase 4: Baseline")
    );
    assert!(split_assignment("Status").is_err());
    assert!(split_assignment("=Done").is_err());
    assert!(split_assignment("Status=").is_err());
  }

  #[test]
  fn api_message_prefers_field_errors() {
    let value = json!({
      "message": "Validation Failed",
      "errors": [{ "message": "label `missing` does not exist" }]
    });
    assert_eq!(
      api_message(&value, "fallback"),
      "Validation Failed: label `missing` does not exist"
    );
  }
}
