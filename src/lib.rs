//! The nostr layer (44.4.0): code shared between the bins that speak it.
//!
//! `kuma` the system tool does not link any of this; the layer's daemon
//! (`kuma-nostrd`) and CLI (`kuma-nostr`) do. It lives as a library so
//! those bins hold one compiled copy of the vault and its key handling,
//! and so the offline test suite for the pure parts runs here, where the
//! daemons that consume it cannot quietly diverge from what was proven.
//!
//! What is here is deliberately narrow: the vault (a gate-style lock over
//! the Secret Service) and the key import/decode surface. The transport,
//! the policy engine and the socket protocol are daemon concerns and will
//! live beside the daemon when they arrive; what forced their hand into a
//! library was the vault, which both binaries must agree on down to the
//! byte format of what the keyring holds.

pub mod nostr;
pub mod relay;
pub mod wake;

use std::io::Write as _;
use std::path::Path;

/// Write `text` to `file` privately and atomically: created at 0600,
/// renamed into place, never following a symlink. The nostr state
/// files and, through `write_private_for`, `kuma.lock` — the lock's digest is
/// interpolated into `FROM name@…`, so a tampered lock is a build
/// injection, and a lock a reader saw half-written is a rebuild
/// nobody asked for.
///
/// The file is *created* at 0600 rather than written-then-chmodded:
/// `std::fs::write` materializes at umask width and only narrows after,
/// a window an inotify watcher can open through and hold past the
/// chmod (an open fd keeps its read across the rename). create_new is
/// also O_EXCL, which refuses to follow a link planted at the tmp
/// name, and the sync makes the rename mean what it says across a
/// power cut. The state dir is tightened as well as created — a dir
/// made by the pre-0600 daemon is 0755, and 0600 files inside a
/// world-traversable dir are enumerated, readably named, even when
/// their bytes are closed. `pub`, not `pub(crate)`: the kuma bin's
/// lock module is compiled outside this crate and needs it too.
pub fn write_private(file: &Path, text: &str) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;

    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
        let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
    }
    replace(file, text, 0o600, None)
}

/// A private file in a folder that isn't kuma's, so the folder keeps its
/// mode: `sudo kuma --config /etc/kuma.toml` must not close /etc to
/// everyone else.
///
/// The owner is for `sudo kuma`, which works on the declaration of
/// whoever ran it. They could not read a lock that root kept.
pub fn write_private_for(
    file: &Path,
    text: &str,
    owner: Option<(u32, u32)>,
) -> std::io::Result<()> {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    replace(file, text, 0o600, owner)
}

/// Replace a file somebody edits by hand, whole, so a crash or a full
/// disk part way leaves the old one. A link is followed, because people
/// keep these in a dotfiles repository, and the owner and mode stay.
///
/// Written in place where replacing it would change what it is: a file
/// with another name, one that belongs to somebody else, or one in a
/// directory that takes no new files.
pub fn rewrite(file: &Path, text: &str) -> std::io::Result<()> {
    use std::os::unix::fs::MetadataExt as _;

    let file = std::fs::canonicalize(file)?;
    let meta = std::fs::metadata(&file)?;
    let me = unsafe { libc::geteuid() };
    if meta.nlink() > 1 || (me != 0 && meta.uid() != me) {
        return std::fs::write(&file, text);
    }
    match replace(&file, text, meta.mode() & 0o7777, Some((meta.uid(), meta.gid()))) {
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => std::fs::write(&file, text),
        done => done,
    }
}

fn replace(file: &Path, text: &str, mode: u32, owner: Option<(u32, u32)>) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt as _;
    use std::os::unix::fs::PermissionsExt as _;

    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("state");
    let tmp = file.with_file_name(format!(".{name}.kuma-tmp"));
    // A tmp a kill left behind must not wedge every later flush, so it
    // goes before the create_new — which would otherwise refuse it
    // forever.
    let _ = std::fs::remove_file(&tmp);
    let result = (|| {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&tmp)?;
        // On the open file and not its path, which somebody else may be
        // able to swap. The mode after the owner, which can clear bits
        // of it, and after the umask took its share.
        if let Some((uid, gid)) = owner {
            std::os::unix::fs::fchown(&f, Some(uid), Some(gid))?;
        }
        f.set_permissions(std::fs::Permissions::from_mode(mode))?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, file)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Seconds since the epoch as `YYYY-MM-DDTHH:MM:SSZ`. Hand-rolled
/// (civil-from-days) rather than adding a date crate for one timestamp
/// nothing parses back.
pub fn rfc3339(secs: u64) -> String {
    let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
    // Howard Hinnant's civil_from_days, with the era shifted so day 0 is
    // 1970-01-01.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, (rem % 3600) / 60, rem % 60)
}

/// What a daemon that panicked exits with: sysexits' EX_SOFTWARE.
pub const PANIC_EXIT: i32 = 70;

/// Make a panic on any thread end the process, after the usual report.
///
/// A panic otherwise ends only its own thread. One that held a lock
/// poisons it, every thread that needs that lock panics in turn, and
/// the process stays up answering nothing, where systemd sees nothing
/// to restart. An exit code and not an abort: an abort can leave a
/// core dump, and this process holds a signing key.
pub fn exit_on_panic() {
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        report(info);
        std::process::exit(PANIC_EXIT);
    }));
}

#[cfg(test)]
mod tests {
    /// Everything about the file somebody chose stays, and only the
    /// text is new.
    #[test]
    fn rewriting_a_file_keeps_its_link_and_its_mode() {
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("dotfiles.toml");
        let link = dir.path().join("kuma.toml");
        std::fs::write(&real, "old").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o664)).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let before = std::fs::metadata(&real).unwrap().ino();

        super::rewrite(&link, "new").unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        let meta = std::fs::metadata(&real).unwrap();
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "new");
        assert_eq!(meta.mode() & 0o7777, 0o664);
        assert_ne!(meta.ino(), before, "replaced whole, not written over");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2, "nothing left behind");

        // Another name for the same file has to keep seeing the edits.
        let other = dir.path().join("other.toml");
        std::fs::hard_link(&real, &other).unwrap();
        super::rewrite(&real, "newer").unwrap();
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "newer");
    }

    /// kuma.lock goes beside the declaration, which can be in a folder
    /// other programs use.
    #[test]
    fn only_kumas_own_folders_are_made_private() {
        use std::os::unix::fs::PermissionsExt as _;
        let mode =
            |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o7777;
        let dir = tempfile::tempdir().unwrap();
        let shared = dir.path().join("shared");
        std::fs::create_dir(&shared).unwrap();
        std::fs::set_permissions(&shared, std::fs::Permissions::from_mode(0o755)).unwrap();

        let lock = shared.join("kuma.lock");
        super::write_private_for(&lock, "lock", None).unwrap();
        assert_eq!(mode(&shared), 0o755);
        assert_eq!(mode(&lock), 0o600);

        let state = dir.path().join("state");
        super::write_private(&state.join("apps.json"), "[]").unwrap();
        assert_eq!(mode(&state), 0o700);
        assert_eq!(mode(&state.join("apps.json")), 0o600);
    }

    /// The hook ends the process it is set in, so the test runs itself
    /// again as a child and reads how the child ended.
    #[test]
    fn a_panic_on_any_thread_ends_the_process() {
        const CHILD: &str = "KUMA_TEST_PANIC_CHILD";
        if std::env::var_os(CHILD).is_some() {
            super::exit_on_panic();
            let lock = std::sync::Arc::new(std::sync::Mutex::new(()));
            let held = lock.clone();
            let _ = std::thread::spawn(move || {
                let _guard = held.lock().unwrap();
                panic!("holding the lock");
            })
            .join();
            // Only reached if the panic stayed on its thread.
            std::process::exit(0);
        }
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "tests::a_panic_on_any_thread_ends_the_process", "--nocapture"])
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert_eq!(child.status.code(), Some(super::PANIC_EXIT), "{child:?}");
        let said = String::from_utf8_lossy(&child.stderr);
        assert!(said.contains("holding the lock"), "the panic is still reported: {said}");
    }
}
