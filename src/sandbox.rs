//! `kuma run`: a sandbox for the scripts a build tool runs behind your
//! back.
//!
//! npm executes lifecycle scripts on every install, and pip's own docs
//! answer "running arbitrary code from distributions" when asked what
//! an install does. A project's directory is yours to give a build
//! tool; your home directory is not necessarily theirs. This verb runs
//! a command inside bubblewrap — unprivileged, no setuid bit, already
//! in every kuma image — with a file system the command can read and a
//! write surface you chose:
//!
//! - Only what programs need is there, and it is read-only: `/usr`,
//!   `/etc`, `/opt`, the DNS settings and Homebrew's programs. A list of
//!   what to show, not of what to hide: a home has copies elsewhere, such
//!   as snapshots, and the command runs as the person who can read them.
//! - `/dev` and `/proc` are fresh, `/tmp` is a tmpfs that dies with the
//!   sandbox.
//! - `$HOME` is a tmpfs: empty when the child looks, gone when it
//!   exits. The caches and tokens a package manager would reach for
//!   (`~/.npmrc`, `~/.cache/pip`, the browser profile a postinstall
//!   might read) are not in the sandbox to find.
//! - The working directory is bound read-write **after** the tmpfs
//!   home — later mounts win, which is the whole trick — so a project
//!   under the home directory is the one real, writable thing the
//!   child sees. The cwd is the deal: `run` exists so `npm install`
//!   can build the thing you are in.
//! - The environment is cleared and re-allowed, not filtered: the
//!   child gets PATH, HOME, TERM, LANG and the proxy variables, and
//!   nothing else — and no bus address of any kind, because `/run`,
//!   where those sockets are, isn't in the sandbox. Abstract sockets,
//!   such as X11's, have no path to leave out. `airlock` has its own
//!   network, so it can't reach them. `no-home` shares the network, so
//!   Landlock blocks them there. The session's sockets are contact
//!   surfaces, not conveniences. A script that cannot see your home has no business
//!   holding your keys, and no business talking to your session
//!   either.
//!
//! Two modes. `no-home` is the shape above with the network up — an
//! install needs its registry. `airlock` adds `--unshare-net`: loopback
//! only, nothing resolves, nothing phones home.
//!
//! Two things this adds that the reference it was ported from lacked,
//! both from bwrap(1)'s own warnings: `--new-session`, without which
//! the child can `TIOCSTI` keystrokes back into the terminal that
//! launched it — "can lead to out-of-sandbox command execution", in
//! the man page's words — and `--die-with-parent`, so a `kuma run`
//! that dies takes its sandbox with it instead of orphaning one.
//!
//! Inside a container the verb fails by default (`CLONE_NEWNS` needs
//! CAP_SYS_ADMIN there); it is a runtime verb — a machine, or a `kuma
//! vm` guest — never a build step. Sandboxing is per-invocation state,
//! not declaration state, which is why this is a verb and not a
//! compose block.

use anyhow::{bail, Context, Result};
use std::path::Path;
use std::process::Command;

/// The two modes `kuma run` speaks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Empty home, network up: an install needs its registry.
    NoHome,
    /// Empty home, and the network is loopback only.
    Airlock,
}

/// Whether this working directory would defeat the sandbox. Refusing
/// is the honest answer: the cwd is bound read-write after the tmpfs
/// home, so a cwd that IS the home — or a directory containing it —
/// binds the real home back into a sandbox whose whole point was that
/// the home is empty. Pure so the tests can pin the rule.
fn defeats_empty_home(cwd: &Path, home: &str) -> bool {
    let home = Path::new(home);
    cwd == home || home.starts_with(cwd)
}

/// Whether using this as the project would show what the sandbox leaves
/// out. Its bind comes last, so it wins. /proc has every process, and
/// through them the real files. /run has the sockets, and drives that
/// people open, which are fine. /sysroot has the real home on some
/// installs. A snapshot can hold a whole home.
fn exposes_hidden_files(cwd: &Path) -> bool {
    let closed = ["/boot", "/dev", "/proc", "/sys", "/sysroot", "/tmp/.ICE-unix", "/tmp/.X11-unix"];
    let a_drive = cwd.starts_with("/run/media") && cwd != Path::new("/run/media");
    closed.iter().any(|closed| cwd.starts_with(closed) || Path::new(closed).starts_with(cwd))
        || (cwd.starts_with("/run") && !a_drive)
        || cwd.components().any(|part| part.as_os_str() == ".snapshots")
}

/// Homebrew, where kuma installs it.
const BREW: &str = "/var/home/linuxbrew/.linuxbrew";

/// The parts of Homebrew that programs need. `var` is left out: services
/// keep their data there, such as a database.
const BREW_PARTS: &[&str] =
    &["Caskroom", "Cellar", "Homebrew", "bin", "etc", "include", "lib", "opt", "sbin", "share"];

/// Where /etc/resolv.conf can lead. The files and not their folders,
/// which also hold sockets.
const DNS: &[&str] = &[
    "/run/systemd/resolve/stub-resolv.conf",
    "/run/systemd/resolve/resolv.conf",
    "/run/NetworkManager/resolv.conf",
];

/// The bwrap argv for `mode` running `command` from `cwd` with `home`
/// swapped for the empty one. Pure so the tests can pin the shape:
/// the program name first, the tmpfs home before the cwd bind, the
/// environment cleared to the allowlist, `--new-session` and
/// `--die-with-parent` in every mode, `--unshare-net` in airlock
/// alone.
pub(crate) fn bwrap_argv(mode: Mode, cwd: &Path, home: &str, command: &[String]) -> Vec<String> {
    let cwd = cwd.display().to_string();
    let mut args: Vec<String> = [
        "bwrap",
        "--ro-bind",
        "/usr",
        "/usr",
        "--ro-bind",
        "/etc",
        "/etc",
        // The link on an image where packages keep their /opt files
        // elsewhere is followed here, not inside.
        "--ro-bind-try",
        "/opt",
        "/opt",
        "--symlink",
        "usr/bin",
        "/bin",
        "--symlink",
        "usr/sbin",
        "/sbin",
        "--symlink",
        "usr/lib",
        "/lib",
        "--symlink",
        "usr/lib64",
        "/lib64",
        // How many processors there are, which build tools ask.
        "--ro-bind-try",
        "/sys/devices/system/cpu",
        "/sys/devices/system/cpu",
        // The process namespace is unshared too, so the fresh /proc
        // shows the sandbox's own processes and not the host's.
        "--dev",
        "/dev",
        "--unshare-pid",
        "--proc",
        "/proc",
        "--tmpfs",
        "/tmp",
        "--tmpfs",
        home,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    // Homebrew's programs name their files through this link.
    if !Path::new(home).starts_with("/home") {
        args.extend(["--symlink", "var/home", "/home"].map(|s| s.to_string()));
    }
    let brew = BREW_PARTS.iter().map(|part| format!("{BREW}/{part}"));
    for path in DNS.iter().map(|path| path.to_string()).chain(brew) {
        args.extend(["--ro-bind-try".to_string(), path.clone(), path]);
    }
    // Last, because later mounts win. Then the top folder is closed: it
    // is a fresh tmpfs, and a file written there would look saved and be
    // gone afterwards.
    args.extend(["--bind".to_string(), cwd.clone(), cwd]);
    args.extend(["--remount-ro", "/", "--new-session", "--die-with-parent"].map(|s| s.to_string()));
    // The environment is cleared, not filtered: the proxy pair an
    // install may need to reach its registry, the terminal and locale
    // for output — and no bus address. Those sockets are not in the
    // sandbox; an address variable with no socket behind it would be a
    // lie the child discovers later.
    args.push("--clearenv".to_string());
    let path = std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".to_string());
    args.extend(["--setenv".to_string(), "PATH".to_string(), path]);
    args.extend(["--setenv".to_string(), "HOME".to_string(), home.to_string()]);
    for name in [
        "TERM",
        "LANG",
        "http_proxy",
        "https_proxy",
        "no_proxy",
        "all_proxy",
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "NO_PROXY",
        "ALL_PROXY",
    ] {
        if let Ok(value) = std::env::var(name) {
            args.extend(["--setenv".to_string(), name.to_string(), value]);
        }
    }
    if mode == Mode::Airlock {
        args.push("--unshare-net".to_string());
    }
    args.push("--".to_string());
    args.extend(command.iter().cloned());
    args
}

/// The kernel's `struct landlock_ruleset_attr`, as of Landlock's sixth
/// version, the first with `scoped`.
#[repr(C)]
struct LandlockRules {
    access_fs: u64,
    access_net: u64,
    scoped: u64,
}

/// The kernel's `LANDLOCK_SCOPE_ABSTRACT_UNIX_SOCKET`.
const SCOPE_ABSTRACT_SOCKETS: u64 = 1;

/// Stops this thread, and everything it starts from now on, connecting
/// to abstract sockets that were made outside. Ones made inside still
/// work, and so do files and the network. It can't be undone.
///
/// No file rules are set, because any would stop bwrap from mounting.
/// Before the kernel allows this, the thread has to give up gaining
/// privileges, so bwrap can't be setuid. Fedora's isn't.
fn block_abstract_sockets() -> std::io::Result<()> {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    let rules = LandlockRules { access_fs: 0, access_net: 0, scoped: SCOPE_ABSTRACT_SOCKETS };
    let none: libc::c_ulong = 0;
    // SAFETY: `rules` has the kernel's layout and outlives the call, and
    // the size is its own.
    let made = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            &rules as *const LandlockRules,
            std::mem::size_of::<LandlockRules>(),
            none,
        )
    };
    if made < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the kernel just made this descriptor, and nothing else
    // owns it. It closes on exec, so the command never gets it.
    let rules = unsafe { OwnedFd::from_raw_fd(made as libc::c_int) };
    // SAFETY: these change only this thread, and use no memory of ours.
    let applied = unsafe {
        libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1 as libc::c_ulong, none, none, none) == 0
            && libc::syscall(
                libc::SYS_landlock_restrict_self,
                libc::c_long::from(rules.as_raw_fd()),
                none,
            ) == 0
    };
    if !applied {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// Run `command` in the sandbox. The child inherits this process's
/// stdio — its output is a stream, and the stream is the product — and
/// its exit code is the verb's, signal deaths included (128+n, the
/// shell's convention). A command that failed is not an error OF the
/// verb; only a sandbox that could not be built is.
pub fn run(mode: Mode, command: &[String]) -> Result<()> {
    if command.is_empty() {
        bail!("run needs a command to sandbox: kuma run no-home -- npm install");
    }
    let home = match std::env::var("HOME") {
        Ok(h) if !h.is_empty() => h,
        _ => bail!("run needs a HOME to swap for the empty one"),
    };
    // Resolved to the physical path before anything compares or mounts
    // it: current_dir() is already physical, and a symlinked HOME —
    // /home/x over /var/home/x, the layout this OS installs — would
    // compare unequal to the very directory it names and slip past the
    // refusal, after which the cwd bind would re-mount the real home
    // over the tmpfs. A HOME that names nothing cannot be swapped for
    // an empty one honestly, so resolving is allowed to fail.
    let home = std::fs::canonicalize(&home)
        .with_context(|| {
            format!(
                "cannot find the home folder {home}. Check that HOME is set to \
         a real folder"
            )
        })?
        .display()
        .to_string();
    let cwd = std::env::current_dir().context("run needs a working directory")?;
    if defeats_empty_home(&cwd, &home) {
        bail!(
            "run refuses to sandbox from {}, because the command could see your home folder. Go \
             to your project's folder and run it there.",
            cwd.display()
        );
    }
    if exposes_hidden_files(&cwd) {
        bail!(
            "run refuses to sandbox from {}: this folder could give the command your files or \
             access to your desktop session. To use a project from a snapshot, copy it out \
             first. Otherwise, cd into your project and run it there.",
            cwd.display()
        );
    }
    let argv = bwrap_argv(mode, &cwd, &home, command);
    // Without this, the command could reach X11 apps, so it doesn't run.
    if mode == Mode::NoHome {
        block_abstract_sockets().context(
            "cannot block access to apps outside the sandbox, so the command wasn't run. \
             no-home needs Linux 6.12 or newer with Landlock turned on. If the command doesn't \
             need the internet, use airlock instead",
        )?;
    }
    let started = std::time::Instant::now();
    let status = Command::new(&argv[0]).args(&argv[1..]).status().with_context(|| {
        format!(
            "cannot start {}. It comes with kumaOS. On another system, install bubblewrap",
            argv[0]
        )
    })?;
    crate::host::trace(&argv, started);
    match status.code() {
        Some(code) => std::process::exit(code),
        None => {
            use std::os::unix::process::ExitStatusExt;
            std::process::exit(128 + status.signal().unwrap_or(1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv_of(mode: Mode, cwd: &str, home: &str, command: &[&str]) -> Vec<String> {
        bwrap_argv(
            mode,
            Path::new(cwd),
            home,
            &command.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        )
    }

    #[test]
    fn a_folder_that_shows_hidden_files_is_refused() {
        for bad in [
            "/",
            "/run",
            "/run/user/1000/build",
            "/run/dbus",
            "/run/media",
            "/run/mediator",
            "/tmp",
            "/tmp/.X11-unix",
            "/proc/self/cwd",
            "/dev/shm",
            "/sys",
            "/boot",
            "/sysroot/ostree",
            "/var/home/.snapshots",
            "/var/home/.snapshots/2026-11-30T10:00:00/me/project",
            "/var/home/me/.snapshots/2026-11-30T10:00:00",
        ] {
            assert!(exposes_hidden_files(Path::new(bad)), "{bad}");
        }
        for fine in [
            "/var/home/me/project",
            "/var/home/me/snapshots",
            "/tmp/build",
            "/run/media/user/disk",
            "/var/srv/site",
        ] {
            assert!(!exposes_hidden_files(Path::new(fine)), "{fine}");
        }
    }

    /// The whole list of what a command can reach, so that adding to it
    /// is a choice. A snapshot of the home, another drive or a socket is
    /// readable by the command, because it runs as the same person.
    #[test]
    fn the_sandbox_shows_only_what_programs_need() {
        let mut expected: Vec<String> =
            ["/usr", "/etc", "/opt", "/sys/devices/system/cpu"].map(String::from).to_vec();
        expected.extend(DNS.iter().map(|path| path.to_string()));
        expected.extend(BREW_PARTS.iter().map(|part| format!("{BREW}/{part}")));
        expected.push("/var/home/x/project".into());
        for mode in [Mode::NoHome, Mode::Airlock] {
            let args = argv_of(mode, "/var/home/x/project", "/var/home/x", &["true"]);
            let mut shown = Vec::new();
            let mounts = args.iter().take_while(|arg| *arg != "--clearenv");
            for (at, arg) in mounts.enumerate() {
                if arg.contains("bind") {
                    let writable = arg == "--bind";
                    assert!(writable || arg == "--ro-bind" || arg == "--ro-bind-try", "{arg}");
                    assert_eq!(args[at + 1], args[at + 2], "{args:?}");
                    assert_eq!(writable, args[at + 1] == "/var/home/x/project", "{args:?}");
                    shown.push(args[at + 1].clone());
                }
            }
            assert_eq!(shown, expected);
        }
        assert!(!BREW_PARTS.contains(&"var"), "services keep their data there");
    }

    /// The real kernel rule, in its own thread because it can't be
    /// undone. Sockets made outside are blocked. Ones made inside still
    /// work, and so do moving and linking files between folders, which
    /// package managers rely on and Landlock's file rules would stop.
    #[test]
    fn only_outside_abstract_sockets_are_blocked() {
        use std::os::linux::net::SocketAddrExt;
        use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
        let name = |which: &str| {
            let name = format!("kuma-test-{which}-{}", std::process::id());
            SocketAddr::from_abstract_name(name).unwrap()
        };
        let (outside, inside) = (name("outside"), name("inside"));
        let _outside = UnixListener::bind_addr(&outside).unwrap();
        UnixStream::connect_addr(&outside).expect("it works before the rule");
        let dir = tempfile::tempdir().unwrap();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                match block_abstract_sockets() {
                    Ok(()) => {}
                    // No Landlock, turned off, or too old for this rule.
                    Err(e)
                        if matches!(
                            e.raw_os_error(),
                            Some(libc::ENOSYS | libc::EOPNOTSUPP | libc::E2BIG)
                        ) =>
                    {
                        eprintln!("skipped: this kernel can't block abstract sockets: {e}");
                        return;
                    }
                    Err(e) => panic!("{e}"),
                }
                let refused = UnixStream::connect_addr(&outside).unwrap_err();
                assert_eq!(refused.raw_os_error(), Some(libc::EPERM));
                let _inside = UnixListener::bind_addr(&inside).unwrap();
                UnixStream::connect_addr(&inside).expect("a socket made inside still works");

                let (from, to) = (dir.path().join("from"), dir.path().join("to"));
                std::fs::create_dir(&from).unwrap();
                std::fs::create_dir(&to).unwrap();
                std::fs::write(from.join("file"), "x").unwrap();
                std::fs::hard_link(from.join("file"), to.join("link")).unwrap();
                std::fs::rename(from.join("file"), to.join("file")).unwrap();
            });
        });
        UnixStream::connect_addr(&outside).expect("other threads are not affected");
    }

    #[test]
    fn the_sandbox_swaps_the_home_and_keeps_the_cwd() {
        let args = argv_of(Mode::NoHome, "/var/home/x/project", "/var/home/x", &["npm", "install"]);
        // The program name is argv[0] — the shape review's HIGH: the
        // flags built alone exec a program named "--ro-bind".
        assert_eq!(args[0], "bwrap", "{args:?}");
        let empty: Vec<&str> =
            args.windows(2).filter(|w| w[0] == "--tmpfs").map(|w| w[1].as_str()).collect();
        assert_eq!(empty, ["/tmp", "/var/home/x"]);
        let home_at = args.iter().position(|a| a == "/var/home/x").unwrap();
        let bind_at = args.iter().position(|a| a == "--bind").unwrap();
        let close_at = args.windows(2).position(|w| w == ["--remount-ro", "/"]).unwrap();
        // Later mounts win: the cwd bind must come after the tmpfs
        // home, or the project directory would be empty too. Nothing
        // can be mounted once the top folder is read-only.
        assert!(home_at < bind_at && bind_at < close_at, "{args:?}");
        assert!(
            args.windows(2).any(|w| w == ["--unshare-pid", "--proc"]),
            "the process namespace is unshared, so /proc shows the sandbox's own processes: {args:?}"
        );
        assert_eq!(&args[bind_at + 1], "/var/home/x/project");
        assert_eq!(&args[bind_at + 2], "/var/home/x/project");
        assert!(
            args.ends_with(["--", "npm", "install"].map(|s| s.to_string()).as_slice()),
            "the command rides after the separator: {args:?}"
        );
    }

    #[test]
    fn the_port_additions_are_in_every_mode_and_the_airlock_is_the_only_difference() {
        let no_home = argv_of(Mode::NoHome, "/tmp/p", "/var/home/x", &["true"]);
        let airlock = argv_of(Mode::Airlock, "/tmp/p", "/var/home/x", &["true"]);
        for args in [&no_home, &airlock] {
            assert!(args.contains(&"--new-session".to_string()), "TIOCSTI: {args:?}");
            assert!(args.contains(&"--die-with-parent".to_string()), "no orphans: {args:?}");
            // The environment is cleared and then allowed, not
            // filtered: the session's sockets (the bus, Wayland and X,
            // XDG_RUNTIME_DIR's signer socket) ride env vars, and a
            // removed var is not the only kind left behind.
            assert!(args.contains(&"--clearenv".to_string()), "the env: {args:?}");
            let path_at = args.iter().position(|a| a == "PATH").unwrap();
            assert_eq!(args[path_at - 1], "--setenv", "PATH is allowed, not inherited: {args:?}");
            let home_at = args.iter().position(|a| a == "HOME").unwrap();
            assert_eq!(args[home_at - 1], "--setenv", "HOME is set to the swapped path: {args:?}");
            assert_eq!(args[home_at + 1], "/var/home/x");
        }
        assert!(!no_home.contains(&"--unshare-net".to_string()));
        // Airlock is no-home with exactly one flag inserted, before the
        // separator — the command's position and everything else is
        // untouched.
        let sep = no_home.iter().position(|a| a == "--").unwrap();
        let mut expected = no_home.clone();
        expected.insert(sep, "--unshare-net".to_string());
        assert_eq!(airlock, expected);
    }

    #[test]
    fn the_cwd_refusal_is_the_home_and_its_ancestors_only() {
        // The home itself, and anything that contains it: both put the
        // real home back in the sandbox.
        assert!(defeats_empty_home(Path::new("/var/home/x"), "/var/home/x"));
        assert!(defeats_empty_home(Path::new("/var"), "/var/home/x"));
        assert!(defeats_empty_home(Path::new("/"), "/var/home/x"));
        // A project under the home is the deal: never refused.
        assert!(!defeats_empty_home(Path::new("/var/home/x/project"), "/var/home/x"));
        // A sibling that merely shares a prefix is fine — starts_with
        // is component-wise, so this is not a string comparison.
        assert!(!defeats_empty_home(Path::new("/var/home/other"), "/var/home/x"));
        assert!(!defeats_empty_home(Path::new("/usr/src"), "/var/home/x"));
    }
}
