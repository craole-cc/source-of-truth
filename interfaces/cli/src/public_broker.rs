//! Own an explicitly configured public-only broker until interrupted.

use crate::__internal::prelude::*;

const CONFIG_LIMIT: u64 = 64 * 1024;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PublicBrokerInput {
  repository: PathBuf,
  commit: String,
  vault: String,
  source: PathBuf,
  mirror: PathBuf,
  manifest: PathBuf,
  broker_state: PathBuf,
  verifier_python: PathBuf,
  verifier_home: PathBuf,
  git: PathBuf,
  resource_root: PathBuf,
  runtime_python: PathBuf,
  unshare: PathBuf,
  bubblewrap: PathBuf,
  basic_memory: PathBuf,
  model_cache: PathBuf,
  mount: PathBuf,
  umount: PathBuf,
  closure: PathBuf,
  state: PathBuf,
  runtime_config: PathBuf,
}

impl PublicBrokerInput {
  fn load(path: &Path) -> Report<Self> {
    let mut bytes = Vec::new();
    let fd = open(
      path,
      OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
      Mode::empty(),
    )
    .into_diagnostic()
    .wrap_err("could not open public broker configuration")?;
    let file = File::from(fd);
    if !file.metadata().into_diagnostic()?.is_file() {
      return Err(miette!("public broker configuration must be a regular file"));
    }
    file
      .take(CONFIG_LIMIT + 1)
      .read_to_end(&mut bytes)
      .into_diagnostic()
      .wrap_err("could not read public broker configuration")?;
    if bytes.len() as u64 > CONFIG_LIMIT {
      return Err(miette!("public broker configuration exceeds its size limit"));
    }
    serde_json::from_slice(&bytes)
      .into_diagnostic()
      .wrap_err("invalid public broker configuration")
  }

  fn bind(self) -> Report<PublicMcpBrokerConfig> {
    let archive = PublicArchiveSpec::explicit(
      self.repository,
      self.commit,
      self.vault,
      self.source,
      self.mirror.clone(),
      self.manifest,
    )?;
    let verifier = PublicVerifierRuntime::explicit(
      self.verifier_python,
      self.resource_root.clone(),
      self.git,
      self.verifier_home,
      Duration::from_secs(30),
    )?;
    Ok(PublicMcpBrokerConfig {
      broker_state_dir: self.broker_state,
      archive,
      verifier,
      serving: PublicServingRuntimePaths {
        resource_root: self.resource_root,
        runtime_python: self.runtime_python,
        unshare: self.unshare,
        bubblewrap: self.bubblewrap,
        basic_memory: self.basic_memory,
        model_cache: self.model_cache,
        mount_executable: self.mount,
        umount_executable: self.umount,
        closure_manifest: self.closure,
        public_mirror: self.mirror,
        state_root: self.state,
        config_path: self.runtime_config,
      },
      deadline: Instant::now() + Duration::from_secs(600),
    })
  }
}

/// Serve one explicitly configured public broker until shutdown.
pub async fn serve(path: &Path) -> Report<()> {
  let config = PublicBrokerInput::load(path)?.bind()?;
  let mut interrupt = signal(SignalKind::interrupt()).into_diagnostic()?;
  let mut terminate = signal(SignalKind::terminate()).into_diagnostic()?;
  let mut broker = match PublicMcpBroker::start(config).await {
    Ok(broker) => broker,
    Err(mut error) => {
      let detail = error.message().to_owned();
      let cleanup = error.stop_before(Instant::now() + Duration::from_secs(30)).await;
      return Err(miette!("public broker startup failed: {detail}; cleanup: {cleanup:?}"));
    }
  };
  println!("Public broker client: {}", broker.client_path().display());
  let (signal_received, task_exit) = select! {
    received = interrupt.recv() => (received, None),
    received = terminate.recv() => (received, None),
    result = broker.wait_for_exit() => (None, Some(result)),
  };
  broker
    .shutdown(Instant::now() + Duration::from_secs(30))
    .await
    .map_err(|error| miette!("public broker shutdown failed: {error}"))?;
  if let Some(result) = task_exit {
    result.map_err(|error| miette!("public broker stopped unexpectedly: {error}"))?;
    return Err(miette!("public broker stopped unexpectedly"));
  }
  if signal_received.is_none() {
    return Err(miette!("public broker signal handler closed unexpectedly"));
  }
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn configuration_rejects_symlinks_nonfiles_and_oversized_input() {
    let root = std::env::temp_dir().join(format!("sot-cli-config-{}", std::process::id()));
    std::fs::create_dir(&root).expect("create synthetic configuration directory");
    let target = root.join("oversized.json");
    std::fs::write(
      &target,
      vec![b' '; usize::try_from(CONFIG_LIMIT + 1).expect("configuration limit fits usize")],
    )
    .expect("write oversized synthetic config");
    let link = root.join("link.json");
    std::os::unix::fs::symlink(&target, &link).expect("create synthetic config symlink");
    assert!(PublicBrokerInput::load(&link).is_err());
    assert!(PublicBrokerInput::load(&root).is_err());
    assert!(PublicBrokerInput::load(&target).is_err());
    std::fs::remove_dir_all(root).expect("remove synthetic configuration directory");
  }

  #[test]
  fn malformed_and_unexpected_configuration_is_rejected() {
    assert!(serde_json::from_slice::<PublicBrokerInput>(b"{}").is_err());
    let error =
      serde_json::from_slice::<PublicBrokerInput>(b"{\"unexpected\": true}").expect_err("unknown fields fail");
    assert!(error.to_string().contains("unknown field"));
  }
}
