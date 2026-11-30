//! The policy engine: who may do what, who asks, and what was decided.
//!
//! The model is Opal's, borrowed whole because it is right, with one
//! deliberate divergence the plan recorded: a newly paired app defaults
//! to **Ask** for everything, not Basic — for a signer a person opts
//! into on purpose, the strict default is the honest one, and relaxing
//! to Basic is one toggle in the panel.
//!
//! * **Basic** — everyday methods sign unattended; sensitive ones ask.
//! * **Ask** — everything asks.
//! * **Trust** — everything signs unattended, sensitive included. This
//!   is what makes Trust the loudest thing in the layer, and why the
//!   doctor grades any app holding it Warn by name.
//!
//! Sensitive — the safe-list direction: at Basic, only kinds the
//! explicit safe list vouches for sign unattended, and everything else
//! asks — the sensitive set the docs narrate (profile and follow
//! writes, relay-list and mute-list writes, deletions, DMs, client
//! auth, the wallet kinds) and every unknown kind alike, plus the
//! decrypt methods, which read what was meant to be private, and
//! NIP-04 encryption, whose whole job is private messages. A sensitive ask may be remembered for
//! at most an hour; that is the longest standing grant the engine can
//! mint, and `approve --remember` is how.
//!
//! Every decision lands in the activity log with its reason, so the
//! panel and the doctor answer "what did this app do" from the same
//! record the decisions made. Privacy mode is the default: entries
//! carry the method, the event kind, and the verdict — never the
//! params, never the content.
//!
//! The kill switch is `lock`: it drops the keys, and a bunker with no
//! keys refuses everything by construction. The engine does not keep a
//! second switch, because two switches are two ways to believe the
//! bunker is dead when it is not.

use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, Result};
use nostr::key::PublicKey;
use nostr::nips::nip46::NostrConnectMethod;
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

use super::bunker::Decision;

/// The three levels a paired app can hold. The default for a newly
/// paired app is `Ask`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Basic,
    Ask,
    Trust,
}

/// Kinds whose writes sign unattended at Basic — the everyday social
/// surface: notes, reposts, reactions, comments, long-form, zap
/// receipts, pin and follow-set lists, blossom authorizations. The
/// blossom kind's safety is the verb's, not the kind's:
/// `is_sensitive` reads the auth's `t` tag, and a `delete`
/// authorization asks the way kind 5 does.
/// The direction is signet's, borrowed with one divergence: only an
/// explicitly safe kind rides, and anything unknown asks — the mute
/// list (10000) is deliberately absent from this list, because a
/// mute-list write reshapes who the identity hears, and the plan
/// counted it sensitive for that reason.
const SAFE_KINDS: &[u16] =
    &[1, 6, 7, 16, 1111, 30023, 30024, 1808, 9735, 10001, 30000, 30001, 24242];

/// Whether this method call reads a private payload or writes a part
/// of the identity an explicit safe list does not vouch for. The
/// decrypt methods always do; NIP-04 encryption does, whose whole job
/// is private messages; a sign_event does for every kind the safe
/// list does not name — the sensitive set the docs narrate (profile,
/// follows, deletions, relay and mute lists, DMs, client auth, the
/// wallet kinds) asks the same way an unknown kind does. An
/// unreadable event asks: what cannot be read cannot be vouched for.
/// The kind is read leniently — the strict typed parse refused whole
/// events over unexpected fields, and sensitivity that fails open into
/// "ask" is the safe direction; a failure that called an event
/// everyday would be the other thing.
fn is_sensitive(method: &NostrConnectMethod, params: &[String]) -> bool {
    match method {
        NostrConnectMethod::Nip04Decrypt | NostrConnectMethod::Nip44Decrypt => true,
        // NIP-04's whole job is private messages: encrypting one is
        // writing one. NIP-44 is general-purpose — blossom auth,
        // arbitrary blobs — and rides at Basic like an everyday sign.
        NostrConnectMethod::Nip04Encrypt => true,
        NostrConnectMethod::SignEvent => match params.first().and_then(|json| event_kind(json)) {
            // A blossom authorization rides the safe list only when
            // the verb it authorizes is not destructive: get, upload
            // and list are the everyday surface, and a `delete` auth
            // can destroy content at a server — a deletion wearing
            // another kind, which asks the way kind 5 does. A verb
            // that cannot be read asks too: what cannot be read
            // cannot be vouched for.
            Some(24242) => params.first().and_then(|json| everyday_blossom_verb(json)).is_none(),
            // try_from, not `as u16`: `as` truncates, so 65536 + 1 or
            // 65536 + 24242 would alias SAFE_KINDS (and skip the
            // Blossom delete check above).
            Some(kind) => !u16::try_from(kind).is_ok_and(|k| SAFE_KINDS.contains(&k)),
            None => true,
        },
        _ => false,
    }
}

/// One paired app: identity, level, and when it was paired. The file
/// form is what persists; the daemon restarts to find its pairings
/// intact, because re-pairing every app after every reboot is how a
/// person stops trusting the feature.
///
/// `name` and `image` are the client metadata the connect may carry
/// (NIP-46's optional fourth param) — the app's own claim about
/// itself, unauthenticated by the protocol's own word, so the panel
/// renders it as a display hint and nothing authorizes by it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Paired {
    pub pubkey: String,
    pub level: Level,
    pub paired_at: u64,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub image: Option<String>,
    /// The permissions the client asked for in its `nostrconnect://`
    /// URI — `method[:kind]` commas, the client's own request. A
    /// display hint like the name: the policy engine's levels decide,
    /// and the perms never widen anything.
    #[serde(default)]
    pub perms: Option<String>,
    /// The client's canonical url, when it claimed one — where a name
    /// is derived at display time for a client that never named
    /// itself. Stored rather than derived-at-pairing so a real name
    /// arriving later still wins: the derivation runs in the views,
    /// name first, url second, fragment last.
    #[serde(default)]
    pub url: Option<String>,
    /// The tombstone: when the person revoked this app. Revocation is
    /// a state, not a deletion — the record stays so the refusal has
    /// teeth across restarts and the panel can offer the way back.
    /// `None` is an app in good standing.
    #[serde(default)]
    pub revoked_at: Option<u64>,
    /// Un-revoked, and not back yet: it takes a fresh URI. Saved,
    /// because the bunker pairs every app on this list when it is
    /// armed, and an unlock is enough to arm it. Left out when false,
    /// so a list with nobody waiting reads as it always did.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub needs_uri: bool,
    /// How many requests the app has made — the list's second line,
    /// the shape Signet's app card carries. A count is not a history:
    /// the log is where the asks are named.
    #[serde(default)]
    pub request_count: u64,
    /// When the app last asked, and in what shape the answer went.
    #[serde(default)]
    pub last_used_at: Option<u64>,
}

/// What `prompts` shows: the ask, enough to decide on. The summary is
/// the glance in words ("Sign a note"); the rest is the decision's
/// material, structured rather than a JSON wall — the kind and its
/// name, the content whole, the sensitive cue, and a detail line for
/// the payload-shaped verbs.
#[derive(Debug, Clone, Serialize)]
pub struct PromptView {
    pub id: String,
    pub app: String,
    /// The raw method, as the app sent it — the panel maps it to a glyph.
    pub method: String,
    pub summary: String,
    /// The event's kind and its name, for a signature ask.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind_label: Option<String>,
    /// The event's content, whole — the judgment is about these words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    /// Whether the kind is one of the identity-, privacy- or
    /// wallet-touching ones — the cue that says look twice.
    pub sensitive: bool,
    /// How many identical asks are waiting behind this one card: a
    /// client that retries while the person reads joins the first
    /// ask instead of stacking a second card, and one answer serves
    /// every waiter.
    pub retries: u64,
    /// A payload shape the struct fields do not carry (the decrypts'
    /// target pubkey). The signature's payload rides `content` now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

struct Prompt {
    app: PublicKey,
    method: NostrConnectMethod,
    params: Vec<String>,
    summary: String,
    /// Every ask that joined this card, each with a response to
    /// receive: the first connect's waiter plus one per identical
    /// retry. One decision answers the lot.
    responders: Vec<oneshot::Sender<Decision>>,
}

/// One line of the activity log: what was asked, by whom, and why it
/// went the way it went. Privacy mode is structural — there is no field
/// a param could hide in.
/// What the log knows it may not lose — a decision (an app asked, a
/// person answered) versus a note (a protocol fact the bunker served
/// or shed without the gate). The distinction exists for the eviction:
/// a flood's notes go first, so the flood cannot evict the record of
/// itself being survived.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub at: u64,
    pub app: String,
    pub method: String,
    pub summary: String,
    pub verdict: String,
    /// Old files predate the flag and load as decisions, which is what
    /// they were.
    #[serde(default)]
    pub note: bool,
}

#[derive(Default)]
struct Inner {
    apps: Vec<Paired>,
    /// Why apps.json could not be read at startup, when it could not.
    /// The file may hold the only copy of who was revoked, so while
    /// this is set nothing writes it and nothing pairs: a pairing could
    /// be a revoked app coming back. Only a restart reads it again.
    apps_fault: Option<String>,
    /// The identity `apps` was paired to, as its file had it. `None`
    /// when there is no file: a new machine, or one whose pairings an
    /// older version wrote.
    identity: Option<String>,
    prompts: Vec<(String, Prompt)>,
    /// `{pubkey}:{method}` until unix-seconds — the remembered answers,
    /// an hour at most by construction of the verb.
    remembered: HashMap<String, u64>,
    log: Vec<LogEntry>,
    next_id: u64,
    /// The batched writes' flags: what changed since the files last
    /// saw it. The per-decision paths (a count, a stamp, a log line)
    /// used to rewrite whole JSON files under the engine lock at the
    /// rate the decisions themselves ran — ten a second at the bunker's
    /// own rate limit — so they mark instead, and the flusher thread
    /// writes at most once per [`FLUSH_PERIOD`]. Structural changes
    /// (pair, revoke, level) persist at once; durability for those is
    /// the point of the files.
    log_dirty: bool,
    apps_dirty: bool,
}

/// What the identity file says after a destroy whose emptied list did
/// not reach the disk. Not hex, so it names no key.
const DESTROYED: &str = "destroyed";

/// How long an Ask waits for a person before it denies itself. A
/// prompt that waited forever was a signature waiting to happen —
/// approved a week later, it executed. Five minutes is what the app
/// on the other side is willing to wait anyway.
const PROMPT_TTL_SECS: u64 = 300;
/// The activity log's cap: the last 500 entries survive, which is
/// more than a person reads and few enough that the file stays a file.
const LOG_CAP: usize = 500;
/// The prompts queue's cap, by the log's own rule: a paired app at
/// Ask level spraying distinct payloads creates a card per request,
/// and the rate limiter bounds the rate, not the queue. At the cap
/// the oldest card is shed — its responders' senders drop, the
/// requester times out, and the person was never asked about what
/// nobody has room to still be asking.
const PROMPTS_MAX: usize = 100;

/// The batched writes' period. A kill can cost the last few seconds of
/// activity log — a record of what apps asked, not state anything
/// decides by — and the flood case the batching exists for (a shed
/// event per attack event, each once rewriting the whole log file
/// under the lock) writes at most once per period now.
const FLUSH_PERIOD: Duration = Duration::from_secs(5);

/// The engine: the [`super::bunker::Gate`] the bunker's worker asks,
/// and the state the socket verbs (`prompts`, `approve`, `deny`,
/// `apps`, `revoke`) drive. Cloneable on purpose — the handle is cheap
/// and the state is shared — because the verbs and the gate are two
/// roads into one decision record.
#[derive(Clone)]
pub struct Engine {
    inner: Arc<Mutex<Inner>>,
    state_path: Option<PathBuf>,
    /// How long an ask waits. The constant in production; the test
    /// seam shrinks it to something a test can wait out.
    prompt_ttl: Duration,
    /// The flusher's bell. The flusher used to tick every
    /// FLUSH_PERIOD whether or not anything was dirty — 17,280 CPU
    /// wakes a day on a daemon with nothing to say — so the marks
    /// ring this and the flusher sleeps through the quiet, waking
    /// only when a mark lands or a batch is due.
    flush_wake: Arc<std::sync::Condvar>,
}

/// The batched writes' two doors, shared by the engine's methods and
/// the flusher thread — the file paths derive from the state dir
/// either way, and a successful write clears the flag it served. A
/// memory-only engine (no state dir) persists nothing and its flags
/// stay set, which costs nothing: there is nothing to flush into.
/// The one writer for state under the state dir: `crate::write_private`
/// — created at 0600, tmp sibling, rename — because the pairing list
/// and the activity log are who-signed-what history, one account's
/// private record, and a bare `std::fs::write` lands at whatever the
/// umask leaves open.
use crate::write_private;

fn persist_log_at(state_path: &Option<PathBuf>, inner: &mut Inner) {
    let Some(file) = state_path.as_ref().map(|dir| dir.join("log.json")) else { return };
    match serde_json::to_string_pretty(&inner.log) {
        Ok(text) => {
            if let Err(e) = write_private(&file, &text) {
                eprintln!("kuma-nostrd: cannot write {file:?}: {e}");
            } else {
                inner.log_dirty = false;
            }
        }
        Err(e) => eprintln!("kuma-nostrd: the activity log did not serialize: {e}"),
    }
}

fn persist_apps_at(state_path: &Option<PathBuf>, inner: &mut Inner) {
    if inner.apps_fault.is_some() {
        // Not dirty either, or the flusher would keep coming back.
        inner.apps_dirty = false;
        return;
    }
    let Some(file) = state_path.as_ref().map(|dir| dir.join("apps.json")) else { return };
    match serde_json::to_string_pretty(&inner.apps) {
        Ok(text) => {
            if let Err(e) = write_private(&file, &text) {
                eprintln!("kuma-nostrd: cannot write {file:?}: {e}");
            } else {
                inner.apps_dirty = false;
            }
        }
        Err(e) => eprintln!("kuma-nostrd: the pairing list did not serialize: {e}"),
    }
}

impl Engine {
    fn with_ttl(state_dir: Option<PathBuf>, prompt_ttl: Duration) -> Self {
        let engine = Self {
            inner: Arc::new(Mutex::new(Inner::default())),
            state_path: state_dir,
            prompt_ttl,
            flush_wake: Arc::new(std::sync::Condvar::new()),
        };
        engine.load_apps();
        engine.load_identity();
        engine.load_log();
        engine.tighten_legacy_state();
        // The batched writes' clock. Spawned only when there is a state
        // dir to flush into, so the memory-only engines of the offline
        // tests spawn nothing. A kill can cost the last few seconds of
        // activity log; a pairing never waits — structural changes
        // persist at once. The loop is condvar-driven now: with
        // nothing dirty it waits without a timeout (zero wakes while
        // idle, where the old fixed 5s sleep woke 17,280 times a day
        // to find nothing), and a mark wakes it into the period's
        // wait — the batching is unchanged, at most one write per
        // FLUSH_PERIOD.
        if engine.state_path.is_some() {
            let inner = Arc::clone(&engine.inner);
            let state_path = engine.state_path.clone();
            let wake = Arc::clone(&engine.flush_wake);
            std::thread::spawn(move || {
                let mut guard = inner.lock().expect("the policy lock");
                loop {
                    if !guard.log_dirty && !guard.apps_dirty {
                        guard = wake.wait(guard).expect("the policy condvar");
                        continue;
                    }
                    // Something is dirty: hold the batch for the
                    // period — a mark during the wait is more of the
                    // same batch, never a reason to flush sooner.
                    let (g, _) =
                        wake.wait_timeout(guard, FLUSH_PERIOD).expect("the policy condvar");
                    guard = g;
                    if guard.log_dirty {
                        persist_log_at(&state_path, &mut guard);
                    }
                    if guard.apps_dirty {
                        persist_apps_at(&state_path, &mut guard);
                    }
                }
            });
        }
        engine
    }

    /// `state_dir` is where `apps.json` lives; `None` makes the engine
    /// memory-only, which is what the offline tests run against.
    pub fn new(state_dir: Option<PathBuf>) -> Self {
        Self::with_ttl(state_dir, Duration::from_secs(PROMPT_TTL_SECS))
    }

    /// The same engine with a window a test can afford to wait out.
    #[cfg(test)]
    fn with_prompt_ttl(state_dir: Option<PathBuf>, ttl: Duration) -> Self {
        Self::with_ttl(state_dir, ttl)
    }

    /// The state file the pairings persist to, if this engine persists.
    fn apps_file(&self) -> Option<PathBuf> {
        self.state_path.as_ref().map(|dir| dir.join("apps.json"))
    }

    /// State files this daemon wrote before the private write existed
    /// are 0644 on disk, and a machine whose pairing never changes
    /// never rewrites them, so startup tightens what it finds. The
    /// metadata is the same either way; the mode should be too.
    /// Failures are ignored: a file a concurrent reader holds open is
    /// a benign loss, and the next flush replaces it at 0600.
    fn tighten_legacy_state(&self) {
        for file in [self.apps_file(), self.log_file()].into_iter().flatten() {
            if file.exists() {
                let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600));
            }
        }
    }

    /// The activity log's file, beside the pairings. Newest last, so a
    /// reader appends; the cap lives at the write.
    fn log_file(&self) -> Option<PathBuf> {
        self.state_path.as_ref().map(|dir| dir.join("log.json"))
    }

    /// The test seam: the flusher's body lives in the thread, which
    /// calls persist_log_at on its own period — a test that wants the
    /// tail durable before a restart makes it so by hand.
    #[cfg(test)]
    fn flush(&self) {
        let mut inner = self.inner.lock().expect("the policy lock");
        if inner.log_dirty {
            persist_log_at(&self.state_path, &mut inner);
        }
        if inner.apps_dirty {
            persist_apps_at(&self.state_path, &mut inner);
        }
    }

    fn load_log(&self) {
        let Some(file) = self.log_file() else { return };
        let Ok(text) = std::fs::read_to_string(&file) else { return };
        match serde_json::from_str::<Vec<LogEntry>>(&text) {
            Ok(log) => {
                self.inner.lock().expect("the policy lock").log = log;
            }
            Err(e) => {
                eprintln!("kuma-nostrd: {file:?} did not parse; starting with an empty log: {e}")
            }
        }
    }

    /// The activity log's one door: push, cap, mark. The write itself
    /// is the flusher's — batching is the point — so a flood's shed
    /// entries cost memory (capped) and a flag, not a file rewrite
    /// each. And the cap's eviction is ordered: notes go first, oldest
    /// first, so a flood of shed events fills and sheds its own kind
    /// instead of pushing the decisions — the record an incident
    /// reads — out the front.
    fn record_log(&self, inner: &mut Inner, entry: LogEntry) {
        inner.log.push(entry);
        if inner.log.len() > LOG_CAP {
            let mut still = inner.log.len() - LOG_CAP;
            let mut idx = 0;
            while still > 0 && idx < inner.log.len() {
                if inner.log[idx].note {
                    inner.log.remove(idx);
                    still -= 1;
                } else {
                    idx += 1;
                }
            }
            // More overflow than the log holds notes for: the oldest
            // entries go regardless of kind, the cap's original rule.
            while still > 0 {
                inner.log.remove(0);
                still -= 1;
            }
        }
        inner.log_dirty = true;
        // The flusher sleeps through the quiet: a mark rings the bell
        // so the batched write lands one period after the entry, not
        // whenever the old fixed tick happened to fall.
        self.flush_wake.notify_all();
    }

    /// The activity log, oldest first — what the `log` verb answers
    /// and what the panel's Activity tab renders newest-first.
    pub fn log(&self) -> Vec<LogEntry> {
        self.inner.lock().expect("the policy lock").log.clone()
    }

    fn load_apps(&self) {
        let Some(file) = self.apps_file() else { return };
        let read = match std::fs::read_to_string(&file) {
            Ok(text) => serde_json::from_str::<Vec<Paired>>(&text).map_err(|e| e.to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(e) => Err(e.to_string()),
        };
        let mut inner = self.inner.lock().expect("the policy lock");
        match read {
            Ok(apps) => inner.apps = apps,
            Err(e) => {
                let fault = format!("cannot read the pairing list {}: {e}", file.display());
                eprintln!("kuma-nostrd: {fault}; pairing is off and the file is left alone");
                inner.apps_fault = Some(fault);
            }
        }
    }

    /// Why the pairing list could not be read, when it could not. While
    /// this answers, no app is paired and none can be.
    pub fn pairings_fault(&self) -> Option<String> {
        self.inner.lock().expect("the policy lock").apps_fault.clone()
    }

    fn persist_apps(&self, inner: &mut Inner) {
        persist_apps_at(&self.state_path, inner);
    }

    /// The identity's file. Not a field in apps.json: an older version
    /// after a rollback reads that as a plain list, and would take any
    /// other shape for no pairings and write over it.
    fn identity_file(&self) -> Option<PathBuf> {
        self.state_path.as_ref().map(|dir| dir.join("identity"))
    }

    fn load_identity(&self) {
        let Some(file) = self.identity_file() else { return };
        let identity = match std::fs::read_to_string(&file) {
            Ok(text) => Some(text.trim().to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            // A file that cannot be read vouches for nobody. The empty
            // name matches no key, so the pairings are not trusted.
            Err(e) => {
                eprintln!("kuma-nostrd: cannot read {file:?}: {e}");
                Some(String::new())
            }
        };
        self.inner.lock().expect("the policy lock").identity = identity;
    }

    /// Tie the pairings to the identity being armed. They were a
    /// person's decisions about one key, so a different key starts
    /// without them, however the old one went: a destroy, or a keyring
    /// that was reset. With no identity recorded they are taken as this
    /// key's, which is what an upgrade finds.
    pub fn bind_identity(&self, identity: &PublicKey) {
        let mut inner = self.inner.lock().expect("the policy lock");
        let hex = identity.to_string();
        if inner.identity.as_deref() == Some(hex.as_str()) {
            return;
        }
        let saved = match inner.identity {
            // Another identity's list, and it cannot be read to be
            // emptied. The old name stays, so the start that can read
            // the list forgets it then.
            Some(_) if inner.apps_fault.is_some() => return,
            Some(_) => self.forget_locked(&mut inner, "the bunker has a new identity"),
            None => true,
        };
        inner.identity = Some(hex.clone());
        // The list goes to disk first. Were the new name there beside
        // the old list, the next start would trust it, so if the list
        // did not save, the old name stays and that start forgets it.
        if saved {
            self.write_identity(&hex);
        }
    }

    fn write_identity(&self, identity: &str) {
        let Some(file) = self.identity_file() else { return };
        if let Err(e) = write_private(&file, identity) {
            eprintln!("kuma-nostrd: cannot write {file:?}: {e}");
        }
    }

    /// The destroy verb's half: everything decided about the identity
    /// goes with it, so even the same key imported again starts clean.
    pub fn forget_pairings(&self) {
        let mut inner = self.inner.lock().expect("the policy lock");
        self.forget_locked(&mut inner, "the bunker's identity was destroyed");
        // A name no key has. If the list could not be saved, the same key
        // would claim it again, and `has_identity` has to say no.
        inner.identity = Some(DESTROYED.into());
        self.write_identity(DESTROYED);
    }

    /// Whether this account has an identity, as far as its files say. A
    /// locked keyring cannot answer that. Before 45.9.0 nothing recorded
    /// one, but a paired app means there was.
    pub fn has_identity(&self) -> bool {
        let inner = self.inner.lock().expect("the policy lock");
        match inner.identity.as_deref() {
            Some(identity) => identity != DESTROYED,
            None => !inner.apps.is_empty(),
        }
    }

    /// Unpair every app, and drop the remembered answers and waiting
    /// prompts (a dropped prompt denies its asks). A revoked app stays
    /// revoked, because that was the person's word about the app, but
    /// at Ask: un-revoking it must not bring back its old level. The
    /// log stays. Answers whether the list reached the disk.
    fn forget_locked(&self, inner: &mut Inner, why: &str) -> bool {
        let gone: Vec<String> = inner
            .apps
            .iter()
            .filter(|p| p.revoked_at.is_none())
            .map(|p| p.pubkey.clone())
            .collect();
        inner.apps.retain(|p| p.revoked_at.is_some());
        for revoked in &mut inner.apps {
            revoked.level = Level::Ask;
        }
        inner.remembered.clear();
        inner.prompts.clear();
        for app in gone {
            self.record_log(
                inner,
                LogEntry {
                    at: unix_now(),
                    app,
                    method: "identity".into(),
                    summary: why.into(),
                    verdict: "removed".into(),
                    note: false,
                },
            );
        }
        // Dirty first: a write that fails leaves it set, and the
        // flusher tries again.
        inner.apps_dirty = true;
        self.persist_apps(inner);
        self.flush_wake.notify_all();
        inner.apps_fault.is_none() && (self.state_path.is_none() || !inner.apps_dirty)
    }

    /// Pair an app, or find it already paired. The default level is
    /// Ask, and no path changes a level except the panel's toggle —
    /// pairing is not a decision the daemon makes for anyone. The
    /// metadata (the app's name and image, its own unverified claim)
    /// lands on the first pairing and fills in on reconnects: an app
    /// that ships a name later gets the better label.
    pub fn pair_with_metadata(
        &self,
        app: &PublicKey,
        name: Option<String>,
        image: Option<String>,
        perms: Option<String>,
        url: Option<String>,
    ) {
        let mut inner = self.inner.lock().expect("the policy lock");
        // The bunker refuses the connect before it gets here.
        if inner.apps_fault.is_some() {
            return;
        }
        let hex = app.to_string();
        if let Some(paired) = inner.apps.iter_mut().find(|p| p.pubkey == hex) {
            // A fill-in is a change to the persisted record: without
            // the flag, a reconnect that taught the pairing its name
            // wrote it to memory only and a restart forgot it. The
            // unchanged path persists nothing.
            let mut filled = std::mem::take(&mut paired.needs_uri);
            if paired.name.is_none() {
                filled |= name.is_some();
                paired.name = name;
            }
            if paired.image.is_none() {
                filled |= image.is_some();
                paired.image = image;
            }
            // A nostrconnect URI's perms fill in on pairing; they do
            // not overwrite a claim the app made later.
            if paired.perms.is_none() {
                filled |= perms.is_some();
                paired.perms = perms;
            }
            if paired.url.is_none() {
                filled |= url.is_some();
                paired.url = url;
            }
            if filled {
                self.persist_apps(&mut inner);
            }
            return;
        }
        inner.apps.push(Paired {
            pubkey: hex.clone(),
            level: Level::Ask,
            paired_at: unix_now(),
            name,
            image,
            perms,
            url,
            revoked_at: None,
            needs_uri: false,
            request_count: 0,
            last_used_at: None,
        });
        self.record_log(
            &mut inner,
            LogEntry {
                at: unix_now(),
                app: hex,
                method: "connect".into(),
                summary: "paired".into(),
                verdict: "paired at ask".into(),
                note: false,
            },
        );
        self.persist_apps(&mut inner);
    }

    #[cfg(test)]
    fn pair(&self, app: &PublicKey) {
        self.pair_with_metadata(app, None, None, None, None);
    }

    /// The paired apps, for the `apps` verb.
    pub fn apps(&self) -> Vec<Paired> {
        self.inner.lock().expect("the policy lock").apps.clone()
    }

    /// Forget an app. Answers whether one was actually removed, so the
    /// verb can tell the caller "no such app" instead of nodding.
    /// Revoke an app: the tombstone's act. The record stays — revoked,
    /// not deleted, so the refusal has teeth across restarts and the
    /// panel can offer the way back — while the standing answers go,
    /// because a grant the person erased does not come back with the
    /// un-revoke. Answers whether a paired app was found, so the verb
    /// can tell the caller "no such app".
    pub fn revoke(&self, app: &str) -> bool {
        let mut inner = self.inner.lock().expect("the policy lock");
        let Some(paired) = inner.apps.iter_mut().find(|p| p.pubkey == app) else {
            return false;
        };
        let fresh = paired.revoked_at.is_none();
        paired.revoked_at = Some(unix_now());
        inner.remembered.retain(|key, _| !key.starts_with(&format!("{app}:")));
        if fresh {
            self.record_log(
                &mut inner,
                LogEntry {
                    at: unix_now(),
                    app: app.to_string(),
                    method: "revoke".into(),
                    summary: "the person revoked the app".into(),
                    verdict: "tombstoned".into(),
                    note: false,
                },
            );
        }
        self.persist_apps(&mut inner);
        true
    }

    /// Make an un-revoked app wait for a fresh URI again: the pairing
    /// that cleared it never reached the app.
    pub fn needs_uri_again(&self, app: &str) {
        let mut inner = self.inner.lock().expect("the policy lock");
        if let Some(paired) = inner.apps.iter_mut().find(|p| p.pubkey == app) {
            paired.needs_uri = true;
            self.persist_apps(&mut inner);
        }
    }

    /// Clear a tombstone: the person un-revoked. The way back in is a
    /// freshly minted URI — the app's original secret burned at its
    /// first connect — so the un-revoke opens the door without
    /// opening the gate: the pairing lands when the app presents the
    /// new URI.
    pub fn unrevoke(&self, app: &str) -> bool {
        let mut inner = self.inner.lock().expect("the policy lock");
        let Some(paired) = inner.apps.iter_mut().find(|p| p.pubkey == app) else {
            return false;
        };
        if paired.revoked_at.is_none() {
            return false;
        }
        paired.revoked_at = None;
        paired.needs_uri = true;
        self.record_log(
            &mut inner,
            LogEntry {
                at: unix_now(),
                app: app.to_string(),
                method: "unrevoke".into(),
                summary: "the person un-revoked the app".into(),
                verdict: "cleared".into(),
                note: false,
            },
        );
        self.persist_apps(&mut inner);
        true
    }

    /// The person's label for an app: what the ask cards and the
    /// pairing list show instead of a pubkey fragment. The person's
    /// word outranks the client's own metadata claim, so this sets
    /// rather than fills. Answers whether a paired app was found.
    pub fn rename(&self, app: &str, name: &str) -> bool {
        let mut inner = self.inner.lock().expect("the policy lock");
        let Some(paired) = inner.apps.iter_mut().find(|p| p.pubkey == app) else {
            return false;
        };
        paired.name = Some(name.to_string());
        self.record_log(
            &mut inner,
            LogEntry {
                at: unix_now(),
                app: app.to_string(),
                method: "label".into(),
                summary: "the person named the app".into(),
                verdict: "named".into(),
                note: false,
            },
        );
        self.persist_apps(&mut inner);
        true
    }

    /// The person's delete: the record and its standing answers go
    /// together — the same deletion the app's own goodbye performs,
    /// logged as the person's act. Not a tombstone: revoke is the
    /// ban, delete is the removal, and re-pairing is a fresh URI
    /// either way.
    pub fn delete(&self, app: &str) -> bool {
        let mut inner = self.inner.lock().expect("the policy lock");
        let removed = remove_app(&mut inner, app);
        if removed {
            self.record_log(
                &mut inner,
                LogEntry {
                    at: unix_now(),
                    app: app.to_string(),
                    method: "delete".into(),
                    summary: "the person deleted the app".into(),
                    verdict: "removed".into(),
                    note: false,
                },
            );
            self.persist_apps(&mut inner);
        }
        removed
    }

    /// The app's own goodbye: the removal delete does, logged as the
    /// caller's act rather than the person's. A logout from an app
    /// with no session removes nothing and is still answered — the
    /// ack is the courtesy, the log the record only when there was
    /// something to remove.
    pub fn logout(&self, app: &str) -> bool {
        let mut inner = self.inner.lock().expect("the policy lock");
        let removed = remove_app(&mut inner, app);
        if removed {
            self.record_log(
                &mut inner,
                LogEntry {
                    at: unix_now(),
                    app: app.to_string(),
                    method: "logout".into(),
                    summary: "the app ended its own session".into(),
                    verdict: "removed".into(),
                    note: false,
                },
            );
            self.persist_apps(&mut inner);
        }
        removed
    }

    /// A protocol-level fact the bunker served or shed without the
    /// gate — `switch_relays` names its relays to any paired app, a
    /// sender over its rate is answered with nothing — recorded so
    /// the activity log's answer stays complete. The verdict is a
    /// fact here, not a decision.
    pub fn noted(&self, app: &str, method: &str, summary: String, verdict: &str) {
        let mut inner = self.inner.lock().expect("the policy lock");
        self.record_log(
            &mut inner,
            LogEntry {
                at: unix_now(),
                app: app.to_string(),
                method: method.into(),
                summary,
                verdict: verdict.into(),
                note: true,
            },
        );
    }

    /// The pending asks, for the `prompts` verb and the panel. The
    /// signature's material is structured here — kind, its name, the
    /// content whole — because the decision's rows are the daemon's
    /// vocabulary to speak, not the panel's to parse.
    pub fn prompts(&self) -> Vec<PromptView> {
        let inner = self.inner.lock().expect("the policy lock");
        inner
            .prompts
            .iter()
            .map(|(id, prompt)| {
                let event_json = (prompt.method == NostrConnectMethod::SignEvent)
                    .then(|| prompt.params.first())
                    .flatten();
                let kind = event_json.and_then(|json| event_kind(json));
                PromptView {
                    id: id.clone(),
                    app: prompt.app.to_string(),
                    method: format!("{:?}", prompt.method),
                    summary: prompt.summary.clone(),
                    kind,
                    kind_label: kind.and_then(kind_label).map(str::to_string),
                    content: event_json.and_then(|json| event_content(json)),
                    sensitive: is_sensitive(&prompt.method, &prompt.params),
                    retries: prompt.responders.len() as u64,
                    detail: detail(&prompt.method, &prompt.params),
                }
            })
            .collect()
    }

    /// Answer an ask with yes. `remember` grants the same method a
    /// standing answer for the given duration — the longest the engine
    /// can mint, and the only standing grant besides Trust.
    pub fn approve(&self, id: &str, remember: Option<Duration>) -> Result<()> {
        self.answer(id, Decision::Allow, remember)
    }

    /// Answer an ask with no.
    pub fn deny(&self, id: &str) -> Result<()> {
        self.answer(id, Decision::Deny("denied".into()), None)
    }

    fn answer(&self, id: &str, decision: Decision, remember: Option<Duration>) -> Result<()> {
        let mut inner = self.inner.lock().expect("the policy lock");
        let index = inner
            .prompts
            .iter()
            .position(|(prompt_id, _)| prompt_id == id)
            .ok_or_else(|| anyhow!("no prompt {id}"))?;
        let (_, prompt) = inner.prompts.remove(index);
        // A prompt can outlive its own app's revocation: the ask was
        // planned while paired, the lock came off for the human's
        // decision, and a revoke in that window tombstones the app
        // without draining the queue (#83 lane 4). The gate's own
        // state vetoes here — an approval answering a dead app's ask
        // would sign for a revoked app, and a standing grant minted
        // in the same breath would outlive the tombstone it contradicts.
        let revoked =
            inner.apps.iter().any(|p| p.pubkey == prompt.app.to_string() && p.revoked_at.is_some());
        let decision = if revoked {
            Decision::Deny("the app was revoked while this ask waited".into())
        } else {
            decision
        };
        // The channel is the single arbiter of who decides: a send
        // that lands is the decision, and a send that fails means the
        // window closed first and the wait is gone. One answer goes to
        // every waiter the card collected — the first ask and its
        // retries together — and the verdict is honest about whether
        // anyone was still there to receive it.
        let answer_verdict = match &decision {
            Decision::Allow => "allowed".to_string(),
            Decision::Deny(reason) => format!("denied: {reason}"),
        };
        let mut received = false;
        for responder in prompt.responders {
            if responder.send(decision.clone()).is_ok() {
                received = true;
            }
        }
        // The remember grant rides the delivery. An approval nobody
        // received answered an ask the app had already timed out of —
        // minting its standing grant anyway would sign future asks on
        // the strength of a click the app never benefited from; the
        // person's yes is re-asked when the app asks again.
        if received {
            if let Decision::Allow = decision {
                if let Some(duration) = remember {
                    if let Some(key) = remember_key(&prompt.app, &prompt.method, &prompt.params) {
                        inner.remembered.insert(key, unix_now() + duration.as_secs());
                    }
                }
            }
        }
        let verdict = if received {
            answer_verdict
        } else {
            "an answer came after the window closed".to_string()
        };
        self.record_log(
            &mut inner,
            LogEntry {
                at: unix_now(),
                app: prompt.app.to_string(),
                method: format!("{:?}", prompt.method),
                summary: prompt.summary.clone(),
                verdict,
                note: false,
            },
        );
        Ok(())
    }

    /// The activity log, newest last.
    pub fn activity(&self) -> Vec<LogEntry> {
        self.inner.lock().expect("the policy lock").log.clone()
    }

    /// Set an app's level — the panel's one toggle, the thing that
    /// relaxes a new app's Ask to Basic or escalates to the standing
    /// grant the doctor will warn about. Unknown apps are refused:
    /// leveling an app that never paired is a typo, not a policy.
    ///
    /// The app's remembered approvals go too, even if the level is the
    /// one it already had: they would answer before the level does.
    pub fn set_level(&self, app: &str, level: Level) -> Result<()> {
        let mut inner = self.inner.lock().expect("the policy lock");
        let paired = inner
            .apps
            .iter_mut()
            .find(|p| p.pubkey == app)
            .ok_or_else(|| anyhow!("no paired app {app}"))?;
        paired.level = level;
        inner.remembered.retain(|key, _| !key.starts_with(&format!("{app}:")));
        self.persist_apps(&mut inner);
        Ok(())
    }
}

impl super::bunker::Gate for Engine {
    async fn decide(
        &self,
        app: &PublicKey,
        method: &NostrConnectMethod,
        params: &[String],
    ) -> Decision {
        let summary = summarize(method, params);
        let sensitive = is_sensitive(method, params);

        // One lock from reading the app's record to queueing its
        // prompt. The ask was planned while the app was paired, but
        // this runs on its own thread, and a logout, delete or revoke
        // can land first. An ask never pairs an app: only a connect
        // does.
        let (id, rx) = {
            let mut inner = self.inner.lock().expect("the policy lock");
            // The ask is a use of the app's pairing, whatever the level
            // answers: the count and the last-used stamp are the list's
            // second line, and they ride the same lock as the level
            // read so they cannot disagree with a decision made here.
            let Some(paired) = inner
                .apps
                .iter_mut()
                .find(|p| p.pubkey == app.to_string() && p.revoked_at.is_none())
            else {
                return Decision::Deny("this app is no longer paired".into());
            };
            paired.request_count += 1;
            paired.last_used_at = Some(unix_now());
            let level = paired.level;
            let trusted_everywhere = level == Level::Trust;
            // Expired grants are pruned where they are consulted: an
            // expired entry answers the same as an absent one, but a
            // map that is only ever consulted is never only grown.
            inner.remembered.retain(|_, until| *until > unix_now());
            let trusted_here = remember_key(app, method, params).is_some_and(|key| {
                inner.remembered.get(&key).is_some_and(|until| *until > unix_now())
            });
            let allowed_without_asking =
                trusted_everywhere || trusted_here || (level == Level::Basic && !sensitive);
            if allowed_without_asking {
                let verdict = if trusted_everywhere {
                    "allowed (trust)"
                } else if trusted_here {
                    "allowed (remembered)"
                } else {
                    "allowed (basic)"
                };
                self.record_log(
                    &mut inner,
                    LogEntry {
                        at: unix_now(),
                        app: app.to_string(),
                        method: format!("{method:?}"),
                        summary: summary.clone(),
                        verdict: verdict.into(),
                        note: false,
                    },
                );
                // The count and last-used stamp ride the flusher: this
                // is the per-decision path, the one that ran at the
                // rate the decisions ran, and it used to rewrite
                // apps.json whole each time — under the lock every
                // verb contends on. The pairing's STRUCTURE changes
                // persist at once; this is bookkeeping.
                inner.apps_dirty = true;
                self.flush_wake.notify_all();
                return Decision::Allow;
            }

            // The ask: an id, a channel, and the lock released the
            // moment the prompt is registered — the answer comes back
            // through the oneshot whenever it comes. An identical ask
            // that arrives while this one waits joins it instead of
            // stacking a second card: one decision answers every
            // waiter, each through its own response id.
            let (tx, rx) = oneshot::channel();
            let joined = inner
                .prompts
                .iter_mut()
                .find(|(_, p)| p.app == *app && p.method == *method && p.params == params);
            let id = match joined {
                Some((existing_id, existing)) => {
                    // The joining ask borrows the card's id for its
                    // expiry bookkeeping; its own response id lives in
                    // its request event, not here.
                    existing.responders.push(tx);
                    existing_id.clone()
                }
                None => {
                    inner.next_id += 1;
                    let id = format!("{}-{:04}", unix_now(), inner.next_id);
                    inner.prompts.push((
                        id.clone(),
                        Prompt {
                            app: *app,
                            method: *method,
                            params: params.to_vec(),
                            summary: summary.clone(),
                            responders: vec![tx],
                        },
                    ));
                    // The cap is the log's eviction, run here: shed the
                    // oldest, whose askers time out waiting on senders
                    // that no longer exist.
                    if inner.prompts.len() > PROMPTS_MAX {
                        inner.prompts.remove(0);
                    }
                    id
                }
            };
            (id, rx)
        };
        eprintln!("kuma-nostrd: asking {id}: {summary}");
        // The window: a prompt that waited forever was a signature
        // waiting to happen. On expiry the ask denies itself, leaves
        // the queue, and the log records it — the app on the other
        // side gets its refusal, and approving the stale id later is
        // the honest error.
        match tokio::time::timeout(self.prompt_ttl, rx).await {
            Ok(Ok(decision)) => decision,
            Ok(Err(_)) => Decision::Deny("the prompt was dropped".into()),
            Err(_) => {
                let mut inner = self.inner.lock().expect("the policy lock");
                // An answer may have landed in the gap between the
                // deadline and this lock: its send failed against a
                // wait already gone, and its verdict is already in the
                // log. Only a prompt still in the queue is one nobody
                // answered — this arm logs the expiry for that one.
                if inner.prompts.iter().any(|(prompt_id, _)| prompt_id == &id) {
                    inner.prompts.retain(|(prompt_id, _)| prompt_id != &id);
                    self.record_log(
                        &mut inner,
                        LogEntry {
                            at: unix_now(),
                            app: app.to_string(),
                            method: format!("{method:?}"),
                            summary,
                            verdict: "expired unanswered".into(),
                            note: false,
                        },
                    );
                }
                Decision::Deny("the ask timed out unanswered".into())
            }
        }
    }
}
/// The logout's body: the record, its standing answers and its waiting
/// prompts go together (a dropped prompt denies its asks) — the app's own goodbye is a deletion, not a tombstone,
/// because re-pairing is a fresh URI either way. Does not persist;
/// the caller does, and logs what it removed.
fn remove_app(inner: &mut Inner, app: &str) -> bool {
    let before = inner.apps.len();
    inner.apps.retain(|p| p.pubkey != app);
    inner.remembered.retain(|key, _| !key.starts_with(&format!("{app}:")));
    inner.prompts.retain(|(_, prompt)| prompt.app.to_string() != app);
    inner.apps.len() < before
}

/// The exact event an approval shows, privacy mode's one exception: a
/// signature cannot be judged blind, so the event's content rides in
/// whole — carried in the view's `content` field, not a JSON wall.
/// The decrypt methods name their scope without their payload — the
/// payload is the secret, and the prompt is rendered on screens.
fn detail(method: &NostrConnectMethod, params: &[String]) -> Option<String> {
    match method {
        NostrConnectMethod::Nip04Decrypt | NostrConnectMethod::Nip44Decrypt => {
            params.first().map(|pk| format!("decrypt for {}", peer_name(pk)))
        }
        NostrConnectMethod::Nip04Encrypt => {
            params.first().map(|pk| format!("encrypt for {}", peer_name(pk)))
        }
        _ => None,
    }
}

/// The app sends this as plain text, so it is shown only when it is a
/// key, and as the key kuma read. Anything else could put the app's own
/// words, or terminal control codes, in the prompt.
fn peer_name(raw: &str) -> String {
    match PublicKey::parse(raw) {
        Ok(key) => key.to_string(),
        Err(_) => "an unreadable key".into(),
    }
}

/// The kind number an event JSON carries, read leniently — a number or
/// a numeric string, and nothing else about the shape matters. The
/// strict typed parse refused whole events over fields it did not
/// expect, and every one of them became "unreadable" to the one person
/// whose decision was being asked.
fn event_kind(json: &str) -> Option<u64> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    match value.get("kind")? {
        serde_json::Value::Number(n) => n.as_u64(),
        serde_json::Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

/// Every action a blossom authorization (kind 24242) could allow, in the
/// order the app wrote them. All the `t` tags and all their values,
/// because the signature covers every one and a server may accept any.
/// A value that is not text counts too, as an empty action.
fn blossom_verbs(json: &str) -> Vec<String> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let Some(tags) = value.get("tags").and_then(|tags| tags.as_array()) else {
        return Vec::new();
    };
    tags.iter()
        .filter_map(|tag| tag.as_array())
        .filter(|tag| tag.first().and_then(|name| name.as_str()) == Some("t"))
        .flat_map(|tag| &tag[1..])
        .map(|verb| verb.as_str().unwrap_or_default().to_string())
        .collect()
}

/// The one action of a blossom authorization that needs no asking at
/// Basic and can be remembered. `None` for anything else, including the
/// same safe action twice.
fn everyday_blossom_verb(json: &str) -> Option<&'static str> {
    match blossom_verbs(json).as_slice() {
        [only] => ["get", "upload", "list"].into_iter().find(|verb| verb == only),
        _ => None,
    }
}

/// What a blossom authorization allows, for the prompt and the log. An
/// action kuma doesn't know is "something else": the app wrote its name,
/// and it must not choose the words a person approves.
fn blossom_summary(json: &str) -> String {
    let verbs = blossom_verbs(json);
    match verbs.as_slice() {
        [] => return "Sign blossom authorization".into(),
        [only] => match only.as_str() {
            "get" => return "Authorize a download (blossom auth)".into(),
            "upload" => return "Authorize an upload (blossom auth)".into(),
            "delete" => return "Delete blobs (blossom auth)".into(),
            "list" => return "List blobs (blossom auth)".into(),
            _ => {}
        },
        _ => {}
    }
    let mut named: Vec<&str> = Vec::new();
    for verb in &verbs {
        let name = ["get", "upload", "list", "delete", "media"]
            .into_iter()
            .find(|known| known == verb)
            .unwrap_or("something else");
        if !named.contains(&name) {
            named.push(name);
        }
    }
    format!("Sign blossom authorization for: {}", named.join(", "))
}

/// The event's content, whole, when it is a string field — the
/// judgment's material.
fn event_content(json: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    value.get("content").and_then(|c| c.as_str()).map(str::to_string)
}

/// What a kind number means — the noun for the detail row. The
/// unknown kinds stay honest with their number rather than pretending
/// to a phrase. (Signet's table, kept.)
fn kind_label(kind: u64) -> Option<&'static str> {
    Some(match kind {
        0 => "Metadata",
        1 => "Note",
        3 => "Contacts",
        4 => "DM",
        5 => "Delete",
        6 => "Repost",
        7 => "Reaction",
        8 => "Badge Award",
        9 => "Chat Message",
        10 => "Group Chat",
        1984 => "Report",
        9734 => "Zap Request",
        9735 => "Zap",
        10000 => "Mute List",
        10001 => "Pin List",
        10002 => "Relay List",
        22242 => "HTTP Auth",
        24242 => "Blossom Auth",
        27235 => "HTTP Auth",
        30000 => "Categorized People",
        30001 => "Categorized Bookmarks",
        30023 => "Long-form Content",
        30078 => "App-specific Data",
        _ => return None,
    })
}

/// What a signature ask is, in words — Signet's present-tense table,
/// the sentence a person decides on. The unknown kinds say their
/// number; an unreadable event says so as a shape, not a shrug.
fn sign_event_summary(params: &[String]) -> String {
    match params.first().and_then(|json| event_kind(json)) {
        Some(kind) => match kind {
            0 => "Update profile".into(),
            1 => "Sign a note".into(),
            3 => "Update contacts".into(),
            4 => "Send DM".into(),
            5 => "Delete event".into(),
            6 => "Repost".into(),
            7 => "Sign a reaction".into(),
            9 => "Sign chat message".into(),
            9734 => "Sign zap request".into(),
            9735 => "Sign zap".into(),
            10002 => "Update relay list".into(),
            22242 => "Sign http auth".into(),
            24133 => "Sign NIP-46 response".into(),
            24242 => blossom_summary(params.first().map_or("", String::as_str)),
            27235 => "Sign http auth".into(),
            30023 => "Sign article".into(),
            other => format!("Sign event (kind {other})"),
        },
        None => "Sign event".into(),
    }
}

/// The ask's one line, for the prompt and the log alike: the method in
/// words. Never the content — the summary goes in the log, and a log
/// that carries every signed sentence is a diary nobody asked for.
fn summarize(method: &NostrConnectMethod, params: &[String]) -> String {
    match method {
        NostrConnectMethod::SignEvent => sign_event_summary(params),
        NostrConnectMethod::GetPublicKey => "Get public key".into(),
        NostrConnectMethod::Nip04Encrypt => "Encrypt message (NIP-04)".into(),
        NostrConnectMethod::Nip04Decrypt => "Decrypt message (NIP-04)".into(),
        NostrConnectMethod::Nip44Encrypt => "Encrypt message (NIP-44)".into(),
        NostrConnectMethod::Nip44Decrypt => "Decrypt message (NIP-44)".into(),
        NostrConnectMethod::Ping => "Ping".into(),
        other => format!("{other:?}").to_lowercase(),
    }
}

/// Scope remembered standing grants so `SignEvent` remembers only the
/// specific event kind (and for kind 24242 Blossom auth, the specific
/// `t` verb), and the crypto methods remember only the specific peer:
/// params[0] of encrypt/decrypt is the counterparty pubkey, and a
/// remember that ignored it would let "always decrypt for peer A"
/// silently approve "decrypt for peer B" — the same shape the
/// SignEvent scoping closes (#114's lesson applied one door over).
fn remember_key(app: &PublicKey, method: &NostrConnectMethod, params: &[String]) -> Option<String> {
    match method {
        NostrConnectMethod::SignEvent => {
            let json = params.first()?;
            let kind = u16::try_from(event_kind(json)?).ok()?;
            if kind == 24242 {
                let verb = everyday_blossom_verb(json)?;
                Some(format!("{app}:{method:?}:{kind}:{verb}"))
            } else {
                Some(format!("{app}:{method:?}:{kind}"))
            }
        }
        // The crypto methods' first param is the peer the payload is
        // for (encrypt) or from (decrypt). A grant scoped without it
        // is a grant to every peer.
        NostrConnectMethod::Nip04Encrypt
        | NostrConnectMethod::Nip04Decrypt
        | NostrConnectMethod::Nip44Encrypt
        | NostrConnectMethod::Nip44Decrypt => {
            let peer = params.first()?;
            Some(format!("{app}:{method:?}:{peer}"))
        }
        _ => Some(format!("{app}:{method:?}")),
    }
}

pub(crate) fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

#[cfg(test)]
mod tests {
    use super::super::bunker::Gate;
    use super::*;

    fn engine() -> Engine {
        Engine::new(None)
    }

    fn app() -> PublicKey {
        nostr::key::Keys::generate().public_key()
    }

    /// The pairing list and the activity log are one account's record
    /// of who signed what. Sitting under the user's own home is not a
    /// permission: these two hold the mode the daemon's own writes
    /// produce, and the migration for files an older daemon left at
    /// 0644.
    #[test]
    fn persisted_state_files_are_private() {
        let dir = tempfile::tempdir().unwrap();
        let engine =
            Engine::with_prompt_ttl(Some(dir.path().to_path_buf()), Duration::from_secs(1));
        engine.pair_with_metadata(&app(), Some("a client".into()), None, None, None);
        engine.noted(&app().to_string(), "GetPublicKey", "asked".to_string(), "served");
        engine.flush();
        for file in ["apps.json", "log.json"] {
            let path = dir.path().join(file);
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "{file} must be 0600: the pairing history is one account's, and the umask is nobody's guarantee");
        }
    }

    #[test]
    fn legacy_world_readable_state_is_tightened_on_startup() {
        let dir = tempfile::tempdir().unwrap();
        // What a daemon from before the private write left behind: both
        // files, world-readable, valid content the loader must still
        // parse after tightening.
        for (file, body) in [("apps.json", "[]"), ("log.json", "[]")] {
            let path = dir.path().join(file);
            std::fs::write(&path, body).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        let _engine =
            Engine::with_prompt_ttl(Some(dir.path().to_path_buf()), Duration::from_secs(1));
        for file in ["apps.json", "log.json"] {
            let path = dir.path().join(file);
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "startup tightens legacy {file}");
        }
    }

    #[test]
    fn a_crash_leftover_tmp_does_not_wedge_the_flush_and_the_dir_is_private() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        std::fs::create_dir_all(&state).unwrap();
        // What a kill between write and rename leaves behind.
        let tmp = state.join(".apps.json.kuma-tmp");
        std::fs::write(&tmp, "half").unwrap();
        let engine = Engine::with_prompt_ttl(Some(state.clone()), Duration::from_secs(1));
        engine.pair_with_metadata(&app(), Some("a client".into()), None, None, None);
        engine.flush();
        assert!(!tmp.exists(), "the stale tmp goes before the create_new");
        let mode = std::fs::metadata(&state).unwrap().permissions().mode();
        assert_eq!(
            mode & 0o777,
            0o700,
            "the dir tightens too: 0600 files in a 0755 dir are enumerable, and the names alone are history"
        );
    }

    fn everyday(method: &NostrConnectMethod) -> Vec<String> {
        match method {
            // A text note is as everyday as signing gets.
            NostrConnectMethod::SignEvent => {
                let unsigned = nostr::event::UnsignedEvent::new(
                    nostr::key::Keys::generate().public_key(),
                    nostr::types::Timestamp::now(),
                    nostr::event::Kind::TextNote,
                    [],
                    "hello",
                );
                vec![unsigned.as_json()]
            }
            _ => vec![],
        }
    }

    fn kind_write(kind: u16) -> Vec<String> {
        let unsigned = nostr::event::UnsignedEvent::new(
            nostr::key::Keys::generate().public_key(),
            nostr::types::Timestamp::now(),
            nostr::event::Kind::from_u16(kind),
            [],
            "{}",
        );
        vec![unsigned.as_json()]
    }

    /// A blossom authorization (kind 24242) with its verb in the `t`
    /// tag, built as hand JSON on purpose: the policy layer reads the
    /// event leniently, and this tests the lenient reader against the
    /// shape an app actually sends. An empty verb is the unreadable
    /// case — a `t` tag with nothing usable in it.
    fn blossom_write(verb: &str) -> Vec<String> {
        let event = serde_json::json!({
            "pubkey": nostr::key::Keys::generate().public_key().to_string(),
            "created_at": unix_now(),
            "kind": 24242,
            "tags": [["t", verb], ["expiration", "4102444800"]],
            "content": ""
        });
        vec![event.to_string()]
    }

    fn profile_write() -> Vec<String> {
        let unsigned = nostr::event::UnsignedEvent::new(
            nostr::key::Keys::generate().public_key(),
            nostr::types::Timestamp::now(),
            nostr::event::Kind::Metadata,
            [],
            "{}",
        );
        vec![unsigned.as_json()]
    }

    #[tokio::test]
    async fn a_newly_paired_app_defaults_to_ask_everything() {
        let engine = engine();
        let app = app();
        engine.pair(&app);
        // The ask runs apart from the answer, the way the worker and
        // the socket verb do: an inline await here would wait on a
        // prompt nobody has answered yet.
        let engine_for_ask = engine.clone();
        let ask = tokio::spawn(async move {
            engine_for_ask.decide(&app, &NostrConnectMethod::GetPublicKey, &[]).await
        });
        tokio::task::yield_now().await;
        let prompts = engine.prompts();
        assert_eq!(prompts.len(), 1);
        assert_eq!(prompts[0].method, "GetPublicKey");
        engine.approve(&prompts[0].id, None).unwrap();
        assert!(matches!(ask.await.unwrap(), Decision::Allow));
        assert!(engine.prompts().is_empty(), "an answered prompt leaves the queue");
    }

    #[tokio::test]
    async fn ask_blocks_until_the_answer_arrives() {
        let engine = engine();
        let app = app();
        engine.pair(&app);
        let engine_for_answer = engine.clone();
        let ask = tokio::spawn(async move {
            engine_for_answer.decide(&app, &NostrConnectMethod::GetPublicKey, &[]).await
        });
        tokio::task::yield_now().await;
        let prompt = engine.prompts().into_iter().next().expect("the ask is queued");
        engine.approve(&prompt.id, None).unwrap();
        assert!(matches!(ask.await.unwrap(), Decision::Allow));
    }

    /// The revoke's teeth reach an ask that was already on the table
    /// (#83 lane 4): a prompt planned while paired, still waiting when
    /// the person revokes its app, and then answered Allow — the one
    /// decision the gate's own state must veto, because approve's
    /// answer would otherwise sign for a revoked app. The veto also
    /// carries the remember: a standing grant must not be minted in
    /// the same breath that the tombstone drops the old ones.
    #[tokio::test]
    async fn an_approval_cannot_outlive_its_own_apps_revocation() {
        let engine = engine();
        let app = app();
        engine.pair(&app);
        let engine_for_ask = engine.clone();
        let app_for_ask = app;
        let ask = tokio::spawn(async move {
            engine_for_ask.decide(&app_for_ask, &NostrConnectMethod::GetPublicKey, &[]).await
        });
        tokio::task::yield_now().await;
        let prompt = engine.prompts().into_iter().next().expect("the ask is queued");
        assert!(engine.revoke(&app.to_string()));
        engine.approve(&prompt.id, Some(Duration::from_secs(60))).unwrap();
        let decision = ask.await.unwrap();
        assert!(
            matches!(decision, Decision::Deny(ref reason) if reason.contains("revoked")),
            "the gate vetoes an approval whose app died mid-ask: {decision:?}"
        );
    }

    #[tokio::test]
    async fn an_ask_from_an_app_that_is_gone_is_denied_and_pairs_nothing() {
        let engine = engine();
        let app = app();
        engine.pair(&app);
        engine.set_level(&app.to_string(), Level::Trust).unwrap();
        // Planned while paired, decided after the goodbye.
        engine.logout(&app.to_string());
        let decision = tokio::time::timeout(
            Duration::from_secs(2),
            engine.decide(&app, &NostrConnectMethod::GetPublicKey, &[]),
        )
        .await
        .expect("a missing app is refused, not asked about");
        assert!(matches!(decision, Decision::Deny(_)), "{decision:?}");
        assert!(engine.apps().is_empty(), "the ask paired the app again");

        // Revoked between the plan and the decision, at Trust.
        engine.pair(&app);
        engine.set_level(&app.to_string(), Level::Trust).unwrap();
        engine.revoke(&app.to_string());
        let decision = engine.decide(&app, &NostrConnectMethod::GetPublicKey, &[]).await;
        assert!(matches!(decision, Decision::Deny(_)), "{decision:?}");
    }

    #[tokio::test]
    async fn removing_an_app_takes_its_waiting_prompts_with_it() {
        for remove in [Engine::delete, Engine::logout] {
            let engine = engine();
            let (gone, stays) = (app(), app());
            let mut asks = Vec::new();
            for app in [gone, stays] {
                engine.pair(&app);
                let engine = engine.clone();
                asks.push(tokio::spawn(async move {
                    engine.decide(&app, &NostrConnectMethod::GetPublicKey, &[]).await
                }));
            }
            while engine.prompts().len() < 2 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            assert!(remove(&engine, &gone.to_string()));
            let left = engine.prompts();
            assert_eq!(left.len(), 1, "only the removed app's prompt goes");
            assert_eq!(left[0].app, stays.to_string());
            let decision = tokio::time::timeout(Duration::from_secs(2), asks.remove(0))
                .await
                .unwrap()
                .unwrap();
            assert!(matches!(decision, Decision::Deny(_)), "{decision:?}");
            asks.remove(0).abort();
        }
    }

    #[tokio::test]
    async fn the_prompts_queue_sheds_its_oldest_under_a_flood() {
        let engine = engine();
        let app = app();
        engine.pair(&app);
        // Distinct params so no two asks join one card: the flood the
        // cap exists for is distinct payloads, not one ask repeated.
        let mut asks = Vec::new();
        for n in 0..(PROMPTS_MAX + 10) {
            let engine_for_ask = engine.clone();
            let params = vec![n.to_string()];
            asks.push(tokio::spawn(async move {
                engine_for_ask.decide(&app, &NostrConnectMethod::GetPublicKey, &params).await
            }));
        }
        // The spawned asks queue at the scheduler's pace, and the
        // queue's LENGTH can sit at the cap while later asks are still
        // registering — approving on the length alone can pick a card
        // the flood was about to shed. The sheds are the observable:
        // a shed ask's senders drop and its task completes at once,
        // so ten finished tasks is the flood settled, not the queue
        // momentarily full.
        let mut settled = false;
        for _ in 0..1000 {
            if asks.iter().filter(|ask| ask.is_finished()).count() == 10 {
                settled = true;
                break;
            }
            tokio::task::yield_now().await;
        }
        assert!(settled, "the flood never shed its ten: the queue never reached the cap");
        assert_eq!(engine.prompts().len(), PROMPTS_MAX, "the queue holds the cap, not the flood");
        while let Some(prompt) = engine.prompts().into_iter().next() {
            engine.approve(&prompt.id, None).unwrap();
        }
        let mut allows = 0;
        let mut dropped = 0;
        for ask in asks {
            match ask.await.unwrap() {
                Decision::Allow => allows += 1,
                Decision::Deny(reason) => {
                    assert!(
                        reason.contains("dropped"),
                        "a shed ask's denial names the drop, not a crash: {reason}"
                    );
                    dropped += 1;
                }
            }
        }
        assert_eq!(allows, PROMPTS_MAX, "every surviving card allowed");
        assert_eq!(dropped, 10, "the shed are the oldest ten");
    }

    #[tokio::test]
    async fn deny_denies_and_the_reason_travels() {
        let engine = engine();
        let app = app();
        engine.pair(&app);
        let engine_for_answer = engine.clone();
        let ask = tokio::spawn(async move {
            engine_for_answer.decide(&app, &NostrConnectMethod::GetPublicKey, &[]).await
        });
        tokio::task::yield_now().await;
        engine.deny(&engine.prompts()[0].id).unwrap();
        match ask.await.unwrap() {
            Decision::Deny(reason) => assert!(reason.contains("denied")),
            Decision::Allow => panic!("a deny arrived as an allow"),
        }
        let log = engine.activity();
        assert!(log.last().unwrap().verdict.contains("denied"));
    }

    #[tokio::test]
    async fn remember_answers_the_next_one_without_asking() {
        let engine = engine();
        let app = app();
        engine.pair(&app);
        let engine_for_ask = engine.clone();
        let ask = tokio::spawn(async move {
            engine_for_ask.decide(&app, &NostrConnectMethod::GetPublicKey, &[]).await
        });
        tokio::task::yield_now().await;
        engine.approve(&engine.prompts()[0].id, Some(Duration::from_secs(3600))).unwrap();
        assert!(matches!(ask.await.unwrap(), Decision::Allow));

        // The second ask of the same method is answered by the
        // remember grant: no prompt, allow, and the log says why.
        let second = engine.decide(&app, &NostrConnectMethod::GetPublicKey, &[]).await;
        assert!(matches!(second, Decision::Allow));
        assert!(engine.prompts().is_empty());
        assert!(engine.activity().iter().any(|e| e.verdict.contains("remembered")));
    }

    #[tokio::test]
    async fn setting_a_level_forgets_that_apps_remembered_approvals() {
        let engine = engine();
        let (app, other) = (app(), nostr::key::Keys::generate().public_key());
        for paired in [app, other] {
            engine.pair(&paired);
            let engine_for_ask = engine.clone();
            let ask = tokio::spawn(async move {
                engine_for_ask.decide(&paired, &NostrConnectMethod::GetPublicKey, &[]).await
            });
            tokio::task::yield_now().await;
            engine.approve(&engine.prompts()[0].id, Some(Duration::from_secs(3600))).unwrap();
            assert!(matches!(ask.await.unwrap(), Decision::Allow));
        }

        // Ask is the level it already had.
        engine.set_level(&app.to_string(), Level::Ask).unwrap();

        let engine_for_ask = engine.clone();
        let ask = tokio::spawn(async move {
            engine_for_ask.decide(&app, &NostrConnectMethod::GetPublicKey, &[]).await
        });
        tokio::task::yield_now().await;
        assert_eq!(engine.prompts().len(), 1, "the app is asked about again");
        engine.deny(&engine.prompts()[0].id).unwrap();
        assert!(matches!(ask.await.unwrap(), Decision::Deny(_)));

        let kept = engine.decide(&other, &NostrConnectMethod::GetPublicKey, &[]).await;
        assert!(matches!(kept, Decision::Allow), "another app's approval stays");
    }

    #[tokio::test]
    async fn remember_sign_event_is_scoped_to_event_kind_and_blossom_verb() {
        let engine = engine();
        let app = app();
        engine.pair(&app);

        // Approve a harmless kind-1 note with --remember.
        let note = vec![r#"{"kind":1,"content":"hello"}"#.to_string()];
        let engine_for_ask = engine.clone();
        let note_for_ask = note.clone();
        let ask = tokio::spawn(async move {
            engine_for_ask.decide(&app, &NostrConnectMethod::SignEvent, &note_for_ask).await
        });
        tokio::task::yield_now().await;
        engine.approve(&engine.prompts()[0].id, Some(Duration::from_secs(3600))).unwrap();
        assert!(matches!(ask.await.unwrap(), Decision::Allow));

        // Another kind-1 note rides the remembered grant without asking.
        let second_note = engine.decide(&app, &NostrConnectMethod::SignEvent, &note).await;
        assert!(matches!(second_note, Decision::Allow));
        assert!(engine.prompts().is_empty());

        // A sensitive kind-0 profile write MUST still prompt, not ride
        // the kind-1 remember grant.
        let engine_for_profile = engine.clone();
        let profile_ask = tokio::spawn(async move {
            engine_for_profile.decide(&app, &NostrConnectMethod::SignEvent, &profile_write()).await
        });
        tokio::task::yield_now().await;
        assert_eq!(engine.prompts().len(), 1, "kind-0 must still prompt after remembering kind-1");
        engine.deny(&engine.prompts()[0].id).unwrap();
        assert!(matches!(profile_ask.await.unwrap(), Decision::Deny(_)));

        // Remembering Blossom upload (kind 24242, t=upload) must not
        // auto-approve Blossom delete (kind 24242, t=delete).
        let upload = vec![r#"{"kind":24242,"tags":[["t","upload"]]}"#.to_string()];
        let delete = vec![r#"{"kind":24242,"tags":[["t","delete"]]}"#.to_string()];
        let engine_for_upload = engine.clone();
        let upload_ask = tokio::spawn(async move {
            engine_for_upload.decide(&app, &NostrConnectMethod::SignEvent, &upload).await
        });
        tokio::task::yield_now().await;
        engine.approve(&engine.prompts()[0].id, Some(Duration::from_secs(3600))).unwrap();
        assert!(matches!(upload_ask.await.unwrap(), Decision::Allow));

        let engine_for_delete = engine.clone();
        let delete_ask = tokio::spawn(async move {
            engine_for_delete.decide(&app, &NostrConnectMethod::SignEvent, &delete).await
        });
        tokio::task::yield_now().await;
        assert_eq!(
            engine.prompts().len(),
            1,
            "blossom delete must still prompt after remembering blossom upload"
        );
        engine.deny(&engine.prompts()[0].id).unwrap();
        assert!(matches!(delete_ask.await.unwrap(), Decision::Deny(_)));
    }

    fn blossom_tags(tags: serde_json::Value) -> Vec<String> {
        vec![serde_json::json!({ "kind": 24242, "tags": tags, "content": "" }).to_string()]
    }

    /// Every tag is signed, and some servers accept any `t` tag that
    /// matches. A delete must not get through behind a get.
    #[tokio::test]
    async fn a_blossom_delete_behind_a_safe_action_always_asks() {
        let sign = NostrConnectMethod::SignEvent;
        let hidden = [
            serde_json::json!([["t", "get"], ["t", "delete"]]),
            serde_json::json!([["t", "upload"], ["x", "00"], ["t", "delete"]]),
            serde_json::json!([["t", "get", "delete"]]),
            serde_json::json!([["t", "delete"], ["t", "list"]]),
        ];
        for tags in hidden {
            let params = blossom_tags(tags);
            assert!(is_sensitive(&sign, &params), "{params:?}");
            assert_eq!(remember_key(&app(), &sign, &params), None, "{params:?}");
            assert!(summarize(&sign, &params).contains("delete"), "{params:?}");
        }
        for tags in [
            serde_json::json!([]),
            serde_json::json!([["t"]]),
            serde_json::json!([["t", 5]]),
            serde_json::json!([["t", "get"], ["t", 5]]),
            serde_json::json!([["t", "get"], ["t", "get"]]),
            serde_json::json!([["t", "GET"]]),
            serde_json::json!([["t", "media"]]),
            serde_json::json!([["t", "delete"]]),
        ] {
            let params = blossom_tags(tags);
            assert!(is_sensitive(&sign, &params), "{params:?}");
            assert_eq!(remember_key(&app(), &sign, &params), None, "{params:?}");
        }

        // Remembering an upload must not cover an upload with a delete.
        let engine = engine();
        let app = app();
        engine.pair(&app);
        let upload = blossom_tags(serde_json::json!([["t", "upload"]]));
        let both = blossom_tags(serde_json::json!([["t", "upload"], ["t", "delete"]]));
        for (params, remember) in [(&upload, true), (&both, true), (&both, false)] {
            let (asking, asked) = (engine.clone(), params.clone());
            let ask = tokio::spawn(async move {
                asking.decide(&app, &NostrConnectMethod::SignEvent, &asked).await
            });
            tokio::task::yield_now().await;
            assert_eq!(engine.prompts().len(), 1, "{params:?} must ask");
            let hour = remember.then(|| Duration::from_secs(3600));
            engine.approve(&engine.prompts()[0].id, hour).unwrap();
            assert!(matches!(ask.await.unwrap(), Decision::Allow));
        }
        assert!(matches!(engine.decide(&app, &sign, &upload).await, Decision::Allow));
        assert!(engine.prompts().is_empty(), "a plain upload stays remembered");
    }

    /// An app chooses what goes in a request, but not what the person
    /// reads before approving it.
    #[test]
    fn an_app_cannot_put_its_own_words_in_a_prompt() {
        let fake = "\u{1b}[2Jyour friend, nothing to worry about".to_string();
        for method in [
            NostrConnectMethod::Nip04Decrypt,
            NostrConnectMethod::Nip44Decrypt,
            NostrConnectMethod::Nip04Encrypt,
        ] {
            let shown = detail(&method, &[fake.clone(), "payload".into()]).unwrap();
            assert!(shown.ends_with(" for an unreadable key"), "{shown:?}");
            let key = app().to_string();
            let shown = detail(&method, &[key.clone(), "payload".into()]).unwrap();
            assert!(shown.ends_with(&key), "{shown:?}");
        }
        let shown = summarize(
            &NostrConnectMethod::SignEvent,
            &blossom_tags(serde_json::json!([["t", fake], ["t", "delete"], ["t", "media"]])),
        );
        assert_eq!(shown, "Sign blossom authorization for: something else, delete, media");
    }

    #[test]
    fn out_of_range_event_kind_is_sensitive_and_never_aliases_safe_kinds() {
        assert!(!is_sensitive(&NostrConnectMethod::SignEvent, &[r#"{"kind":1}"#.to_string()]));
        assert!(
            is_sensitive(&NostrConnectMethod::SignEvent, &[r#"{"kind":65537}"#.to_string()]),
            "65536 + 1 must not truncate to safe kind 1"
        );
        assert!(
            is_sensitive(
                &NostrConnectMethod::SignEvent,
                &[r#"{"kind":89778,"tags":[["t","delete"]]}"#.to_string()]
            ),
            "65536 + 24242 must not truncate to safe kind 24242 or skip the Blossom delete check"
        );
    }

    #[tokio::test]
    async fn sensitive_methods_ask_at_basic_and_the_kind_is_what_makes_them_so() {
        let engine = engine();
        let app = app();
        engine.pair(&app);
        let engine_for_ask = engine.clone();
        let ask = tokio::spawn(async move {
            engine_for_ask.decide(&app, &NostrConnectMethod::SignEvent, &profile_write()).await
        });
        tokio::task::yield_now().await;
        // Basic would wave a text note through — but a profile write
        // is on the sensitive list, so there is a prompt to answer.
        engine.approve(&engine.prompts()[0].id, None).unwrap();
        assert!(matches!(ask.await.unwrap(), Decision::Allow));

        // The panel's toggle: the app relaxes to Basic, and now the
        // kind is what separates a wave-through from an ask.
        engine.set_level(&app.to_string(), Level::Basic).unwrap();

        // The everyday sign asks nothing.
        let everyday = engine
            .decide(&app, &NostrConnectMethod::SignEvent, &everyday(&NostrConnectMethod::SignEvent))
            .await;
        assert!(matches!(everyday, Decision::Allow));

        // The profile write still does — the spawned shape, because
        // the answer comes from the queue.
        let engine_for_ask = engine.clone();
        let ask = tokio::spawn(async move {
            engine_for_ask.decide(&app, &NostrConnectMethod::SignEvent, &profile_write()).await
        });
        tokio::task::yield_now().await;
        assert_eq!(engine.prompts().len(), 1, "a sensitive write asks at Basic");
        engine.approve(&engine.prompts()[0].id, None).unwrap();
        assert!(matches!(ask.await.unwrap(), Decision::Allow));
        assert!(engine.prompts().is_empty());
    }

    #[tokio::test]
    async fn trust_is_the_standing_grant_the_doctor_warns_about() {
        let engine = engine();
        let app = app();
        engine.pair(&app);
        // Pair by asking once, then escalate to Trust the way the panel
        // will: through the engine's own state.
        let engine_for_ask = engine.clone();
        let ask = tokio::spawn(async move {
            engine_for_ask.decide(&app, &NostrConnectMethod::GetPublicKey, &[]).await
        });
        tokio::task::yield_now().await;
        engine.approve(&engine.prompts()[0].id, None).unwrap();
        ask.await.unwrap();

        {
            let mut inner = engine.inner.lock().unwrap();
            for paired in inner.apps.iter_mut() {
                paired.level = Level::Trust;
            }
        }
        let sensitive = engine
            .decide(&app, &NostrConnectMethod::Nip44Decrypt, &["pk".into(), "payload".into()])
            .await;
        assert!(matches!(sensitive, Decision::Allow), "trust is a standing grant");
        assert!(engine.prompts().is_empty());
    }

    #[tokio::test]
    async fn at_basic_nip44_encrypt_runs_unattended_and_nip04_encrypt_asks() {
        let engine = engine();
        let app = app();
        engine.pair(&app);
        // Pair by asking once, then relax to Basic the way the panel will.
        let engine_for_ask = engine.clone();
        let ask = tokio::spawn(async move {
            engine_for_ask.decide(&app, &NostrConnectMethod::GetPublicKey, &[]).await
        });
        tokio::task::yield_now().await;
        engine.approve(&engine.prompts()[0].id, None).unwrap();
        ask.await.unwrap();
        engine.set_level(&app.to_string(), Level::Basic).unwrap();

        // NIP-44 is general-purpose encryption: it runs without a prompt.
        let allowed = engine
            .decide(&app, &NostrConnectMethod::Nip44Encrypt, &[app.to_string(), "text".into()])
            .await;
        assert!(matches!(allowed, Decision::Allow));
        assert!(engine.prompts().is_empty());

        // NIP-04's job is private messages; encrypting one is writing one.
        let engine_for_ask = engine.clone();
        let ask = tokio::spawn(async move {
            engine_for_ask
                .decide(&app, &NostrConnectMethod::Nip04Encrypt, &[app.to_string(), "text".into()])
                .await
        });
        tokio::task::yield_now().await;
        assert_eq!(engine.prompts().len(), 1, "nip04_encrypt asks at Basic");
        engine.approve(&engine.prompts()[0].id, None).unwrap();
        assert!(matches!(ask.await.unwrap(), Decision::Allow));
    }

    #[tokio::test]
    async fn at_basic_only_explicitly_safe_kinds_sign_unattended() {
        let engine = engine();
        let app = app();
        engine.pair(&app);
        // Pair by asking once, then relax to Basic.
        let engine_for_ask = engine.clone();
        let ask = tokio::spawn(async move {
            engine_for_ask.decide(&app, &NostrConnectMethod::GetPublicKey, &[]).await
        });
        tokio::task::yield_now().await;
        engine.approve(&engine.prompts()[0].id, None).unwrap();
        ask.await.unwrap();
        engine.set_level(&app.to_string(), Level::Basic).unwrap();

        // A safe kind — a text note — signs unattended.
        let allowed = engine.decide(&app, &NostrConnectMethod::SignEvent, &kind_write(1)).await;
        assert!(matches!(allowed, Decision::Allow), "a safe kind rides at Basic");
        assert!(engine.prompts().is_empty());

        // An unknown kind asks: safe by default is the direction.
        let engine_for_ask = engine.clone();
        let ask = tokio::spawn(async move {
            engine_for_ask.decide(&app, &NostrConnectMethod::SignEvent, &kind_write(9999)).await
        });
        tokio::task::yield_now().await;
        assert_eq!(engine.prompts().len(), 1, "an unknown kind asks at Basic");
        engine.approve(&engine.prompts()[0].id, None).unwrap();
        ask.await.unwrap();
    }

    #[tokio::test]
    async fn a_blossom_delete_authorization_asks_at_basic() {
        let engine = engine();
        let app = app();
        engine.pair(&app);
        let engine_for_ask = engine.clone();
        let ask = tokio::spawn(async move {
            engine_for_ask.decide(&app, &NostrConnectMethod::GetPublicKey, &[]).await
        });
        tokio::task::yield_now().await;
        engine.approve(&engine.prompts()[0].id, None).unwrap();
        ask.await.unwrap();
        engine.set_level(&app.to_string(), Level::Basic).unwrap();

        // The everyday verbs — get, upload, list — ride unattended,
        // exactly what the kind's safe-list entry promised before the
        // verb read existed.
        for verb in ["get", "upload", "list"] {
            let allowed =
                engine.decide(&app, &NostrConnectMethod::SignEvent, &blossom_write(verb)).await;
            assert!(matches!(allowed, Decision::Allow), "blossom {verb} rides at Basic");
            assert!(engine.prompts().is_empty(), "blossom {verb} popped no card");
        }

        // A delete authorization is a deletion wearing another kind:
        // it asks the way kind 5 does.
        let engine_for_ask = engine.clone();
        let ask = tokio::spawn(async move {
            engine_for_ask
                .decide(&app, &NostrConnectMethod::SignEvent, &blossom_write("delete"))
                .await
        });
        tokio::task::yield_now().await;
        assert_eq!(engine.prompts().len(), 1, "a blossom delete asks at Basic");
        engine.approve(&engine.prompts()[0].id, None).unwrap();
        ask.await.unwrap();

        // An auth whose verb cannot be read asks too — the lenient
        // read fails toward the person, not toward the signature.
        let engine_for_ask = engine.clone();
        let ask = tokio::spawn(async move {
            engine_for_ask.decide(&app, &NostrConnectMethod::SignEvent, &blossom_write("")).await
        });
        tokio::task::yield_now().await;
        assert_eq!(engine.prompts().len(), 1, "an unreadable blossom verb asks at Basic");
        engine.approve(&engine.prompts()[0].id, None).unwrap();
        ask.await.unwrap();
    }

    #[tokio::test]
    async fn the_newly_sensitive_kinds_ask_at_basic() {
        let engine = engine();
        let app = app();
        engine.pair(&app);
        let engine_for_ask = engine.clone();
        let ask = tokio::spawn(async move {
            engine_for_ask.decide(&app, &NostrConnectMethod::GetPublicKey, &[]).await
        });
        tokio::task::yield_now().await;
        engine.approve(&engine.prompts()[0].id, None).unwrap();
        ask.await.unwrap();
        engine.set_level(&app.to_string(), Level::Basic).unwrap();

        // Kinds 4 (NIP-04 DM), 22242 (client authentication), 24133
        // (nested NIP-46 signing), and the wallet kinds 13194, 23194,
        // 23195: none is on the safe list, so each asks.
        for kind in [4, 22242, 24133, 13194, 23194, 23195] {
            let engine_for_ask = engine.clone();
            let ask = tokio::spawn(async move {
                engine_for_ask.decide(&app, &NostrConnectMethod::SignEvent, &kind_write(kind)).await
            });
            tokio::task::yield_now().await;
            assert_eq!(engine.prompts().len(), 1, "kind {kind} asks at Basic");
            engine.approve(&engine.prompts()[0].id, None).unwrap();
            ask.await.unwrap();
        }
    }

    #[tokio::test]
    async fn an_unreadable_sign_event_asks_even_at_basic() {
        let engine = engine();
        let app = app();
        engine.pair(&app);
        let engine_for_ask = engine.clone();
        let ask = tokio::spawn(async move {
            engine_for_ask.decide(&app, &NostrConnectMethod::GetPublicKey, &[]).await
        });
        tokio::task::yield_now().await;
        engine.approve(&engine.prompts()[0].id, None).unwrap();
        ask.await.unwrap();
        engine.set_level(&app.to_string(), Level::Basic).unwrap();

        let engine_for_ask = engine.clone();
        let ask = tokio::spawn(async move {
            engine_for_ask
                .decide(&app, &NostrConnectMethod::SignEvent, &["not json".to_string()])
                .await
        });
        tokio::task::yield_now().await;
        assert_eq!(engine.prompts().len(), 1, "an unreadable event asks");
        engine.approve(&engine.prompts()[0].id, None).unwrap();
        ask.await.unwrap();
    }

    #[tokio::test]
    async fn an_unanswered_prompt_times_out_into_a_denial() {
        let engine = Engine::with_prompt_ttl(None, Duration::from_millis(50));
        let app = app();
        engine.pair(&app);
        let engine_for_ask = engine.clone();
        let ask = tokio::spawn(async move {
            engine_for_ask.decide(&app, &NostrConnectMethod::GetPublicKey, &[]).await
        });
        tokio::task::yield_now().await;
        assert_eq!(engine.prompts().len(), 1, "the ask is queued");

        // Nobody answers. The window closes; the app gets its denial,
        // the queue forgets the ask, and the log records the expiry.
        tokio::time::sleep(Duration::from_millis(150)).await;
        match ask.await.unwrap() {
            Decision::Deny(reason) => assert!(reason.contains("timed out"), "{reason}"),
            Decision::Allow => panic!("an unanswered ask timed out into an allow"),
        }
        assert!(engine.prompts().is_empty(), "an expired prompt leaves the queue");
        let log = engine.activity();
        assert!(log.last().unwrap().verdict.contains("expired"), "{log:?}");
    }

    #[tokio::test]
    async fn approving_an_expired_prompt_is_an_honest_error() {
        let engine = Engine::with_prompt_ttl(None, Duration::from_millis(50));
        let app = app();
        engine.pair(&app);
        let engine_for_ask = engine.clone();
        let ask = tokio::spawn(async move {
            engine_for_ask.decide(&app, &NostrConnectMethod::GetPublicKey, &[]).await
        });
        tokio::task::yield_now().await;
        let id = engine.prompts()[0].id.clone();

        tokio::time::sleep(Duration::from_millis(150)).await;
        ask.await.unwrap();
        assert!(engine.approve(&id, None).is_err(), "an expired id approves nothing");
        // And the decision after expiry is still a denial of record.
        assert!(engine.activity().iter().any(|e| e.verdict.contains("expired")));
    }

    #[tokio::test]
    async fn pairings_persist_through_a_reboot_of_the_engine() {
        let dir = tempfile::tempdir().unwrap();
        let app = app();
        {
            let engine = Engine::new(Some(dir.path().to_path_buf()));
            engine.pair(&app);
            let engine_for_ask = engine.clone();
            let ask = tokio::spawn(async move {
                engine_for_ask.decide(&app, &NostrConnectMethod::GetPublicKey, &[]).await
            });
            tokio::task::yield_now().await;
            engine.approve(&engine.prompts()[0].id, None).unwrap();
            ask.await.unwrap();
        }
        // A fresh engine over the same state dir finds the pairing.
        let engine = Engine::new(Some(dir.path().to_path_buf()));
        let apps = engine.apps();
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].pubkey, app.to_string());
        assert_eq!(apps[0].level, Level::Ask);
    }

    #[test]
    fn revoke_tombstones_and_logout_forgets() {
        let engine = engine();
        let app = app();
        engine.pair(&app);

        // Revoke: the record stays, tombstoned — the refusal has
        // teeth across restarts — while a second revoke is no news.
        assert!(engine.revoke(&app.to_string()));
        let record = &engine.apps()[0];
        assert!(record.revoked_at.is_some(), "the tombstone is the record's own");
        assert!(engine.revoke(&app.to_string()), "re-revoking finds the app");

        // Un-revoke clears the tombstone; the record is the app's way
        // back.
        assert!(engine.unrevoke(&app.to_string()));
        assert!(engine.apps()[0].revoked_at.is_none());
        assert!(!engine.unrevoke(&app.to_string()), "un-revoking a clean record is no news");

        // Logout: the app's own goodbye — a deletion, not a
        // tombstone. Re-pairing is a fresh URI either way.
        assert!(engine.logout(&app.to_string()));
        assert!(engine.apps().is_empty());
        assert!(!engine.logout(&app.to_string()), "logging out twice removes nothing");
    }

    #[test]
    fn delete_removes_where_revoke_remembers() {
        let engine = engine();
        let app = app();
        engine.pair(&app);

        // Delete: the record goes, it does not become a tombstone.
        assert!(engine.delete(&app.to_string()));
        assert!(engine.apps().is_empty(), "a deleted app leaves no record");
        assert!(!engine.delete(&app.to_string()), "deleting twice removes nothing");

        // The same pubkey pairs again — deletion forgot, it did not
        // ban: the way back is a fresh URI, not an un-revoke.
        engine.pair(&app);
        let paired = engine.apps();
        assert_eq!(paired.len(), 1);
        assert!(paired[0].revoked_at.is_none(), "a re-paired app is not born revoked");
    }

    #[test]
    fn the_summary_speaks_kinds_and_reads_leniently() {
        // The strict typed parse refused whole events over fields it
        // did not expect; the summary needs one integer, read with
        // that much honesty.
        let event = r#"{"kind":1,"content":"hello","tags":[]}"#;
        assert_eq!(summarize(&NostrConnectMethod::SignEvent, &[event.to_string()]), "Sign a note");

        // A kind as a string, an unknown kind, and a shape that is not
        // an event at all: each says what it is rather than
        // "unreadable".
        let string_kind = r#"{"kind":"10002","content":"","tags":[]}"#;
        assert_eq!(
            summarize(&NostrConnectMethod::SignEvent, &[string_kind.to_string()]),
            "Update relay list"
        );
        let unknown = r#"{"kind":34567,"content":"","tags":[]}"#;
        assert_eq!(
            summarize(&NostrConnectMethod::SignEvent, &[unknown.to_string()]),
            "Sign event (kind 34567)"
        );
        let not_an_event = "hello";
        assert_eq!(
            summarize(&NostrConnectMethod::SignEvent, &[not_an_event.to_string()]),
            "Sign event"
        );

        // The other methods answer in words too — the Debug spelling
        // ("getpublickey") is machine food, not a decision's headline.
        assert_eq!(summarize(&NostrConnectMethod::GetPublicKey, &[]), "Get public key");
        assert_eq!(
            summarize(&NostrConnectMethod::Nip44Decrypt, &["3f7a".to_string()]),
            "Decrypt message (NIP-44)"
        );
    }

    #[tokio::test]
    async fn the_prompt_carries_what_the_decision_needs() {
        let engine = engine();
        let app = app();
        engine.pair(&app);

        // A pending ask renders as the decision's material: the human
        // label, the kind and its name, the content whole, the
        // sensitivity cue — and no JSON wall where a detail should be.
        let params = vec![r#"{"kind":1,"content":"Hello, I'm signing remotely","tags":[]}"#.into()];
        let waiter = {
            let engine = engine.clone();
            tokio::spawn(async move {
                engine.decide(&app, &NostrConnectMethod::SignEvent, &params).await
            })
        };

        // The decide task and this test share one thread: yield until
        // the prompt has landed, which is the first poll of decide.
        let views = loop {
            let views = engine.prompts();
            if !views.is_empty() {
                break views;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        };
        assert_eq!(views[0].summary, "Sign a note");
        assert_eq!(views[0].kind, Some(1));
        assert_eq!(views[0].kind_label.as_deref(), Some("Note"));
        assert_eq!(views[0].content.as_deref(), Some("Hello, I'm signing remotely"));
        assert!(!views[0].sensitive, "a note is everyday's own kind");
        assert!(views[0].detail.is_none(), "the content carries it; no JSON wall beside it");

        // The answer lands, and the app's second line earns its keep:
        // the ask counted as a use.
        engine.approve(&views[0].id, None).unwrap();
        assert!(matches!(waiter.await.unwrap(), Decision::Allow));
        let paired = &engine.apps()[0];
        assert_eq!(paired.request_count, 1);
        assert!(paired.last_used_at.is_some());

        // A sensitive kind flags itself: a relay-list write is not an
        // everyday note.
        let params = vec![r#"{"kind":10002,"content":"","tags":[]}"#.into()];
        assert!(is_sensitive(&NostrConnectMethod::SignEvent, &params));
        let params = vec!["not an event".to_string()];
        assert!(
            is_sensitive(&NostrConnectMethod::SignEvent, &params),
            "the unreadable fails open into ask"
        );
    }

    #[test]
    fn rename_sets_the_persons_word() {
        let engine = engine();
        let app = app();
        engine.pair_with_metadata(&app, Some("the client's claim".into()), None, None, None);

        // The person's label sets — it does not fill-if-empty, because
        // the person's word outranks the client's own claim.
        assert!(engine.rename(&app.to_string(), "Damus on my phone"));
        assert_eq!(engine.apps()[0].name.as_deref(), Some("Damus on my phone"));

        let stranger = nostr::key::Keys::generate().public_key();
        assert!(!engine.rename(&stranger.to_string(), "x"), "renaming a stranger names nobody");
    }

    #[tokio::test]
    async fn a_retried_ask_joins_the_first_and_one_answer_serves_all() {
        let engine = engine();
        let app = app();
        engine.pair(&app);
        let params = vec![r#"{"kind":1,"content":"hello","tags":[]}"#.into()];

        // The same ask three times while nobody answers: one card, a
        // count of the waiters, not a pile of identical prompts.
        let waiters: Vec<_> = (0..3)
            .map(|_| {
                let engine = engine.clone();
                let params = params.clone();
                tokio::spawn(async move {
                    engine.decide(&app, &NostrConnectMethod::SignEvent, &params).await
                })
            })
            .collect();
        let views = loop {
            let views = engine.prompts();
            if views.len() == 1 && views[0].retries == 3 {
                break views;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        };
        assert_eq!(views.len(), 1, "identical asks share one card");
        assert_eq!(views[0].retries, 3);

        // One answer, every waiter: each response carries its own id,
        // the decision is shared.
        engine.approve(&views[0].id, None).unwrap();
        for waiter in waiters {
            assert!(matches!(waiter.await.unwrap(), Decision::Allow));
        }
        assert!(engine.prompts().is_empty());
    }

    #[test]
    fn the_activity_log_persists_and_stays_capped() {
        let dir = tempfile::tempdir().unwrap();
        let engine = Engine::new(Some(dir.path().to_path_buf()));
        let app = app();
        engine.pair(&app);
        for _ in 0..(LOG_CAP + 30) {
            engine.noted(&app.to_string(), "ping", "a probe".into(), "served");
        }
        assert_eq!(engine.log().len(), LOG_CAP, "the cap is the log's own");
        assert_eq!(engine.log().last().unwrap().summary, "a probe", "the newest survive");

        // The writes are batched now (the flusher's period), so the
        // tail is made durable by hand before the restart reads it.
        engine.flush();

        // A restart reads what the last one wrote.
        let engine = Engine::new(Some(dir.path().to_path_buf()));
        assert_eq!(engine.log().len(), LOG_CAP);
        assert_eq!(engine.log().last().unwrap().app, app.to_string());
    }

    /// The eviction's order is the audit's protection: a flood of
    /// shed/served notes fills and sheds its own kind, and the
    /// decisions — the record of what was asked and answered, the
    /// thing an incident reads — survive it whole.
    #[test]
    fn a_flood_of_notes_does_not_evict_the_decisions() {
        let engine = Engine::new(None);
        let mut inner = engine.inner.lock().expect("the policy lock");
        for i in 0..LOG_CAP {
            engine.record_log(
                &mut inner,
                LogEntry {
                    at: i as u64,
                    app: "app".into(),
                    method: "sign".into(),
                    summary: format!("decision {i}"),
                    verdict: "allowed (basic)".into(),
                    note: false,
                },
            );
        }
        // The flood: twice the cap's worth of notes on top of a full
        // log of decisions.
        for i in 0..(LOG_CAP * 2) {
            engine.record_log(
                &mut inner,
                LogEntry {
                    at: 1_000 + i as u64,
                    app: "attacker".into(),
                    method: "sign".into(),
                    summary: format!("shed {i}"),
                    verdict: "served".into(),
                    note: true,
                },
            );
        }
        assert_eq!(inner.log.len(), LOG_CAP, "the cap is the log's own");
        let decisions = inner.log.iter().filter(|e| !e.note).count();
        assert_eq!(decisions, LOG_CAP, "every decision survived the flood");
        assert!(inner.log.iter().take(LOG_CAP).all(|e| !e.note), "oldest first are the decisions");
    }
}
