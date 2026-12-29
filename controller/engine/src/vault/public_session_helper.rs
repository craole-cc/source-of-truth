//! Unrouted draft of a descriptor-backed Basic Memory launcher (helper core).
//!
//! This is the trusted
//! broker captures its mount/user namespace descriptors and UID/GID, verifies
//! the outer mount namespace owner, then provides them through the fixed argv
//! protocol (`--config`, `--outer-mount-fd`, `--outer-user-fd`, `--operator-uid`,
//! `--operator-gid`). The generation-bound state receipt and expected digests
//! are caller-supplied consistency checks; they do not authenticate the caller
//! or the Git generation. A broker must keep the expected generation and state
//! digest in trusted state outside the mutable receipt.
//!
//! Error semantics mirror the Python draft one-to-one: [`Error::Message`] is
//! `LaunchError`, [`Error::Deadline`] is `TimeoutError`, and [`Error::Io`] is
//! `OSError` at the points where the Python code catches and re-raises.

use {
  crate::__internal::prelude::*,
  serde::de::{
    self,
    Deserialize,
    Deserializer,
    MapAccess,
    Visitor,
  },
  serde_json::Value,
  sha2::{
    Digest,
    Sha256,
  },
  std::{
    collections::{
      BTreeMap,
      BTreeSet,
    },
    ffi::OsString,
    fmt,
    fs::{
      File,
      OpenOptions,
    },
    io::Read,
    os::{
      fd::{
        AsFd,
        AsRawFd,
        OwnedFd,
        RawFd,
      },
      unix::{
        ffi::OsStrExt,
        fs::{
          MetadataExt,
          OpenOptionsExt,
        },
      },
    },
    path::{
      Path,
      PathBuf,
    },
    process::{
      Child,
      Command,
      Stdio,
    },
    time::{
      Duration,
      Instant,
    },
  },
};

pub(super) const OUTPUT_LIMIT: usize = 128 * 1024;
pub(super) const CONFIG_LIMIT: usize = 64 * 1024;
pub(super) const CLOSURE_MANIFEST_LIMIT: usize = 1024 * 1024;
pub(super) const CLOSURE_ENTRY_LIMIT: usize = 500_000;
pub(super) const MAX_CLOSURE_SECONDS: u64 = 30;
pub(super) const MOUNTINFO_LIMIT: usize = 8 * 1024 * 1024;
pub(super) const COMMAND_TIMEOUT: f64 = 30.0;
pub(super) const STATE_ENTRY_LIMIT: usize = 50_000;
pub(super) const STATE_BYTE_LIMIT: usize = 1024 * 1024 * 1024;
pub(super) const STATE_SECONDS: u64 = 30;
pub(super) const STATE_DEPTH_LIMIT: usize = 128;
pub(super) const CLONE_NEWNS: i32 = 0x0002_0000;
pub(super) const CLONE_NEWUSER: i32 = 0x1000_0000;
pub(super) const PROJECT: &str = "sot-public";

/// The default Nix store root. Tests substitute their own store.
pub(super) fn store() -> PathBuf {
  PathBuf::from("/nix/store")
}

/// An explicit launch input or supported process boundary is invalid
/// (`LaunchError`), the operation hit its deadline (`TimeoutError`), or a
/// raw operating-system error surfaced where Python would raise `OSError`.
#[derive(Debug)]
pub(super) enum Error {
  /// `LaunchError`.
  Message(String),
  /// `TimeoutError`.
  Deadline(String),
  /// `OSError` at a Python catch site.
  Io(std::io::Error),
}

impl fmt::Display for Error {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Message(message) | Self::Deadline(message) => formatter.write_str(message),
      Self::Io(error) => write!(formatter, "{error}"),
    }
  }
}

impl From<std::io::Error> for Error {
  fn from(error: std::io::Error) -> Self {
    Self::Io(error)
  }
}

impl Error {
  pub(super) fn message(text: impl Into<String>) -> Self {
    Self::Message(text.into())
  }

  pub(super) fn deadline(text: impl Into<String>) -> Self {
    Self::Deadline(text.into())
  }
}

pub(super) type Result<T> = std::result::Result<T, Error>;

/// One `/proc/self/mountinfo` record.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::struct_field_names)] // field names mirror the mountinfo record
pub(super) struct Mount {
  pub mount_id: u64,
  pub parent_id: u64,
  pub device: String,
  /// Filesystem-relative root; `None` for opaque `nsfs` roots.
  pub root: Option<Vec<String>>,
  pub point: Vec<String>,
  pub filesystem: String,
  pub optional_fields: Vec<String>,
}

/// A validated open descriptor over one broker-selected source.
#[derive(Debug)]
pub(super) struct Source {
  pub label: String,
  /// The descriptor number, as handed to Bubblewrap via `--bind-fd`.
  pub fd: RawFd,
  /// Keeps the descriptor alive for the source's lifetime. `None` for
  /// test fixtures that describe numbers only.
  pub keepalive: Option<File>,
  pub identity: (u64, u64, u32),
  pub mount_id: u64,
  pub device: String,
  pub path: Vec<String>,
  pub mount: Option<Mount>,
  pub kind: String,
}

/// One staging target inside the private scratch tree.
#[derive(Debug)]
pub(super) struct ScratchTarget {
  pub path: PathBuf,
  pub kind: String,
  pub mounted: bool,
}

/// The private staging tree overlaid on `/tmp`.
#[derive(Debug)]
pub(super) struct Scratch {
  pub root: PathBuf,
  pub targets: Vec<ScratchTarget>,
}

impl Scratch {
  /// Unmounts staging binds in reverse order, then removes the tree.
  ///
  /// After any unmount failure the sequence stops: the source is left
  /// mounted and the scratch path is retained rather than recursed into.
  pub(super) fn cleanup(&mut self, umount_executable: &Path) -> Result<()> {
    let mut failures: Vec<String> = Vec::new();
    for target in self.targets.iter_mut().rev() {
      if !target.mounted {
        continue;
      }
      let (status, _, stderr) = run_bounded(
        &[
          umount_executable.to_string_lossy().into_owned(),
          "--".to_string(),
          target.path.to_string_lossy().into_owned(),
        ],
        COMMAND_TIMEOUT,
        &[],
      )?;
      if status != 0 {
        failures.push(format!(
          "could not unmount {}: {}",
          target.path.display(),
          String::from_utf8_lossy(&stderr)
        ));
      } else {
        target.mounted = false;
      }
    }
    if !failures.is_empty() {
      return Err(Error::message(format!(
        "source mount cleanup failed; scratch path retained: {}",
        failures.join("; ")
      )));
    }
    let mountinfo = read_text_limited(Path::new("/proc/self/mountinfo"), MOUNTINFO_LIMIT, "mountinfo")?;
    let mounts = parse_mountinfo(&mountinfo)?;
    for target in &self.targets {
      let point = parts(&target.path.to_string_lossy())?;
      if mounts.values().any(|mount| is_at_or_below(&mount.point, &point)) {
        return Err(Error::message(format!(
          "scratch target still has a mount; retained {}",
          target.path.display()
        )));
      }
    }
    for target in self.targets.iter_mut().rev() {
      let removal = if target.kind == "directory" {
        std::fs::remove_dir(&target.path)
      } else {
        std::fs::remove_file(&target.path)
      };
      match removal {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
          return Err(Error::message(format!(
            "scratch target was not empty after unmount; retained {}: {error}",
            target.path.display()
          )));
        }
      }
    }
    match std::fs::remove_dir(&self.root) {
      Ok(()) => Ok(()),
      Err(error) => Err(Error::message(format!(
        "scratch directory was not empty after unmount; retained {}: {error}",
        self.root.display()
      ))),
    }
  }
}

/// The runtime configuration document: exactly the sixteen fixed string fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Config(pub(super) BTreeMap<String, String>);

impl std::ops::Index<&str> for Config {
  type Output = String;

  fn index(&self, key: &str) -> &Self::Output {
    &self.0[key]
  }
}

/// Reads a bounded UTF-8 text file.
pub(super) fn read_text_limited(path: &Path, maximum: usize, label: &str) -> Result<String> {
  read_text_limited_private(path, maximum, label, false)
}

/// Reads a bounded UTF-8 text file with the private-file policy applied.
pub(super) fn read_text_limited_private(path: &Path, maximum: usize, label: &str, private: bool) -> Result<String> {
  #[cfg(test)]
  if let Some(result) = hooks::read_text_override() {
    return result;
  }
  let content = read_bytes_limited(path, maximum, label, private, false)?;
  String::from_utf8(content).map_err(|_| Error::message(format!("{label} is not valid UTF-8")))
}

/// Reads a bounded byte file, optionally pinned as private or stable.
pub(super) fn read_bytes_limited(
  path: &Path,
  maximum: usize,
  label: &str,
  private: bool,
  stable: bool,
) -> Result<Vec<u8>> {
  let file = OpenOptions::new()
    .read(true)
    .custom_flags(libc_flags::O_NOFOLLOW | libc_flags::O_NONBLOCK)
    .open(path)
    .map_err(|error| Error::message(format!("could not open {label}: {error}")))?;
  let metadata = file.metadata().map_err(Error::Io)?;
  if !metadata.is_file() {
    return Err(Error::message(format!("{label} is not a regular file")));
  }
  if private && (metadata.uid() != current_euid() || metadata.mode() & 0o077 != 0) {
    return Err(Error::message(format!("{label} must be caller-owned and private")));
  }
  if stable && metadata.size() > maximum as u64 {
    return Err(Error::message(format!("{label} exceeds its {maximum}-byte limit")));
  }
  let mut content: Vec<u8> = Vec::new();
  while content.len() <= maximum {
    let want = (maximum + 1 - content.len()).min(64 * 1024);
    #[cfg(test)]
    let chunk = match hooks::read_fd_override(&file, want) {
      Some(result) => result.map_err(Error::Io)?,
      None => read_chunk(&file, want)?,
    };
    #[cfg(not(test))]
    let chunk = read_chunk(&file, want)?;
    if chunk.is_empty() {
      break;
    }
    content.extend_from_slice(&chunk);
  }
  if content.len() > maximum {
    return Err(Error::message(format!("{label} exceeds its {maximum}-byte limit")));
  }
  if stable {
    let after = file.metadata().map_err(Error::Io)?;
    if content.len() as u64 != metadata.size()
      || after.size() != metadata.size()
      || after.mtime() != metadata.mtime()
      || after.mtime_nsec() != metadata.mtime_nsec()
      || after.ctime() != metadata.ctime()
      || after.ctime_nsec() != metadata.ctime_nsec()
    {
      return Err(Error::message(format!("{label} changed while being read")));
    }
  }
  Ok(content)
}

fn read_chunk(file: &File, want: usize) -> Result<Vec<u8>> {
  let mut buffer = vec![0u8; want];
  let mut offset = 0;
  while offset < buffer.len() {
    match (&*file).read(&mut buffer[offset..]) {
      Ok(0) => break,
      Ok(count) => offset += count,
      Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
      Err(error) => return Err(Error::Io(error)),
    }
  }
  buffer.truncate(offset);
  Ok(buffer)
}

fn current_euid() -> u32 {
  std::fs::metadata("/proc/self").map_or(u32::MAX, |metadata| metadata.uid())
}

mod libc_flags {
  // Open(2) flags must be taken from the target's ABI, never copied: Linux
  // architectures disagree (O_NOFOLLOW/O_DIRECTORY are 0o400_000/0o200_000 on
  // x86_64 but 0o100_000/0o40_000 on aarch64), and copied constants make every
  // open fail with EINVAL on the mismatched target. O_PATH anchors the mount
  // walk without granting filesystem access through the descriptor.
  pub(super) const O_RDONLY: i32 = 0;
  #[allow(clippy::cast_possible_wrap)] // flag bits fit in i32
  pub(super) const O_NOFOLLOW: i32 = rustix::fs::OFlags::NOFOLLOW.bits() as i32;
  #[allow(clippy::cast_possible_wrap)] // flag bits fit in i32
  pub(super) const O_NONBLOCK: i32 = rustix::fs::OFlags::NONBLOCK.bits() as i32;
  #[allow(clippy::cast_possible_wrap)] // flag bits fit in i32
  pub(super) const O_PATH: i32 = rustix::fs::OFlags::PATH.bits() as i32;
  #[allow(clippy::cast_possible_wrap)] // flag bits fit in i32
  pub(super) const O_DIRECTORY: i32 = rustix::fs::OFlags::DIRECTORY.bits() as i32;
  #[allow(clippy::cast_possible_wrap)] // flag bits fit in i32
  pub(super) const O_CLOEXEC: i32 = rustix::fs::OFlags::CLOEXEC.bits() as i32;
}

/// Decodes one mountinfo path field, honouring the four supported escapes.
pub(super) fn decode_mount_field(value: &str) -> Result<String> {
  let encoded = value.as_bytes();
  let mut output: Vec<u8> = Vec::with_capacity(encoded.len());
  let mut index = 0;
  while index < encoded.len() {
    if encoded[index] == b'\\' {
      if index + 3 >= encoded.len() {
        return Err(Error::message("mountinfo contains a truncated escape"));
      }
      let octal = &encoded[index + 1..index + 4];
      let replacement: &[u8] = match octal {
        b"040" => b" ",
        b"011" => b"\t",
        b"012" => b"\n",
        b"134" => b"\\",
        _ => return Err(Error::message("mountinfo contains an invalid escape")),
      };
      output.extend_from_slice(replacement);
      index += 4;
    } else {
      output.push(encoded[index]);
      index += 1;
    }
  }
  String::from_utf8(output).map_err(|_| Error::message("mountinfo path is not valid UTF-8"))
}

/// Normalizes an absolute path into its non-root components.
pub(super) fn parts(path: &str) -> Result<Vec<String>> {
  let normalized = || Error::message(format!("path is not a normalized absolute path: {path:?}"));
  if !path.starts_with('/') {
    return Err(normalized());
  }
  let mut components: Vec<String> = Vec::new();
  for component in path.split('/') {
    if component.is_empty() || component == "." {
      continue;
    }
    if component == ".." {
      return Err(normalized());
    }
    components.push(component.to_string());
  }
  Ok(components)
}

/// True when `path` is `root` or lies below it.
pub(super) fn is_at_or_below(path: &[String], root: &[String]) -> bool {
  path.len() >= root.len() && path[..root.len()] == *root
}

/// Parses and validates the structure of a full mount table.
///
/// Stacked mountpoints (two mounts claiming one point) are structurally
/// tolerated here and rejected per guarded path chain by
/// [`assert_chain_unstacked`] and [`validate_original_sources`]; see the
/// divergence note on [`assert_chain_unstacked`].
#[allow(clippy::too_many_lines)] // mount-table parser; checks mirror the shell original
pub(super) fn parse_mountinfo(contents: &str) -> Result<BTreeMap<u64, Mount>> {
  let mut mounts: BTreeMap<u64, Mount> = BTreeMap::new();
  for (index, line) in contents.lines().enumerate() {
    let line_number = index + 1;
    if line.is_empty() {
      return Err(Error::message(format!(
        "mountinfo has a blank record at line {line_number}"
      )));
    }
    let mut halves = line.split(" - ");
    let before_raw = halves.next().unwrap_or_default();
    let after_raw = halves.next();
    let extra = halves.next();
    if after_raw.is_none() || extra.is_some() {
      return Err(Error::message(format!("mountinfo record {line_number} is malformed")));
    }
    let before: Vec<&str> = before_raw.split_whitespace().collect();
    let after: Vec<&str> = after_raw.unwrap_or_default().split_whitespace().collect();
    if before.len() < 6 || after.len() < 3 {
      return Err(Error::message(format!("mountinfo record {line_number} is incomplete")));
    }
    let mount_id: u64 = before[0]
      .parse()
      .map_err(|_| Error::message("mountinfo contains an invalid ID or device"))?;
    let parent_id: u64 = before[1]
      .parse()
      .map_err(|_| Error::message("mountinfo contains an invalid ID or device"))?;
    let device_parts: Vec<&str> = before[2].splitn(2, ':').collect();
    if device_parts.len() != 2 {
      return Err(Error::message("mountinfo contains an invalid ID or device"));
    }
    let (major, minor) = (device_parts[0], device_parts[1]);
    if mount_id == 0
      || parent_id == 0
      || major.is_empty()
      || minor.is_empty()
      || !major.bytes().all(|byte| byte.is_ascii_digit())
      || !minor.bytes().all(|byte| byte.is_ascii_digit())
    {
      return Err(Error::message("mountinfo contains an invalid ID or device"));
    }
    if mounts.contains_key(&mount_id) {
      return Err(Error::message("mountinfo contains a duplicate mount ID"));
    }
    let raw_root = decode_mount_field(before[3])?;
    let filesystem = after[0].to_string();
    let root = if raw_root.starts_with('/') {
      Some(parts(&raw_root)?)
    } else if filesystem == "nsfs" {
      None
    } else {
      return Err(Error::message(format!(
        "mountinfo root is not absolute at line {line_number}"
      )));
    };
    let point = parts(&decode_mount_field(before[4])?)?;
    mounts.insert(
      mount_id,
      Mount {
        mount_id,
        parent_id,
        device: format!("{major}:{minor}"),
        root,
        point,
        filesystem,
        optional_fields: before[6..].iter().map(|field| (*field).to_string()).collect(),
      },
    );
  }
  if mounts.is_empty() {
    return Err(Error::message("mountinfo is empty"));
  }
  let roots: Vec<&Mount> = mounts.values().filter(|mount| mount.point.is_empty()).collect();
  if roots.len() != 1 {
    return Err(Error::message("mountinfo must contain exactly one namespace root"));
  }
  let namespace_root = roots[0];
  if mounts.contains_key(&namespace_root.parent_id) {
    return Err(Error::message("namespace root has a parent inside its mount table"));
  }
  for mount in mounts.values() {
    if mount.mount_id == namespace_root.mount_id {
      continue;
    }
    let parent = mounts
      .get(&mount.parent_id)
      .ok_or_else(|| Error::message(format!("mount {} has a missing parent", mount.mount_id)))?;
    if parent.mount_id == mount.mount_id {
      return Err(Error::message("mount parent cycle is unsupported"));
    }
    if !is_at_or_below(&mount.point, &parent.point) {
      return Err(Error::message(format!(
        "mount {} escapes its parent mountpoint",
        mount.mount_id
      )));
    }
    let mut seen: BTreeSet<u64> = BTreeSet::new();
    seen.insert(mount.mount_id);
    let mut current = parent.clone();
    while current.mount_id != namespace_root.mount_id {
      if !seen.insert(current.mount_id) {
        return Err(Error::message("mount parent graph contains a cycle"));
      }
      current = mounts
        .get(&current.parent_id)
        .cloned()
        .ok_or_else(|| Error::message("mount parent graph does not reach namespace root"))?;
    }
  }
  Ok(mounts)
}

/// Fails closed when a stacked mountpoint lies on the resolved ancestry chain
/// of `path`: every mount whose point is at or below `path` covers the path,
/// and a mountpoint claimed by more than one mount on that chain makes path
/// resolution ambiguous. Stacked mountpoints elsewhere in the table — for
/// example systemd's `binfmt_misc` automount stack under /proc, present from
/// boot on stock systemd hosts — cannot influence `path` and are
/// deliberately tolerated.
///
/// This is a documented, user-approved divergence from the retired Python
/// helper (2026-12-23): its whole-table rejection of stacked mountpoints
/// prevented the public session pipeline from running on any stock systemd
/// host while guarding nothing on the operated paths themselves.
pub(super) fn assert_chain_unstacked(mounts: &BTreeMap<u64, Mount>, path: &[String], label: &str) -> Result<()> {
  for mount in mounts.values() {
    if !is_at_or_below(path, &mount.point) {
      continue;
    }
    let claims = mounts
      .values()
      .filter(|candidate| candidate.point == mount.point)
      .count();
    if claims > 1 {
      return Err(Error::message(format!(
        "{label} path chain crosses a stacked mountpoint at /{}",
        mount.point.join("/")
      )));
    }
  }
  Ok(())
}

/// The private scratch root lives inside the tmpfs `prepare_tmpfs_scratch`
/// just verified: its ancestry chain must be unstacked except at `/tmp`,
/// where this helper's own overmount may legally stack over a host
/// mountpoint (the approved 2026-12-24 divergence), provided the topmost
/// `/tmp` mount is a tmpfs.
pub(super) fn assert_scratch_chain(mounts: &BTreeMap<u64, Mount>, path: &[String]) -> Result<()> {
  for mount in mounts.values() {
    if mount.point == ["tmp"] || !is_at_or_below(path, &mount.point) {
      continue;
    }
    let claims = mounts
      .values()
      .filter(|candidate| candidate.point == mount.point)
      .count();
    if claims > 1 {
      return Err(Error::message(format!(
        "private scratch root path chain crosses a stacked mountpoint at /{}",
        mount.point.join("/")
      )));
    }
  }
  let mut tmp_claims: Vec<&Mount> = mounts.values().filter(|mount| mount.point == ["tmp"]).collect();
  tmp_claims.sort_by_key(|mount| mount.mount_id);
  if tmp_claims.last().map(|mount| mount.filesystem.as_str()) != Some("tmpfs") {
    return Err(Error::message(
      "private scratch root chain does not sit on the private tmpfs at /tmp",
    ));
  }
  Ok(())
}

/// Fails closed while any mount still carries shared propagation.
pub(super) fn assert_private_propagation(contents: &str) -> Result<()> {
  #[cfg(test)]
  if let Some(result) = hooks::assert_private_propagation_override(contents) {
    return result;
  }
  let mounts = parse_mountinfo(contents)?;
  let shared: Vec<u64> = mounts
    .values()
    .filter(|mount| {
      mount.optional_fields.iter().any(|field| {
        field.starts_with("shared:") || field.starts_with("master:") || field.starts_with("propagate_from:")
      })
    })
    .map(|mount| mount.mount_id)
    .collect();
  if shared.is_empty() {
    return Ok(());
  }
  let listed: Vec<String> = shared.iter().take(8).map(u64::to_string).collect();
  Err(Error::message(format!(
    "mount namespace still has shared propagation relationships: {}",
    listed.join(", ")
  )))
}

/// Validates the original (pre-bind) topology of each source descriptor.
pub(super) fn validate_original_sources(sources: &BTreeMap<String, Source>, mountinfo: &str) -> Result<()> {
  let mounts = parse_mountinfo(mountinfo)?;
  for source in sources.values() {
    let mount = mounts
      .get(&source.mount_id)
      .filter(|mount| mount.device == source.device);
    let Some(mount) = mount else {
      return Err(Error::message(format!(
        "{} original mount record disagrees with its descriptor",
        source.label
      )));
    };
    if mount.filesystem != "ext4" && mount.filesystem != "xfs" {
      return Err(Error::message(format!(
        "{} original filesystem is unsupported: {}",
        source.label, mount.filesystem
      )));
    }
    if mount.root.is_none() {
      return Err(Error::message(format!(
        "{} has an opaque original mount root",
        source.label
      )));
    }
    if !is_at_or_below(&source.path, &mount.point) {
      return Err(Error::message(format!(
        "{} original path escapes its mountpoint",
        source.label
      )));
    }
    if mounts
      .values()
      .any(|candidate| candidate.mount_id != mount.mount_id && candidate.point == mount.point)
    {
      return Err(Error::message(format!(
        "{} original path has a stacked mount",
        source.label
      )));
    }
    assert_chain_unstacked(&mounts, &source.path, &source.label)?;
    if source.kind == "directory" {
      for candidate in mounts.values() {
        if candidate.mount_id != mount.mount_id && is_at_or_below(&candidate.point, &source.path) {
          return Err(Error::message(format!(
            "{} contains original nested or shadowing mount {} at {:?}",
            source.label, candidate.mount_id, candidate.point
          )));
        }
      }
    }
  }
  Ok(())
}

/// Reads one descriptor's `mnt_id` from `/proc/self/fdinfo`.
pub(super) fn descriptor_mount_id(fd: RawFd) -> Result<u64> {
  #[cfg(test)]
  if let Some(result) = hooks::descriptor_mount_id_override(fd) {
    return result;
  }
  descriptor_mount_id_real(fd)
}

pub(super) fn descriptor_mount_id_real(fd: RawFd) -> Result<u64> {
  let raw = std::fs::read(format!("/proc/self/fdinfo/{fd}")).map_err(Error::Io)?;
  let text = String::from_utf8_lossy(&raw);
  let records: Vec<&str> = text
    .lines()
    .filter_map(|line| {
      let (key, value) = line.split_once(':')?;
      (key == "mnt_id").then(|| value.trim())
    })
    .collect();
  if records.len() != 1 {
    return Err(Error::message(format!(
      "descriptor {fd} has an absent or ambiguous mount ID"
    )));
  }
  match records[0].parse::<u64>() {
    Ok(value) if value > 0 => Ok(value),
    _ => Err(Error::message(format!(
      "descriptor {fd} has an absent or ambiguous mount ID"
    ))),
  }
}

/// Opens and pins one broker-selected source descriptor.
pub(super) fn open_source(label: &str, path: &Path, kind: &str) -> Result<Source> {
  if !path.is_absolute() {
    return Err(Error::message(format!("{label} path must be absolute")));
  }
  let resolved =
    std::fs::canonicalize(path).map_err(|error| Error::message(format!("{label} path does not resolve: {error}")))?;
  if resolved != path {
    return Err(Error::message(format!(
      "{label} path contains a symlink or noncanonical component"
    )));
  }
  let file = OpenOptions::new()
    .read(true)
    .custom_flags(libc_flags::O_PATH | libc_flags::O_NOFOLLOW)
    .open(path)
    .map_err(Error::Io)?;
  let fd = file.as_raw_fd();
  let metadata = file.metadata().map_err(Error::Io)?;
  if kind == "directory" && !metadata.is_dir() {
    return Err(Error::message(format!("{label} is not a directory")));
  }
  if kind == "file" && !metadata.is_file() {
    return Err(Error::message(format!("{label} is not a regular file")));
  }
  let proc_path = std::fs::read_link(format!("/proc/self/fd/{fd}")).map_err(Error::Io)?;
  let proc_text = proc_path.to_string_lossy().into_owned();
  if proc_text.ends_with(" (deleted)") || proc_path != path {
    return Err(Error::message(format!(
      "{label} descriptor does not name its configured path"
    )));
  }
  let device = format!("{}:{}", dev_major(metadata.dev()), dev_minor(metadata.dev()));
  let mount_id = descriptor_mount_id(fd)?;
  Ok(Source {
    label: label.to_string(),
    fd,
    keepalive: Some(file),
    identity: (metadata.dev(), metadata.ino(), metadata.mode() & 0o17_0000),
    mount_id,
    device,
    path: parts(&proc_text)?,
    mount: None,
    kind: kind.to_string(),
  })
}

pub(super) const fn dev_major(dev: u64) -> u64 {
  (dev >> 8) & 0xfff
}

pub(super) const fn dev_minor(dev: u64) -> u64 {
  (dev & 0xff) | ((dev >> 12) & 0xfff00)
}

/// Reports the namespace identity of a live namespace descriptor.
pub(super) fn namespace_identity(fd: RawFd, expected_type: i32, label: &str) -> Result<(u64, u64)> {
  if fd <= 2 {
    return Err(Error::message(format!(
      "{label} namespace FD must not alias standard I/O"
    )));
  }
  let namespace_type = syscalls::namespace_type(fd)
    .map_err(|_| Error::message(format!("{label} descriptor is not an nsfs namespace FD")))?;
  if namespace_type != expected_type {
    return Err(Error::message(format!(
      "{label} descriptor has the wrong namespace type"
    )));
  }
  let metadata = std::fs::metadata(format!("/proc/self/fd/{fd}")).map_err(Error::Io)?;
  Ok((metadata.dev(), metadata.ino()))
}

/// Reports the identity of the user namespace that owns `fd`'s namespace.
pub(super) fn namespace_owner_identity(fd: RawFd, label: &str) -> Result<(u64, u64)> {
  #[cfg(test)]
  hooks::record_owner_call();
  let owner = syscalls::namespace_owner_userns(fd).map_err(Error::Io)?;
  let owner_type = syscalls::namespace_type(owner.as_raw_fd()).map_err(Error::Io)?;
  if owner_type != CLONE_NEWUSER {
    return Err(Error::message(format!("{label} namespace owner has the wrong type")));
  }
  let metadata = std::fs::metadata(format!("/proc/self/fd/{}", owner.as_raw_fd())).map_err(Error::Io)?;
  Ok((metadata.dev(), metadata.ino()))
}

/// True when `/proc/self/{name}` maps `0 <operator_id> 1`.
pub(super) fn uid_gid_map_matches(name: &str, operator_id: u32) -> Result<bool> {
  let contents = read_text_limited(Path::new(&format!("/proc/self/{name}")), 4096, name)?;
  let fields: Vec<&str> = contents.split_whitespace().collect();
  Ok(fields.len() == 3 && fields[0] == "0" && fields[1] == operator_id.to_string() && fields[2] == "1")
}

/// Validates the delegated namespace pair and operator mapping.
#[allow(clippy::too_many_arguments)] // namespace assertion takes both descriptors and ids
pub(super) fn assert_namespace(
  outer_mount_fd: RawFd,
  outer_user_fd: RawFd,
  operator_user: u32,
  operator_group: u32,
) -> Result<()> {
  #[cfg(test)]
  if let Some(result) = hooks::assert_namespace_override(outer_mount_fd, outer_user_fd, operator_user, operator_group) {
    return result;
  }
  let outer_mount = namespace_identity(outer_mount_fd, CLONE_NEWNS, "outer mount")?;
  let outer_user = namespace_identity(outer_user_fd, CLONE_NEWUSER, "outer user")?;

  let current_mount_file = File::open("/proc/self/ns/mnt").map_err(Error::Io)?;
  let current_user_file = File::open("/proc/self/ns/user").map_err(Error::Io)?;
  let current_mount_fd = current_mount_file.as_raw_fd();
  let current_user_fd = current_user_file.as_raw_fd();
  let current_mount = namespace_identity(current_mount_fd, CLONE_NEWNS, "current mount")?;
  let current_user = namespace_identity(current_user_fd, CLONE_NEWUSER, "current user")?;
  if outer_mount == current_mount {
    return Err(Error::message("helper is not running in a distinct mount namespace"));
  }
  if outer_user == current_user {
    return Err(Error::message("helper is not running in a distinct user namespace"));
  }
  if namespace_owner_identity(current_mount_fd, "current mount")? != current_user {
    return Err(Error::message("current mount namespace has an unexpected owner"));
  }
  if current_euid() != 0 {
    return Err(Error::message("helper is not root inside its delegated user namespace"));
  }
  if !uid_gid_map_matches("uid_map", operator_user)? {
    return Err(Error::message("helper UID map does not match the broker handoff"));
  }
  if !uid_gid_map_matches("gid_map", operator_group)? {
    return Err(Error::message("helper GID map does not match the broker handoff"));
  }
  Ok(())
}

/// Derives the public generation from the verified manifest digest.
pub(super) fn generation_from_manifest(manifest_digest: &str) -> Result<String> {
  if validate_sha256(manifest_digest).is_err() {
    return Err(Error::message(
      "public manifest digest is not a lowercase SHA-256 value",
    ));
  }
  let mut hasher = Sha256::new();
  hasher.update(b"sot-public-generation-v1\0");
  hasher.update(hex_bytes(manifest_digest));
  Ok(hex_digest(&hasher.finalize()))
}

pub(super) fn validate_sha256(value: &str) -> std::result::Result<(), ()> {
  if value.len() == 64
    && value
      .bytes()
      .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
  {
    Ok(())
  } else {
    Err(())
  }
}

pub(super) fn hex_bytes(value: &str) -> Vec<u8> {
  (0..32)
    .map(|index| u8::from_str_radix(&value[index * 2..index * 2 + 2], 16).unwrap_or(0))
    .collect()
}

pub(super) fn hex_digest(bytes: &[u8]) -> String {
  use std::fmt::Write as _;
  let mut out = String::with_capacity(bytes.len() * 2);
  for byte in bytes {
    let _ = write!(out, "{byte:02x}");
  }
  out
}

/// Parses a JSON object rejecting duplicate fields and non-standard constants.
pub(super) fn parse_unique_object(raw: &str) -> std::result::Result<BTreeMap<String, Value>, String> {
  let mut deserializer = serde_json::Deserializer::from_str(raw);
  UniqueObject::deserialize(&mut deserializer)
    .map(|UniqueObject(map)| map)
    .map_err(|error| error.to_string())
}

struct UniqueObject(BTreeMap<String, Value>);

impl<'de> Deserialize<'de> for UniqueObject {
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
    struct UniqueVisitor;

    impl<'de> Visitor<'de> for UniqueVisitor {
      type Value = BTreeMap<String, Value>;

      fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON object with unique fields")
      }

      fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<Self::Value, A::Error> {
        let mut out: BTreeMap<String, Value> = BTreeMap::new();
        while let Some(key) = map.next_key::<String>()? {
          if out.contains_key(&key) {
            return Err(de::Error::custom(format!("duplicate JSON field '{key}'")));
          }
          let value: Value = map.next_value()?;
          out.insert(key, value);
        }
        Ok(out)
      }
    }

    deserializer.deserialize_map(UniqueVisitor).map(UniqueObject)
  }
}

pub(super) fn canonical_json(value: &Value) -> String {
  // serde_json::Value::Object is a BTreeMap (no `preserve_order` feature),
  // so serialization is sorted-key compact JSON exactly like Python's
  // `json.dumps(..., sort_keys=True, separators=(",", ":"))`. Non-ASCII
  // content would diverge from `ensure_ascii=True`; all receipt content is
  // fixed ASCII.
  let mut text = serde_json::to_string(value).expect("serializable");
  text.push('\n');
  text
}

/// Loads the fixed sixteen-field runtime configuration.
pub(super) fn load_config(path: &Path) -> Result<Config> {
  let parsed = (|| -> Result<BTreeMap<String, Value>> {
    let raw = read_text_limited_private(path, CONFIG_LIMIT, "runtime config", true)?;
    parse_unique_object(&raw).map_err(Error::message)
  })();
  let mut map = match parsed {
    Ok(map) => map,
    Err(error) => {
      return Err(Error::message(format!(
        "could not read fixed public runtime config: {error}"
      )));
    }
  };
  let expected: BTreeSet<String> = [
    "mount_executable",
    "umount_executable",
    "bubblewrap",
    "runtime_python",
    "basic_memory",
    "model_cache",
    "public_mirror",
    "state_root",
    "repository",
    "public_source",
    "closure_manifest",
    "closure_manifest_sha256",
    "public_generation",
    "public_manifest_sha256",
    "public_mirror_sha256",
    "state_digest",
  ]
  .iter()
  .map(|key| (*key).to_string())
  .collect();
  if map.len() != expected.len() || map.keys().any(|key| !expected.contains(key)) {
    return Err(Error::message("public runtime config has missing or unexpected fields"));
  }
  let digest_fields: BTreeSet<String> = [
    "closure_manifest_sha256",
    "public_generation",
    "public_manifest_sha256",
    "public_mirror_sha256",
    "state_digest",
  ]
  .iter()
  .map(|key| (*key).to_string())
  .collect();
  let mut out: BTreeMap<String, String> = BTreeMap::new();
  for key in expected.difference(&digest_fields) {
    match map.remove(key) {
      Some(Value::String(text)) => {
        out.insert(key.clone(), text);
      }
      _ => {
        return Err(Error::message("public runtime config path fields must be strings"));
      }
    }
  }
  for key in &digest_fields {
    match map.remove(key) {
      Some(Value::String(text))
        if text.len() == 64
          && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)) =>
      {
        out.insert(key.clone(), text);
      }
      _ => {
        return Err(Error::message(format!(
          "public runtime config {key} must be lowercase SHA-256"
        )));
      }
    }
  }
  Ok(Config(out))
}

/// Reads and validates the generation-bound state receipt.
pub(super) fn read_state_receipt(state_root: &Path) -> Result<BTreeMap<String, Value>> {
  let path = state_root.join("sot-public-state.json");
  let parsed = (|| -> Result<(String, BTreeMap<String, Value>)> {
    let raw = read_text_limited_private(&path, 4096, "public state receipt", true)?;
    let document = parse_unique_object(&raw).map_err(Error::Message)?;
    Ok((raw, document))
  })();
  let (raw, document) = match parsed {
    Ok(parsed) => parsed,
    Err(error) => {
      return Err(Error::message(format!(
        "could not read generation-bound state receipt: {error}"
      )));
    }
  };
  let fixed: [(&str, &str); 9] = [
    ("schema", "sot-basic-memory-state-v2"),
    ("closure_manifest_sha256", ""),
    ("public_generation", ""),
    ("public_manifest_sha256", ""),
    ("public_mirror_sha256", ""),
    ("project", "sot-public"),
    ("project_root", "/workspace"),
    ("config_dir", "/state/config"),
    ("home", "/state/home"),
  ];
  if document.len() != fixed.len() || fixed.iter().any(|(field, _)| !document.contains_key(*field)) {
    return Err(Error::message("generation-bound state receipt has an invalid shape"));
  }
  for (field, value) in &fixed {
    if !value.is_empty() {
      match document.get(*field) {
        Some(Value::String(text)) if text == value => {}
        _ => {
          return Err(Error::message(format!(
            "generation-bound state receipt has invalid {field}"
          )));
        }
      }
    }
  }
  for field in [
    "closure_manifest_sha256",
    "public_generation",
    "public_manifest_sha256",
    "public_mirror_sha256",
  ] {
    match document.get(field) {
      Some(Value::String(text))
        if text.len() == 64
          && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)) => {}
      _ => {
        return Err(Error::message(format!(
          "generation-bound state receipt has invalid {field}"
        )));
      }
    }
  }
  let as_value = Value::Object(
    document
      .iter()
      .map(|(key, value)| (key.clone(), value.clone()))
      .collect(),
  );
  if canonical_json(&as_value) != raw {
    return Err(Error::message("generation-bound state receipt is not canonical JSON"));
  }
  Ok(document)
}

/// Reads the explicit Nix closure manifest with the stable-file policy.
pub(super) fn read_closure_manifest(path: &Path) -> Result<Vec<u8>> {
  read_closure_manifest_limited(path, CLOSURE_MANIFEST_LIMIT)
}

pub(super) fn read_closure_manifest_limited(path: &Path, limit: usize) -> Result<Vec<u8>> {
  read_bytes_limited(path, limit, "explicit Nix closure manifest", false, true)
}

/// Parses and validates the explicit Nix closure manifest.
pub(super) fn closure(
  path: &Path,
  roots: &[PathBuf],
  store: &Path,
  expected_sha256: Option<&str>,
) -> Result<(Vec<PathBuf>, String)> {
  let manifest = read_closure_manifest(path)?;
  closure_from_bytes(&manifest, roots, store, expected_sha256)
}

#[allow(clippy::too_many_lines)] // bounded sequence; steps mirror the shell original
pub(super) fn closure_from_bytes(
  manifest: &[u8],
  roots: &[PathBuf],
  store: &Path,
  expected_sha256: Option<&str>,
) -> Result<(Vec<PathBuf>, String)> {
  let mut hasher = Sha256::new();
  hasher.update(manifest);
  let digest = hex_digest(&hasher.finalize());
  if let Some(expected) = expected_sha256
    && digest != expected
  {
    return Err(Error::message(
      "Nix closure manifest changed after Basic Memory index preparation",
    ));
  }
  let text = std::str::from_utf8(manifest)
    .map_err(|error| Error::message(format!("could not decode explicit Nix closure manifest: {error}")))?;
  let mut declared: Vec<PathBuf> = text
    .split('\n')
    .filter(|line| !line.is_empty())
    .map(PathBuf::from)
    .collect();
  declared.sort();
  if declared.is_empty() {
    return Err(Error::message("explicit Nix closure manifest is empty"));
  }
  let unique: BTreeSet<&PathBuf> = declared.iter().collect();
  if unique.len() != declared.len() {
    return Err(Error::message("Nix closure contains duplicate paths"));
  }
  if roots.iter().any(|root| !declared.contains(root)) {
    return Err(Error::message("explicit Nix closure omits a runtime or model root"));
  }
  for root in &declared {
    if !root.is_absolute() || root.parent() != Some(store) {
      return Err(Error::message(format!(
        "closure member is not a direct Nix store child: {}",
        root.display()
      )));
    }
    let metadata = std::fs::symlink_metadata(root).map_err(Error::Io)?;
    if metadata.file_type().is_symlink() {
      return Err(Error::message(format!(
        "closure member root must not be a symlink: {}",
        root.display()
      )));
    }
    if !metadata.is_dir() && !metadata.is_file() {
      return Err(Error::message(format!(
        "closure member has unsupported type: {}",
        root.display()
      )));
    }
  }
  Ok((declared, digest))
}

/// Walks up to the direct Nix store root containing `path`.
pub(super) fn store_root(path: &Path, store: &Path) -> Result<PathBuf> {
  let resolved = std::fs::canonicalize(path).map_err(Error::Io)?;
  let mut candidate = Some(resolved.as_path());
  while let Some(current) = candidate {
    if current.parent() == Some(store) {
      return Ok(current.to_path_buf());
    }
    candidate = current.parent();
  }
  Err(Error::message(format!(
    "runtime path is not within a direct Nix store root: {}",
    path.display()
  )))
}

/// The digest root: a path to open, or an already-open descriptor to rehash
/// through `/proc/self/fd`.
#[derive(Clone, Copy)]
pub(super) enum Root<'a> {
  Path(&'a Path),
  Fd(RawFd),
}

/// A pinned stat stamp: identity, type, size and change times.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Stamp {
  pub dev: u64,
  pub ino: u64,
  pub mode: u32,
  pub nlink: u64,
  pub size: u64,
  pub mtime_ns: i128,
  pub ctime_ns: i128,
}

impl Stamp {
  pub(super) const fn is_dir(&self) -> bool {
    self.mode & 0o17_0000 == 0o04_0000
  }

  pub(super) const fn is_file(&self) -> bool {
    self.mode & 0o17_0000 == 0o10_0000
  }

  fn of(metadata: &std::fs::Metadata) -> Self {
    Self {
      dev: metadata.dev(),
      ino: metadata.ino(),
      mode: metadata.mode(),
      nlink: metadata.nlink(),
      size: metadata.size(),
      mtime_ns: i128::from(metadata.mtime()) * 1_000_000_000 + i128::from(metadata.mtime_nsec()),
      ctime_ns: i128::from(metadata.ctime()) * 1_000_000_000 + i128::from(metadata.ctime_nsec()),
    }
  }

  #[allow(clippy::useless_conversion)] // st_nlink is u32 on aarch64, u64 on x86_64
  fn from_rustix(stat: &rustix::fs::Stat) -> Self {
    Self {
      dev: stat.st_dev,
      ino: stat.st_ino,
      mode: stat.st_mode,
      nlink: u64::try_from(stat.st_nlink).unwrap_or(u64::MAX),
      size: u64::try_from(stat.st_size).unwrap_or(u64::MAX),
      mtime_ns: i128::from(stat.st_mtime) * 1_000_000_000 + i128::from(stat.st_mtime_nsec),
      ctime_ns: i128::from(stat.st_ctime) * 1_000_000_000 + i128::from(stat.st_ctime_nsec),
    }
  }
}

fn hooked_metadata(file: &File) -> Result<std::fs::Metadata> {
  #[cfg(test)]
  if let Some(error) = hooks::fstat_error_override(file.as_raw_fd()) {
    return Err(Error::Io(error));
  }
  file.metadata().map_err(Error::Io)
}

#[allow(clippy::missing_const_for_fn)] // test-only call; the hook is not const
fn record_open(fd: RawFd) {
  #[cfg(test)]
  hooks::record_open(fd);
  #[cfg(not(test))]
  let _ = fd;
}

fn add_path(hasher: &mut Sha256, kind: u8, relative: &[u8], stamp: &Stamp) {
  hasher.update([kind]);
  hasher.update(u32::try_from(relative.len()).unwrap_or(u32::MAX).to_be_bytes());
  hasher.update(relative);
  hasher.update((stamp.mode & 0o7777).to_be_bytes());
  hasher.update(stamp.size.to_be_bytes());
}

/// Hashes a bounded, symlink-free tree under one generation domain.
#[allow(clippy::too_many_lines)] // bounded sequence; steps mirror the shell original
pub(super) fn bound_tree_digest(root: &Root<'_>, public_generation: &str, label: &str) -> Result<String> {
  #[cfg(test)]
  if let Some(result) = hooks::bound_tree_digest_override(label) {
    return result;
  }
  if validate_sha256(public_generation).is_err() {
    return Err(Error::message(
      "public tree generation is not a lowercase SHA-256 value",
    ));
  }
  let deadline = Instant::now() + Duration::from_secs(STATE_SECONDS);
  let mut hasher = Sha256::new();
  hasher.update(format!("sot-{}-v1\0", label.replace(' ', "-")).as_bytes());
  hasher.update(hex_bytes(public_generation));
  let mut entries_seen: usize = 0;
  let mut bytes_seen: usize = 0;

  let root_file = match *root {
    Root::Fd(fd) => {
      let expected = std::fs::metadata(format!("/proc/self/fd/{fd}")).map_err(Error::Io)?;
      let proc = PathBuf::from(format!("/proc/self/fd/{fd}"));
      // No O_NOFOLLOW here: the procfs magiclink is itself a symlink and
      // must be followed to the pinned inode (Python reopens the same way).
      let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc_flags::O_DIRECTORY | libc_flags::O_CLOEXEC)
        .open(&proc)
        .map_err(Error::Io)?;
      record_open(file.as_raw_fd());
      let opened = hooked_metadata(&file)?;
      if (expected.dev(), expected.ino()) != (opened.dev(), opened.ino()) {
        return Err(Error::message(format!(
          "{label} source descriptor changed while opening"
        )));
      }
      file
    }
    Root::Path(path) => {
      let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc_flags::O_DIRECTORY | libc_flags::O_NOFOLLOW | libc_flags::O_CLOEXEC)
        .open(path)
        .map_err(Error::Io)?;
      record_open(file.as_raw_fd());
      file
    }
  };
  let (root_metadata, root_mount_id) = match (hooked_metadata(&root_file), descriptor_mount_id(root_file.as_raw_fd())) {
    (Ok(metadata), Ok(mount_id)) => (Stamp::of(&metadata), mount_id),
    (Err(Error::Io(error)), _) | (_, Err(Error::Io(error))) => {
      return Err(Error::message(format!("could not open {label} root: {error}")));
    }
    (Err(error), _) | (_, Err(error)) => return Err(error),
  };

  let outcome = visit_tree(
    &root_file,
    b"",
    0,
    deadline,
    label,
    &root_metadata,
    root_mount_id,
    &mut hasher,
    &mut entries_seen,
    &mut bytes_seen,
  );
  outcome?;
  let root_after = Stamp::of(&hooked_metadata(&root_file)?);
  if (
    root_metadata.dev,
    root_metadata.ino,
    root_metadata.mtime_ns,
    root_metadata.ctime_ns,
  ) != (root_after.dev, root_after.ino, root_after.mtime_ns, root_after.ctime_ns)
  {
    return Err(Error::message(format!("{label} root changed while hashing")));
  }
  Ok(hex_digest(&hasher.finalize()))
}

#[allow(clippy::too_many_arguments)] // recursive tree walk carries its context explicitly
#[allow(clippy::too_many_lines)] // depth-first hash walk; steps mirror the shell original
fn visit_tree(
  directory: &File,
  relative_prefix: &[u8],
  depth: usize,
  deadline: Instant,
  label: &str,
  root_metadata: &Stamp,
  root_mount_id: u64,
  hasher: &mut Sha256,
  entries_seen: &mut usize,
  bytes_seen: &mut usize,
) -> Result<()> {
  if depth > STATE_DEPTH_LIMIT {
    return Err(Error::message(format!("{label} exceeds the directory depth limit")));
  }
  let mut names: Vec<Vec<u8>> = Vec::new();
  {
    let listing = std::fs::read_dir(format!("/proc/self/fd/{}", directory.as_raw_fd()))
      .map_err(|error| Error::message(format!("could not enumerate {label}: {error}")))?;
    for entry in listing {
      let entry = entry.map_err(|error| Error::message(format!("could not enumerate {label}: {error}")))?;
      *entries_seen += 1;
      if *entries_seen > STATE_ENTRY_LIMIT {
        return Err(Error::message(format!("{label} exceeds the entry limit")));
      }
      let name = entry.file_name().as_bytes().to_vec();
      if name.is_empty() || name.contains(&b'/') || name == b"." || name == b".." {
        return Err(Error::message(format!("{label} contains an invalid filename")));
      }
      names.push(name);
    }
  }
  #[cfg(test)]
  if relative_prefix.is_empty() {
    hooks::post_scan("");
  } else {
    hooks::post_scan(&String::from_utf8_lossy(relative_prefix));
  }
  names.sort();
  for name in names {
    if Instant::now() >= deadline {
      return Err(Error::message(format!("{label} digest exceeded its time limit")));
    }
    let relative: Vec<u8> = if relative_prefix.is_empty() {
      name.clone()
    } else {
      let mut joined = relative_prefix.to_vec();
      joined.push(b'/');
      joined.extend_from_slice(&name);
      joined
    };
    let before = fstatat_entry(directory, &name)
      .map_err(|error| Error::message(format!("could not stat {label} entry: {error}")))?;
    if before.is_dir() {
      let child = openat_entry(
        directory,
        &name,
        rustix::fs::OFlags::DIRECTORY | rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::CLOEXEC,
      )
      .map_err(|error| Error::message(format!("could not open {label} directory: {error}")))?;
      record_open(child.as_raw_fd());
      let current = Stamp::of(&hooked_metadata(&child)?);
      if (before.dev, before.ino, before.mode) != (current.dev, current.ino, current.mode)
        || current.dev != root_metadata.dev
        || descriptor_mount_id(child.as_raw_fd())? != root_mount_id
      {
        return Err(Error::message(format!("{label} topology changed while hashing")));
      }
      add_path(hasher, b'D', &relative, &current);
      visit_tree(
        &child,
        &relative,
        depth + 1,
        deadline,
        label,
        root_metadata,
        root_mount_id,
        hasher,
        entries_seen,
        bytes_seen,
      )?;
      let after = Stamp::of(&hooked_metadata(&child)?);
      if (
        current.dev,
        current.ino,
        current.mode,
        current.mtime_ns,
        current.ctime_ns,
      ) != (after.dev, after.ino, after.mode, after.mtime_ns, after.ctime_ns)
      {
        return Err(Error::message(format!("{label} directory changed while hashing")));
      }
      continue;
    }
    if !before.is_file() || before.nlink != 1 {
      return Err(Error::message(format!("{label} contains a non-regular or linked file")));
    }
    let file = openat_entry(
      directory,
      &name,
      rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::CLOEXEC | rustix::fs::OFlags::NONBLOCK,
    )
    .map_err(|error| Error::message(format!("could not open {label} file: {error}")))?;
    record_open(file.as_raw_fd());
    let current = Stamp::of(&hooked_metadata(&file)?);
    if (before.dev, before.ino, before.mode, before.nlink) != (current.dev, current.ino, current.mode, current.nlink)
      || current.dev != root_metadata.dev
      || descriptor_mount_id(file.as_raw_fd())? != root_mount_id
    {
      return Err(Error::message(format!("{label} file changed while hashing")));
    }
    add_path(hasher, b'F', &relative, &current);
    let mut read_bytes = 0usize;
    loop {
      if Instant::now() >= deadline {
        return Err(Error::message(format!("{label} digest exceeded its time limit")));
      }
      let want = (64 * 1024).min(STATE_BYTE_LIMIT + 1 - *bytes_seen);
      let chunk = read_chunk(&file, want)?;
      if chunk.is_empty() {
        break;
      }
      read_bytes += chunk.len();
      *bytes_seen += chunk.len();
      if *bytes_seen > STATE_BYTE_LIMIT {
        return Err(Error::message(format!("{label} exceeds the byte limit")));
      }
      hasher.update(&chunk);
    }
    let after = Stamp::of(&hooked_metadata(&file)?);
    if read_bytes as u64 != current.size
      || (
        current.dev,
        current.ino,
        current.size,
        current.mtime_ns,
        current.ctime_ns,
      ) != (after.dev, after.ino, after.size, after.mtime_ns, after.ctime_ns)
    {
      return Err(Error::message(format!("{label} file changed while hashing")));
    }
  }
  Ok(())
}

fn fstatat_entry(directory: &File, name: &[u8]) -> Result<Stamp> {
  let owned = std::ffi::OsStr::from_bytes(name);
  let stat = rustix::fs::statat(directory.as_fd(), owned, rustix::fs::AtFlags::SYMLINK_NOFOLLOW)
    .map_err(|error| Error::Io(error.into()))?;
  Ok(Stamp::from_rustix(&stat))
}

fn openat_entry(directory: &File, name: &[u8], oflags: rustix::fs::OFlags) -> Result<File> {
  let owned = std::ffi::OsStr::from_bytes(name);
  rustix::fs::openat(directory.as_fd(), owned, oflags, rustix::fs::Mode::empty())
    .map(File::from)
    .map_err(|error| Error::Io(error.into()))
}

/// Scans every listed closure root so each symlink hop stays inside the set.
#[allow(clippy::too_many_lines)] // bounded sequence; steps mirror the shell original
pub(super) fn check_closure_links(closure: &[PathBuf], store: &Path) -> Result<()> {
  let roots: BTreeSet<&Path> = closure.iter().map(PathBuf::as_path).collect();
  let deadline = Instant::now() + Duration::from_secs(MAX_CLOSURE_SECONDS);
  let mut entries_seen: usize = 0;

  let inside_root = |path: &Path| -> bool { roots.iter().any(|root| path.starts_with(root)) };
  let inside_or_prefix = |path: &Path| -> bool { path == store || store.starts_with(path) || inside_root(path) };

  let validate_link = |path: &Path| -> Result<()> {
    let resolved = std::fs::canonicalize(path)
      .map_err(|_| Error::message(format!("closure symlink does not resolve: {}", path.display())))?;
    if !inside_root(&resolved) {
      return Err(Error::message(format!(
        "closure symlink resolves outside listed roots: {} -> {}",
        path.display(),
        resolved.display()
      )));
    }
    // Check every traversed component so a link cannot escape the set of
    // listed store roots and later re-enter one before its final target.
    let mut prefix: PathBuf = PathBuf::from("/");
    let mut pending: Vec<String> = components(path);
    let mut symlink_hops = 0usize;
    while !pending.is_empty() {
      let part = pending.remove(0);
      if part == ".." {
        if !prefix.is_dir() {
          return Err(Error::message(format!(
            "closure path traverses through a non-directory: {}",
            prefix.display()
          )));
        }
        prefix.pop();
      } else {
        let candidate = prefix.join(&part);
        let info = std::fs::symlink_metadata(&candidate)
          .map_err(|_| Error::message(format!("closure path component is missing: {}", candidate.display())))?;
        if info.file_type().is_symlink() {
          if !inside_or_prefix(&candidate) {
            return Err(Error::message(format!(
              "closure symlink hop is outside listed roots: {}",
              candidate.display()
            )));
          }
          symlink_hops += 1;
          if symlink_hops > 40 {
            return Err(Error::message(format!(
              "closure symlink chain is too long: {}",
              path.display()
            )));
          }
          let target = std::fs::read_link(&candidate).map_err(Error::Io)?;
          let mut replacement = components(&target);
          replacement.append(&mut pending);
          pending = replacement;
          if target.is_absolute() {
            prefix = PathBuf::from("/");
          }
        } else {
          prefix = candidate;
          if !pending.is_empty() && !info.is_dir() {
            return Err(Error::message(format!(
              "closure path component is not a directory: {}",
              prefix.display()
            )));
          }
        }
      }
      if !inside_or_prefix(&prefix) {
        return Err(Error::message(format!(
          "closure traversal leaves listed roots at {}",
          prefix.display()
        )));
      }
    }
    if prefix != resolved {
      return Err(Error::message(format!(
        "closure path resolution disagrees: {} != {}",
        prefix.display(),
        resolved.display()
      )));
    }
    Ok(())
  };

  for root in closure {
    let root_metadata = std::fs::symlink_metadata(root)
      .map_err(|error| Error::message(format!("could not inspect closure root {}: {error}", root.display())))?;
    entries_seen += 1;
    if entries_seen > CLOSURE_ENTRY_LIMIT {
      return Err(Error::message("enumerated Nix closure exceeds its entry limit"));
    }
    if Instant::now() > deadline {
      return Err(Error::message("enumerated Nix closure traversal exceeded its deadline"));
    }
    if root_metadata.file_type().is_symlink() {
      return Err(Error::message(format!("closure root is a symlink: {}", root.display())));
    }
    if !root_metadata.is_dir() {
      continue;
    }
    let mut iterators: Vec<(PathBuf, std::fs::ReadDir)> = Vec::new();
    match std::fs::read_dir(root) {
      Ok(entries) => iterators.push((root.clone(), entries)),
      Err(error) => {
        return Err(Error::message(format!(
          "could not traverse closure root {}: {error}",
          root.display()
        )));
      }
    }
    while !iterators.is_empty() {
      let next = {
        let (_, entries) = iterators.last_mut().expect("iterator");
        entries.next()
      };
      match next {
        None => {
          iterators.pop();
        }
        Some(Err(error)) => {
          let (current, _) = iterators.last().expect("iterator");
          return Err(Error::message(format!(
            "could not traverse closure directory {}: {error}",
            current.display()
          )));
        }
        Some(Ok(entry)) => {
          entries_seen += 1;
          if entries_seen > CLOSURE_ENTRY_LIMIT {
            return Err(Error::message("enumerated Nix closure exceeds its entry limit"));
          }
          if Instant::now() > deadline {
            return Err(Error::message("enumerated Nix closure traversal exceeded its deadline"));
          }
          let child = entry.path();
          let metadata = std::fs::symlink_metadata(&child)
            .map_err(|error| Error::message(format!("could not inspect closure entry {}: {error}", child.display())))?;
          if metadata.file_type().is_symlink() {
            validate_link(&child)?;
          } else if metadata.is_dir() {
            match std::fs::read_dir(&child) {
              Ok(nested) => iterators.push((child, nested)),
              Err(error) => {
                return Err(Error::message(format!(
                  "could not traverse closure directory {}: {error}",
                  child.display()
                )));
              }
            }
          }
        }
      }
    }
  }
  Ok(())
}

/// Splits a path into its components with the anchor normalized away.
fn components(path: &Path) -> Vec<String> {
  path
    .components()
    .filter_map(|component| match component {
      std::path::Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
      std::path::Component::ParentDir => Some("..".to_string()),
      _ => None,
    })
    .collect()
}

/// Runs a bounded command with capped output and a hard deadline.
pub(super) fn run_bounded(argv: &[String], timeout: f64, pass_fds: &[RawFd]) -> Result<(i32, Vec<u8>, Vec<u8>)> {
  #[cfg(test)]
  if let Some(result) = hooks::run_bounded_override(argv, timeout, pass_fds) {
    return result;
  }
  run_bounded_real(argv, timeout, pass_fds)
}

#[allow(clippy::too_many_lines)] // bounded sequence; steps mirror the shell original
fn run_bounded_real(argv: &[String], timeout: f64, pass_fds: &[RawFd]) -> Result<(i32, Vec<u8>, Vec<u8>)> {
  let program = PathBuf::from(&argv[0]);
  let path_env = program.parent().map_or_default(Path::to_path_buf);
  let mut command = Command::new(&argv[0]);
  command
    .args(&argv[1..])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .env_clear()
    .env("PATH", path_env.as_os_str())
    .env("LANG", "C")
    .env("LC_ALL", "C");
  let mut restore: Vec<(RawFd, bool)> = Vec::new();
  for fd in pass_fds {
    if let Ok(previous) = syscalls::get_inheritable(*fd)
      && !previous
    {
      let _ = syscalls::set_inheritable(*fd, true);
      restore.push((*fd, false));
    }
  }
  let mut child = match command.spawn() {
    Ok(child) => child,
    Err(error) => {
      for (fd, inheritable) in restore {
        let _ = syscalls::set_inheritable(fd, inheritable);
      }
      return Err(Error::Io(error));
    }
  };
  for (fd, inheritable) in restore {
    let _ = syscalls::set_inheritable(fd, inheritable);
  }

  let stdout = child.stdout.take().expect("piped stdout");
  let stderr = child.stderr.take().expect("piped stderr");
  let deadline = Instant::now() + Duration::from_secs_f64(timeout.max(0.0));
  match capture_streams(stdout, stderr, deadline, timeout) {
    Ok(captured) => loop {
      match child.try_wait().map_err(Error::Io)? {
        Some(status) => return Ok((status.code().unwrap_or(-1), captured.0, captured.1)),
        None if Instant::now() >= deadline => {
          let _ = child.kill();
          reap(&mut child);
          return Err(Error::deadline(format!("command exceeded {timeout}-second deadline")));
        }
        None => std::thread::sleep(Duration::from_millis(2)),
      }
    },
    Err(error) => {
      let _ = child.kill();
      reap(&mut child);
      Err(error)
    }
  }
}

fn reap(child: &mut Child) {
  let deadline = Instant::now() + Duration::from_secs_f64(2.0);
  loop {
    match child.try_wait() {
      Ok(Some(_)) | Err(_) => break,
      Ok(None) if Instant::now() >= deadline => break,
      Ok(None) => std::thread::sleep(Duration::from_millis(10)),
    }
  }
}

fn capture_streams<O: Read + AsFd, E: Read + AsFd>(
  mut stdout: O,
  mut stderr: E,
  deadline: Instant,
  timeout: f64,
) -> Result<(Vec<u8>, Vec<u8>)> {
  use rustix::event::{
    PollFd,
    PollFlags,
    Timespec,
    poll,
  };

  let mut out: Vec<u8> = Vec::new();
  let mut err: Vec<u8> = Vec::new();
  let mut stdout_open = true;
  let mut stderr_open = true;
  while stdout_open || stderr_open {
    let now = Instant::now();
    if now >= deadline {
      return Err(Error::deadline(format!("command exceeded {timeout}-second deadline")));
    }
    let remaining = deadline - now;
    let timespan = Timespec {
      tv_sec: i64::try_from(remaining.as_secs()).unwrap_or(i64::MAX),
      tv_nsec: remaining.subsec_nanos().into(),
    };
    let mut readable = [false, false];
    {
      let stdout_fd = stdout.as_fd();
      let stderr_fd = stderr.as_fd();
      let mut pollfds: Vec<PollFd<'_>> = Vec::new();
      let mut origins: Vec<usize> = Vec::new();
      if stdout_open {
        pollfds.push(PollFd::new(&stdout_fd, PollFlags::IN));
        origins.push(0);
      }
      if stderr_open {
        pollfds.push(PollFd::new(&stderr_fd, PollFlags::IN));
        origins.push(1);
      }
      // Retry on EINTR like Python's selector loop: child reaping elsewhere
      // in the process must not surface as a spurious command failure.
      let ready = match poll(&mut pollfds, Some(&timespan)) {
        Ok(ready) => ready,
        Err(rustix::io::Errno::INTR) => continue,
        Err(error) => return Err(Error::Io(error.into())),
      };
      if ready == 0 {
        continue;
      }
      for (index, origin) in origins.iter().copied().enumerate() {
        if !pollfds[index].revents().is_empty() {
          readable[origin] = true;
        }
      }
    }
    if readable[0] && drain_stream(&mut stdout, &mut out)? {
      stdout_open = false;
    }
    if readable[1] && drain_stream(&mut stderr, &mut err)? {
      stderr_open = false;
    }
  }
  Ok((out, err))
}

/// Reads one ready stream once. Returns true at EOF.
fn drain_stream(stream: &mut impl Read, sink: &mut Vec<u8>) -> Result<bool> {
  let mut buffer = vec![0u8; 64 * 1024];
  match stream.read(&mut buffer) {
    Ok(0) => Ok(true),
    Ok(count) => {
      if sink.len() + count > OUTPUT_LIMIT {
        return Err(Error::message("bounded helper command exceeded output cap"));
      }
      sink.extend_from_slice(&buffer[..count]);
      Ok(false)
    }
    Err(error) if error.kind() == std::io::ErrorKind::Interrupted || error.kind() == std::io::ErrorKind::WouldBlock => {
      Ok(false)
    }
    Err(error) => Err(Error::Io(error)),
  }
}

/// Overlays a private tmpfs scratch at `/tmp` inside the private mount
/// namespace.
///
/// The tmpfs is mounted over `/tmp` regardless of whether the host had
/// already mounted something there: the new mount stacks inside this private
/// namespace, so the sandboxed server still never sees the host `/tmp`, and
/// path resolution at `/tmp` is unambiguous because the topmost mount is
/// verified to be exactly this tmpfs afterwards.
///
/// This is a documented, user-approved divergence from the retired Python
/// helper (2026-12-24, same class as the `assert_chain_unstacked` note
/// above): the Python helper required `/tmp` not to be a mountpoint at all,
/// which rejected every stock Ubuntu 26.04 host where `/tmp` is mounted by
/// default, while the operated-path guarantee — a private, single-owner
/// scratch tmpfs whose topmost `/tmp` view is ours — is preserved exactly.
#[allow(clippy::too_many_lines)] // bounded sequence; steps mirror the shell original
pub(super) fn prepare_tmpfs_scratch(mount_executable: &Path) -> Result<()> {
  #[cfg(test)]
  if let Some(result) = hooks::prepare_tmpfs_scratch_override(mount_executable) {
    return result;
  }
  let scratch_mountpoint = Path::new("/tmp");
  let metadata = std::fs::symlink_metadata(scratch_mountpoint)
    .map_err(|error| Error::message(format!("private scratch mountpoint is unavailable: {error}")))?;
  if !metadata.is_dir() {
    return Err(Error::message("private scratch mountpoint must be a real directory"));
  }
  let before = read_text_limited(Path::new("/proc/self/mountinfo"), MOUNTINFO_LIMIT, "mountinfo")?;
  let before_tmp_mounts = parse_mountinfo(&before)?
    .values()
    .filter(|mount| mount.point == ["tmp"])
    .count();
  let argv = [
    mount_executable.to_string_lossy().into_owned(),
    "-t".to_string(),
    "tmpfs".to_string(),
    "-o".to_string(),
    "mode=1777,nosuid,nodev".to_string(),
    "tmpfs".to_string(),
    "/tmp".to_string(),
  ];
  let (status, _, stderr) = run_bounded(&argv, COMMAND_TIMEOUT, &[])?;
  if status != 0 {
    return Err(Error::message(format!(
      "could not prepare private tmpfs scratch: {}",
      String::from_utf8_lossy(&stderr)
    )));
  }
  let after = read_text_limited(Path::new("/proc/self/mountinfo"), MOUNTINFO_LIMIT, "mountinfo")?;
  assert_private_propagation(&after)?;
  let after_mounts = parse_mountinfo(&after)?;
  let mut tmp_mounts: Vec<&Mount> = after_mounts.values().filter(|mount| mount.point == ["tmp"]).collect();
  tmp_mounts.sort_by_key(|mount| mount.mount_id);
  if tmp_mounts.len() != before_tmp_mounts + 1 {
    return Err(Error::message(
      "private scratch mount did not add exactly one mount at /tmp",
    ));
  }
  if tmp_mounts.last().map(|mount| mount.filesystem.as_str()) != Some("tmpfs") {
    return Err(Error::message(
      "the topmost /tmp mount is not the private scratch tmpfs",
    ));
  }
  Ok(())
}

/// Validates one configured path: absolute, canonical, and resolvable.
pub(super) fn path_field(config: &Config, key: &str) -> Result<PathBuf> {
  let value = &config[key];
  let path = PathBuf::from(value);
  if value.is_empty() || !path.is_absolute() {
    return Err(Error::message(format!(
      "configured {key} path must be an absolute string"
    )));
  }
  let resolved = std::fs::canonicalize(&path)
    .map_err(|error| Error::message(format!("configured {key} path does not resolve: {error}")))?;
  if resolved != path {
    return Err(Error::message(format!("configured {key} path is not canonical")));
  }
  Ok(path)
}

/// Validates the fixed broker namespace-handoff argv.
#[allow(clippy::too_many_lines)] // bounded sequence; steps mirror the shell original
pub(super) fn parse_invocation(argv: &[OsString]) -> Result<(PathBuf, RawFd, RawFd, u32, u32)> {
  let expected = [
    Some("--config"),
    None,
    Some("--outer-mount-fd"),
    None,
    Some("--outer-user-fd"),
    None,
    Some("--operator-uid"),
    None,
    Some("--operator-gid"),
    None,
  ];
  let shape_matches = argv.len() == expected.len()
    && expected
      .iter()
      .enumerate()
      .all(|(index, wanted)| wanted.is_none_or(|wanted| argv[index].as_bytes() == wanted.as_bytes()))
    && argv.iter().all(|value| std::str::from_utf8(value.as_bytes()).is_ok());
  if !shape_matches {
    return Err(Error::message("expected the fixed broker namespace-handoff argv"));
  }
  let mut numbers: Vec<i64> = Vec::new();
  for index in [3usize, 5, 7, 9] {
    let text = std::str::from_utf8(argv[index].as_bytes()).unwrap_or_default();
    match text.parse::<i64>() {
      Ok(value) => numbers.push(value),
      Err(_) => {
        return Err(Error::message(
          "broker namespace-handoff values must be decimal integers",
        ));
      }
    }
  }
  if numbers.iter().any(|value| *value < 0) {
    return Err(Error::message("broker namespace-handoff values must be nonnegative"));
  }
  let config = PathBuf::from(&argv[1]);
  let mount_fd =
    RawFd::try_from(numbers[0]).map_err(|_| Error::message("broker namespace-handoff values must be nonnegative"))?;
  let user_fd =
    RawFd::try_from(numbers[1]).map_err(|_| Error::message("broker namespace-handoff values must be nonnegative"))?;
  let uid =
    u32::try_from(numbers[2]).map_err(|_| Error::message("broker namespace-handoff values must be nonnegative"))?;
  let gid =
    u32::try_from(numbers[3]).map_err(|_| Error::message("broker namespace-handoff values must be nonnegative"))?;
  Ok((config, mount_fd, user_fd, uid, gid))
}

/// The outcome of full configuration validation.
/// The outcome of full configuration validation.
#[derive(Debug)]
pub(super) struct Validation {
  pub sources: BTreeMap<String, Source>,
  pub closure: Vec<String>,
  pub mountinfo: String,
  pub executable_identities: BTreeMap<String, (u64, u64, u32)>,
  pub scratch: Scratch,
}

impl Source {
  /// Closes the descriptor exactly once: the held file drops when present.
  pub(super) fn close(&mut self) {
    if let Some(file) = self.keepalive.take() {
      drop(file);
    } else {
      let _ = syscalls::close(self.fd);
    }
  }
}

fn close_all(map: &mut BTreeMap<String, Source>) {
  for (_, mut source) in std::mem::take(map) {
    source.close();
  }
}

fn joined_rooted(path: &[String]) -> PathBuf {
  let mut joined = PathBuf::from("/");
  for component in path {
    joined.push(component);
  }
  joined
}

/// Captures pinned source descriptors over scratch bind mounts.
#[allow(clippy::too_many_lines)] // bounded sequence; steps mirror the shell original
pub(super) fn capture_topology(
  paths: &BTreeMap<String, (PathBuf, String)>,
  mount_executable: &Path,
  umount_executable: &Path,
) -> Result<(BTreeMap<String, Source>, String, Scratch)> {
  let mut original: BTreeMap<String, Source> = BTreeMap::new();
  let mut bound: BTreeMap<String, Source> = BTreeMap::new();
  let scratch_root = Path::new("/tmp").join(format!(
    "public-source-fds-{}-{}",
    std::process::id(),
    Instant::now().elapsed().as_nanos()
  ));
  std::fs::create_dir(&scratch_root).map_err(Error::Io)?;
  let mut scratch = Scratch {
    root: scratch_root.clone(),
    targets: Vec::new(),
  };
  let deadline = Instant::now() + Duration::from_secs_f64(COMMAND_TIMEOUT);
  let outcome: Result<(BTreeMap<String, Source>, String)> = (|| {
    for (label, (path, kind)) in paths {
      original.insert(label.clone(), open_source(label, path, kind)?);
    }
    let original_mountinfo =
      read_text_limited(Path::new("/proc/self/mountinfo"), MOUNTINFO_LIMIT, "original mountinfo")?;
    validate_original_sources(&original, &original_mountinfo)?;
    assert_scratch_chain(
      &parse_mountinfo(&original_mountinfo)?,
      &parts(&scratch_root.to_string_lossy())?,
    )?;
    let labels: Vec<String> = original.keys().cloned().collect();
    for (index, label) in labels.iter().enumerate() {
      let source = original.get(label).expect("source");
      validate_original_sources(
        &original,
        &read_text_limited(Path::new("/proc/self/mountinfo"), MOUNTINFO_LIMIT, "mountinfo")?,
      )?;
      let target = scratch_root.join(format!("source-{index:04}"));
      if source.kind == "directory" {
        std::fs::create_dir(&target).map_err(Error::Io)?;
      } else {
        std::fs::write(&target, b"").map_err(Error::Io)?;
      }
      scratch.targets.push(ScratchTarget {
        path: target.clone(),
        kind: source.kind.clone(),
        mounted: false,
      });
      let remaining = deadline
        .checked_duration_since(Instant::now())
        .ok_or_else(|| Error::deadline("source bind sequence exceeded its deadline"))?;
      let (status, _, stderr) = run_bounded(
        &[
          mount_executable.to_string_lossy().into_owned(),
          "--bind".to_string(),
          format!("/proc/self/fd/{}", source.fd),
          target.to_string_lossy().into_owned(),
        ],
        remaining.as_secs_f64(),
        &[source.fd],
      )?;
      if status != 0 {
        return Err(Error::message(format!(
          "could not bind {label} FD into validation namespace: {}",
          String::from_utf8_lossy(&stderr)
        )));
      }
      scratch.targets.last_mut().expect("target").mounted = true;
      let bound_source = open_source(label, &target, &source.kind)?;
      if bound_source.identity != source.identity {
        return Err(Error::message(format!(
          "bound {label} FD does not preserve source identity"
        )));
      }
      bound.insert(label.clone(), bound_source);
    }
    validate_original_sources(
      &original,
      &read_text_limited(Path::new("/proc/self/mountinfo"), MOUNTINFO_LIMIT, "mountinfo")?,
    )?;
    let mut mount_ids: BTreeSet<u64> = BTreeSet::new();
    for source in bound.values() {
      if !mount_ids.insert(source.mount_id) {
        return Err(Error::message("source binds did not produce unique mount IDs"));
      }
    }
    let mountinfo = read_text_limited(Path::new("/proc/self/mountinfo"), MOUNTINFO_LIMIT, "mountinfo")?;
    let mounts = parse_mountinfo(&mountinfo)?;
    let namespace_root = mounts
      .values()
      .find(|mount| mount.point.is_empty())
      .expect("one namespace root")
      .clone();
    let mut updated: BTreeMap<String, Source> = BTreeMap::new();
    let mut identities: BTreeMap<(u64, u64, u32), String> = BTreeMap::new();
    let mut source_rows: Vec<(String, Option<Vec<String>>)> = Vec::new();
    for (label, mut source) in std::mem::take(&mut bound) {
      let mount = mounts
        .get(&source.mount_id)
        .filter(|mount| mount.device == source.device)
        .cloned();
      let Some(mount) = mount else {
        return Err(Error::message(format!(
          "{label} mount record disagrees with its descriptor"
        )));
      };
      if mount.filesystem != "ext4" && mount.filesystem != "xfs" {
        return Err(Error::message(format!(
          "{label} uses unsupported filesystem {:?}",
          mount.filesystem
        )));
      }
      if mount.mount_id == namespace_root.mount_id {
        return Err(Error::message(format!("{label} is on the namespace root mount")));
      }
      if mount.root.is_none() {
        return Err(Error::message(format!(
          "{label} has an opaque filesystem-relative root"
        )));
      }
      if !is_at_or_below(&source.path, &mount.point) {
        return Err(Error::message(format!(
          "{label} descriptor path escapes its mountpoint"
        )));
      }
      if let Some(previous) = identities.get(&source.identity) {
        return Err(Error::message(format!("{label} aliases the opened object {previous}")));
      }
      identities.insert(source.identity, label.clone());
      for (previous_device, previous_root) in &source_rows {
        if source.device == *previous_device
          && (mount.root.is_none()
            || previous_root.is_none()
            || is_at_or_below(
              mount.root.as_ref().expect("root"),
              previous_root.as_ref().expect("root"),
            )
            || is_at_or_below(
              previous_root.as_ref().expect("root"),
              mount.root.as_ref().expect("root"),
            ))
        {
          return Err(Error::message(format!(
            "filesystem-relative roots overlap on device {}: {:?} and {:?}",
            source.device, mount.root, previous_root
          )));
        }
      }
      source_rows.push((source.device.clone(), mount.root.clone()));
      source.mount = Some(mount);
      updated.insert(label, source);
    }
    for source in updated.values() {
      let mount = source.mount.as_ref().expect("attached mount");
      let mut ancestors: BTreeSet<u64> = BTreeSet::new();
      let mut current = mounts
        .get(&mount.parent_id)
        .ok_or_else(|| Error::message("mount parent graph does not reach namespace root"))?
        .clone();
      while current.mount_id != namespace_root.mount_id {
        ancestors.insert(current.mount_id);
        current = mounts
          .get(&current.parent_id)
          .ok_or_else(|| Error::message("mount parent graph does not reach namespace root"))?
          .clone();
      }
      ancestors.insert(namespace_root.mount_id);
      for candidate in mounts.values() {
        if candidate.mount_id == source.mount_id {
          continue;
        }
        if candidate.point == mount.point {
          return Err(Error::message("stacked mountpoints are unsupported"));
        }
        if is_at_or_below(&candidate.point, &mount.point) {
          return Err(Error::message(format!(
            "{} contains nested or shadowing mount {}",
            source.label, candidate.mount_id
          )));
        }
        if is_at_or_below(&mount.point, &candidate.point) && !ancestors.contains(&candidate.mount_id) {
          return Err(Error::message("selected mountpoint has an unrecognized mount ancestor"));
        }
      }
    }
    if read_text_limited(Path::new("/proc/self/mountinfo"), MOUNTINFO_LIMIT, "mountinfo")? != mountinfo {
      return Err(Error::message("mount topology changed during validation"));
    }
    for source in updated.values() {
      let file = source.keepalive.as_ref().expect("held source");
      let current = hooked_metadata(file)?;
      let current_path = std::fs::read_link(format!("/proc/self/fd/{}", source.fd)).map_err(Error::Io)?;
      if (current.dev(), current.ino(), current.mode() & 0o17_0000) != source.identity
        || descriptor_mount_id(source.fd)? != source.mount_id
        || current_path != joined_rooted(&source.path)
      {
        return Err(Error::message(format!(
          "{} descriptor changed during validation",
          source.label
        )));
      }
    }
    Ok((updated, mountinfo))
  })();
  match outcome {
    Ok((updated, mountinfo)) => {
      close_all(&mut original);
      Ok((updated, mountinfo, scratch))
    }
    Err(error) => {
      close_all(&mut original);
      close_all(&mut bound);
      if let Err(cleanup_error) = scratch.cleanup(umount_executable) {
        eprintln!("scratch cleanup also failed: {cleanup_error}");
      }
      Err(error)
    }
  }
}

/// Closes captured sources and tears down the scratch tree.
pub(super) fn cleanup_sources(
  sources: &mut BTreeMap<String, Source>,
  scratch: &mut Scratch,
  umount_executable: &Path,
) -> Result<()> {
  #[cfg(test)]
  if let Some(result) = hooks::cleanup_sources_override(sources, scratch, umount_executable) {
    return result;
  }
  close_all(sources);
  scratch.cleanup(umount_executable)
}

/// Rechecks the captured topology immediately before exec.
pub(super) fn assert_captured_topology(sources: &BTreeMap<String, Source>, mountinfo: &str) -> Result<()> {
  if read_text_limited(Path::new("/proc/self/mountinfo"), MOUNTINFO_LIMIT, "mountinfo")? != mountinfo {
    return Err(Error::message("mount topology changed after validation"));
  }
  for source in sources.values() {
    let file = source.keepalive.as_ref().expect("held source");
    let current = hooked_metadata(file)?;
    if (current.dev(), current.ino(), current.mode() & 0o17_0000) != source.identity
      || descriptor_mount_id(source.fd)? != source.mount_id
      || std::fs::read_link(format!("/proc/self/fd/{}", source.fd)).map_err(Error::Io)? != joined_rooted(&source.path)
    {
      return Err(Error::message(format!(
        "{} source descriptor changed before exec",
        source.label
      )));
    }
  }
  Ok(())
}

/// Opens one validated executable through its captured closure root.
pub(super) fn open_checked_executable(
  config: &Config,
  key: &str,
  sources: &BTreeMap<String, Source>,
  expected_identity: Option<(u64, u64, u32)>,
) -> Result<OwnedFd> {
  #[cfg(test)]
  if let Some(result) = hooks::open_checked_executable_override(config, key, sources, expected_identity) {
    return result;
  }
  let executable = path_field(config, key)?;
  let root = store_root(&executable, &store())?;
  let root_label = format!("closure {}", root.file_name().unwrap_or_default().to_string_lossy());
  let root_source = sources.get(&root_label);
  let relative = executable
    .strip_prefix(&root)
    .map_err(|_| Error::message(format!("configured {key} is outside its validated closure root")))?;
  let Some(root_source) = root_source else {
    return Err(Error::message(format!(
      "configured {key} is outside its validated closure root"
    )));
  };
  let proc = format!("/proc/self/fd/{}/{}", root_source.fd, relative.to_string_lossy());
  let file = OpenOptions::new()
    .read(true)
    .custom_flags(libc_flags::O_NOFOLLOW | libc_flags::O_CLOEXEC)
    .open(&proc)
    .map_err(Error::Io)?;
  let metadata = hooked_metadata(&file)?;
  let identity = (metadata.dev(), metadata.ino(), metadata.mode() & 0o17_0000);
  if !metadata.is_file()
    || metadata.mode() & 0o111 == 0
    || expected_identity.is_some_and(|expected| identity != expected)
    || descriptor_mount_id(file.as_raw_fd())? != root_source.mount_id
  {
    return Err(Error::message(format!(
      "configured {key} executable changed before exec"
    )));
  }
  Ok(file.into())
}

/// Builds the fixed Bubblewrap plan: fd-based binds only.
#[allow(clippy::too_many_lines)] // bounded sequence; steps mirror the shell original
pub(super) fn fixed_bwrap_argv(
  config: &Config,
  sources: &BTreeMap<String, Source>,
  closure: &[String],
  preparation_command: Option<&[&str]>,
) -> Result<Vec<String>> {
  #[cfg(test)]
  if let Some(result) = hooks::fixed_bwrap_argv_override(config, sources, closure, preparation_command) {
    return result;
  }
  let bubblewrap = path_field(config, "bubblewrap")?;
  let mut args: Vec<String> = vec![
    bubblewrap.to_string_lossy().into_owned(),
    "--die-with-parent".to_string(),
    "--unshare-net".to_string(),
    "--unshare-pid".to_string(),
    "--new-session".to_string(),
    "--dir".to_string(),
    "/nix".to_string(),
    "--dir".to_string(),
    "/nix/store".to_string(),
  ];
  let mirror_option = if preparation_command.is_none() {
    "--ro-bind-fd"
  } else {
    "--bind-fd"
  };
  for (label, destination, option) in [
    ("public mirror", "/workspace", mirror_option),
    ("dedicated state", "/state", "--bind-fd"),
  ] {
    let source = sources
      .get(label)
      .ok_or_else(|| Error::message(format!("validated source {label} is absent from the launch plan")))?;
    args.extend([option.to_string(), source.fd.to_string(), destination.to_string()]);
  }
  for path in closure {
    let name = Path::new(path)
      .file_name()
      .unwrap_or_default()
      .to_string_lossy()
      .into_owned();
    let source = sources
      .get(&format!("closure {name}"))
      .ok_or_else(|| Error::message(format!("validated closure root {path} is absent from the launch plan")))?;
    args.extend(["--ro-bind-fd".to_string(), source.fd.to_string(), path.clone()]);
  }
  for item in [
    "--tmpfs",
    "/tmp",
    "--proc",
    "/proc",
    "--dev",
    "/dev",
    "--chdir",
    "/",
    "--clearenv",
    "--setenv",
    "PATH",
  ] {
    args.push(item.to_string());
  }
  args.push(
    Path::new(&config["runtime_python"])
      .parent()
      .unwrap_or_else(|| Path::new(""))
      .to_string_lossy()
      .into_owned(),
  );
  for (key, value) in [
    ("HOME", "/state/home"),
    ("BASIC_MEMORY_CONFIG_DIR", "/state/config"),
    ("BASIC_MEMORY_FORCE_LOCAL", "true"),
    ("BASIC_MEMORY_CLOUD_MODE", "0"),
    ("BASIC_MEMORY_AUTO_UPDATE", "false"),
    ("XDG_CACHE_HOME", "/state/cache"),
  ] {
    args.extend([item_string("--setenv"), item_string(key), item_string(value)]);
  }
  args.extend([
    item_string("--setenv"),
    item_string("FASTEMBED_CACHE_PATH"),
    config["model_cache"].clone(),
  ]);
  for (key, value) in [
    ("HF_HUB_OFFLINE", "1"),
    ("TRANSFORMERS_OFFLINE", "1"),
    ("TOKENIZERS_PARALLELISM", "false"),
    ("PYTHONDONTWRITEBYTECODE", "1"),
  ] {
    args.extend([item_string("--setenv"), item_string(key), item_string(value)]);
  }
  let command: Vec<String> = if preparation_command.is_none() {
    args.extend([
      item_string("--setenv"),
      item_string("PYTHONWARNINGS"),
      item_string("error"),
    ]);
    ["mcp", "--transport", "stdio", "--project", PROJECT]
      .iter()
      .map(|item| item_string(item))
      .collect()
  } else {
    preparation_command
      .unwrap_or_default()
      .iter()
      .map(|item| item_string(item))
      .collect()
  };
  args.push("--".to_string());
  args.push(config["basic_memory"].clone());
  args.extend(command);
  if args.iter().any(|item| item == "--ro-bind" || item == "--bind") {
    return Err(Error::message("fixed public launch unexpectedly uses path-based binds"));
  }
  Ok(args)
}

fn item_string(value: &str) -> String {
  value.to_string()
}

/// Validates the full fixed configuration: receipts, digests and topology.
#[allow(clippy::too_many_lines)] // bounded sequence; steps mirror the shell original
pub(super) fn validate(config: &Config) -> Result<Validation> {
  #[cfg(test)]
  if let Some(result) = hooks::validate_override(config) {
    return result;
  }
  let mut values: BTreeMap<String, PathBuf> = BTreeMap::new();
  for key in config.0.keys() {
    if ![
      "closure_manifest_sha256",
      "public_generation",
      "public_manifest_sha256",
      "public_mirror_sha256",
      "state_digest",
    ]
    .contains(&key.as_str())
    {
      values.insert(key.clone(), path_field(config, key)?);
    }
  }
  for key in [
    "bubblewrap",
    "runtime_python",
    "basic_memory",
    "mount_executable",
    "umount_executable",
  ] {
    let metadata = std::fs::metadata(&values[key]).map_err(Error::Io)?;
    if !metadata.is_file() || metadata.mode() & 0o111 == 0 {
      return Err(Error::message(format!(
        "configured {key} is not an executable regular file"
      )));
    }
  }
  if !std::fs::metadata(&values["model_cache"]).map_err(Error::Io)?.is_dir() {
    return Err(Error::message("offline model cache must be a directory"));
  }
  for key in ["public_mirror", "state_root", "repository", "public_source"] {
    if !std::fs::metadata(&values[key]).map_err(Error::Io)?.is_dir() {
      return Err(Error::message(format!("configured {key} is not a directory")));
    }
  }
  let state_info = std::fs::metadata(&values["state_root"]).map_err(Error::Io)?;
  if state_info.uid() != current_euid() || state_info.mode() & 0o077 != 0 {
    return Err(Error::message(
      "dedicated public state root must be caller-owned and private",
    ));
  }
  if config["public_generation"] != generation_from_manifest(&config["public_manifest_sha256"])? {
    return Err(Error::message(
      "public generation does not match the verified manifest digest",
    ));
  }
  let receipt = read_state_receipt(&values["state_root"])?;
  for (key, expected) in [
    ("public_generation", &config["public_generation"]),
    ("public_manifest_sha256", &config["public_manifest_sha256"]),
    ("public_mirror_sha256", &config["public_mirror_sha256"]),
  ] {
    if receipt.get(key).and_then(Value::as_str) != Some(expected.as_str()) {
      return Err(Error::message(
        "dedicated state receipt belongs to a different public generation",
      ));
    }
  }
  if receipt.get("closure_manifest_sha256").and_then(Value::as_str) != Some(config["closure_manifest_sha256"].as_str())
  {
    return Err(Error::message(
      "dedicated state receipt does not match the expected Nix closure manifest",
    ));
  }
  let mirror_digest = bound_tree_digest(
    &Root::Path(&values["public_mirror"]),
    &config["public_generation"],
    "public mirror",
  )?;
  if mirror_digest != config["public_mirror_sha256"] {
    return Err(Error::message(
      "public mirror changed after Basic Memory index preparation",
    ));
  }
  let actual_state_digest = bound_tree_digest(
    &Root::Path(&values["state_root"]),
    &config["public_generation"],
    "dedicated state",
  )?;
  if actual_state_digest != config["state_digest"] {
    return Err(Error::message("dedicated Basic Memory state is stale or tampered"));
  }

  let mut root_set: BTreeSet<PathBuf> = BTreeSet::new();
  for key in ["runtime_python", "basic_memory", "bubblewrap", "model_cache"] {
    root_set.insert(store_root(&values[key], &store())?);
  }
  let roots: Vec<PathBuf> = root_set.into_iter().collect();
  let (closure_paths, _) = closure(
    &values["closure_manifest"],
    &roots,
    &store(),
    Some(&config["closure_manifest_sha256"]),
  )?;
  for (label, key) in [
    ("runtime Python root", "runtime_python"),
    ("Basic Memory root", "basic_memory"),
    ("Bubblewrap root", "bubblewrap"),
    ("offline model root", "model_cache"),
  ] {
    if !closure_paths.contains(&store_root(&values[key], &store())?) {
      return Err(Error::message(format!("{label} is absent from enumerated closure")));
    }
  }
  check_closure_links(&closure_paths, &store())?;
  if values["basic_memory"].file_name() != Some(std::ffi::OsStr::new("basic-memory")) {
    return Err(Error::message("Basic Memory executable selection is invalid"));
  }

  let mut paths: BTreeMap<String, (PathBuf, String)> = BTreeMap::new();
  for (label, key) in [
    ("repository", "repository"),
    ("public source", "public_source"),
    ("public mirror", "public_mirror"),
    ("dedicated state", "state_root"),
  ] {
    paths.insert(label.to_string(), (values[key].clone(), "directory".to_string()));
  }
  for path in &closure_paths {
    let kind = if path.is_dir() { "directory" } else { "file" };
    paths.insert(
      format!("closure {}", path.file_name().unwrap_or_default().to_string_lossy()),
      (path.clone(), kind.to_string()),
    );
  }
  let (mut sources, mountinfo, mut scratch) =
    capture_topology(&paths, &values["mount_executable"], &values["umount_executable"])?;
  let tail: Result<BTreeMap<String, (u64, u64, u32)>> = (|| {
    let mut executable_identities: BTreeMap<String, (u64, u64, u32)> = BTreeMap::new();
    for key in ["basic_memory", "bubblewrap", "runtime_python"] {
      let executable = &values[key];
      let root = store_root(executable, &store())?;
      let root_label = format!("closure {}", root.file_name().unwrap_or_default().to_string_lossy());
      let root_source = sources
        .get(&root_label)
        .ok_or_else(|| Error::message(format!("configured {key} is outside its validated closure root")))?;
      let relative = executable
        .strip_prefix(&root)
        .map_err(|_| Error::message(format!("configured {key} is outside its validated closure root")))?;
      let proc = format!("/proc/self/fd/{}/{}", root_source.fd, relative.to_string_lossy());
      let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc_flags::O_NOFOLLOW | libc_flags::O_CLOEXEC)
        .open(&proc)
        .map_err(Error::Io)?;
      let metadata = hooked_metadata(&file)?;
      if !metadata.is_file() || metadata.mode() & 0o111 == 0 {
        return Err(Error::message(format!(
          "configured {key} is not an executable regular file"
        )));
      }
      if descriptor_mount_id(file.as_raw_fd())? != root_source.mount_id {
        return Err(Error::message(format!(
          "configured {key} crossed an unvalidated mount boundary"
        )));
      }
      executable_identities.insert(
        key.to_string(),
        (metadata.dev(), metadata.ino(), metadata.mode() & 0o17_0000),
      );
    }
    let model_root = store_root(&values["model_cache"], &store())?;
    let model_label = format!(
      "closure {}",
      model_root.file_name().unwrap_or_default().to_string_lossy()
    );
    if !sources.contains_key(&model_label) {
      return Err(Error::message(
        "configured model_cache is outside its validated closure root",
      ));
    }
    Ok(executable_identities)
  })();
  let executable_identities = match tail {
    Ok(identities) => identities,
    Err(error) => {
      let _ = cleanup_sources(&mut sources, &mut scratch, &values["umount_executable"]);
      return Err(error);
    }
  };
  Ok(Validation {
    sources,
    closure: closure_paths
      .iter()
      .map(|path| path.to_string_lossy().into_owned())
      .collect(),
    mountinfo,
    executable_identities,
    scratch,
  })
}

/// The hidden CLI route that re-enters the public session helper pipeline
/// from the running app binary (the same self-exec pattern as
/// `--public-session-preparation`).
pub const HELPER_ROUTE: &str = "--public-session-helper";

/// The `main()` contract: strip the optional route marker, validate the
/// fixed broker namespace-handoff argv, run the launch, and fail closed to
/// stderr.
///
/// Exit zero only after the sandboxed server process has been exec'd in
/// place of this process.
pub fn helper_main(argv: &[String]) -> i32 {
  let mut rest = argv.to_vec();
  if rest.first().map(String::as_str) == Some(HELPER_ROUTE) {
    rest.remove(0);
  }
  let os_args: Vec<std::ffi::OsString> = rest.iter().map(std::ffi::OsString::from).collect();
  let outcome = parse_invocation(&os_args)
    .and_then(|(config, mount_fd, user_fd, uid, gid)| launch(&config, mount_fd, user_fd, uid, gid));
  match outcome {
    Ok(()) => 0,
    Err(error) => {
      eprintln!("public session helper failed closed: {error}");
      1
    }
  }
}

/// Validates the fixed argv and either execs Bubblewrap or fails closed.
#[allow(clippy::too_many_lines)] // bounded sequence; steps mirror the shell original
pub(super) fn launch(
  config_path: &Path,
  outer_mount_fd: RawFd,
  outer_user_fd: RawFd,
  operator_user: u32,
  operator_group: u32,
) -> Result<()> {
  let config = load_config(config_path)?;
  let mut sources: BTreeMap<String, Source> = BTreeMap::new();
  let mut scratch: Option<Scratch> = None;
  let mut execution_fd: Option<OwnedFd> = None;
  let mut outer_closed = false;
  let outcome = (|| -> Result<()> {
    assert_namespace(outer_mount_fd, outer_user_fd, operator_user, operator_group)?;
    let mount_executable = path_field(&config, "mount_executable")?;
    let (status, _, stderr) = run_bounded(
      &[
        mount_executable.to_string_lossy().into_owned(),
        "--make-rprivate".to_string(),
        "/".to_string(),
      ],
      COMMAND_TIMEOUT,
      &[],
    )?;
    if status != 0 {
      return Err(Error::message(format!(
        "mount propagation setup failed: {}",
        String::from_utf8_lossy(&stderr)
      )));
    }
    assert_private_propagation(&read_text_limited(
      Path::new("/proc/self/mountinfo"),
      MOUNTINFO_LIMIT,
      "mountinfo",
    )?)?;
    prepare_tmpfs_scratch(&mount_executable)?;
    let validation = validate(&config)?;
    sources = validation.sources;
    scratch = Some(validation.scratch);
    let mut argv = fixed_bwrap_argv(&config, &sources, &validation.closure, None)?;
    assert_captured_topology(&sources, &validation.mountinfo)?;
    single_threaded()?;
    let operand_labels: BTreeSet<String> = std::iter::once("public mirror".to_string())
      .chain(std::iter::once("dedicated state".to_string()))
      .chain(validation.closure.iter().map(|path| {
        format!(
          "closure {}",
          Path::new(path).file_name().unwrap_or_default().to_string_lossy()
        )
      }))
      .collect();
    let allowed_fds: BTreeSet<RawFd> = sources
      .iter()
      .filter(|(label, _)| operand_labels.contains(*label))
      .map(|(_, source)| source.fd)
      .collect();
    let fd_directory = OpenOptions::new()
      .read(true)
      .custom_flags(libc_flags::O_DIRECTORY | libc_flags::O_CLOEXEC)
      .open("/proc/self/fd")
      .map_err(Error::Io)?;
    for entry in std::fs::read_dir("/proc/self/fd").map_err(Error::Io)? {
      let entry = entry.map_err(Error::Io)?;
      let Ok(fd) = entry.file_name().to_string_lossy().parse::<RawFd>() else {
        continue;
      };
      if fd <= 2 || fd == fd_directory.as_raw_fd() || allowed_fds.contains(&fd) {
        continue;
      }
      if let Err(error) = syscalls::set_inheritable(fd, false)
        && error.raw_os_error() != Some(9)
      {
        return Err(Error::Io(error));
      }
    }
    drop(fd_directory);
    for (label, source) in &sources {
      syscalls::set_inheritable(source.fd, operand_labels.contains(label)).map_err(Error::Io)?;
    }
    syscalls::set_inheritable(outer_mount_fd, false).map_err(Error::Io)?;
    syscalls::set_inheritable(outer_user_fd, false).map_err(Error::Io)?;
    if read_text_limited(Path::new("/proc/self/mountinfo"), MOUNTINFO_LIMIT, "mountinfo")? != validation.mountinfo {
      return Err(Error::message("mount topology changed immediately before exec"));
    }
    for source in sources.values() {
      let file = source.keepalive.as_ref().expect("held source");
      let current = hooked_metadata(file)?;
      if (current.dev(), current.ino(), current.mode() & 0o17_0000) != source.identity
        || descriptor_mount_id(source.fd)? != source.mount_id
      {
        return Err(Error::message(format!(
          "{} source FD was replaced before exec",
          source.label
        )));
      }
    }
    for (key, identity) in &validation.executable_identities {
      let checked_fd = open_checked_executable(&config, key, &sources, Some(*identity))?;
      if key == "bubblewrap" {
        execution_fd = Some(checked_fd);
      } else {
        drop(checked_fd);
      }
    }
    let execution = execution_fd
      .as_ref()
      .ok_or_else(|| Error::message("validated Bubblewrap executable FD is absent"))?;
    let mirror_source = sources
      .get("public mirror")
      .ok_or_else(|| Error::message("public mirror source is absent from the launch plan"))?;
    let mirror_digest = bound_tree_digest(
      &Root::Fd(mirror_source.fd),
      &config["public_generation"],
      "public mirror",
    )?;
    if mirror_digest != config["public_mirror_sha256"] {
      return Err(Error::message(
        "public mirror changed after Basic Memory index preparation",
      ));
    }
    let state_source = sources
      .get("dedicated state")
      .ok_or_else(|| Error::message("state source is absent from the launch plan"))?;
    let state_digest = bound_tree_digest(
      &Root::Fd(state_source.fd),
      &config["public_generation"],
      "dedicated state",
    )?;
    if state_digest != config["state_digest"] {
      return Err(Error::message("dedicated Basic Memory state changed before spawn"));
    }
    argv[0] = format!("/proc/self/fd/{}", execution.as_raw_fd());
    // The outer namespace reference is only needed to establish this
    // helper's invocation context. It must not reach Bubblewrap or MCP.
    let _ = syscalls::close(outer_mount_fd);
    let _ = syscalls::close(outer_user_fd);
    outer_closed = true;
    let path_env = Path::new(&config["runtime_python"])
      .parent()
      .unwrap_or_else(|| Path::new(""))
      .to_string_lossy()
      .into_owned();
    exec_replace(
      Path::new(&argv[0]),
      &argv,
      &[("PATH", path_env.as_str()), ("LANG", "C")],
    )?;
    Err(Error::message("exec returned without replacing the helper"))
  })();
  let cleanup_outcome = {
    let umount = path_field(&config, "umount_executable");
    match (&mut scratch, umount) {
      (Some(scratch), Ok(umount)) => cleanup_sources(&mut sources, scratch, &umount),
      (Some(_), Err(error)) => Err(error),
      (None, _) => Ok(()),
    }
  };
  drop(execution_fd);
  if !outer_closed {
    let _ = syscalls::close(outer_mount_fd);
    let _ = syscalls::close(outer_user_fd);
  }
  match (outcome, cleanup_outcome) {
    (Err(primary), Err(cleanup_error)) => {
      eprintln!("source cleanup also failed: {cleanup_error}");
      Err(primary)
    }
    (Err(primary), Ok(())) => Err(primary),
    (Ok(()), Err(cleanup_error)) => Err(cleanup_error),
    (Ok(()), Ok(())) => Ok(()),
  }
}

/// Replaces the current process image with the given program.
pub(super) fn exec_replace(program: &Path, argv: &[String], env: &[(&str, &str)]) -> Result<()> {
  #[cfg(test)]
  if let Some(result) = hooks::exec_override(program, argv) {
    return result;
  }
  let mut command = Command::new(program);
  command
    .args(&argv[1..])
    .env_clear()
    .envs(env.iter().map(|(key, value)| (*key, *value)));
  let error = std::os::unix::process::CommandExt::exec(&mut command);
  Err(Error::Io(error))
}

/// Fails closed unless the helper still runs on a single thread.
pub(super) fn single_threaded() -> Result<()> {
  #[cfg(test)]
  if let Some(result) = hooks::single_thread_check_override() {
    return result;
  }
  let count = std::fs::read_dir("/proc/self/task").map_err(Error::Io)?.count();
  if count != 1 {
    return Err(Error::message("descriptor handoff requires a single-threaded helper"));
  }
  Ok(())
}
/// Test seams mirroring the Python suite's `mock.patch` targets.
#[cfg(test)]
pub(super) mod hooks {
  use {
    super::*,
    std::{
      cell::RefCell,
      collections::VecDeque,
    },
  };

  type BoundedOutcome = Result<(i32, Vec<u8>, Vec<u8>)>;
  type RunBoundedHook = dyn FnMut(&[String], f64, &[RawFd]) -> BoundedOutcome;
  type ReadFdHook = dyn FnMut(&File, usize) -> std::io::Result<Vec<u8>>;
  type DescriptorMountIdHook = dyn FnMut(RawFd) -> Result<u64>;
  type FstatErrorHook = dyn FnMut(RawFd) -> Option<std::io::Error>;
  type PostScanHook = dyn FnMut(&str);
  type AssertNamespaceHook = dyn FnMut(RawFd, RawFd, u32, u32) -> Result<()>;
  type AssertPropagationHook = dyn FnMut(&str) -> Result<()>;
  type PrepareTmpfsHook = dyn FnMut(&Path) -> Result<()>;
  type ValidateHook = dyn FnMut(&Config) -> Result<Validation>;
  type FixedBwrapHook =
    dyn FnMut(&Config, &BTreeMap<String, Source>, &[String], Option<&[&str]>) -> Result<Vec<String>>;
  type OpenCheckedHook =
    dyn FnMut(&Config, &str, &BTreeMap<String, Source>, Option<(u64, u64, u32)>) -> Result<OwnedFd>;
  type ExecHook = dyn FnMut(&Path, &[String]) -> Result<()>;
  type CleanupSourcesHook = dyn FnMut(&BTreeMap<String, Source>, &Scratch, &Path) -> Result<()>;
  type SingleThreadHook = dyn FnMut() -> Result<()>;
  type BoundTreeDigestHook = dyn FnMut(&str) -> Result<String>;

  thread_local! {
    static RUN_BOUNDED: RefCell<Option<Box<RunBoundedHook>>> =
        const { RefCell::new(None) };
    static READ_TEXT_QUEUE: RefCell<VecDeque<String>> = const { RefCell::new(VecDeque::new()) };
    static READ_FD: RefCell<Option<Box<ReadFdHook>>> =
        const { RefCell::new(None) };
      static DESCRIPTOR_MOUNT_ID: RefCell<Option<Box<DescriptorMountIdHook>>> =
          const { RefCell::new(None) };
      static OWNER_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
      static OPENED_FDS: RefCell<Vec<RawFd>> = const { RefCell::new(Vec::new()) };
      static FSTAT_ERROR: RefCell<Option<Box<FstatErrorHook>>> =
          const { RefCell::new(None) };
      static POST_SCAN: RefCell<Option<Box<PostScanHook>>> = const { RefCell::new(None) };
      static ASSERT_NAMESPACE: RefCell<Option<Box<AssertNamespaceHook>>> =
          const { RefCell::new(None) };
      static ASSERT_PRIVATE_PROPAGATION: RefCell<Option<Box<AssertPropagationHook>>> =
          const { RefCell::new(None) };
      static PREPARE_TMPFS_SCRATCH: RefCell<Option<Box<PrepareTmpfsHook>>> =
          const { RefCell::new(None) };
      static VALIDATE: RefCell<Option<Box<ValidateHook>>> =
          const { RefCell::new(None) };
      static FIXED_BWRAP_ARGV: RefCell<Option<Box<FixedBwrapHook>>> =
          const { RefCell::new(None) };
      static OPEN_CHECKED_EXECUTABLE: RefCell<Option<Box<OpenCheckedHook>>> =
          const { RefCell::new(None) };
      static EXEC: RefCell<Option<Box<ExecHook>>> =
          const { RefCell::new(None) };
      static CLEANUP_SOURCES: RefCell<Option<Box<CleanupSourcesHook>>> =
          const { RefCell::new(None) };
      static SINGLE_THREAD_CHECK: RefCell<Option<Box<SingleThreadHook>>> =
          const { RefCell::new(None) };
      static BOUND_TREE_DIGEST: RefCell<Option<Box<BoundTreeDigestHook>>> =
          const { RefCell::new(None) };
  }

  pub(super) fn set_run_bounded(hook: Box<RunBoundedHook>) {
    RUN_BOUNDED.with(|cell| *cell.borrow_mut() = Some(hook));
  }

  pub(super) fn run_bounded_override(argv: &[String], timeout: f64, pass_fds: &[RawFd]) -> Option<BoundedOutcome> {
    RUN_BOUNDED.with(|cell| {
      let mut borrowed = cell.borrow_mut();
      borrowed.as_mut().map(|hook| hook(argv, timeout, pass_fds))
    })
  }

  pub(super) fn push_read_text(scripted: String) {
    READ_TEXT_QUEUE.with(|cell| cell.borrow_mut().push_back(scripted));
  }

  pub(super) fn read_text_override() -> Option<Result<String>> {
    READ_TEXT_QUEUE.with(|cell| cell.borrow_mut().pop_front()).map(Ok)
  }

  pub(super) fn set_read_fd(hook: Box<ReadFdHook>) {
    READ_FD.with(|cell| *cell.borrow_mut() = Some(hook));
  }

  pub(super) fn read_fd_override(file: &File, want: usize) -> Option<std::io::Result<Vec<u8>>> {
    READ_FD.with(|cell| {
      let mut borrowed = cell.borrow_mut();
      borrowed.as_mut().map(|hook| hook(file, want))
    })
  }

  pub(super) fn set_descriptor_mount_id(hook: Box<DescriptorMountIdHook>) {
    DESCRIPTOR_MOUNT_ID.with(|cell| *cell.borrow_mut() = Some(hook));
  }

  pub(super) fn descriptor_mount_id_override(fd: RawFd) -> Option<Result<u64>> {
    DESCRIPTOR_MOUNT_ID.with(|cell| {
      let mut borrowed = cell.borrow_mut();
      borrowed.as_mut().map(|hook| hook(fd))
    })
  }

  pub(super) fn record_owner_call() {
    OWNER_CALLS.with(|calls| calls.set(calls.get() + 1));
  }

  pub(super) fn owner_calls() -> usize {
    OWNER_CALLS.with(std::cell::Cell::get)
  }

  pub(super) fn record_open(fd: RawFd) {
    OPENED_FDS.with(|cell| cell.borrow_mut().push(fd));
  }

  pub(super) fn opened_fds() -> Vec<RawFd> {
    OPENED_FDS.with(|cell| cell.borrow().clone())
  }

  pub(super) fn set_fstat_error(hook: Box<FstatErrorHook>) {
    FSTAT_ERROR.with(|cell| *cell.borrow_mut() = Some(hook));
  }

  pub(super) fn fstat_error_override(fd: RawFd) -> Option<std::io::Error> {
    FSTAT_ERROR.with(|cell| {
      let mut borrowed = cell.borrow_mut();
      borrowed.as_mut().and_then(|hook| hook(fd))
    })
  }

  pub(super) fn set_post_scan(hook: Box<PostScanHook>) {
    POST_SCAN.with(|cell| *cell.borrow_mut() = Some(hook));
  }

  pub(super) fn post_scan(relative: &str) {
    POST_SCAN.with(|cell| {
      let mut borrowed = cell.borrow_mut();
      if let Some(hook) = borrowed.as_mut() {
        hook(relative);
      }
    });
  }

  pub(super) fn set_assert_namespace(hook: Box<AssertNamespaceHook>) {
    ASSERT_NAMESPACE.with(|cell| *cell.borrow_mut() = Some(hook));
  }

  pub(super) fn assert_namespace_override(mount_fd: RawFd, user_fd: RawFd, uid: u32, gid: u32) -> Option<Result<()>> {
    ASSERT_NAMESPACE.with(|cell| {
      let mut borrowed = cell.borrow_mut();
      borrowed.as_mut().map(|hook| hook(mount_fd, user_fd, uid, gid))
    })
  }

  pub(super) fn set_assert_private_propagation(hook: Box<AssertPropagationHook>) {
    ASSERT_PRIVATE_PROPAGATION.with(|cell| *cell.borrow_mut() = Some(hook));
  }

  pub(super) fn assert_private_propagation_override(mountinfo: &str) -> Option<Result<()>> {
    ASSERT_PRIVATE_PROPAGATION.with(|cell| {
      let mut borrowed = cell.borrow_mut();
      borrowed.as_mut().map(|hook| hook(mountinfo))
    })
  }

  pub(super) fn set_prepare_tmpfs_scratch(hook: Box<PrepareTmpfsHook>) {
    PREPARE_TMPFS_SCRATCH.with(|cell| *cell.borrow_mut() = Some(hook));
  }

  pub(super) fn prepare_tmpfs_scratch_override(mount_executable: &Path) -> Option<Result<()>> {
    PREPARE_TMPFS_SCRATCH.with(|cell| {
      let mut borrowed = cell.borrow_mut();
      borrowed.as_mut().map(|hook| hook(mount_executable))
    })
  }

  pub(super) fn set_validate(hook: Box<ValidateHook>) {
    VALIDATE.with(|cell| *cell.borrow_mut() = Some(hook));
  }

  pub(super) fn validate_override(config: &Config) -> Option<Result<Validation>> {
    VALIDATE.with(|cell| {
      let mut borrowed = cell.borrow_mut();
      borrowed.as_mut().map(|hook| hook(config))
    })
  }

  pub(super) fn set_fixed_bwrap_argv(hook: Box<FixedBwrapHook>) {
    FIXED_BWRAP_ARGV.with(|cell| *cell.borrow_mut() = Some(hook));
  }

  pub(super) fn fixed_bwrap_argv_override(
    config: &Config,
    sources: &BTreeMap<String, Source>,
    closure: &[String],
    preparation_command: Option<&[&str]>,
  ) -> Option<Result<Vec<String>>> {
    FIXED_BWRAP_ARGV.with(|cell| {
      let mut borrowed = cell.borrow_mut();
      borrowed
        .as_mut()
        .map(|hook| hook(config, sources, closure, preparation_command))
    })
  }

  pub(super) fn set_open_checked_executable(hook: Box<OpenCheckedHook>) {
    OPEN_CHECKED_EXECUTABLE.with(|cell| *cell.borrow_mut() = Some(hook));
  }

  pub(super) fn open_checked_executable_override(
    config: &Config,
    key: &str,
    sources: &BTreeMap<String, Source>,
    expected_identity: Option<(u64, u64, u32)>,
  ) -> Option<Result<OwnedFd>> {
    OPEN_CHECKED_EXECUTABLE.with(|cell| {
      let mut borrowed = cell.borrow_mut();
      borrowed
        .as_mut()
        .map(|hook| hook(config, key, sources, expected_identity))
    })
  }

  pub(super) fn set_exec(hook: Box<ExecHook>) {
    EXEC.with(|cell| *cell.borrow_mut() = Some(hook));
  }

  pub(super) fn exec_override(program: &Path, argv: &[String]) -> Option<Result<()>> {
    EXEC.with(|cell| {
      let mut borrowed = cell.borrow_mut();
      borrowed.as_mut().map(|hook| hook(program, argv))
    })
  }

  pub(super) fn set_cleanup_sources(hook: Box<CleanupSourcesHook>) {
    CLEANUP_SOURCES.with(|cell| *cell.borrow_mut() = Some(hook));
  }

  pub(super) fn cleanup_sources_override(
    sources: &BTreeMap<String, Source>,
    scratch: &Scratch,
    umount_executable: &Path,
  ) -> Option<Result<()>> {
    CLEANUP_SOURCES.with(|cell| {
      let mut borrowed = cell.borrow_mut();
      borrowed.as_mut().map(|hook| hook(sources, scratch, umount_executable))
    })
  }

  pub(super) fn set_single_thread_check(hook: Box<SingleThreadHook>) {
    SINGLE_THREAD_CHECK.with(|cell| *cell.borrow_mut() = Some(hook));
  }

  pub(super) fn single_thread_check_override() -> Option<Result<()>> {
    SINGLE_THREAD_CHECK.with(|cell| {
      let mut borrowed = cell.borrow_mut();
      borrowed.as_mut().map(|hook| hook())
    })
  }

  pub(super) fn set_bound_tree_digest(hook: Box<BoundTreeDigestHook>) {
    BOUND_TREE_DIGEST.with(|cell| *cell.borrow_mut() = Some(hook));
  }

  pub(super) fn bound_tree_digest_override(label: &str) -> Option<Result<String>> {
    BOUND_TREE_DIGEST.with(|cell| {
      let mut borrowed = cell.borrow_mut();
      borrowed.as_mut().map(|hook| hook(label))
    })
  }
}

#[cfg(test)]
#[path = "public_session_helper_tests.rs"]
mod tests;
