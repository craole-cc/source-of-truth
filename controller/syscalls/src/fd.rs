use crate::__internal::prelude::*;

const F_GETFD: libc::c_int = 1;
const F_SETFD: libc::c_int = 2;
const FD_CLOEXEC: libc::c_int = 1;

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

/// Reads the descriptor status flags (`F_GETFL`).
pub fn get_status_flags(fd: RawFd) -> io::Result<i32> {
  // SAFETY: F_GETFL only reads descriptor flags of a caller-live descriptor.
  let result = unsafe { libc::fcntl(fd, libc::F_GETFL) };
  if result < 0 {
    return Err(io::Error::last_os_error());
  }
  Ok(result)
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

/// Reads the seal set of a sealed memfd (`F_GET_SEALS`).
pub fn memfd_seals(fd: RawFd) -> io::Result<i32> {
  // SAFETY: fcntl(F_GET_SEALS) reads only the descriptor's seal set.
  let seals = unsafe { libc::fcntl(fd, libc::F_GET_SEALS) };
  if seals < 0 {
    return Err(io::Error::last_os_error());
  }
  Ok(seals)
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
