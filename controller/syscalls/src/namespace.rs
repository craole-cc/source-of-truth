use crate::__internal::prelude::*;

/// `_IO(0xB7, 0x3)`: returns the namespace type of an nsfs descriptor.
const NS_GET_NSTYPE: libc::c_ulong = 0xB703;
/// `_IO(0xB7, 0x1)`: returns a new descriptor for the owning user namespace.
const NS_GET_USERNS: libc::c_ulong = 0xB701;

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
