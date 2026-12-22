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

/// Returns the parent process id.
pub fn getppid() -> i32 {
  // SAFETY: plain process-state query.
  unsafe { libc::getppid() }
}

/// Returns the effective user id.
pub fn effective_uid() -> u32 {
  // SAFETY: plain process-state query.
  unsafe { libc::geteuid() }
}

/// Returns the effective group id.
pub fn effective_gid() -> u32 {
  // SAFETY: plain process-state query.
  unsafe { libc::getegid() }
}

/// Arms `PR_SET_PDEATHSIG` for the calling process.
pub fn set_pdeathsig(signal: i32) -> io::Result<()> {
  // SAFETY: prctl only updates process state; no memory is shared.
  let result = unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, signal as libc::c_ulong, 0, 0, 0) };
  if result != 0 {
    return Err(io::Error::last_os_error());
  }
  Ok(())
}

/// Marks the calling process as a child subreaper.
pub fn set_child_subreaper() -> io::Result<()> {
  // SAFETY: prctl only updates process state; no memory is shared.
  let result = unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) };
  if result != 0 {
    return Err(io::Error::last_os_error());
  }
  Ok(())
}

/// Sends `signal` to a whole process group.
pub fn signal_process_group(pgid: i32, signal: i32) -> io::Result<()> {
  // SAFETY: killpg only delivers a signal through the kernel.
  let result = unsafe { libc::killpg(pgid, signal) };
  if result < 0 {
    return Err(io::Error::last_os_error());
  }
  Ok(())
}

/// Reads the descriptor status flags (`F_GETFL`).
pub fn get_status_flags(fd: RawFd) -> io::Result<i32> {
  // SAFETY: F_GETFL only reads descriptor flags of a caller-live descriptor.
  let result = unsafe { libc::fcntl(fd, libc::F_GETFL) };
  if result < 0 {
    return Err(io::Error::last_os_error());
  }
  Ok(result)
}

/// Observes a direct child's exit without reaping it (`waitid(WNOWAIT)`).
/// `Ok(true)` means a status was observed and the pid remains unreaped.
pub fn waitid_direct_child(pid: i32) -> io::Result<bool> {
  let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
  // SAFETY: waitid writes only into the local siginfo; no memory is shared.
  let result = unsafe {
    libc::waitid(
      libc::P_PID,
      pid as libc::id_t,
      &mut info,
      libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
    )
  };
  if result != 0 {
    return Err(io::Error::last_os_error());
  }
  let observed_pid = unsafe { info.si_pid() };
  Ok(observed_pid != 0)
}

/// Waits for any owned descendant including clone children (`__WALL`).
/// `Ok(true)` means the child set is exhausted; `Ok(false)` means some are
/// still running. `ECHILD` maps to `Ok(true)`.
pub fn waitid_any_child_wall() -> io::Result<bool> {
  let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
  // SAFETY: waitid writes only into the local siginfo; no memory is shared.
  let result = unsafe { libc::waitid(libc::P_ALL, 0, &mut info, libc::WEXITED | libc::WNOHANG | 0x40000000) };
  if result != 0 {
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(libc::ECHILD) {
      return Ok(true);
    }
    return Err(error);
  }
  Ok(false)
}

/// The most recently delivered watched signal (0 when none).
pub static RECORDED_SIGNAL: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

/// Signal-handler-safe recording hook.
pub fn record_signal(signal: i32) {
  RECORDED_SIGNAL.store(signal, std::sync::atomic::Ordering::Relaxed);
}

/// Installs [`record_signal`] as the handler for `signal`.
pub fn install_signal_recorder(signal: i32) -> io::Result<()> {
  let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
  action.sa_sigaction = record_signal as *const () as usize;
  // SAFETY: sigaction installs an async-signal-safe handler that only
  // stores to an atomic; no memory is shared with signal delivery.
  let result = unsafe {
    libc::sigemptyset(&mut action.sa_mask);
    libc::sigaction(signal, &action, std::ptr::null_mut())
  };
  if result != 0 {
    return Err(io::Error::last_os_error());
  }
  Ok(())
}

/// Restores the default disposition for `signal`.
pub fn reset_signal_default(signal: i32) -> io::Result<()> {
  let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
  action.sa_sigaction = libc::SIG_DFL;
  // SAFETY: sigaction updates the process signal disposition only.
  let result = unsafe {
    libc::sigemptyset(&mut action.sa_mask);
    libc::sigaction(signal, &action, std::ptr::null_mut())
  };
  if result != 0 {
    return Err(io::Error::last_os_error());
  }
  Ok(())
}

/// Sends `signal` to the process identified by `pid`; signal `0` probes
/// existence without delivering anything.
pub fn signal_process(pid: i32, signal: i32) -> io::Result<()> {
  // SAFETY: kill(2) with the provided identifiers performs no memory access.
  let result = unsafe { libc::kill(pid, signal) };
  if result != 0 {
    return Err(io::Error::last_os_error());
  }
  Ok(())
}

/// Creates an anonymous sealed-capable memory file (`memfd_create` with
/// `MFD_CLOEXEC | MFD_ALLOW_SEALING`).
pub fn memfd_create(name: &str) -> io::Result<OwnedFd> {
  use std::os::fd::FromRawFd;
  let c_name = std::ffi::CString::new(name).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
  // SAFETY: memfd_create returns a fresh descriptor owned by this process.
  let fd = unsafe { libc::memfd_create(c_name.as_ptr(), libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING) };
  if fd < 0 {
    return Err(io::Error::last_os_error());
  }
  Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

/// Applies the write/grow/shrink/seal seals to `fd` (`F_ADD_SEALS`).
pub fn seal_memfd(fd: RawFd) -> io::Result<()> {
  let seals = libc::F_SEAL_WRITE | libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_SEAL;
  // SAFETY: fcntl(F_ADD_SEALS) touches only the descriptor's seal set.
  let result = unsafe { libc::fcntl(fd, libc::F_ADD_SEALS, seals) };
  if result != 0 {
    return Err(io::Error::last_os_error());
  }
  Ok(())
}

/// The process-group id of the calling process (`getpgrp`).
pub fn getpgrp() -> i32 {
  // SAFETY: getpgrp takes no arguments and performs no memory access.
  unsafe { libc::getpgrp() }
}

/// Reads the seal set of a sealed memfd (`F_GET_SEALS`).
pub fn memfd_seals(fd: RawFd) -> io::Result<i32> {
  // SAFETY: fcntl(F_GET_SEALS) reads only the descriptor's seal set.
  let seals = unsafe { libc::fcntl(fd, libc::F_GET_SEALS) };
  if seals < 0 {
    return Err(io::Error::last_os_error());
  }
  Ok(seals)
}

/// Ignores `signal` (`SIG_IGN`) for the current process.
pub fn ignore_signal(signal: i32) -> io::Result<()> {
  let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
  action.sa_sigaction = libc::SIG_IGN;
  // SAFETY: sigaction updates the process signal disposition only.
  let result = unsafe {
    libc::sigemptyset(&mut action.sa_mask);
    libc::sigaction(signal, &action, std::ptr::null_mut())
  };
  if result != 0 {
    return Err(io::Error::last_os_error());
  }
  Ok(())
}

/// Child-process setup applied between fork and exec.
pub struct Preexec {
  /// Call `setsid()` so the child leads a fresh session and group.
  pub setsid: bool,
  /// Arm `PR_SET_PDEATHSIG` with this signal in the child.
  pub pdeathsig: Option<i32>,
  /// With `pdeathsig`: expected parent; a mismatch self-kills the child.
  pub expected_parent: Option<i32>,
  /// Set `SIGCHLD` to `SIG_IGN` in the child.
  pub ignore_sigchld: bool,
}

/// Spawns `command` with [`Preexec`] actions applied in the child.
pub fn spawn_preexec(command: &mut std::process::Command, preexec: &Preexec) -> io::Result<std::process::Child> {
  let setsid = preexec.setsid;
  let pdeathsig = preexec.pdeathsig;
  let expected_parent = preexec.expected_parent;
  let ignore_sigchld = preexec.ignore_sigchld;
  // SAFETY: the closure only calls async-signal-safe syscalls (setsid,
  // prctl, signal, getppid, raise) between fork and exec; no allocation,
  // locking, or non-async-signal-safe libc entry points are used.
  unsafe {
    use std::os::unix::process::CommandExt as _;
    command.pre_exec(move || {
      if setsid && libc::setsid() < 0 {
        return Err(io::Error::last_os_error());
      }
      if ignore_sigchld {
        libc::signal(libc::SIGCHLD, libc::SIG_IGN);
      }
      if let Some(signal) = pdeathsig {
        if libc::prctl(libc::PR_SET_PDEATHSIG, signal as libc::c_ulong, 0, 0, 0) != 0 {
          return Err(io::Error::last_os_error());
        }
        if let Some(expected) = expected_parent {
          if libc::getppid() != expected {
            libc::raise(signal);
          }
        }
      }
      Ok(())
    });
  }
  command.spawn()
}

/// Raises `signal` in the calling process.
pub fn raise_signal(signal: i32) {
  // SAFETY: raise only delivers a signal to the caller.
  unsafe { libc::raise(signal) };
}

/// Sets or clears `O_NONBLOCK` on a caller-owned descriptor.
pub fn set_nonblocking(fd: RawFd) -> io::Result<()> {
  let flags = get_status_flags(fd)?;
  // SAFETY: F_SETFL only updates status flags of a caller-live descriptor.
  let result = unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) };
  if result < 0 {
    return Err(io::Error::last_os_error());
  }
  Ok(())
}
