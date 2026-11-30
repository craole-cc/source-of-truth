//! Opens the authenticated local app in the user's browser.

use crate::__internal::prelude::*;

pub struct Desktop {
  directory: PathBuf,
  page: PathBuf,
  opener: Option<Child>,
}

impl Desktop {
  pub(super) fn open(address: u16, url: &str) -> Result<Self> {
    let runtime = var_os("XDG_RUNTIME_DIR").map_or_else(temp_dir, PathBuf::from);
    let directory = runtime.join(format!("sot-browser-{}-{address}", id()));
    DirBuilder::new().mode(0o700).create(&directory)?;
    let page = directory.join("Source of Truth.html");
    let mut launch = Self {
      directory,
      page,
      opener: None,
    };
    let mut file = OpenOptions::new()
      .write(true)
      .create_new(true)
      .mode(0o600)
      .open(&launch.page)?;
    write!(
      file,
      "<!doctype html><meta charset=utf-8><meta name=referrer content=no-referrer>\
       <meta http-equiv=refresh content='0;url={url}'><title>Source of Truth</title>\
       <a href='{url}' rel=noreferrer>Open Source of Truth</a>"
    )?;
    drop(file);
    launch.opener = Some(
      TokioCommand::new("xdg-open")
        .arg(&launch.page)
        .stdin(Stdio::null())
        .spawn()
        .map_err(Error::BrowserOpener)?,
    );
    let page = launch.page.clone();
    let directory = launch.directory.clone();
    tokio::spawn(async move {
      sleep(Duration::from_secs(90)).await;
      let _ = remove_file(page);
      let _ = remove_dir(directory);
    });
    Ok(launch)
  }

  pub(super) async fn launch_failure(&mut self) -> Result<()> {
    if let Some(opener) = self.opener.as_mut() {
      let status = opener.wait().await?;
      if !status.success() {
        return Err(Error::BrowserLaunchFailed(status));
      }
    }
    pending().await
  }
}

impl Drop for Desktop {
  fn drop(&mut self) {
    let _ = remove_file(&self.page);
    let _ = remove_dir(&self.directory);
  }
}
