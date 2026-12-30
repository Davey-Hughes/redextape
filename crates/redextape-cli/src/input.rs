//! Where source text comes from and where it goes back to.
//!
//! Every failure a real invocation can hit lives here — a missing file, a directory where a file was
//! expected, bytes that are not UTF-8 — because each has to produce a message and an exit code rather
//! than a panic. The crate denies `unwrap`, and this is the module that would otherwise want one.
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// One resolved input.
pub enum Input {
    Path(PathBuf),
    Stdin,
}

/// Why an input could not be read. `Display` is the message the user sees on stderr.
pub enum InputError {
    Io { label: String, err: std::io::Error },
    NotUtf8 { label: String },
}

impl fmt::Display for InputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InputError::Io { label, err } => write!(f, "cannot read `{label}`: {err}"),
            InputError::NotUtf8 { label } => write!(f, "`{label}` is not valid UTF-8"),
        }
    }
}

impl Input {
    /// `-` is standard input. Everything else is a path, including a path that does not exist — that
    /// is `read`'s problem to report, not this function's to guess at.
    #[must_use]
    pub fn from_arg(p: &Path) -> Self {
        if p.as_os_str() == "-" { Input::Stdin } else { Input::Path(p.to_path_buf()) }
    }

    /// What a diagnostic calls this input.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Input::Path(p) => p.display().to_string(),
            Input::Stdin => "<stdin>".to_string(),
        }
    }

    /// Read the whole input as UTF-8.
    ///
    /// # Errors
    ///
    /// `InputError::Io` if the path cannot be opened or read (missing, a directory, unreadable), and
    /// `InputError::NotUtf8` if the bytes are not valid UTF-8. A source file is text; decoding it
    /// lossily would hand the parser bytes the author never wrote.
    pub fn read(&self) -> Result<String, InputError> {
        let label = self.label();
        let mut bytes = Vec::new();
        match self {
            Input::Stdin => {
                std::io::stdin().read_to_end(&mut bytes).map_err(|err| InputError::Io { label: label.clone(), err })?;
            }
            Input::Path(p) => {
                bytes = std::fs::read(p).map_err(|err| InputError::Io { label: label.clone(), err })?;
            }
        }
        String::from_utf8(bytes).map_err(|_| InputError::NotUtf8 { label })
    }
}

/// Replace `path`'s contents, atomically.
///
/// **`path` is taken literally: no symlink is followed.** If `path` names a symlink, the LINK
/// itself is what gets replaced — the sibling temporary is created next to the link, and the
/// rename lands a fresh regular file at the link's own name, leaving whatever the link used to
/// point at untouched. A caller that wants a symlinked target's real file rewritten in place,
/// with the link left standing, must resolve `path` (e.g. `Path::canonicalize`) before calling
/// this function; `fmt::one` and `write_output` need that and each does it there, so this
/// primitive can stay a literal "replace exactly this path" operation.
///
/// Write a sibling temporary and rename over the target. A formatter killed between opening and
/// closing a file must not leave a truncated source file behind, and rename within one directory is
/// the cheapest guarantee against that. The temporary is a sibling rather than in the system temp
/// directory because rename across filesystems is not atomic and may not be permitted at all.
///
/// The temporary's name is `temp_path`'s, which carries this process's id, so two `redextape fmt` runs racing on the
/// same file do not collide. It is opened with `create_new` (`O_EXCL` on Unix) so a file or symlink already at that
/// path is refused rather than followed or truncated. Before the rename, the temporary takes the target's permissions
/// (when the target exists), so replacing a `0600` file does not widen it, and under `executable` whoever may then
/// read it may run it too. If anything fails after the temporary is created, it is removed before the original error
/// is returned; a failure to create it in the first place leaves nothing to remove.
///
/// Nothing is synced to disk: the guarantee is against a killed process, not a system crash, and `fmt`
/// would pay for a sync on every file it is given.
///
/// Permission semantics follow from the mechanism, in both directions. A target file with no write
/// bit of its own (e.g. `0444`) IS still replaced: the rename swaps the directory entry rather than
/// writing through the existing inode, so the target's own permissions never come into play — only
/// the temporary's, which are freshly created and then widened to match the target's mode (see
/// `fill_temp`). Conversely, a perfectly writable target in a directory that itself denies write
/// (e.g. `0555`) is refused: creating the sibling temporary requires a directory entry to be added,
/// which needs write permission on the DIRECTORY, not the file.
///
/// # Errors
///
/// Any `std::io::Error` from creating, writing or renaming the temporary.
pub fn write_atomic(path: &Path, contents: &[u8], executable: bool) -> std::io::Result<()> {
    let tmp = temp_path(path);

    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    let filled = fill_temp(&mut file, path, contents, executable);
    drop(file);

    if let Err(err) = filled {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }

    if let Err(err) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }

    Ok(())
}

/// The longest file name most file systems take, in bytes.
const MAX_FILE_NAME: usize = 255;

/// The sibling temporary `write_atomic` writes `path` through: `path`'s file name, then a suffix with this
/// process's id. A process killed before the rename leaves it behind, and the name says whose it is.
///
/// A name too long to take the suffix is cut short, and a hash of the whole of it tells apart the
/// temporaries of names that are cut to the same start.
pub(crate) fn temp_path(path: &Path) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path.file_name().unwrap_or_default();
    let mut suffix = format!(".redextape-tmp.{}", std::process::id());
    let mut temp = name.to_os_string();
    if name.len() + suffix.len() > MAX_FILE_NAME {
        let mut hash = std::hash::DefaultHasher::new();
        name.hash(&mut hash);
        suffix = format!("{suffix}.{:016x}", hash.finish());
        temp = name_start(name, MAX_FILE_NAME - suffix.len());
    }
    temp.push(suffix);
    dir.join(temp)
}

/// As much of the start of `name` as fits in `room` bytes, not ending partway through a character. The bytes
/// of a name need not be UTF-8, and those that are not are kept as they are.
#[cfg(unix)]
fn name_start(name: &OsStr, room: usize) -> OsString {
    use std::os::unix::ffi::OsStrExt;
    let bytes = name.as_bytes();
    // A character is at most four bytes, all but the first of the form `10xxxxxx`.
    let starts_character = |&at: &usize| bytes.get(at).is_none_or(|byte| byte & 0xC0 != 0x80);
    let end = (room.saturating_sub(3)..=room).rev().find(starts_character).unwrap_or(room);
    OsStr::from_bytes(&bytes[..end.min(bytes.len())]).to_os_string()
}

#[cfg(not(unix))]
fn name_start(name: &OsStr, room: usize) -> OsString {
    let name = name.to_string_lossy();
    let fits = name.char_indices().take_while(|(at, c)| at + c.len_utf8() <= room);
    fits.map(|(_, c)| c).collect::<String>().into()
}

/// What this process's standard output is open on, or `None` if the system can't say.
#[cfg(unix)]
fn standard_output() -> Option<std::fs::Metadata> {
    use std::os::fd::AsFd;
    let stdout = std::io::stdout().as_fd().try_clone_to_owned().ok()?;
    std::fs::File::from(stdout).metadata().ok()
}

#[cfg(not(unix))]
fn standard_output() -> Option<std::fs::Metadata> {
    None
}

/// Whether `a` and `b` describe one file, pipe or device.
#[cfg(unix)]
fn same_file(a: &std::fs::Metadata, b: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    (a.dev(), a.ino()) == (b.dev(), b.ino())
}

#[cfg(not(unix))]
fn same_file(_a: &std::fs::Metadata, _b: &std::fs::Metadata) -> bool {
    false
}

/// Whether `at`, an entry of the table of open files `table`, is a descriptor of standard output's own file, pipe
/// or device. `found` is what `stat` says of `at`, and `stdout` describes standard output.
///
/// Where `/dev/fd` is a real directory, as on macOS, `stat` of a regular file's entry gives the device number of
/// `/dev` and not the file's, so it can't tell which file it is. Entry 1 is standard output by definition. Any
/// other is asked through a handle on it, and is taken for another file if the file's permissions or the
/// descriptor's mode forbid that open.
fn leads_to_standard_output(at: &Path, table: &Path, found: &std::fs::Metadata, stdout: &std::fs::Metadata) -> bool {
    if table != Path::new("/dev/fd") || !found.is_file() {
        return same_file(found, stdout);
    }
    // Read as a number, since `01` names the same descriptor.
    let entry = at.file_name().and_then(|name| name.to_str()?.parse::<u32>().ok());
    let by_handle = || std::fs::OpenOptions::new().write(true).open(at)?.metadata();
    entry == Some(1) || by_handle().is_ok_and(|file| same_file(&file, stdout))
}

/// Write `contents` to `path`, the output file a user named, where `out` is standard output.
///
/// `path` is followed one symlink at a time, so that a link stays a link and what it names is written. What
/// that is decides how:
///
/// - Standard output by a descriptor's name, such as `/dev/stdout`, is written through `out`.
/// - Any other regular file by a descriptor's name, such as `/dev/fd/3`, is refused. Whoever opened it may
///   still be writing: a rename would leave them a file with no name, and a second `open` would write over them.
/// - Any other regular file, or nothing, is replaced or created as `write_atomic` does it, `executable` included.
/// - Anything else, such as a FIFO or a device, is opened and written: a rename would replace it.
///
/// # Errors
///
/// Any `std::io::Error` from following `path`, a loop of links included; from writing `out`, a pipe or a
/// device; or from `write_atomic`, which has to create a file in the target's directory.
pub fn write_output(path: &Path, contents: &[u8], executable: bool, out: &mut impl Write) -> std::io::Result<()> {
    let mut at = path.to_path_buf();
    loop {
        // Asked of every link, since it is the call that refuses a loop, which `read_link` would go round.
        let found = match std::fs::metadata(&at) {
            Ok(meta) => Some(meta),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        // What such a link reads as need not be a path: a pipe's is `pipe:[1234]`.
        let table = descriptor_table(&at);
        if table.is_none()
            && let Ok(next) = std::fs::read_link(&at)
        {
            at = at.parent().unwrap_or(Path::new("")).join(next);
            continue;
        }
        return match (found, table) {
            (Some(meta), Some(table))
                if standard_output().is_some_and(|stdout| leads_to_standard_output(&at, &table, &meta, &stdout)) =>
            {
                out.write_all(contents)?;
                out.flush()
            }
            (Some(meta), _) if !meta.is_file() => {
                std::fs::OpenOptions::new().write(true).open(&at)?.write_all(contents)
            }
            (Some(_), Some(_)) => {
                Err(std::io::Error::other("it is a file that is already open; redirect standard output to it"))
            }
            _ => write_atomic(&at, contents, executable),
        };
    }
}

/// The directory of `path`, resolved, when that is a process's table of open files: `path` is `/dev/fd/N` or
/// `/proc/PID/fd/N`, by any spelling of the directory.
fn descriptor_table(path: &Path) -> Option<PathBuf> {
    // `join` makes the parent of a bare name the directory it is in, not the empty path.
    let table = path.parent()?.join(".").canonicalize().ok()?;
    let holds_descriptors = table == Path::new("/dev/fd") || (table.starts_with("/proc") && table.ends_with("fd"));
    holds_descriptors.then_some(table)
}

/// Write `contents` into the freshly created `file`, then — if `target` already exists — copy its
/// permissions onto `file` so the eventual rename does not widen them — then make it `executable`.
fn fill_temp(file: &mut std::fs::File, target: &Path, contents: &[u8], executable: bool) -> std::io::Result<()> {
    file.write_all(contents)?;
    if let Ok(meta) = std::fs::metadata(target) {
        file.set_permissions(meta.permissions())?;
    }
    if executable { let_readers_execute(file) } else { Ok(()) }
}

/// Give `file`'s owner, group and others permission to execute it wherever they have permission to read it.
#[cfg(unix)]
fn let_readers_execute(file: &std::fs::File) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mut permissions = file.metadata()?.permissions();
    let mode = permissions.mode();
    permissions.set_mode(mode | (mode & 0o444) >> 2);
    file.set_permissions(permissions)
}

#[cfg(not(unix))]
fn let_readers_execute(_file: &std::fs::File) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn a_single_dash_means_standard_input() {
        assert!(matches!(Input::from_arg(Path::new("-")), Input::Stdin));
        assert!(matches!(Input::from_arg(Path::new("a.rxt")), Input::Path(_)));
    }

    #[test]
    fn stdin_is_labelled_so_a_diagnostic_can_name_it() {
        assert_eq!(Input::Stdin.label(), "<stdin>");
        assert_eq!(Input::from_arg(Path::new("a.rxt")).label(), "a.rxt");
    }

    #[test]
    fn a_missing_file_is_an_error_and_not_a_panic() {
        let e = Input::from_arg(Path::new("does/not/exist.rxt")).read().unwrap_err();
        assert!(e.to_string().contains("does/not/exist.rxt"), "the message names the file: {e}");
    }

    #[test]
    fn a_directory_is_an_error_and_not_a_panic() {
        let e = Input::from_arg(Path::new(".")).read().unwrap_err();
        assert_ne!(e.to_string(), "");
    }

    #[test]
    fn non_utf8_bytes_are_reported_rather_than_lossily_decoded() {
        let dir = redextape_test_support::ScratchDir::new("input-nonutf8").unwrap();
        let p = dir.join("bad.rxt");
        std::fs::write(&p, [0xff, 0xfe, 0x00]).unwrap();
        let e = Input::from_arg(&p).read().unwrap_err();
        assert!(e.to_string().contains("not valid UTF-8"), "got {e}");
    }

    #[test]
    fn an_atomic_write_replaces_the_file_contents() {
        let dir = redextape_test_support::ScratchDir::new("input-atomic").unwrap();
        let p = dir.join("out.rxt");
        std::fs::write(&p, "old").unwrap();
        write_atomic(&p, b"new", false).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "new");
    }

    // The previous test only pins the end state, which a plain `std::fs::write` would also satisfy.
    // Rename replaces the directory entry with a new inode; an in-place write would truncate and
    // rewrite the *same* inode. Unix-only because inode identity is a Unix concept — there is no
    // portable equivalent to assert.
    #[cfg(unix)]
    #[test]
    fn an_atomic_write_goes_through_a_rename_rather_than_truncating_in_place() {
        use std::os::unix::fs::MetadataExt;

        let dir = redextape_test_support::ScratchDir::new("input-atomic-inode").unwrap();
        let p = dir.join("out.rxt");
        std::fs::write(&p, "old").unwrap();
        let before = std::fs::metadata(&p).unwrap().ino();

        write_atomic(&p, b"new", false).unwrap();

        let after = std::fs::metadata(&p).unwrap().ino();
        assert_ne!(before, after, "write_atomic should replace the file via rename, not truncate it in place");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "new");
    }

    // `0444` stays without write permission, and `0200` gives nobody anything to execute.
    #[cfg(unix)]
    #[test]
    fn an_executable_write_lets_whoever_may_read_the_file_run_it() {
        use std::os::unix::fs::PermissionsExt;

        let dir = redextape_test_support::ScratchDir::new("input-atomic-executable").unwrap();
        let p = dir.join("prog");
        write_atomic(&p, b"new", true).unwrap();
        let mode = || std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
        let created = mode();
        assert_eq!((created & 0o444) >> 2, created & 0o111, "a new file: {created:o}");
        assert_ne!(created & 0o100, 0, "a new file: {created:o}");
        for (old, new) in [(0o644, 0o755), (0o640, 0o750), (0o600, 0o700), (0o444, 0o555), (0o200, 0o200)] {
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(old)).unwrap();
            write_atomic(&p, b"newer", true).unwrap();
            assert_eq!(mode(), new, "over {old:o}");
        }
    }

    // A source file that was privately-permissioned before `fmt` touched it must come out with
    // the same permissions, not the process umask's default. Unix-specific — permission bits are a
    // Unix concept.
    #[cfg(unix)]
    #[test]
    fn an_atomic_write_preserves_the_target_s_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let dir = redextape_test_support::ScratchDir::new("input-atomic-perms").unwrap();
        let p = dir.join("out.rxt");
        std::fs::write(&p, "old").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();

        write_atomic(&p, b"new", false).unwrap();

        let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "write_atomic must not widen the target's permissions");
    }

    // The temporary's name is deterministic (the target's file name plus this process's id), so it is
    // predictable — but `create_new` (`O_EXCL`) must still refuse a path that already exists, symlink
    // included, rather than following it. Plant the symlink at exactly the path `write_atomic` will use
    // (`temp_path` gives it, in this process as in that call), pointing at a "victim" file that must
    // never be touched.
    #[cfg(unix)]
    #[test]
    fn write_atomic_refuses_to_follow_a_symlink_planted_at_the_temp_path() {
        let dir = redextape_test_support::ScratchDir::new("input-atomic-symlink").unwrap();
        let target = dir.join("out.rxt");
        std::fs::write(&target, "old").unwrap();
        let victim = dir.join("victim.txt");
        std::fs::write(&victim, "victim-untouched").unwrap();

        let tmp = temp_path(&target);
        std::os::unix::fs::symlink(&victim, &tmp).unwrap();

        let result = write_atomic(&target, b"new", false);
        assert!(result.is_err(), "a pre-existing temp path must not be silently written through");
        assert_eq!(
            std::fs::read_to_string(&victim).unwrap(),
            "victim-untouched",
            "the symlink target must be untouched"
        );
    }

    // If the write succeeds but the rename fails, the temporary must not be left behind. Force
    // the rename to fail portably-within-Unix by making the destination an existing, non-empty
    // directory — renaming a regular file onto that is refused by the OS.
    #[test]
    fn a_failed_rename_does_not_leave_the_temporary_behind() {
        let dir = redextape_test_support::ScratchDir::new("input-atomic-rename-fails").unwrap();
        let target = dir.join("out.rxt");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("occupant"), "keeps the directory non-empty").unwrap();

        let result = write_atomic(&target, b"new", false);
        assert!(result.is_err(), "renaming a file onto an existing non-empty directory should fail");

        let tmp = temp_path(&target);
        assert!(!tmp.exists(), "the temporary should be removed after a failed rename");
    }

    // A file name may be as long as the file system allows, 255 bytes on most, so the temporary
    // cannot be that name with a suffix. No temporary is left beside it either.
    #[test]
    fn an_atomic_write_replaces_a_file_whose_name_is_as_long_as_a_name_can_be() {
        let dir = redextape_test_support::ScratchDir::new("input-atomic-long-name").unwrap();
        let name = format!("{}.rxt", "n".repeat(251));
        let p = dir.join(&name);
        std::fs::write(&p, "old").unwrap();

        write_atomic(&p, b"new", false).unwrap();

        assert_eq!(std::fs::read_to_string(&p).unwrap(), "new");
        let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(left, [name.as_str()]);
    }

    /// A directory for the tests of `leads_to_standard_output`, holding `out.txt`, the file standard output is taken
    /// to go to, `3`, a second name for it, and `4`, another file; and what `stat` says of `out.txt` and of `4`.
    /// The entries are ordinary files, so that Linux can run the rule for a `/dev/fd` it does not have.
    #[cfg(unix)]
    fn open_files(name: &str) -> (redextape_test_support::ScratchDir, std::fs::Metadata, std::fs::Metadata) {
        let dir = redextape_test_support::ScratchDir::new(name).unwrap();
        std::fs::write(dir.join("out.txt"), "out").unwrap();
        std::fs::hard_link(dir.join("out.txt"), dir.join("3")).unwrap();
        std::fs::write(dir.join("4"), "other").unwrap();
        let stdout = std::fs::metadata(dir.join("out.txt")).unwrap();
        let other = std::fs::metadata(dir.join("4")).unwrap();
        (dir, stdout, other)
    }

    // Nothing is at these paths, so an answer that needed an open would be no.
    #[cfg(unix)]
    #[test]
    fn entry_1_of_dev_fd_is_standard_output_by_its_number() {
        let (dir, stdout, other) = open_files("input-entry-1");
        let is_it = |entry| leads_to_standard_output(&dir.join(entry), Path::new("/dev/fd"), &other, &stdout);
        for (entry, want) in [("1", true), ("01", true), ("11", false), ("5", false)] {
            assert_eq!(is_it(entry), want, "{entry}");
            assert!(!dir.join(entry).exists(), "{entry} is not created");
        }
    }

    // `found` is wrong on purpose, as `stat` can be there.
    #[cfg(unix)]
    #[test]
    fn another_entry_of_dev_fd_is_known_by_its_handle_and_not_by_stat() {
        let (dir, stdout, other) = open_files("input-entry-handle");
        let table = Path::new("/dev/fd");
        assert!(leads_to_standard_output(&dir.join("3"), table, &other, &stdout));
        assert!(!leads_to_standard_output(&dir.join("4"), table, &stdout, &stdout));
        for (file, kept) in [("out.txt", "out"), ("4", "other")] {
            assert_eq!(std::fs::read_to_string(dir.join(file)).unwrap(), kept, "{file} is not truncated");
        }
    }

    // An open there would be a new open of the file, which its permissions may forbid.
    #[cfg(unix)]
    #[test]
    fn an_entry_of_proc_is_known_by_stat_and_not_opened() {
        let (dir, stdout, other) = open_files("input-entry-proc");
        let table = Path::new("/proc/self/fd");
        assert!(leads_to_standard_output(&dir.join("absent"), table, &stdout, &stdout));
        assert!(!leads_to_standard_output(&dir.join("3"), table, &other, &stdout));
    }

    // Someone who finds the temporary of a killed run has to be able to tell which file it was for.
    #[test]
    fn a_temporary_is_named_after_its_target_when_the_name_leaves_room() {
        let suffix = format!(".redextape-tmp.{}", std::process::id());
        let longest = "n".repeat(MAX_FILE_NAME - suffix.len());
        for name in ["out.rxt", "π.rxt", longest.as_str()] {
            let want = Path::new("dir").join(format!("{name}{suffix}"));
            assert_eq!(temp_path(&Path::new("dir").join(name)), want);
        }
    }

    // Two targets of one directory may differ only past the cut.
    #[test]
    fn a_temporary_keeps_the_start_of_a_name_with_no_room_for_the_suffix() {
        let suffix = format!(".redextape-tmp.{}", std::process::id());
        let room = MAX_FILE_NAME - suffix.len() - ".0123456789abcdef".len();
        for (c, kept) in [("n", room), ("é", room / 2), ("€", room / 3), ("𝟙", room / 4)] {
            let start = c.repeat(MAX_FILE_NAME / c.len() - 1);
            let names = [format!("{start}1"), format!("{start}2")];
            let temps = names.map(|name| {
                assert!(name.len() + suffix.len() > MAX_FILE_NAME, "{name} must not have room");
                let temp = temp_path(Path::new(&name)).into_os_string().into_string().unwrap();
                assert!(temp.len() <= MAX_FILE_NAME, "{temp} is {} bytes", temp.len());
                assert!(temp.starts_with(&format!("{}{suffix}.", c.repeat(kept))), "{temp} keeps {kept} of `{c}`");
                temp
            });
            assert_ne!(temps[0], temps[1]);
        }
    }

    // `FF` begins no character and `80` only continues one, so there is no character to cut at.
    #[cfg(unix)]
    #[test]
    fn a_temporary_keeps_the_bytes_of_a_name_that_is_not_utf_8() {
        use std::os::unix::ffi::OsStrExt;

        let suffix = format!(".redextape-tmp.{}", std::process::id());
        let room = MAX_FILE_NAME - suffix.len() - ".0123456789abcdef".len();
        for byte in [0xFF, 0x80] {
            let short = [byte; 4];
            let temp = temp_path(Path::new(OsStr::from_bytes(&short)));
            assert_eq!(temp.as_os_str().as_bytes(), [&short, suffix.as_bytes()].concat());

            let long = [byte; MAX_FILE_NAME];
            let temp = temp_path(Path::new(OsStr::from_bytes(&long)));
            let kept = [&long[..room], suffix.as_bytes(), b"."].concat();
            assert!(temp.as_os_str().as_bytes().starts_with(&kept), "{temp:?}");
            assert_eq!(temp.as_os_str().len(), MAX_FILE_NAME);
        }
    }

    // A weakened `starts_with('-')` check would wrongly route `-foo` and `--` to stdin. Only an exact
    // `-` is stdin; everything else, including other dash-leading strings and a dash with a leading
    // path component, is a path.
    #[test]
    fn only_a_lone_dash_means_standard_input() {
        assert!(matches!(Input::from_arg(Path::new("-")), Input::Stdin));
        assert!(matches!(Input::from_arg(Path::new("-foo")), Input::Path(_)));
        assert!(matches!(Input::from_arg(Path::new("--")), Input::Path(_)));
        assert!(matches!(Input::from_arg(Path::new("./-")), Input::Path(_)));
    }
}
