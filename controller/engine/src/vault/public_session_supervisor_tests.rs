//! Ported contract tests for the unrouted public-session supervisor.
//!
//! These are the in-process cases of `tests/test_public_session_supervisor.py`;
//! the process-level cases drive the real supervisor binary from the
//! `public_session_supervisor` integration test.

use {
  super::*,
  std::{
    cell::RefCell,
    os::{
      fd::AsRawFd,
      unix::fs::{
        MetadataExt as _,
        OpenOptionsExt as _,
      },
    },
    rc::Rc,
  },
};

fn error_text(error: &SupervisorError) -> String {
  error.to_string()
}

/// The real open behind the Python suite's `capture_open`.
fn real_open(path: &str, flags: i32) -> Result<File> {
  let mut options = std::fs::OpenOptions::new();
  if flags & O_WRONLY == 0 {
    options.read(true);
  } else {
    options.write(true);
  }
  options
    .custom_flags(flags & !(O_WRONLY | O_RDONLY))
    .open(path)
    .map_err(|error| SupervisorError::new(format!("{error}")))
}

/// True when `fd` no longer refers to `original`: closed, or the number was
/// reused by another thread for a different file.
fn descriptor_no_longer_holds(fd: RawFd, original: &Path) -> bool {
  match std::fs::metadata(format!("/proc/self/fd/{fd}")) {
    Err(_) => true,
    Ok(current) => {
      let held = std::fs::metadata(original).expect("original file");
      (current.dev(), current.ino()) != (held.dev(), held.ino())
    }
  }
}

#[test]
fn fixed_argv_parser_rejects_reordered_or_extra_arguments() {
  let reordered = [
    "--helper",
    "h",
    "--runtime-python",
    "p",
    "--config",
    "c",
    "--broker-pid",
    "9",
  ]
  .iter()
  .map(|item| (*item).to_string())
  .collect::<Vec<String>>();
  let error = arguments(&reordered).expect_err("reordered argv rejected");
  assert!(error_text(&error).contains("fixed broker"), "unexpected: {error}");
  let extra = [
    "--broker-pid",
    "9",
    "--unshare",
    "u",
    "--runtime-python",
    "p",
    "--helper",
    "h",
    "--config",
    "c",
    "extra",
  ]
  .iter()
  .map(|item| (*item).to_string())
  .collect::<Vec<String>>();
  let error = arguments(&extra).expect_err("extra argv rejected");
  assert!(error_text(&error).contains("fixed broker"), "unexpected: {error}");
}

#[test]
fn namespace_fd_is_closed_when_post_open_fstat_fails() {
  let opened: Rc<RefCell<Vec<RawFd>>> = Rc::new(RefCell::new(Vec::new()));
  let opened_record = opened.clone();
  hooks::set_open(Box::new(move |path, flags| {
    let file = real_open(path, flags)?;
    opened_record.borrow_mut().push(file.as_raw_fd());
    Ok(file)
  }));
  hooks::set_fstat(Box::new(|_| {
    Err(std::io::Error::other("injected namespace fstat failure"))
  }));
  let error = open_namespace("mnt").expect_err("fstat failure");
  assert!(
    error_text(&error).contains("capture current"),
    "unexpected: {}",
    error_text(&error)
  );
  assert_eq!(opened.borrow().len(), 1);
  let fd = opened.borrow()[0];
  assert!(
    descriptor_no_longer_holds(fd, Path::new("/proc/self/ns/mnt")),
    "namespace descriptor must be closed"
  );
}

#[test]
fn stdio_fd_is_closed_when_post_open_fstat_fails() {
  let (reader, writer) = std::io::pipe().expect("pipe");
  let writer_fd = writer.as_raw_fd();
  let opened: Rc<RefCell<Vec<RawFd>>> = Rc::new(RefCell::new(Vec::new()));
  let opened_record = opened.clone();
  let fstat_calls = Rc::new(RefCell::new(0usize));
  let fstat_calls_record = fstat_calls.clone();
  hooks::set_open(Box::new(move |path, flags| {
    let file = real_open(path, flags)?;
    opened_record.borrow_mut().push(file.as_raw_fd());
    Ok(file)
  }));
  hooks::set_fstat(Box::new(move |fd| {
    let mut calls = fstat_calls_record.borrow_mut();
    *calls += 1;
    if *calls == 1 {
      std::fs::metadata(format!("/proc/self/fd/{fd}")).map(|metadata| {
        use std::os::unix::fs::MetadataExt as _;
        (metadata.dev(), metadata.ino(), metadata.mode())
      })
    } else {
      Err(std::io::Error::other("injected reopened stdio fstat failure"))
    }
  }));
  let error = independent_nonblocking_stdio(writer_fd, O_WRONLY, "test").expect_err("reopened fstat failure");
  assert!(
    error_text(&error).contains("reopened stdio fstat failure"),
    "unexpected: {}",
    error_text(&error)
  );
  assert_eq!(opened.borrow().len(), 1);
  let fd = opened.borrow()[0];
  assert!(
    descriptor_no_longer_holds(fd, Path::new(&format!("/proc/self/fd/{writer_fd}"))),
    "reopened stdio descriptor must be closed"
  );
  drop(reader);
  drop(writer);
}

#[test]
fn stdio_fd_is_closed_when_original_flags_cannot_be_checked() {
  let (reader, writer) = std::io::pipe().expect("pipe");
  let writer_fd = writer.as_raw_fd();
  let opened: Rc<RefCell<Vec<RawFd>>> = Rc::new(RefCell::new(Vec::new()));
  let opened_record = opened.clone();
  hooks::set_open(Box::new(move |path, flags| {
    let file = real_open(path, flags)?;
    opened_record.borrow_mut().push(file.as_raw_fd());
    Ok(file)
  }));
  hooks::set_fcntl_getfl(Box::new(|_| {
    Err(std::io::Error::other("injected original flag inspection failure"))
  }));
  let error = independent_nonblocking_stdio(writer_fd, O_WRONLY, "test").expect_err("flag inspection failure");
  assert!(
    error_text(&error).contains("original flag inspection failure"),
    "unexpected: {}",
    error_text(&error)
  );
  assert_eq!(opened.borrow().len(), 1);
  let fd = opened.borrow()[0];
  assert!(
    descriptor_no_longer_holds(fd, Path::new(&format!("/proc/self/fd/{writer_fd}"))),
    "reopened stdio descriptor must be closed"
  );
  drop(reader);
  drop(writer);
}
