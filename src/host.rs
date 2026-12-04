use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

/// Set when the verb's stdout is a JSON document: everything else —
/// progress notes, subprocess chatter — must land on stderr instead, so
/// an agent can parse stdout without sifting.
static JSON_OUTPUT: AtomicBool = AtomicBool::new(false);

pub fn set_json_output() {
    JSON_OUTPUT.store(true, Ordering::Relaxed);
}

/// A progress note: stdout for humans; with `--json`, one
/// `{"progress": "..."}` line on stderr. A program reading stderr can
/// tell kuma's steps from podman's and bootc's output by that shape,
/// which is stable, rather than by the sentence, which isn't (#158).
pub fn note(msg: &str) {
    if JSON_OUTPUT.load(Ordering::Relaxed) {
        eprintln!("{}", progress_line(msg));
    } else {
        println!("{msg}");
    }
}

/// The JSON form of a progress note. The blank lines some notes carry
/// for a terminal are trimmed; a note's own line breaks are kept,
/// escaped, so the note is still one line.
fn progress_line(msg: &str) -> String {
    serde_json::json!({ "progress": msg.trim() }).to_string()
}

/// One line per subprocess, behind `KUMA_TRACE`.
///
/// Every measurement in the 2026-08-21 performance review was taken by
/// hand, and the ranking that came out of it did not survive contact
/// with a stopwatch: the item ranked first cost 1.1s and the one
/// mentioned in passing cost 4.6s on every build. That is not a failure
/// of judgement, it is what happens when the numbers have to be produced
/// by a person who already has a hypothesis.
///
/// So the numbers stop being something anybody has to produce. Set
/// `KUMA_TRACE=1` and every command kuma runs prints what it was and how
/// long it took, on stderr, where it does not disturb `--json` on stdout.
///
/// CANONICAL rather than the full argv: a digest, a tempdir and an image
/// tag change on every run, and a ledger nobody can diff is a ledger
/// nobody reads. `podman image inspect --format {{.Id}} localhost/kuma:latest`
/// prints as `podman image inspect`, which is stable, and two identical
/// lines in one verb's ledger is itself a finding.
fn canonical<S: AsRef<str>>(args: &[S]) -> String {
    let words: Vec<&str> = args.iter().map(|a| a.as_ref()).collect();
    let mut out: Vec<&str> = words
        .iter()
        .copied()
        .take_while(|word| !word.starts_with('-') && !word.contains('/') && !word.contains('='))
        .take(3)
        .collect();
    // `sh -c <script>` would otherwise print as `sh`, and the first two
    // lines of doctor's own ledger were two indistinguishable `sudo sh`
    // entries at 2.2s and 1.9s. An instrument that cannot tell its most
    // expensive entries apart is not one. The script's first word is
    // what it actually ran.
    if let Some(index) = words.iter().position(|word| *word == "-c") {
        if let Some(script) = words.get(index + 1) {
            if let Some(first) = script.split_whitespace().next() {
                out.push(first);
            }
        }
    }
    out.join(" ")
}

pub(crate) fn trace<S: AsRef<str>>(args: &[S], started: std::time::Instant) {
    if std::env::var_os("KUMA_TRACE").is_none() {
        return;
    }
    eprintln!("[kuma-trace] {:7.3}s  {}", started.elapsed().as_secs_f64(), canonical(args));
}

/// Run a command on the host, escaping the container if kuma itself is
/// running inside one (e.g. a distrobox dev environment).
pub fn run_host<S: AsRef<str>>(args: &[S]) -> Result<()> {
    run_piped(args, None, None)
}

/// Run a command on the host and keep what it says on stderr in `said`,
/// whether or not it fails. It is still shown as it comes, because the
/// command this is for can retry for minutes.
pub fn run_host_heard<S: AsRef<str>>(args: &[S], said: &mut String) -> Result<()> {
    run_piped(args, None, Some(said))
}

/// Run a command on the host, handing it `input` on standard input.
///
/// For the one thing kuma has that must not appear in argv: a disk
/// passphrase. `ps` shows any process's arguments to any user, so a
/// secret passed as one is readable by everybody on the machine for as
/// long as the command runs, and a file would leave it on a disk.
///
/// `sudo` still gets its own prompt: it reads a password from the
/// terminal rather than from stdin unless it is asked to do otherwise,
/// so a piped stdin does not swallow the one the person has to answer.
pub fn run_host_stdin<S: AsRef<str>>(args: &[S], input: &str) -> Result<()> {
    run_piped(args, Some(input), None)
}

/// The body they share, because they differ only in their pipes and the
/// rest of it (finding the host, moving stdout out of the way of JSON,
/// naming the command that failed) was worth writing once. Nothing
/// pipes both: the input is written before stderr is read.
fn run_piped<S: AsRef<str>>(
    args: &[S],
    input: Option<&str>,
    heard: Option<&mut String>,
) -> Result<()> {
    use std::io::Write;
    let started = std::time::Instant::now();
    let mut cmd = host_command(args)?;
    if input.is_some() {
        cmd.stdin(std::process::Stdio::piped());
    }
    if heard.is_some() {
        cmd.stderr(std::process::Stdio::piped());
    }
    if JSON_OUTPUT.load(Ordering::Relaxed) {
        // The child's stream (podman build output, bootc progress) stays
        // visible — just not where the JSON goes.
        use std::os::fd::AsFd;
        let stderr = std::io::stderr()
            .as_fd()
            .try_clone_to_owned()
            .context("cannot redirect subprocess output to stderr")?;
        cmd.stdout(std::process::Stdio::from(stderr));
    }
    let mut child = cmd.spawn().with_context(|| format!("failed to run {}", args[0].as_ref()))?;
    // A write that fails is not the failure worth reporting. When sudo
    // refuses a password it exits before reading, and this write then
    // returns EPIPE: reporting that would replace "sudo: 3 incorrect
    // password attempts" with "cannot write to the child process", which
    // sends somebody looking at the wrong thing entirely. So the child's
    // own status is asked first, and the write is only news if the
    // command otherwise succeeded.
    let wrote = match (input, child.stdin.take()) {
        (Some(input), Some(mut stdin)) => stdin.write_all(input.as_bytes()),
        (Some(_), None) => Ok(()),
        (None, _) => Ok(()),
    };
    let said = child.stderr.take().map(|err| relay(err, std::io::stderr())).unwrap_or_default();
    let status = child.wait().with_context(|| format!("failed to run {}", args[0].as_ref()))?;
    trace(args, started);
    if let Some(heard) = heard {
        heard.clone_from(&said);
    }
    if !status.success() {
        bail!("{} exited with {status}{}", shown(args), reason(said.as_bytes()));
    }
    wrote.context("cannot write to the child process")?;
    Ok(())
}

/// Pass everything from one to the other as it arrives, and return it.
/// A write that fails does not stop the reading: a child whose stderr
/// is left unread blocks once the pipe is full.
fn relay(mut from: impl std::io::Read, mut to: impl std::io::Write) -> String {
    let mut kept = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match from.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                let _ = to.write_all(&chunk[..n]).and_then(|()| to.flush());
                kept.extend_from_slice(&chunk[..n]);
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&kept).into_owned()
}

/// A command as an error names it. A long `sh -c` script is left out:
/// printed in full, it buries the reason that follows it.
fn shown<S: AsRef<str>>(args: &[S]) -> String {
    const LONGEST: usize = 80;
    let words: Vec<&str> = args.iter().map(|a| a.as_ref()).collect();
    let mut out = words.clone();
    for i in 2..words.len() {
        let script = matches!(words[i - 2], "sh" | "bash") && words[i - 1] == "-c";
        if script && words[i].len() > LONGEST {
            out[i] = "<script>";
        }
    }
    out.join(" ")
}

/// Run a host command and capture its trimmed stdout; Err on failure.
pub fn host_output<S: AsRef<str>>(args: &[S]) -> Result<String> {
    let started = std::time::Instant::now();
    let out = host_command(args)?
        // Captured rather than discarded, so a failure that reaches a
        // human carries the tool's own words. podman saying "Treating
        // single images as manifest lists is not implemented" is worth
        // rather more than "exited with exit status: 125". Probes that
        // expect to fail drop the Err anyway, so nothing gets noisier.
        .stderr(std::process::Stdio::piped())
        .output()
        .with_context(|| format!("failed to run {}", args[0].as_ref()))?;
    trace(args, started);
    if !out.status.success() {
        bail!("{} exited with {}{}", shown(args), out.status, reason(&out.stderr));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The tail of stderr, where tools put the reason. Bounded in both
/// directions: the last two lines, each clipped, because some of them
/// answer with a kilobyte of JSON and an error nobody can read is worth
/// no more than the exit code it replaced.
fn reason(stderr: &[u8]) -> String {
    const WIDTH: usize = 200;
    let text = String::from_utf8_lossy(stderr);
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let tail: Vec<String> = lines[lines.len().saturating_sub(2)..]
        .iter()
        // Clipped from the middle, not the end: tools put the reason at
        // either end and sometimes both. podman answers a bad manifest
        // request with a kilobyte of echoed JSON and then, last of all,
        // the sentence that explains it.
        .map(|line| {
            let chars: Vec<char> = line.chars().collect();
            if chars.len() <= WIDTH {
                return line.to_string();
            }
            let half = WIDTH / 2;
            let head: String = chars[..half].iter().collect();
            let tail: String = chars[chars.len() - half..].iter().collect();
            format!("{head} ... {tail}")
        })
        .collect();
    if tail.is_empty() {
        String::new()
    } else {
        format!(": {}", tail.join("; "))
    }
}

/// Capture stdout even when the command exits non-zero — for tools like
/// `systemctl is-enabled` that report state through stdout AND exit status.
/// Err only when the command cannot run at all.
/// A probe whose exit code means something: the code (None when a
/// signal ended it) and stdout, whatever the command answered.
pub fn host_output_code<S: AsRef<str>>(args: &[S]) -> Result<(Option<i32>, String)> {
    let out = host_command(args)?
        .stderr(std::process::Stdio::null())
        .output()
        .with_context(|| format!("failed to run {}", args[0].as_ref()))?;
    Ok((out.status.code(), String::from_utf8_lossy(&out.stdout).trim().to_string()))
}

pub fn host_output_any<S: AsRef<str>>(args: &[S]) -> Result<String> {
    let out = host_command(args)?
        .stderr(std::process::Stdio::null())
        .output()
        .with_context(|| format!("failed to run {}", args[0].as_ref()))?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// A private working directory whose contents are handed to a
/// root-run script.
///
/// Every privileged verb stages the same way: write a script and the
/// files it reads into a fresh tempdir, then run the script as root.
/// The discipline that kept going wrong lives here, once.
///
/// The directory is 0700 for whoever created it, and root reads through
/// that without help — the 2026-08-31 audit confirmed it against the
/// code's own record: the widen this directory used to perform before a
/// run (`chmod -R a+rX` over everything, credentials pruned) made the
/// staged scripts and build context world-readable for the length of a
/// run, and nothing that reads them needed it. The widen is gone; what
/// protects a credential is the mode it is created with.
///
/// A credential is written 0600 from the moment it exists — created
/// with the mode, and forced to it even over a file that is already
/// there — and a plain file can never land on a credential's name,
/// because a plain file's mode would silently widen the secret that
/// name holds.
///
/// ANSWERED, 2026-10-22 (#49 Lane 3): when kuma itself runs inside a
/// container, `host_command` escapes to the host but this directory is
/// created in the container's /tmp, so a host-side `sudo bash
/// /tmp/…/enable` needs that /tmp to be the host's. Distrobox mounts
/// it — `--volume /tmp:/tmp`, bind-propagated, in its own podman and
/// docker command builders — which is the integration this seam is
/// written for, and staging works there unchanged. A container that
/// does NOT share /tmp (a plain podman or docker run) is outside the
/// seam's contract: the host-side script path does not exist there,
/// and the verb fails loudly at the missing file. A correctness
/// boundary, recorded rather than guarded.
pub struct ForRoot {
    /// Held rather than borrowed so the directory lives exactly as
    /// long as the staging does and is removed when the verb ends.
    dir: tempfile::TempDir,
    /// The names already staged as credentials. `file` refuses them:
    /// a plain file's mode would silently widen the secret such a
    /// name holds.
    credentials: Vec<String>,
}

/// Stage a working directory for a root-run script.
pub fn for_root() -> Result<ForRoot> {
    Ok(ForRoot {
        dir: tempfile::tempdir().context("cannot create a working directory")?,
        credentials: Vec::new(),
    })
}

impl ForRoot {
    /// The directory itself, for the one argument a staged script
    /// takes that is neither a disk nor a size: its own context.
    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    /// Write a file the script will read, and return where it landed.
    /// `name` is a basename; the directory is the adapter's to place.
    pub fn file(&self, name: &str, contents: &str) -> Result<PathBuf> {
        if self.credentials.iter().any(|staged| staged == name) {
            bail!("cannot stage {name} as a plain file: it is already a credential, and this would widen it");
        }
        let path = self.dir.path().join(name);
        std::fs::write(&path, contents).with_context(|| format!("cannot stage {name}"))?;
        Ok(path)
    }

    /// Write a credential: 0600 from the moment it exists, and kept
    /// there even when a file of the same name already exists, whose
    /// mode would otherwise survive the truncate. The mode is the whole
    /// of the protection; nothing that reads these needs anything more
    /// than root already has.
    pub fn credential(&mut self, name: &str, contents: &str) -> Result<PathBuf> {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let path = self.dir.path().join(name);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&path)
            .with_context(|| format!("cannot stage {name}"))?;
        file.write_all(contents.as_bytes()).with_context(|| format!("cannot stage {name}"))?;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))
            .with_context(|| format!("cannot keep {name} private"))?;
        self.credentials.push(name.to_string());
        Ok(path)
    }

    /// Run a staged script as root, discarding its output.
    pub fn run<S: AsRef<str>>(&self, script: &Path, args: &[S]) -> Result<()> {
        run_host(&sudo_bash(script, args)?)
    }

    /// Run a staged script as root, feeding it `input` on stdin: the
    /// one channel for what must not appear in argv, which is why a
    /// disk passphrase travels this way.
    pub fn run_stdin<S: AsRef<str>>(&self, script: &Path, args: &[S], input: &str) -> Result<()> {
        run_host_stdin(&sudo_bash(script, args)?, input)
    }

    /// Run a staged script as root and capture its stdout, for the
    /// scripts that answer with a fact rather than an exit code.
    pub fn output<S: AsRef<str>>(&self, script: &Path, args: &[S]) -> Result<String> {
        host_output(&sudo_bash(script, args)?)
    }
}

/// `sudo bash <script> <args…>`, gathered because that is the one
/// shape a staged script is run in and no other.
fn sudo_bash<S: AsRef<str>>(script: &Path, args: &[S]) -> Result<Vec<String>> {
    let mut argv = vec![
        "sudo".to_string(),
        "bash".to_string(),
        script.to_str().context("non-UTF-8 script path")?.to_string(),
    ];
    argv.extend(args.iter().map(|a| a.as_ref().to_string()));
    Ok(argv)
}

fn host_command<S: AsRef<str>>(args: &[S]) -> Result<Command> {
    let in_container =
        Path::new("/run/.containerenv").exists() || Path::new("/.dockerenv").exists();
    let mut full: Vec<&str> = Vec::new();
    if in_container {
        full.extend(["flatpak-spawn", "--host"]);
    }
    full.extend(args.iter().map(|s| s.as_ref()));

    let mut cmd = Command::new(full[0]);
    cmd.args(&full[1..]);
    Ok(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #158: with `--json`, a progress note is one JSON line with one
    /// key, `progress`, which docs/agents.md promises. The desktop's
    /// updates panel picks kuma's steps out of stderr by this shape.
    #[test]
    fn a_progress_note_is_one_json_line() {
        for (note, text) in [
            ("Downloading the release (45.11.0)...", "Downloading the release (45.11.0)..."),
            ("\nA warning with room around it.\n", "A warning with room around it."),
            ("Two lines,\nstill one note.", "Two lines,\nstill one note."),
        ] {
            let line = progress_line(note);
            assert!(!line.contains('\n'), "a progress note spans lines: {line}");
            let doc: serde_json::Value = serde_json::from_str(&line).unwrap();
            let keys: Vec<&String> = doc.as_object().unwrap().keys().collect();
            assert_eq!(keys, ["progress"]);
            assert_eq!(doc["progress"], text);
        }
    }

    /// The staging half, testable without root because only the run
    /// half needs it: a plain file round-trips, and a credential is
    /// 0600 from the moment it exists rather than a write followed by
    /// a narrowing that a crash in between would undo.
    #[test]
    fn files_stage_and_credentials_start_private() {
        use std::os::unix::fs::PermissionsExt;
        let mut root = for_root().expect("a tempdir is all this needs");
        let plain = root.file("Containerfile", "FROM scratch\n").expect("staged");
        assert_eq!(std::fs::read_to_string(&plain).unwrap(), "FROM scratch\n");
        let secret = root.credential("kuma-user", "KUMA_USER='root'\n").expect("staged");
        let mode = std::fs::metadata(&secret).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert!(root.path().join("kuma-user").exists());
    }

    /// A credential's protection is its mode, and a plain file's write
    /// is 0644: staging one over a credential's name would widen the
    /// secret that name holds. The adapter refuses rather than allows
    /// the shape to exist.
    #[test]
    fn a_plain_file_cannot_land_on_a_credential() {
        let mut root = for_root().expect("a tempdir is all this needs");
        root.credential("kuma-user", "KUMA_USER='root'\n").expect("staged");
        let attempted = root.file("kuma-user", "not a secret\n");
        assert!(attempted.is_err(), "file() must refuse a credential's name");
        let secret = root.path().join("kuma-user");
        assert_eq!(
            std::fs::read_to_string(&secret).unwrap(),
            "KUMA_USER='root'\n",
            "the refusal happened before the write"
        );
    }

    /// The mode applies at create, so a credential staged over a file
    /// that is already there would inherit its 0644. The adapter forces
    /// the mode after the write instead of trusting it.
    #[test]
    fn a_credential_stays_private_over_an_existing_file() {
        use std::os::unix::fs::PermissionsExt;
        let mut root = for_root().expect("a tempdir is all this needs");
        let path = root.file("kuma-user", "placeholder\n").expect("staged wide");
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o644, "the fixture is the hazard: {mode:o}");
        root.credential("kuma-user", "KUMA_USER='root'\n").expect("restaged as a credential");
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "the credential inherited the wider mode: {mode:o}");
    }

    /// The two capture halves disagree on exit status on purpose, and
    /// the delta lane's unit probe lives on the disagreement: one ls
    /// asks about several files whose absence is a FINDING (ls exits
    /// non-zero while printing the ones it found), so the probe needs
    /// the stdout a strict capture would throw away. The erroring half
    /// keeps its contract — an Err, stdout gone — because elsewhere
    /// the exit status IS the answer.
    #[test]
    fn what_a_command_says_is_passed_on_and_kept() {
        let said = "x".repeat(10_000) + "\nFatal: the reason\n";
        let mut passed = Vec::new();
        assert_eq!(relay(said.as_bytes(), &mut passed), said);
        assert_eq!(passed, said.as_bytes());
        // Nowhere to pass it on to is not a reason to stop reading.
        assert_eq!(relay(said.as_bytes(), &mut [0u8; 8][..]), said);
    }

    #[test]
    fn an_error_names_the_command_without_its_script() {
        let script = "while read -r line; do export \"$line\"; done < \"$1\"; ".repeat(5);
        assert_eq!(
            shown(&["sudo", "sh", "-c", &script, "_", "/etc/key", "init"]),
            "sudo sh -c <script> _ /etc/key init"
        );
        assert_eq!(shown(&["sh", "-c", "exit 2"]), "sh -c exit 2", "a short one says more");
        let long = "a".repeat(200);
        assert_eq!(shown(&["podman", "rm", &long]), format!("podman rm {long}"));
    }

    #[test]
    fn stdout_survives_a_failed_command_only_in_the_any_half() {
        // The probe below must run as itself. Inside a build container
        // host_command re-executes through flatpak-spawn --host, which
        // fails at the bus before the command runs — that failure is
        // the wrap's own business, not the capture halves' contract.
        // The paths this contract serves (the runner, the guest) carry
        // no such marker.
        if Path::new("/run/.containerenv").exists() || Path::new("/.dockerenv").exists() {
            return;
        }
        // `sh` because the delta lane's unit probe runs this shape; the
        // exit status and the stdout line are the whole setup.
        let probe = ["sh", "-c", "echo found; exit 2"];
        let any = host_output_any(&probe).expect("any keeps a failing command's stdout");
        assert_eq!(any, "found");
        assert!(host_output(&probe).is_err(), "strict treats the exit as the answer");
    }
}
