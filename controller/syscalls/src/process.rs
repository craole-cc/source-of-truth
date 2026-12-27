use crate::__internal::prelude::*;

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

/// The process-group id of the calling process (`getpgrp`).
pub fn getpgrp() -> i32 {
  // SAFETY: getpgrp takes no arguments and performs no memory access.
  unsafe { libc::getpgrp() }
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
