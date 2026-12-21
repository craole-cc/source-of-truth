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

use std::{
  io,
  os::fd::{
    FromRawFd,
    OwnedFd,
    RawFd,
  },
};

/// `_IO(0xB7, 0x3)`: returns the namespace type of an nsfs descriptor.
const NS_GET_NSTYPE: libc::c_ulong = 0xB703;
/// `_IO(0xB7, 0x1)`: returns a new descriptor for the owning user namespace.
const NS_GET_USERNS: libc::c_ulong = 0xB701;

const F_GETFD: libc::c_int = 1;
const F_SETFD: libc::c_int = 2;
const FD_CLOEXEC: libc::c_int = 1;

/// `CLONE_NEWNS`: the namespace type reported for mount namespaces.
pub const CLONE_NEWNS: i32 = 0x0002_0000;
/// `CLONE_NEWUSER`: the namespace type reported for user namespaces.
pub const CLONE_NEWUSER: i32 = 0x1000_0000;

/// Reports the namespace type (`CLONE_NEWNS`, `CLONE_NEWUSER`, …) an nsfs
/// descriptor refers to. `ENOTTY`/`EBADF` surface as ordinary I/O errors.
pub fn namespace_type(fd: RawFd) -> io::Result<i32> {
  // SAFETY: NS_GET_NSTYPE is a no-argument ioctl defined for any live file
  // descriptor. The kernel rejects non-nsfs descriptors with ENOTTY and
  // returns the namespace type as the call result; no memory is passed in
  // or out of the kernel beyond that integer.
  let result = unsafe { libc::ioctl(fd, NS_GET_NSTYPE) };
  if result < 0 {
    return Err(io::Error::last_os_error());
  }
  Ok(result)
}

/// Returns a new descriptor for the user namespace that owns the given
/// namespace descriptor.
pub fn namespace_owner_userns(fd: RawFd) -> io::Result<OwnedFd> {
  // SAFETY: NS_GET_USERNS is a no-argument ioctl that returns a freshly
  // opened file descriptor on success, or -1 with errno set. A successful
  // return value is a new open descriptor that we take exclusive ownership
  // of exactly once via OwnedFd::from_raw_fd.
  let result = unsafe { libc::ioctl(fd, NS_GET_USERNS) };
  if result < 0 {
    return Err(io::Error::last_os_error());
  }
  // SAFETY: the ioctl returned a fresh open descriptor (>= 0), which we now
  // own; from_raw_fd takes that ownership exactly once and closes it on drop.
  Ok(unsafe { OwnedFd::from_raw_fd(result) })
}

/// Reports whether a descriptor is closed on `exec`.
pub fn get_inheritable(fd: RawFd) -> io::Result<bool> {
  // SAFETY: F_GETFD on a caller-live descriptor only reads its flags.
  let result = unsafe { libc::fcntl(fd, F_GETFD) };
  if result < 0 {
    return Err(io::Error::last_os_error());
  }
  Ok(result & FD_CLOEXEC == 0)
}

/// Marks a descriptor inheritable or closed-on-`exec`.
pub fn set_inheritable(fd: RawFd, inheritable: bool) -> io::Result<()> {
  let flags = if inheritable { 0 } else { FD_CLOEXEC };
  // SAFETY: F_SETFD only updates the descriptor flags of a caller-live
  // descriptor; no memory is shared with the kernel.
  let result = unsafe { libc::fcntl(fd, F_SETFD, flags) };
  if result < 0 {
    return Err(io::Error::last_os_error());
  }
  Ok(())
}

/// Closes a raw descriptor the caller has transferred ownership of.
pub fn close(fd: RawFd) -> io::Result<()> {
  // SAFETY: the caller transferred ownership of this descriptor (for example
  // via `File::into_raw_fd`); closing it exactly once here is the contract.
  let result = unsafe { libc::close(fd) };
  if result < 0 {
    return Err(io::Error::last_os_error());
  }
  Ok(())
}

/// Sends SIGKILL to a whole process group the caller owns.
pub fn kill_process_group(pgid: i32) -> io::Result<()> {
  // SAFETY: killpg only delivers a signal through the kernel; no memory is
  // shared. Callers pass a group they created (the spawned child's id).
  let result = unsafe { libc::killpg(pgid, libc::SIGKILL) };
  if result < 0 {
    return Err(io::Error::last_os_error());
  }
  Ok(())
}

#[cfg(test)]
mod tests {
  use {
    super::*,
    std::{
      fs::File,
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
