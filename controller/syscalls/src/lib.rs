//! Audited syscall shims with safe public APIs.
//!
//! The public-session helper must verify namespace identity and ownership:
//! `NS_GET_NSTYPE` reports which namespace kind an nsfs descriptor refers to,
//! and `NS_GET_USERNS` returns a new descriptor for the user namespace that
//! owns a given namespace. Descriptor inheritance flags need `F_GETFD`/
//! `F_SETFD`. Neither ioctl has a safe wrapper in this workspace's dependency
//! set ([`rustix`] exposes only `unsafe fn ioctl` and takes `AsFd`, not the
//! raw descriptors the helper's fd table produces), and the rest of the
//! workspace forbids unsafe code outright. Unsafe is therefore confined to
//! this crate, kept to the calls below, and exposed only as safe functions.

mod fd;
mod namespace;
mod process;

/// Errors of the syscalls crate.
pub mod error;

/// Names used to implement the syscalls crate.
pub mod __internal {
  /// Shared imports for implementation modules.
  pub mod prelude {
    pub use std::{
      io,
      os::fd::{
        FromRawFd,
        OwnedFd,
        RawFd,
      },
    };
  }
}

/// Public, context-qualified aliases for the syscalls API.
pub mod prelude {
  pub use {
    crate::{
      error::{
        Error as SyscallsError,
        Report as SyscallsReport,
        Result as SyscallsResult,
      },
      fd::{
        close as syscalls_fd_close,
        get_inheritable as syscalls_fd_get_inheritable,
        get_status_flags as syscalls_fd_get_status_flags,
        memfd_create as syscalls_fd_memfd_create,
        memfd_seals as syscalls_fd_memfd_seals,
        seal_memfd as syscalls_fd_seal_memfd,
        set_inheritable as syscalls_fd_set_inheritable,
        set_nonblocking as syscalls_fd_set_nonblocking,
      },
      namespace::{
        CLONE_NEWNS as SYSCALLS_CLONE_NEWNS,
        CLONE_NEWUSER as SYSCALLS_CLONE_NEWUSER,
        namespace_owner_userns as syscalls_namespace_namespace_owner_userns,
        namespace_type as syscalls_namespace_namespace_type,
      },
      process::{
        Preexec as SyscallsPreexec,
        RECORDED_SIGNAL as SYSCALLS_RECORDED_SIGNAL,
        effective_gid as syscalls_process_effective_gid,
        effective_uid as syscalls_process_effective_uid,
        getpgrp as syscalls_process_getpgrp,
        getppid as syscalls_process_getppid,
        ignore_signal as syscalls_process_ignore_signal,
        install_signal_recorder as syscalls_process_install_signal_recorder,
        kill_process_group as syscalls_process_kill_process_group,
        raise_signal as syscalls_process_raise_signal,
        record_signal as syscalls_process_record_signal,
        reset_signal_default as syscalls_process_reset_signal_default,
        set_child_subreaper as syscalls_process_set_child_subreaper,
        set_pdeathsig as syscalls_process_set_pdeathsig,
        signal_process as syscalls_process_signal_process,
        signal_process_group as syscalls_process_signal_process_group,
        spawn_preexec as syscalls_process_spawn_preexec,
        waitid_any_child_wall as syscalls_process_waitid_any_child_wall,
        waitid_direct_child as syscalls_process_waitid_direct_child,
      },
    },
  };
}

pub use {
  error::{
    Error,
    Report,
    Result,
  },
  fd::{
    close,
    get_inheritable,
    get_status_flags,
    memfd_create,
    memfd_seals,
    seal_memfd,
    set_inheritable,
    set_nonblocking,
  },
  namespace::{
    CLONE_NEWNS,
    CLONE_NEWUSER,
    namespace_owner_userns,
    namespace_type,
  },
  process::{
    Preexec,
    RECORDED_SIGNAL,
    effective_gid,
    effective_uid,
    getpgrp,
    getppid,
    ignore_signal,
    install_signal_recorder,
    kill_process_group,
    raise_signal,
    record_signal,
    reset_signal_default,
    set_child_subreaper,
    set_pdeathsig,
    signal_process,
    signal_process_group,
    spawn_preexec,
    waitid_any_child_wall,
    waitid_direct_child,
  },
};

pub use prelude::*;

#[cfg(test)]
use std::os::fd::RawFd;

#[cfg(test)]
mod tests {
  use {
    super::*,
    std::{
      fs::File,
      io,
      os::{
        fd::AsRawFd,
        unix::fs::MetadataExt,
      },
    },
  };

  fn stat_identity(fd: RawFd) -> io::Result<(u64, u64)> {
    // std exposes no raw fstat over a RawFd; /proc/self/fd/N metadata
    // resolves to the same inode the descriptor refers to.
    let metadata = std::fs::metadata(format!("/proc/self/fd/{fd}"))?;
    Ok((metadata.dev(), metadata.ino()))
  }

  #[test]
  fn current_namespaces_report_their_types() {
    let mount = File::open("/proc/self/ns/mnt").expect("open mount namespace");
    assert_eq!(namespace_type(mount.as_raw_fd()).expect("mnt type"), CLONE_NEWNS);
    let user = File::open("/proc/self/ns/user").expect("open user namespace");
    assert_eq!(namespace_type(user.as_raw_fd()).expect("user type"), CLONE_NEWUSER);
  }

  #[test]
  fn regular_files_are_not_namespaces() {
    let null = File::open("/dev/null").expect("open /dev/null");
    assert!(namespace_type(null.as_raw_fd()).is_err());
  }

  #[test]
  fn current_mount_owner_is_the_current_user_namespace() {
    let mount = File::open("/proc/self/ns/mnt").expect("open mount namespace");
    let user = File::open("/proc/self/ns/user").expect("open user namespace");
    let owner = namespace_owner_userns(mount.as_raw_fd()).expect("owner user namespace");
    assert_eq!(namespace_type(owner.as_raw_fd()).expect("owner type"), CLONE_NEWUSER);
    assert_eq!(
      stat_identity(owner.as_raw_fd()).expect("owner stat"),
      stat_identity(user.as_raw_fd()).expect("user stat")
    );
  }

  #[test]
  fn inheritable_flags_round_trip() {
    let file = File::open("/dev/null").expect("open /dev/null");
    let fd = file.as_raw_fd();
    assert!(!get_inheritable(fd).expect("flags"), "std opens with CLOEXEC");
    set_inheritable(fd, true).expect("set inheritable");
    assert!(get_inheritable(fd).expect("flags"));
    set_inheritable(fd, false).expect("set cloexec");
    assert!(!get_inheritable(fd).expect("flags"));
  }
}
