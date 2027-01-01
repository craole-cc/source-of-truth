//! `proposal` subcommands: submit §8 agent proposals and decide them
//! as the local owner. Submission authenticates as an agent;
//! approval is the owner's explicit merge.

use {
  super::arguments::ProposalAction,
  crate::__internal::prelude::*,
  api::{
    agents::AgentStore,
    proposals::{
      ProposalRecord,
      ProposalStatus,
    },
    tokens::format_timestamp,
  },
};

fn service(config: Option<&Path>) -> Report<ProposalService> {
  let root = engine_workspace_root()?;
  let vault_root = engine_selected_vault_path(&root, config)?;
  Ok(ProposalService::new(vault_root, config.map(Path::to_path_buf)))
}

fn authenticate(config: Option<&Path>, secret_file: Option<&String>) -> Report<api::agents::AgentIdentity> {
  let secret = match secret_file {
    Some(path) => {
      std::fs::read_to_string(path).map_err(|error| miette!("could not read secret file {path}: {error}"))?
    }
    None => std::env::var("VAULT_AGENT_SECRET").map_err(|_| miette!("pass --secret-file or set VAULT_AGENT_SECRET"))?,
  };
  let agents_path = configuration::agents_path(config).ok_or_else(|| miette!("set APP_CONFIG or APP_CONFIG_HOME"))?;
  AgentStore::at(agents_path)
    .authenticate(secret.trim())
    .ok_or_else(|| miette!("agent secret not recognized (unknown or revoked)"))
}

fn show(record: &ProposalRecord) {
  println!(
    "{:<16}  {:<16}  {:<6}  {:<44}  {:<9}  created {}",
    record.id,
    record.agent_name,
    record.operation.label(),
    record.target_path,
    record.status.label(),
    format_timestamp(record.created)
  );
}

/// Run a `proposal` subcommand.
///
/// # Errors
/// Returns an error when the vault or stores cannot be resolved,
/// authentication fails, the proposal is invalid or out of scope,
/// or a decision conflicts with the canonical vault.
#[allow(clippy::too_many_lines)]
pub(super) fn run(action: ProposalAction, config: Option<&Path>) -> Report<()> {
  let proposals = service(config)?;
  match action {
    ProposalAction::Submit {
      secret_file,
      file,
      target,
      idempotency_key,
      session,
      task,
    } => {
      let identity = authenticate(config, secret_file.as_ref())?;
      let content =
        std::fs::read_to_string(&file).map_err(|error| miette!("could not read proposal content {file}: {error}"))?;
      let record = proposals
        .submit(
          &identity,
          &SubmitProposal {
            content,
            target_path: target,
            idempotency_key,
            session_label: session,
            task_label: task,
          },
        )
        .map_err(|error| miette!("{error}"))?;
      info!(
        "proposal {} {} for {} (canonical vault unchanged until approval)",
        record.id,
        record.status.label(),
        record.target_path
      );
      // stdout carries the proposal id and nothing else.
      println!("proposal: {}", record.id);
    }
    ProposalAction::List => {
      let records = proposals.list().map_err(|error| miette!("{error}"))?;
      for record in &records {
        show(record);
      }
      if records.is_empty() {
        info!("no proposals");
      }
    }
    ProposalAction::Show { id } => {
      let record = proposals
        .get(&id)
        .map_err(|error| miette!("{error}"))?
        .ok_or_else(|| miette!("no proposal with id {id}"))?;
      show(&record);
      println!("  base commit {}", record.base_commit);
      if let Some(blob) = &record.prior_blob {
        println!("  prior blob {blob}");
      }
      if let Some(commit) = &record.decision_commit {
        println!("  landed as {commit}");
      }
      if record.status == ProposalStatus::Pending {
        let diff = proposals.diff(&id).map_err(|error| miette!("{error}"))?;
        if !diff.is_empty() {
          println!("{diff}");
        }
      }
    }
    ProposalAction::Approve { id } => {
      let record = proposals.approve(&id).map_err(|error| miette!("{error}"))?;
      info!(
        "approved proposal {} — landed as {}",
        record.id,
        record.decision_commit.as_deref().unwrap_or("-")
      );
    }
    ProposalAction::Reject { id } => {
      let record = proposals.reject(&id).map_err(|error| miette!("{error}"))?;
      info!("rejected proposal {} — canonical vault unchanged", record.id);
    }
  }
  Ok(())
}
