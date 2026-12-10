//! The socket protocol and the request handler behind it.
//!
//! The shape is the house response shape (docs/agents.md): every answer
//! carries `ok` first, a failure carries `error`, and a caller that reads
//! one document reads them all. Requests are newline-delimited JSON on a
//! unix socket; the verbs here are the vault's, and they will be joined —
//! not changed — by the policy and pairing verbs the policy engine
//! brings, because the CLI and the shell's signer plugin both talk to
//! this one surface and a verb that changes meaning under a plugin is a
//! bug that ships twice.
//!
//! Everything here is offline-testable: [`Daemon`] is generic over the
//! vault's store, and the socket layer at the bottom of the stack is the
//! only thing that knows a network exists.

use std::collections::HashMap;
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Result};
use nostr::event::Event;
use nostr::key::PublicKey;
use nostr::key::{Keys, SecretKey};
use nostr::nips::nip19::ToBech32;
use serde::{Deserialize, Serialize};

use super::bunker::Bunker;
use super::keys;
use super::policy::Level;
use super::pool::{RelayPool, RelayState, RelayStatus};
use super::vault::Vault;

/// A request, one line of JSON. `confirm` is the socket spelling of the
/// house `--yes`: destructive verbs answer a dry run without it.
#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Request {
    Ping,
    Status,
    /// Provision the vault: generated, or imported from an nsec, hex
    /// secret key, or NIP-06 mnemonic.
    Setup {
        mode: SetupMode,
    },
    Unlock,
    Lock,
    /// The keep-alive: resets the inactivity clock without unlocking.
    /// The surfaces that know the person is present — the panel, the
    /// CLI — send it, so a switch nobody interacted with is one that
    /// means it.
    Touch,
    /// Deletes the vault. `confirm` defaults to false, so a bare
    /// destroy is the dry run — the cost is named before it is paid.
    Destroy {
        #[serde(default)]
        confirm: bool,
    },
    /// Wrap the vault's key fresh under a passphrase the person chose
    /// and answer the `ncryptsec1` string — the backup that makes
    /// `destroy` survivable on purpose. The passphrase rides the same
    /// loopback socket the import's secret rides in on: mode 0600, the
    /// person's own uid, the boundary the layer already trusts.
    Export {
        passphrase: String,
    },
    /// The pending asks, for the CLI's `prompts` and the panel.
    Prompts,
    /// The activity log, oldest first — what was asked, by whom, and
    /// how it went. The last 500 entries, persisted across restarts.
    Log,
    /// Answer an ask with yes; `remember_hours` grants the method a
    /// standing yes for that long — an hour at most by the verb's own
    /// ceiling.
    Approve {
        id: String,
        #[serde(default)]
        remember_hours: Option<u64>,
    },
    /// Answer an ask with no.
    Deny {
        id: String,
    },
    /// The paired apps and their levels.
    Apps,
    /// Forget a paired app.
    Revoke {
        app: String,
    },
    /// Set a paired app's policy level: ask, basic, or trust. Trust is
    /// the indefinite approval — every method signs unattended — and
    /// the panel is the only road that offers it.
    Level {
        app: String,
        level: Level,
    },
    /// Mint a fresh pairing nonce and re-arm. Every URI printed before
    /// this verb dies with it: stored copies point at a nonce the
    /// bunker no longer answers, and the apps holding them must be
    /// given the new URI. Pairings survive; the front door changes.
    Rotate,
    /// Mint a one-time pairing secret and answer the URI that carries
    /// it. The act of creating a pairing URI; the connect that uses
    /// it burns it. The label is the person's name for the app the
    /// URI is for, which the connect pairs under.
    Mint {
        #[serde(default)]
        label: Option<String>,
    },
    /// Begin a `nostrconnect://` pairing from the client's URI — the
    /// person's paste is the approval, the handshake the daemon's act.
    Connect {
        uri: String,
    },
    /// Clear a revocation's tombstone. The way back in is still a
    /// freshly minted URI — the un-revoke opens the door, the mint
    /// hands over the key.
    Unrevoke {
        app: String,
    },
    /// Remove a paired app outright: the record and its standing
    /// answers go, and a freshly minted URI pairs it again. Not the
    /// tombstone — revoke is the ban, delete is the removal.
    Delete {
        app: String,
    },
    /// Name a paired app: the person's word, which outranks the
    /// client's own metadata claim on every surface after it.
    Label {
        app: String,
        name: String,
    },
}

#[derive(Debug, Deserialize)]
#[serde(tag = "how", rename_all = "snake_case")]
pub enum SetupMode {
    Generate,
    Import {
        secret: String,
        /// The passphrase an `ncryptsec` was wrapped in. Absent for the
        /// formats whose key rides in the clear; required by the one
        /// format that carries it wrapped.
        #[serde(default)]
        passphrase: Option<String>,
    },
}

/// An answer, one line of JSON, `ok` first.
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum Response {
    Ok(OkResponse),
    Err(ErrResponse),
}

#[derive(Debug, Serialize)]
pub struct ErrResponse {
    pub ok: bool,
    pub error: String,
}

/// The `ok: true` variants. Untagged serialization keeps the wire shape
/// exactly as wide as the verb that answered, so `ping` carries nothing
/// and `status` carries the facts a caller renders.
#[derive(Debug, Serialize)]
#[serde(tag = "verb", rename_all = "snake_case")]
pub enum OkResponse {
    Ping {
        ok: bool,
    },
    /// `shed` is the events the relay pool dropped at its inbound
    /// bound since the daemon's birth (#82's fix shape 1) — the
    /// drop was a requester's timeout with no other trace, and this
    /// field is the trace. A field gained, not a shape changed.
    ///
    /// `pairings_unreadable` is there only when the pairing list could
    /// not be read, and says why. Nothing is paired until it is fixed.
    Status {
        ok: bool,
        vault: VaultFact,
        shed: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        pairings_unreadable: Option<String>,
    },
    Setup {
        ok: bool,
        pubkey: String,
    },
    Unlock {
        ok: bool,
        pubkey: String,
    },
    Lock {
        ok: bool,
    },
    Touch {
        ok: bool,
    },
    DestroyDryRun {
        ok: bool,
        would: String,
    },
    Destroy {
        ok: bool,
    },
    Export {
        ok: bool,
        ncryptsec: String,
    },
    Prompts {
        ok: bool,
        prompts: Vec<super::policy::PromptView>,
    },
    Log {
        ok: bool,
        log: Vec<super::policy::LogEntry>,
    },
    Approve {
        ok: bool,
    },
    Deny {
        ok: bool,
    },
    Apps {
        ok: bool,
        apps: Vec<super::policy::Paired>,
    },
    Revoke {
        ok: bool,
        removed: bool,
    },
    Level {
        ok: bool,
    },
    Rotate {
        ok: bool,
        uri: String,
    },
    Mint {
        ok: bool,
        uri: String,
    },
    Connect {
        ok: bool,
        name: Option<String>,
        relays: Vec<String>,
    },
    Unrevoke {
        ok: bool,
        cleared: bool,
    },
    Delete {
        ok: bool,
        removed: bool,
    },
    Label {
        ok: bool,
        named: bool,
    },
}

/// What `status` says, and what `doctor` will grade through it later.
#[derive(Debug, Serialize)]
pub struct VaultFact {
    /// A vault exists in the store at all.
    pub exists: bool,
    /// The gate is open in this daemon.
    pub unlocked: bool,
    /// The bunker's public identity, when a vault exists — from the
    /// bunker when unlocked, from the stored blob when locked. An npub —
    /// the form everything downstream renders — never the raw key.
    pub pubkey: Option<String>,
    /// The relay set the bunker talks to.
    pub relays: Vec<String>,
    /// The relays currently reporting a live connection.
    pub connected: Vec<String>,
    /// The pairing URI an app logs in with — bunker:// with the
    /// relays and the nonce the connect must echo. Present only while
    /// the bunker is armed: a locked daemon has no answer to give a
    /// connect, and a URI that promised one would be a lie with a
    /// sixty-second fuse.
    pub uri: Option<String>,
    /// The inactivity switch, when it is armed: the window and what
    /// remains of it. A switch that is off is absent — `status` says
    /// nothing about a switch nobody configured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inactivity: Option<InactivityFact>,
    /// Whether the session's keyring itself is locked, asked only for
    /// a locked gate: an open vault read its key through the keyring
    /// already, so the fact adds nothing there. This is the difference
    /// between "unlock costs nothing" and "unlock cannot work" — the
    /// 2026-11-20 boot had a locked keyring answering a doctor that
    /// claimed the opposite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keyring_locked: Option<bool>,
}

/// The inactivity switch's state at the moment `status` asked: the
/// window it was configured with, and what remains of it. Remaining
/// floor-clips at zero; a switch past its window with the gate still
/// open is one the watchdog's next beat is about to close.
#[derive(Debug, Clone, Serialize)]
pub struct InactivityFact {
    pub window_secs: u64,
    pub remaining_secs: u64,
}

/// One line in, one line out, over a newline.
pub fn decode(line: &str) -> Result<Request> {
    serde_json::from_str(line).map_err(|e| anyhow!("unparsable request: {e}"))
}

pub fn encode(response: &Response) -> String {
    let mut line = serde_json::to_string(response).expect("responses serialize");
    line.push('\n');
    line
}

/// How many asks may be in flight, each on a thread of its own: one
/// app's share, and everyone's. The prompt cap counts cards, and any
/// number of identical asks share one card, so it bounds no threads. A
/// share is above the rate limiter's burst, so a batch it admits is
/// never refused here, and four apps have to fill theirs before anyone
/// else is turned away.
const ASKS_PER_APP: usize = 32;
const ASKS_MAX: usize = 128;

/// The asks in flight, by app.
#[derive(Clone, Default)]
struct Asks(Arc<std::sync::Mutex<HashMap<PublicKey, usize>>>);

/// One ask's place. Dropping it gives the place back, however the ask
/// ended.
struct AskPlace {
    asks: Asks,
    app: PublicKey,
}

impl Asks {
    /// A place for this app's ask, or `None` at either limit.
    fn take(&self, app: PublicKey) -> Option<AskPlace> {
        let mut asks = self.0.lock().expect("the asks lock");
        let mine = asks.get(&app).copied().unwrap_or(0);
        if mine >= ASKS_PER_APP || asks.values().sum::<usize>() >= ASKS_MAX {
            return None;
        }
        asks.insert(app, mine + 1);
        Some(AskPlace { asks: self.clone(), app })
    }
}

impl Drop for AskPlace {
    fn drop(&mut self) {
        let mut asks = self.asks.0.lock().expect("the asks lock");
        if let Some(mine) = asks.get_mut(&self.app) {
            *mine -= 1;
            // No entry at zero: the map stays as small as the asks.
            if *mine == 0 {
                asks.remove(&self.app);
            }
        }
    }
}

/// The daemon's brain: the vault, the bunker it arms when the gate
/// opens, and the relay pool that carries the bunker — behind one
/// mutex, because the socket verbs and the bunker worker both hold it,
/// and every verb's answer is the state's truth at that instant.
///
/// The relay set comes in at construction and the verbs do not change
/// it: relays are a declaration fact (the block, when it lands), not a
/// socket verb, and a caller who wants a different set restarts the
/// daemon with a different declaration behind it.
pub struct Daemon<S: super::vault::SecretStore> {
    vault: Vault<S>,
    relays: Vec<String>,
    bunker: Option<Bunker>,
    /// The replay memory while no bunker is armed. Arming hands it to
    /// the new bunker and teardown takes it back.
    replay: super::bunker::Replay,
    pool: Option<RelayPool>,
    engine: super::policy::Engine,
    asks: Asks,
    /// The sender every spawned pool gets a clone of, and the receiver
    /// the bunker worker consumes; made once in [`Daemon::new`], so a
    /// lock-unlock cycle spawns a fresh pool onto a channel the worker
    /// is already reading.
    inbound: SyncSender<Event>,
    status_tx: SyncSender<RelayStatus>,
    status_rx: Receiver<RelayStatus>,
    /// The last thing each relay said, as the Status verb drains the
    /// channel. Stale by design between statuses: the doctor's liveness
    /// probe is the live answer, this is the rendered one.
    relay_states: HashMap<String, RelayState>,
    /// The inactivity switch's window, when it is armed. `None` is the
    /// switch off — the desktop daemon's posture is the PAM-open
    /// keyring, and a switch on by default would lock the bunker while
    /// the person is away from the keyboard, which is the opposite of
    /// the surprise-free boot the layer promises.
    inactivity: Option<Duration>,
    /// The last reset the switch saw — construction, an unlock, or a
    /// keep-alive. Requests do not reset it: the switch's question is
    /// whether a person is present, not whether an app is talking.
    last_activity: std::time::Instant,
    /// Started locked, and the keyring was not known to be open, so the
    /// signer unlocks when the keyring does. Any unlock ends the wait, and so does any lock:
    /// opening the keyring later must not undo one.
    waiting: bool,
}

/// Whether this desktop session has not been asked for the keyring's
/// password yet, and remembers that it now has. The file can outlive a
/// session, so it names the one that was asked. If it cannot be written,
/// the answer is no: a restarting daemon must not ask over and over.
fn first_ask(asked: &std::path::Path, session: &str) -> bool {
    match std::fs::read_to_string(asked) {
        Ok(last) if last == session => false,
        _ => std::fs::write(asked, session).is_ok(),
    }
}

impl<S: super::vault::SecretStore> Daemon<S> {
    /// Build the daemon and hand back the receiver the bunker worker
    /// consumes. The split is explicit because the worker is the
    /// binary's to spawn — it needs the daemon's own `Arc` around it,
    /// which does not exist until after construction. `state_dir` is
    /// where pairings persist; `None` is memory-only, which is what the
    /// offline tests run against.
    pub fn new(
        vault: Vault<S>,
        relays: Vec<String>,
        state_dir: Option<std::path::PathBuf>,
    ) -> (Self, Receiver<Event>) {
        // Both sides are bounded, and both shed at the producer. The
        // inbound side: relay threads may read frames off the wire
        // faster than the worker plans them (each planned event costs
        // a NIP-44 decrypt attempt), and a reconnecting relay's
        // backlog replay is the legitimate case that looks like a
        // flood. The status side used to read "needs no bound — one
        // message per state change, backoff-capped", and that was
        // true of the rate but not of the drain: nothing reads this
        // channel until someone asks for status, so a relay flapping
        // unwatched for weeks wrote messages nobody consumed. At the
        // bound the shed is free — the drain keeps only the newest
        // state per URL, so a shed transition is exactly the message
        // the drain would have overwritten.
        let (inbound, inbound_rx) = sync_channel(crate::nostr::pool::INBOUND_CAP);
        let (status_tx, status_rx) = sync_channel(crate::nostr::pool::STATUS_CAP);
        let daemon = Self {
            vault,
            relays,
            bunker: None,
            replay: super::bunker::Replay::starting_now(),
            pool: None,
            engine: super::policy::Engine::new(state_dir),
            asks: Asks::default(),
            inbound,
            status_tx,
            status_rx,
            relay_states: HashMap::new(),
            inactivity: None,
            last_activity: std::time::Instant::now(),
            waiting: false,
        };
        (daemon, inbound_rx)
    }

    /// Arm the inactivity switch. The window is the daemon operator's
    /// decision, carried as an argument until the declaration block
    /// exists to carry it — the same gap the relay set has — and the
    /// floor is enforced where the argument is parsed, not here.
    pub fn with_inactivity(&mut self, window: Option<Duration>) {
        self.inactivity = window;
        self.last_activity = std::time::Instant::now();
    }

    /// The keep-alive: the clock starts over. Unlocking touches too —
    /// a fresh gate is a present person by definition.
    fn touch(&mut self) {
        self.last_activity = std::time::Instant::now();
    }

    /// Whether the window has passed on an open gate — the only state
    /// the watchdog acts on. A locked daemon's switch has nothing to
    /// do: the lock is the switch's own act, and an unlock resets the
    /// clock by construction.
    fn inactivity_expired(&self) -> bool {
        self.vault.is_unlocked()
            && self.inactivity.is_some_and(|window| self.last_activity.elapsed() > window)
    }

    /// The lock's body, shared by the verb and the watchdog. The
    /// bunker and its keys go first, so nothing can answer with a key
    /// the vault no longer holds, then the vault's key, and the relay
    /// roads last: no relay gets a say in when the keys are gone.
    fn lock_switch(&mut self) {
        self.waiting = false;
        self.disarm();
        self.vault.lock();
        self.drop_roads();
    }

    /// The switch's state for `status`: the window and what remains.
    /// `None` when the switch is off.
    fn inactivity_fact(&self) -> Option<InactivityFact> {
        let window = self.inactivity?;
        let remaining = window.saturating_sub(self.last_activity.elapsed());
        Some(InactivityFact { window_secs: window.as_secs(), remaining_secs: remaining.as_secs() })
    }

    /// The watchdog: a thread that wakes on its beat and closes the
    /// switch when the window has passed. It holds no state of its
    /// own — every beat re-locks the daemon and asks the one question
    /// — and a switch that is off spawns no thread, because a switch
    /// nobody configured has nothing to watch. The beat is a minute:
    /// longer than the floor's granularity needs to be exact, shorter
    /// than any window a person would set.
    pub fn spawn_inactivity_watchdog(
        daemon: &std::sync::Arc<std::sync::Mutex<Self>>,
        beat: Duration,
    ) -> Option<std::thread::JoinHandle<()>>
    where
        S: std::marker::Send + 'static,
    {
        // A switch that is off spawns no thread, because a switch
        // nobody configured has nothing to watch.
        daemon.lock().expect("the daemon lock").inactivity.as_ref()?;
        let daemon = Arc::clone(daemon);
        Some(std::thread::spawn(move || loop {
            std::thread::sleep(beat);
            let mut daemon = daemon.lock().expect("the daemon lock");
            if daemon.inactivity_expired() {
                eprintln!("kuma-nostrd: the inactivity window closed; the switch locks");
                daemon.lock_switch();
            }
        }))
    }

    /// One ask's whole life, off the worker: decide (the wait on a
    /// person, up to the prompt TTL, with no daemon lock held — the
    /// person's approve arrives through a socket verb that needs the
    /// lock free), then execute under the lock, then publish. The
    /// worker stays the sole planner — admission, the replay gates,
    /// the rate buckets, all of it stays queue-ordered — but a
    /// person's think-time now parks a per-ask thread instead of the
    /// transport: every other app's asks plan, decide, and answer
    /// while one card waits (#82). The FIFO answer order the single
    /// worker gave for free is gone — NIP-46 clients correlate by id,
    /// the spec requires no ordering, and nothing in-tree consumed
    /// it.
    ///
    /// [`ASKS_PER_APP`] and [`ASKS_MAX`] bound the threads. An ask past
    /// either, or one whose thread or runtime cannot start, is answered
    /// busy and returns `None`. Running out of threads must cost the
    /// one ask and not the daemon, which any panic ends.
    pub fn spawn_ask(
        daemon: &std::sync::Arc<std::sync::Mutex<Self>>,
        engine: super::policy::Engine,
        ask: super::bunker::Plan,
    ) -> Option<std::thread::JoinHandle<()>>
    where
        S: std::marker::Send + 'static,
    {
        // Only an Ask rides this road; every other plan is the
        // worker's straight-line business.
        let super::bunker::Plan::Ask { request, .. } = &ask else {
            return None;
        };
        let app = request.pubkey;
        let asks = daemon.lock().expect("the daemon lock").asks.clone();
        let Some(place) = asks.take(app) else {
            Self::refuse_busy(daemon, ask, "too many asks waiting");
            return None;
        };
        // The ask is handed over once its thread exists: a closure that
        // owned it would take it down with a spawn that failed, and
        // leave nothing to answer.
        let (hand_over, handed) = sync_channel::<(super::bunker::Plan, AskPlace)>(1);
        let shared = std::sync::Arc::clone(daemon);
        let spawned = std::thread::Builder::new().spawn(move || {
            let daemon = shared;
            let Ok((ask, _place)) = handed.recv() else { return };
            // The runtime is the ask's own, for the reason the socket
            // connection's is: the vault's futures are un-`Send`, and
            // a current-thread runtime polls what it spawned only
            // while its own thread is inside `block_on`. An ask of
            // one's own parks a thread of one's own — that is the
            // point.
            let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(runtime) => runtime,
                Err(e) => {
                    Self::refuse_busy(&daemon, ask, &format!("no runtime for it: {e}"));
                    return;
                }
            };
            use crate::nostr::bunker::Gate;
            let decision = match &ask {
                super::bunker::Plan::Ask { request, method, params, .. } => {
                    runtime.block_on(engine.decide(&request.pubkey, method, params))
                }
                // spawn_ask guarded the shape above; the match only
                // lets the borrow see the fields.
                _ => unreachable!("spawn_ask only spawns an Ask"),
            };
            let answer =
                daemon.lock().expect("the daemon lock").execute_bunker_event(ask, decision);
            if let Some(answer) = answer {
                if let Err(e) = daemon.lock().expect("the daemon lock").publish(&answer) {
                    eprintln!("kuma-nostrd: the answer was not published: {e:#}");
                }
            }
        });
        match spawned {
            Ok(thread) => {
                // The thread is waiting on this, and the channel has
                // room for it.
                let _ = hand_over.send((ask, place));
                Some(thread)
            }
            Err(e) => {
                Self::refuse_busy(daemon, ask, &format!("no thread for it: {e}"));
                None
            }
        }
    }

    /// Answer an ask there is no room to wait on, and log it as a note,
    /// so a flood of these cannot push the decisions out of the log.
    fn refuse_busy(
        daemon: &std::sync::Arc<std::sync::Mutex<Self>>,
        ask: super::bunker::Plan,
        why: &str,
    ) {
        let super::bunker::Plan::Ask { request, .. } = &ask else { return };
        let app = request.pubkey.to_string();
        let mut daemon = daemon.lock().expect("the daemon lock");
        daemon.engine.noted(&app, "ask_limit", why.to_string(), "refused");
        let busy = super::bunker::Decision::Deny("the bunker is busy; try again".into());
        if let Some(answer) = daemon.execute_bunker_event(ask, busy) {
            if let Err(e) = daemon.publish(&answer) {
                eprintln!("kuma-nostrd: the answer was not published: {e:#}");
            }
        }
    }

    /// A pairing's completion, off the worker: the connect's secret
    /// burns into the keyring — a D-Bus write, and the 51.x storm's
    /// own stage — and only then does the ack publish. The remove
    /// already happened in `plan` under the daemon lock; what this
    /// task owns is burn → publish, in that order, for its one
    /// secret. Two pairings burning two secrets are independent: the
    /// vault's burn is keyed by value, and no ordering between
    /// distinct secrets' burns is relied on anywhere.
    pub fn spawn_paired_completion(
        daemon: &std::sync::Arc<std::sync::Mutex<Self>>,
        answer: Event,
        burned: super::bunker::Outstanding,
    ) where
        S: std::marker::Send + 'static,
    {
        let daemon = std::sync::Arc::clone(daemon);
        let spawned = std::thread::Builder::new().spawn(move || {
            // The ask runtime's own rationale, one pairing wide. With
            // no runtime the burn is lost and the ack still goes out,
            // the same as when the keyring refuses the write.
            let burn = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(runtime) => {
                    runtime.block_on(daemon.lock().expect("the daemon lock").burn(&burned.secret))
                }
                Err(e) => Err(anyhow!("no runtime to burn it on: {e}")),
            };
            if let Err(e) = burn {
                eprintln!("kuma-nostrd: the burned secret did not persist: {e:#}");
            }
            if let Err(e) = daemon.lock().expect("the daemon lock").publish(&answer) {
                eprintln!("kuma-nostrd: the answer was not published: {e:#}");
            }
        });
        if let Err(e) = spawned {
            eprintln!("kuma-nostrd: no thread to finish a pairing, so its secret was not burned in the keyring: {e}");
        }
    }

    pub async fn handle(&mut self, request: Request) -> Response {
        match request {
            Request::Ping => Response::Ok(OkResponse::Ping { ok: true }),
            Request::Status => {
                // A store failure is not "no vault" — saying so would turn
                // a dead keyring into advice to run setup, and a second
                // setup would then be refused on a vault nobody can see.
                // The failure is the answer.
                match self.vault.stored().await {
                    Ok(exists) => {
                        // Drain what the relays said since last time;
                        // their last word is the rendered truth.
                        while let Ok(RelayStatus { url, state }) = self.status_rx.try_recv() {
                            self.relay_states.insert(url, state);
                        }
                        let unlocked = self.vault.is_unlocked();
                        let pubkey = self.bunker_pubkey().await;
                        let pairings_unreadable = self.engine.pairings_fault();
                        // No URI while pairing is off: nothing could
                        // connect with it.
                        let can_pair = self.bunker.is_some() && pairings_unreadable.is_none();
                        let uri = match (&pubkey, self.vault.uri_secret(), can_pair) {
                            (Some(npub), Some(secret), true) => {
                                PublicKey::parse(npub).ok().map(|pk| {
                                    super::bunker::bunker_uri(&pk, &self.relays, Some(secret))
                                })
                            }
                            _ => None,
                        };
                        let connected = self
                            .relay_states
                            .iter()
                            .filter(|(_, state)| **state == RelayState::Connected)
                            .map(|(url, _)| url.clone())
                            .collect();
                        Response::Ok(OkResponse::Status {
                            ok: true,
                            vault: VaultFact {
                                exists,
                                unlocked,
                                pubkey,
                                relays: self.relays.clone(),
                                connected,
                                uri,
                                inactivity: self.inactivity_fact(),
                                keyring_locked: if unlocked {
                                    None
                                } else {
                                    self.vault.keyring_locked().await
                                },
                            },
                            shed: self.pool.as_ref().map(|p| p.shed()).unwrap_or(0),
                            pairings_unreadable,
                        })
                    }
                    Err(e) => err_response(anyhow!("couldn't read your key from the keyring: {e}")),
                }
            }
            Request::Setup { mode } => self.setup(mode).await,
            Request::Unlock => self.unlock().await,
            Request::Lock => {
                self.lock_switch();
                Response::Ok(OkResponse::Lock { ok: true })
            }
            Request::Touch => {
                self.touch();
                Response::Ok(OkResponse::Touch { ok: true })
            }
            Request::Destroy { confirm } => {
                if !confirm {
                    return Response::Ok(OkResponse::DestroyDryRun {
                        ok: true,
                        would: "delete the key from your keyring and unpair every \
                                app. Without a backup, the key is unrecoverable"
                            .into(),
                    });
                }
                // The pool stops before the key does: a bunker that can
                // still be asked to sign while its vault is being
                // deleted is answering with a dead identity.
                self.waiting = false;
                self.teardown_bunker();
                match self.vault.destroy().await {
                    Ok(()) => {
                        self.engine.forget_pairings();
                        Response::Ok(OkResponse::Destroy { ok: true })
                    }
                    // The vault may still be there, and the pairings
                    // are still its. If it did go, the next identity
                    // is a new one and binding forgets them.
                    Err(e) => err_response(e),
                }
            }
            Request::Export { passphrase } => match self.export(&passphrase) {
                Ok(ncryptsec) => Response::Ok(OkResponse::Export { ok: true, ncryptsec }),
                Err(e) => err_response(e),
            },
            Request::Prompts => {
                Response::Ok(OkResponse::Prompts { ok: true, prompts: self.engine.prompts() })
            }
            Request::Log => Response::Ok(OkResponse::Log { ok: true, log: self.engine.log() }),
            Request::Approve { id, remember_hours } => {
                // The ceiling is the verb's own: more than an hour is
                // not a remember, it is a Trust that forgot its name.
                let remember = match remember_hours {
                    Some(hours) if hours > 1 => {
                        return err_response(anyhow!(
                            "a remember is an hour at most; longer wants Trust"
                        ));
                    }
                    Some(hours) => Some(Duration::from_secs(hours * 3600)),
                    None => None,
                };
                match self.engine.approve(&id, remember) {
                    Ok(()) => Response::Ok(OkResponse::Approve { ok: true }),
                    Err(e) => err_response(anyhow!("{e}")),
                }
            }
            Request::Deny { id } => match self.engine.deny(&id) {
                Ok(()) => Response::Ok(OkResponse::Deny { ok: true }),
                Err(e) => err_response(anyhow!("{e}")),
            },
            Request::Apps => Response::Ok(OkResponse::Apps { ok: true, apps: self.engine.apps() }),
            Request::Revoke { app } => {
                let removed = self.engine.revoke(&app);
                // The tombstone, the eviction, and the road teardown
                // are one act: the refusal is live, and the app's own
                // traffic cannot re-pair what the person removed —
                // its relays stop being the bunker's business.
                if removed {
                    if let (Some(bunker), Ok(pubkey)) =
                        (self.bunker.as_mut(), PublicKey::parse(&app))
                    {
                        bunker.mark_revoked(&pubkey);
                        bunker.evict(&app);
                        if let Some(pool) = self.pool.as_mut() {
                            // The roads' threads stop AND the state
                            // map forgets the urls nobody serves
                            // anymore — a status answered from a
                            // stale Connected is a lie the next
                            // report would take minutes to correct.
                            for url in pool.drop_app(&pubkey) {
                                self.relay_states.remove(&url);
                            }
                        }
                    }
                }
                Response::Ok(OkResponse::Revoke { ok: true, removed })
            }
            Request::Unrevoke { app } => {
                let cleared = self.engine.unrevoke(&app);
                if cleared {
                    if let (Some(bunker), Ok(pubkey)) =
                        (self.bunker.as_mut(), PublicKey::parse(&app))
                    {
                        bunker.mark_unrevoked(&pubkey);
                    }
                }
                Response::Ok(OkResponse::Unrevoke { ok: true, cleared })
            }
            Request::Delete { app } => {
                // The deletion takes the live session with it, as the
                // revoke does: the record and the roads go together,
                // and what pairs next does it with a fresh URI.
                let removed = self.engine.delete(&app);
                if removed {
                    if let (Some(bunker), Ok(pubkey)) =
                        (self.bunker.as_mut(), PublicKey::parse(&app))
                    {
                        bunker.evict(&app);
                        if let Some(pool) = self.pool.as_mut() {
                            // Revoke's forget, word for word: the
                            // record and the roads go together, and
                            // the state map follows the roads.
                            for url in pool.drop_app(&pubkey) {
                                self.relay_states.remove(&url);
                            }
                        }
                    }
                }
                Response::Ok(OkResponse::Delete { ok: true, removed })
            }
            Request::Level { app, level } => match self.engine.set_level(&app, level) {
                Ok(()) => Response::Ok(OkResponse::Level { ok: true }),
                Err(e) => err_response(anyhow!("{e}")),
            },
            Request::Connect { uri } => {
                // The person's paste is the approval: parse, open the
                // session, publish the handshake on the client's
                // relays, record the pairing. A locked bunker has no
                // key to sign the handshake with, and a URI that
                // promises one would be a lie.
                if self.bunker.is_none() {
                    return err_response(anyhow!(
                        "the bunker is locked; unlock it, then pair the app again"
                    ));
                }
                if let Some(fault) = self.engine.pairings_fault() {
                    return err_response(anyhow!("{fault}; no app can pair until it is fixed"));
                }
                let parsed = match super::bunker::parse_nostrconnect_uri(&uri) {
                    Ok(parts) => parts,
                    Err(e) => return err_response(anyhow!("the URI did not parse: {e}")),
                };
                let client_hex = parsed.client_pubkey.to_string();
                let existing = self.engine.apps().into_iter().find(|a| a.pubkey == client_hex);
                if existing.as_ref().is_some_and(|a| a.revoked_at.is_some()) {
                    return err_response(anyhow!(
                        "this app is revoked; unrevoke it before pairing again"
                    ));
                }
                let waiting = existing.as_ref().is_some_and(|a| a.needs_uri);
                let already_paired = existing.is_some() && !waiting;
                match self.bunker.as_mut().expect("checked").start_handshake(&uri) {
                    Ok((handshake, parts)) => {
                        if let Some(pool) = self.pool.as_mut() {
                            pool.subscribe_relays(
                                &parts.client_pubkey,
                                parts.relays.clone(),
                                self.bunker.as_ref().expect("checked").public_key(),
                                &self.inbound,
                                &self.status_tx,
                            );
                        }
                        self.engine.pair_with_metadata(
                            &parts.client_pubkey,
                            parts.name.clone(),
                            None,
                            parts.perms.clone(),
                            // The url is stored, not derived here: the
                            // derivation runs in the views, so a real
                            // name arriving later still wins.
                            parts.url.clone(),
                        );
                        let published = match self.pool.as_ref() {
                            Some(pool) => pool.publish_only_to(&handshake, &parts.client_pubkey),
                            None => Err(anyhow!("the bunker is not running")),
                        };
                        if let Err(e) = published {
                            // Roll the half-pairing back before answering,
                            // unless the app was already paired before this
                            // Connect attempt (a failed re-handshake must
                            // not destroy a pre-existing live pairing).
                            // drop_app is the revocation's own teardown —
                            // same machinery, no tombstone, because the
                            // pairing never happened to forgive.
                            if !already_paired {
                                if let Some(pool) = self.pool.as_mut() {
                                    for url in pool.drop_app(&parts.client_pubkey) {
                                        self.relay_states.remove(&url);
                                    }
                                }
                                // The session rides in at start_handshake
                                // (the pubkey enters bunker.sessions before
                                // anything is published), and a session the
                                // tombstone-less bunker still holds is one
                                // it treats as paired: a request over a
                                // declared relay would route to Ask and
                                // re-pair the app in the engine. Evict the
                                // session to match the roads and the record.
                                if let Some(bunker) = self.bunker.as_mut() {
                                    bunker.evict(&parts.client_pubkey.to_string());
                                }
                                // An un-revoked app had a record before
                                // this, and goes back to waiting.
                                if waiting {
                                    self.engine.needs_uri_again(&client_hex);
                                } else {
                                    self.engine.delete(&client_hex);
                                }
                            }
                            return err_response(anyhow!("the handshake was not published: {e}"));
                        }
                        Response::Ok(OkResponse::Connect {
                            ok: true,
                            name: parts.name,
                            relays: parts.relays,
                        })
                    }
                    Err(e) => err_response(anyhow!("the URI did not parse: {e}")),
                }
            }
            Request::Rotate => match self.rotate().await {
                Ok(uri) => Response::Ok(OkResponse::Rotate { ok: true, uri }),
                Err(e) => err_response(e),
            },
            Request::Mint { label } => {
                // A mint is the act of creating a pairing URI: one
                // secret, one URI, one connect. Status shows the
                // latest mint while it lives; it does not mint,
                // because a status with side effects lies about its
                // own name. A locked bunker refuses — a URI minted
                // beside a closed gate is a URI nobody can answer.
                if self.bunker.is_none() {
                    return err_response(anyhow!(
                        "the bunker is locked; unlock it to get the pairing link"
                    ));
                }
                if let Some(fault) = self.engine.pairings_fault() {
                    return err_response(anyhow!("{fault}; no app can pair until it is fixed"));
                }
                match self.vault.mint_secret(label).await {
                    Ok(secret) => {
                        // The bunker hears about the new door now — a
                        // secret the live list never saw would refuse
                        // the very connect the URI invites.
                        if let Some(bunker) = self.bunker.as_mut() {
                            bunker.with_secrets(self.vault.outstanding());
                        }
                        let pubkey = self.bunker.as_ref().expect("the armed bunker").public_key();
                        Response::Ok(OkResponse::Mint {
                            ok: true,
                            uri: super::bunker::bunker_uri(&pubkey, &self.relays, Some(&secret)),
                        })
                    }
                    Err(e) => err_response(e),
                }
            }
            Request::Label { app, name } => {
                let named = self.engine.rename(&app, &name);
                Response::Ok(OkResponse::Label { ok: true, named })
            }
        }
    }

    /// The startup posture: auto-unlock when a vault exists. The unit
    /// restarts with the session and the keyring is PAM-open, so the
    /// gate is open by design and the bunker comes up answering; the
    /// lock verb is momentary suspension, not a reboot-persistent
    /// state. A failure is honest on stderr and the daemon keeps
    /// running locked — the doctor will say so too.
    pub async fn startup_unlock(&mut self) -> Result<String> {
        self.vault.unlock().await?;
        let key = self
            .vault
            .key()
            .ok_or_else(|| {
                anyhow!(
                    "the keyring is unlocked, but there's no key \
             in it"
                )
            })?
            .clone();
        self.touch();
        Ok(self.arm_bunker(&key))
    }

    /// The startup posture with retries. The session's first minute is
    /// the Secret Service's worst: it can be mid-activation or mid-handoff
    /// between the PAM-spawned daemon and a DBus-activated one, and a
    /// single NoReply would strand the bunker locked for the whole
    /// session. A short retry burst gives the same PAM-open wall a second
    /// and third chance. The OpenSession abort itself is guarded where it
    /// actually lives — the caller-record beat in `secrets::connect` —
    /// not here: that race is microseconds on the ask's own connection,
    /// and a 45.7.2 interim proved a settle of the daemon's age guards
    /// nothing (the same +4s ask won one boot and lost the next). A
    /// vault that is genuinely absent or locked answers the same every
    /// time, so the last error is returned as-is after the attempts run
    /// out.
    pub async fn startup_unlock_with_retries(
        &mut self,
        attempts: u32,
        pause: Duration,
    ) -> Result<String> {
        let mut last = None;
        for attempt in 1..=attempts.max(1) {
            match self.startup_unlock().await {
                Ok(npub) => return Ok(npub),
                Err(e) => {
                    if attempt < attempts {
                        eprintln!(
                            "kuma-nostrd: startup unlock attempt {attempt} failed, retrying: {e:#}"
                        );
                        tokio::time::sleep(pause).await;
                    }
                    last = Some(e);
                }
            }
        }
        // A fingerprint sign-in gives the keyring no password, so it
        // stays locked until somebody types one. No answer is worth the
        // wait too: a keyring that crashed comes back locked.
        self.waiting = self.vault.keyring_locked().await != Some(false);
        Err(last.expect("the loop runs at least once"))
    }

    /// Unlock because the keyring just did. `None` when the wait is over:
    /// it is already unlocked, or it was locked on purpose.
    async fn late_unlock(&mut self) -> Result<Option<String>> {
        if !self.waiting {
            return Ok(None);
        }
        self.startup_unlock().await.map(Some)
    }

    /// When the signer started locked because the keyring was, unlock it
    /// once the keyring is. Asks for the password once per desktop
    /// session, and only for an account that has an identity. `asked`
    /// remembers that across a restart of the daemon. The daemon's lock is
    /// never held during the wait, so every other command still answers.
    pub fn spawn_late_unlock(
        daemon: &std::sync::Arc<std::sync::Mutex<Self>>,
        asked: &std::path::Path,
    ) -> Option<std::thread::JoinHandle<()>>
    where
        S: std::marker::Send + 'static,
    {
        let has_identity = {
            let daemon = daemon.lock().expect("the daemon lock");
            if !daemon.waiting {
                return None;
            }
            daemon.engine.has_identity()
        };
        let session = std::env::var("NIRI_SOCKET").unwrap_or_default();
        let asked = asked.to_path_buf();
        let daemon = std::sync::Arc::clone(daemon);
        Some(std::thread::spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(runtime) => runtime,
                Err(e) => {
                    eprintln!("kuma-nostrd: cannot wait for the keyring: {e}");
                    return;
                }
            };
            let wanted = || daemon.lock().expect("the daemon lock").waiting;
            let mut failures = 0;
            while wanted() && failures < 3 {
                // A keyring that cannot be reached may be restarting.
                if let Ok(mut wait) = runtime.block_on(super::secrets::UnlockWait::start()) {
                    let may_ask = || has_identity && first_ask(&asked, &session);
                    if let Ok(true) = runtime.block_on(wait.unlocked(may_ask, wanted)) {
                        let mut daemon = daemon.lock().expect("the daemon lock");
                        match runtime.block_on(daemon.late_unlock()) {
                            Ok(Some(npub)) => {
                                eprintln!("kuma-nostrd: the keyring opened, bunker live as {npub}")
                            }
                            Ok(None) => {}
                            Err(e) => {
                                failures += 1;
                                eprintln!("kuma-nostrd: still locked: {e:#}");
                            }
                        }
                    }
                    // After the daemon's lock is dropped: this can wait on
                    // a person.
                    runtime.block_on(wait.finish());
                }
                if wanted() {
                    std::thread::sleep(super::secrets::UNLOCK_BEAT);
                }
            }
        }))
    }

    async fn setup(&mut self, mode: SetupMode) -> Response {
        let key = match mode {
            SetupMode::Generate => SecretKey::generate(),
            SetupMode::Import { secret, passphrase } => {
                let imported = match secret.trim().starts_with("ncryptsec1") {
                    // The one import that carries its key wrapped: the
                    // passphrase is not decoration, it is the second
                    // half of the secret.
                    true => match passphrase.as_deref() {
                        Some(pass) => {
                            keys::decrypt_ncryptsec(&secret, pass).map_err(|e| e.to_string())
                        }
                        None => {
                            Err("an ncryptsec needs the passphrase it was wrapped with".to_string())
                        }
                    },
                    false => keys::import(&secret).map_err(|e| e.to_string()),
                };
                match imported {
                    Ok(key) => key,
                    Err(e) => return err_response(anyhow!("import failed: {e}")),
                }
            }
        };
        match self.vault.setup(&key).await {
            Ok(()) => {
                let pubkey = self.arm_bunker(&key);
                Response::Ok(OkResponse::Setup { ok: true, pubkey })
            }
            Err(e) => err_response(anyhow!("{e}")),
        }
    }

    async fn unlock(&mut self) -> Response {
        match self.vault.unlock().await {
            Ok(()) => match self.vault.key().cloned() {
                Some(key) => {
                    self.touch();
                    let pubkey = self.arm_bunker(&key);
                    Response::Ok(OkResponse::Unlock { ok: true, pubkey })
                }
                None => err_response(anyhow!("the keyring is unlocked, but there's no key in it")),
            },
            Err(e) => err_response(anyhow!("{e}")),
        }
    }

    /// Arm the bunker on a fresh unlock: keys in, relay pool up. Any
    /// previous pool is torn down first — a lock that left one running
    /// was a bunker that never stopped. The vault's pairing nonce goes
    /// with the keys: the URI is the daemon's to build and the connect
    /// echo is the bunker's to verify.
    fn arm_bunker(&mut self, key: &SecretKey) -> String {
        self.waiting = false;
        self.teardown_bunker();
        let keys = Keys::new(key.clone());
        let pubkey = keys.public_key();
        self.pool = Some(RelayPool::spawn(
            self.relays.clone(),
            pubkey,
            self.inbound.clone(),
            self.status_tx.clone(),
        ));
        // Before the list is read below: another identity's pairings
        // must not be seeded into this one.
        self.engine.bind_identity(&pubkey);
        let mut bunker = Bunker::new(keys, self.vault.outstanding());
        bunker.with_replay(std::mem::take(&mut self.replay));
        // The persisted pairings ride in: a fresh session set is not
        // a forgetting, and the restart is invisible to a paired app.
        // One source of truth answers "paired" — the engine's record,
        // which revocation tombstones. The tombstoned ride in as
        // tombstones: the bunker refuses them whatever they carry,
        // until the person un-revokes.
        let mut seeded = Vec::new();
        for paired in self.engine.apps() {
            match PublicKey::parse(&paired.pubkey) {
                Ok(pubkey) => {
                    if paired.revoked_at.is_some() {
                        // On the local handle, never through `self` —
                        // teardown_bunker emptied `self.bunker` at the
                        // top of this function and the armed bunker is
                        // only assigned back at the end, so the
                        // as_mut() this loop used to consult was None
                        // on every iteration and every tombstone died
                        // at the restart it was set to survive. A
                        // revoked app could then re-pair with a live
                        // secret, which is the one thing revocation
                        // exists to refuse.
                        bunker.mark_revoked(&pubkey);
                    } else if !paired.needs_uri {
                        seeded.push(pubkey);
                    }
                }
                Err(e) => eprintln!("kuma-nostrd: a persisted pairing's pubkey did not parse: {e}"),
            }
        }
        bunker.seed(seeded);
        if self.engine.pairings_fault().is_some() {
            bunker.close_pairing();
        }
        bunker.with_relays(self.relays.clone());
        self.bunker = Some(bunker);
        public_key_bech32(&pubkey)
    }

    /// Mint a fresh pairing nonce, persist it, and re-arm the bunker
    /// with it. The key is the vault's own — rotation is a URI surgery,
    /// not a re-provisioning — and the old URI dies at the moment the
    /// new one exists.
    async fn rotate(&mut self) -> anyhow::Result<String> {
        let key = self
            .vault
            .key()
            .cloned()
            .ok_or_else(|| anyhow!("the bunker is locked; unlock before rotating"))?;
        let secret = self.vault.rotate_secret().await?;
        let pubkey = self.arm_bunker(&key);
        let _ = pubkey;
        let npub = self
            .vault
            .stored_pubkey()
            .await?
            .ok_or_else(|| anyhow!("rotated and found no identity"))?;
        Ok(super::bunker::bunker_uri(&npub, &self.relays, Some(&secret)))
    }

    /// The export that gives `destroy` a way through on purpose: the
    /// vault's key, wrapped fresh under a passphrase the person chose —
    /// never the stored wrap's random one, which lives beside the key
    /// it protects and would ship with the file. The stored blob is
    /// untouched; this reads, it does not rewrite. The passphrase
    /// clears the same strength bar the independent-passphrase vault
    /// mode will ask, because the file it protects is the same thing:
    /// a nostr identity whose compromise is silent and total.
    fn export(&self, passphrase: &str) -> anyhow::Result<String> {
        let key = self
            .vault
            .key()
            .cloned()
            .ok_or_else(|| anyhow!("the bunker is locked; unlock before exporting"))?;
        keys::passphrase_strength(passphrase)?;
        Ok(keys::to_ncryptsec(&key, passphrase)?.to_bech32()?)
    }

    /// Bunker dropped, roads told to stop. A locked bunker holds no
    /// secret and no subscription; the apps see silence, which is what
    /// locked means.
    fn teardown_bunker(&mut self) {
        self.disarm();
        self.drop_roads();
    }

    /// Drop the bunker and its keys, keeping its replay memory.
    fn disarm(&mut self) {
        if let Some(bunker) = self.bunker.take() {
            self.replay = bunker.into_replay();
        }
    }

    /// Signal every road to stop and forget what they reported. This
    /// runs under the daemon lock, so it never waits for a road, and an
    /// old road may still be finishing after the next arm. It keeps the
    /// old status channel, and the new roads report on a fresh one, so
    /// nothing it says can be taken for theirs. What it still hands the
    /// worker meets the same checks as any other event.
    fn drop_roads(&mut self) {
        self.pool = None;
        (self.status_tx, self.status_rx) = sync_channel(crate::nostr::pool::STATUS_CAP);
        self.relay_states.clear();
    }

    /// Beat one of the bunker's answer: plan the event under the
    /// caller's lock. The lock story is the point of the split — an
    /// Ask waits on a person, and the person's answer arrives through
    /// a socket verb that needs this lock free, so the worker releases
    /// it before beat two and takes it again for
    /// [`Daemon::execute_bunker_event`]. `None` is the quiet path: a
    /// locked bunker, or noise.
    ///
    /// A pairing or a logout is recorded here, under the same lock that
    /// changed the live session. Recorded later, a destroy could land
    /// in between, and an app that paired with the old identity would
    /// be written into the new one's list.
    pub fn plan_bunker_event(&mut self, event: &Event) -> Option<super::bunker::Plan> {
        use super::bunker::Plan;
        let plan = self.bunker.as_mut()?.plan(event);
        match &plan {
            Plan::Paired { app, metadata, burned, perms, .. } => {
                // The name is the person's word first — a label minted
                // onto the URI outranks the client's own metadata claim
                // — and the client's self-report second. Neither is an
                // authorization input; both are what the ask cards
                // show. The url is stored, not derived here: the views
                // derive the display name from it, so a real name
                // arriving later still wins.
                let name = burned
                    .as_ref()
                    .and_then(|o| o.label.clone())
                    .or_else(|| metadata.as_ref().and_then(|m| m.name.clone()));
                self.engine.pair_with_metadata(
                    app,
                    name,
                    metadata.as_ref().and_then(|m| m.image.clone()),
                    perms.clone(),
                    metadata.as_ref().and_then(|m| m.url.clone()),
                );
            }
            Plan::Ended { app, .. } => {
                self.engine.logout(&app.to_string());
            }
            _ => {}
        }
        Some(plan)
    }

    /// The connect's other half: the secret the bunker burned live
    /// dies in the stored blob too, so a restart cannot resurrect it.
    pub async fn burn(&mut self, secret: &str) -> Result<()> {
        self.vault.burn_secret(secret).await?;
        Ok(())
    }

    /// Whether an app's relay roads are still threaded — what the
    /// teardown test reads.
    #[cfg(test)]
    pub(crate) fn app_road_count(&self, app: &PublicKey) -> usize {
        self.pool.as_ref().map_or(0, |pool| pool.app_road_count(app))
    }

    /// A handle to the engine for beat two — the decision — which the
    /// worker awaits with no lock held. The engine's state is shared
    /// through its own interior lock; this handle is a window, not a
    /// fork.
    pub fn engine(&self) -> super::policy::Engine {
        self.engine.clone()
    }

    /// Beat three: run the decided ask under the caller's lock. The
    /// parts are the Ask that beat one returned; `decision` is what
    /// beat two waited for. `None` when the bunker went away between
    /// beats (a lock during the wait) — the app sees its own timeout,
    /// and the log still holds the decision.
    pub fn execute_bunker_event(
        &mut self,
        ask: super::bunker::Plan,
        decision: super::bunker::Decision,
    ) -> Option<Event> {
        let crate::nostr::bunker::Plan::Ask { request, id, method, params } = ask else {
            return None;
        };
        self.bunker.as_ref()?.execute(&request, &id, &method, &params, decision)
    }

    /// Publish a bunker answer to every relay that is up.
    /// Publish the bunker's answer down the road its own p-tag names:
    /// the client an answer is encrypted to is the client whose relays
    /// carry it, and the declared set rides every answer regardless —
    /// that is the NIP's addressing, and the pool is the one that
    /// knows the roads.
    pub fn publish(&self, event: &Event) -> Result<()> {
        match &self.pool {
            Some(pool) => match event.tags.public_keys().next() {
                Some(app) => pool.publish_for(event, &app),
                None => pool.publish(event),
            },
            None => Err(anyhow!("the bunker is not running")),
        }
    }

    /// The bunker's public identity: from the armed bunker when
    /// unlocked, from the stored blob when locked, and honestly None
    /// when neither exists.
    async fn bunker_pubkey(&self) -> Option<String> {
        if let Some(bunker) = &self.bunker {
            return Some(public_key_bech32(&bunker.public_key()));
        }
        match self.vault.stored_pubkey().await {
            Ok(Some(pubkey)) => Some(pubkey.to_bech32().expect("an npub encodes")),
            Ok(None) => None,
            // The identity is decoration; a broken blob answers nothing
            // rather than failing a status read.
            Err(_) => None,
        }
    }
}

/// The bunker's public identity in the form everything downstream
/// renders. Deriving it from the key rather than storing it means a
/// stored blob never has a second copy of a public value to disagree
/// with itself.
fn public_key_bech32(key: &PublicKey) -> String {
    key.to_bech32().expect("an npub encodes")
}

pub fn err_response(error: anyhow::Error) -> Response {
    Response::Err(ErrResponse { ok: false, error: error.to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nostr::vault::{MemoryStore, SecretStore, Vault};
    use nostr::prelude::*;

    /// The keys of one JSON object, sorted: the set is the promise.
    fn keys(value: &serde_json::Value) -> Vec<String> {
        let mut keys: Vec<String> =
            value.as_object().expect("a JSON object").keys().cloned().collect();
        keys.sort_unstable();
        keys
    }

    fn sorted(want: &[&str]) -> Vec<String> {
        let mut want: Vec<String> = want.iter().map(|k| k.to_string()).collect();
        want.sort_unstable();
        want
    }

    /// #166: kuma-shell's signer panel deserializes these documents by
    /// field name (kumaUI's nostr.rs and nostr_panel.rs), and every one
    /// of them comes from a struct here, so renaming a field would
    /// change the wire without a word. Each optional field is filled,
    /// so the whole set shows.
    #[test]
    fn the_documents_kuma_shell_reads_keep_their_field_names() {
        let encoded = |response: OkResponse| -> serde_json::Value {
            serde_json::from_str(&encode(&Response::Ok(response))).expect("one JSON line")
        };

        let prompt = super::super::policy::PromptView {
            id: "1".into(),
            app: "Notes".into(),
            method: "sign_event".into(),
            summary: "Sign a note".into(),
            kind: Some(1),
            kind_label: Some("note".into()),
            content: Some("hello".into()),
            sensitive: false,
            retries: 0,
            detail: Some("for npub1".into()),
        };
        let doc = encoded(OkResponse::Prompts { ok: true, prompts: vec![prompt] });
        assert_eq!(keys(&doc), sorted(&["ok", "verb", "prompts"]));
        assert_eq!(
            keys(&doc["prompts"][0]),
            sorted(&[
                "id",
                "app",
                "method",
                "summary",
                "kind",
                "kind_label",
                "content",
                "sensitive",
                "retries",
                "detail",
            ])
        );

        let app = super::super::policy::Paired {
            pubkey: "ab".repeat(32),
            level: super::super::policy::Level::Trust,
            paired_at: 1,
            name: Some("Notes".into()),
            image: Some("https://example.com/i.png".into()),
            perms: Some("sign_event:1".into()),
            url: Some("https://example.com".into()),
            revoked_at: Some(2),
            needs_uri: true,
            request_count: 3,
            last_used_at: Some(4),
        };
        let doc = encoded(OkResponse::Apps { ok: true, apps: vec![app] });
        assert_eq!(keys(&doc), sorted(&["ok", "verb", "apps"]));
        assert_eq!(
            keys(&doc["apps"][0]),
            sorted(&[
                "pubkey",
                "level",
                "paired_at",
                "name",
                "image",
                "perms",
                "url",
                "revoked_at",
                "needs_uri",
                "request_count",
                "last_used_at",
            ])
        );
        // the panel sends these words back to `kuma-nostr level`
        assert_eq!(doc["apps"][0]["level"], "trust");

        let entry = super::super::policy::LogEntry {
            at: 1,
            app: "Notes".into(),
            method: "sign_event".into(),
            summary: "Sign a note".into(),
            verdict: "approved".into(),
            note: false,
        };
        let doc = encoded(OkResponse::Log { ok: true, log: vec![entry] });
        assert_eq!(keys(&doc), sorted(&["ok", "verb", "log"]));
        assert_eq!(
            keys(&doc["log"][0]),
            sorted(&["at", "app", "method", "summary", "verdict", "note"])
        );

        let vault = VaultFact {
            exists: true,
            unlocked: true,
            pubkey: Some("npub1".into()),
            relays: vec!["wss://relay.example".into()],
            connected: vec!["wss://relay.example".into()],
            uri: Some("bunker://x".into()),
            inactivity: Some(InactivityFact { window_secs: 3600, remaining_secs: 60 }),
            keyring_locked: Some(false),
        };
        let doc =
            encoded(OkResponse::Status { ok: true, vault, shed: 0, pairings_unreadable: None });
        assert_eq!(keys(&doc), sorted(&["ok", "verb", "vault", "shed"]));
        assert_eq!(
            keys(&doc["vault"]),
            sorted(&[
                "exists",
                "unlocked",
                "pubkey",
                "relays",
                "connected",
                "uri",
                "inactivity",
                "keyring_locked",
            ])
        );
        assert_eq!(keys(&doc["vault"]["inactivity"]), sorted(&["window_secs", "remaining_secs"]));

        // `bunker --json` and the destroy preview: one field each
        let doc = encoded(OkResponse::Mint { ok: true, uri: "bunker://x".into() });
        assert_eq!(keys(&doc), sorted(&["ok", "verb", "uri"]));
        let doc = encoded(OkResponse::DestroyDryRun { ok: true, would: "delete the key".into() });
        assert_eq!(keys(&doc), sorted(&["ok", "verb", "would"]));
    }

    async fn daemon() -> Daemon<MemoryStore> {
        Daemon::new(Vault::new(MemoryStore::default()), Vec::new(), None).0
    }

    async fn round_trip(request: &str) -> String {
        let mut daemon = daemon().await;
        let response = daemon.handle(decode(request).unwrap()).await;
        encode(&response)
    }

    /// The status line's vault fact, parsed — what the switch's tests
    /// read.
    fn decode_status_vault(line: &str) -> serde_json::Value {
        let value: serde_json::Value = serde_json::from_str(line).expect("a house line");
        value["vault"].clone()
    }

    #[tokio::test]
    async fn ping_answers_and_carries_nothing() {
        assert_eq!(round_trip(r#"{"cmd":"ping"}"#).await, "{\"verb\":\"ping\",\"ok\":true}\n");
    }

    #[tokio::test]
    async fn an_unparsable_line_is_an_error_not_a_crash() {
        // The verb is unknown, so the request never reaches the daemon:
        // decode refuses, and the socket layer renders that refusal in
        // the one shape a caller can read.
        assert!(decode(r#"{"cmd":"nope"}"#).is_err());
        let line = encode(&err_response(anyhow!("unparsable request")));
        assert!(line.contains("\"ok\":false"));
        assert!(line.contains("unparsable request"));
    }

    #[tokio::test]
    async fn a_vaultless_startup_arms_nothing() {
        // The dormant-state guarantee the default-on ruling stands on:
        // arming the layer in the declaration creates nothing. The
        // startup unlock is the only thing that would arm the bunker
        // and its relay pool, and with no vault it stops at the honest
        // error — so a machine that never provisioned holds no wss
        // road at all, however many relays the unit names.
        let (mut daemon, _rx) = Daemon::new(
            Vault::new(MemoryStore::default()),
            vec!["wss://relay.example".to_string()],
            None,
        );
        assert!(daemon.startup_unlock().await.is_err());
        assert!(daemon.bunker.is_none(), "no vault, no bunker");
        assert!(daemon.pool.is_none(), "no vault, no road");
    }

    /// A store whose first N loads fail with the transport-shaped error
    /// the session's first minute produces: the Secret Service refusing
    /// its handshake. The startup retry burst's instrument.
    struct FlakyStore {
        inner: std::sync::Arc<MemoryStore>,
        failures: std::sync::atomic::AtomicUsize,
    }

    impl SecretStore for FlakyStore {
        async fn load(&self) -> Result<Option<Vec<u8>>> {
            let remaining = self.failures.load(std::sync::atomic::Ordering::SeqCst);
            if remaining > 0 {
                self.failures.store(remaining - 1, std::sync::atomic::Ordering::SeqCst);
                anyhow::bail!(
                    "cannot open a Secret Service session: NoReply: Remote peer disconnected"
                );
            }
            self.inner.load().await
        }

        async fn save(&self, payload: &[u8]) -> Result<()> {
            self.inner.save(payload).await
        }

        async fn remove(&self) -> Result<()> {
            self.inner.remove().await
        }
    }

    #[tokio::test]
    async fn a_flaky_secret_service_does_not_strand_the_startup() {
        // The 51.x keyring's first-minute abort storm, held still: a
        // vault that exists behind a Secret Service that refuses its
        // first two handshakes. One attempt strands the bunker locked —
        // the session the panel watched on the morning of the update —
        // and the burst brings it up answering.
        let key = SecretKey::generate();
        let inner = std::sync::Arc::new(MemoryStore::default());
        Vault::new(inner.clone()).setup(&key).await.unwrap();

        let flaky = |failures: usize| FlakyStore {
            inner: inner.clone(),
            failures: std::sync::atomic::AtomicUsize::new(failures),
        };

        let mut daemon = Daemon::new(Vault::new(flaky(2)), Vec::new(), None).0;
        assert!(
            daemon.startup_unlock_with_retries(1, Duration::ZERO).await.is_err(),
            "one attempt is the old startup: the refusal strands it"
        );
        assert!(daemon.bunker.is_none(), "one refusal, no bunker");

        let mut daemon = Daemon::new(Vault::new(flaky(2)), Vec::new(), None).0;
        daemon
            .startup_unlock_with_retries(3, Duration::from_millis(1))
            .await
            .expect("the burst rides over the storm");
        assert!(daemon.bunker.is_some(), "the retry burst brings the bunker up");
    }

    #[tokio::test]
    async fn a_paired_app_reaches_the_gate_after_a_restart() {
        use nostr::nips::nip44::Nip44;
        use nostr::nips::nip46::{NostrConnectMessage, NostrConnectMethod};

        // The state dir is real so the pairings persist; the vault
        // store is shared so the second daemon holds the same identity.
        let dir = tempfile::tempdir().unwrap();
        let store = std::sync::Arc::new(MemoryStore::default());
        let mut daemon =
            Daemon::new(Vault::new(store.clone()), Vec::new(), Some(dir.path().to_path_buf())).0;
        daemon.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;

        // An app pairs — the engine's record is the durable side.
        let app_keys = Keys::generate();
        daemon.engine.pair_with_metadata(&app_keys.public_key(), None, None, None, None);
        drop(daemon);

        // A fresh daemon over the same state: the restart, with the
        // keyring PAM-open — the startup posture comes up answering.
        let mut daemon =
            Daemon::new(Vault::new(store), Vec::new(), Some(dir.path().to_path_buf())).0;
        daemon.startup_unlock().await.unwrap();

        // The app's next request reaches the gate, not a refusal.
        let bunker_pubkey = daemon.bunker.as_ref().expect("armed").public_key();
        let message = NostrConnectMessage::Request {
            id: "after-restart".into(),
            method: NostrConnectMethod::GetPublicKey,
            params: vec![],
        };
        let content = app_keys.nip44_encrypt(&bunker_pubkey, &message.as_json()).unwrap();
        let request = EventBuilder::new(Kind::NostrConnect, content)
            .tag(Tag::public_key(bunker_pubkey))
            .finalize(&app_keys)
            .unwrap();
        match daemon.plan_bunker_event(&request) {
            Some(crate::nostr::bunker::Plan::Ask { .. }) => {}
            other => panic!("a paired app reaches the gate after a restart: {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_paired_app_reaches_the_gate_after_a_lock_and_unlock_cycle() {
        use nostr::nips::nip44::Nip44;
        use nostr::nips::nip46::{NostrConnectMessage, NostrConnectMethod};

        let mut daemon = daemon().await;
        daemon.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;

        let app_keys = Keys::generate();
        daemon.engine.pair_with_metadata(&app_keys.public_key(), None, None, None, None);

        // The cycle: lock tears the bunker down, unlock arms it fresh.
        daemon.handle(decode(r#"{"cmd":"lock"}"#).unwrap()).await;
        daemon.handle(decode(r#"{"cmd":"unlock"}"#).unwrap()).await;

        let bunker_pubkey = daemon.bunker.as_ref().expect("armed").public_key();
        let message = NostrConnectMessage::Request {
            id: "after-cycle".into(),
            method: NostrConnectMethod::GetPublicKey,
            params: vec![],
        };
        let content = app_keys.nip44_encrypt(&bunker_pubkey, &message.as_json()).unwrap();
        let request = EventBuilder::new(Kind::NostrConnect, content)
            .tag(Tag::public_key(bunker_pubkey))
            .finalize(&app_keys)
            .unwrap();
        match daemon.plan_bunker_event(&request) {
            Some(crate::nostr::bunker::Plan::Ask { .. }) => {}
            other => panic!("a paired app reaches the gate after re-arming: {other:?}"),
        }
    }

    /// A request an app signed, dated now.
    fn request_from(
        app: &Keys,
        bunker: &PublicKey,
        method: nostr::nips::nip46::NostrConnectMethod,
        params: Vec<String>,
    ) -> Event {
        use nostr::nips::nip44::Nip44;
        let message = nostr::nips::nip46::NostrConnectMessage::Request {
            id: "request".into(),
            method,
            params,
        };
        let content = app.nip44_encrypt(bunker, &message.as_json()).unwrap();
        EventBuilder::new(Kind::NostrConnect, content)
            .tag(Tag::public_key(*bunker))
            .finalize(app)
            .unwrap()
    }

    /// What an answer says to the app it was sent to: result, error.
    fn read_answer(app: &Keys, answer: &Event) -> (Option<String>, Option<String>) {
        use nostr::nips::nip44::Nip44;
        use nostr::nips::nip46::NostrConnectMessage;
        let plain = app.nip44_decrypt(&answer.pubkey, &answer.content).unwrap();
        match NostrConnectMessage::from_json(&plain).unwrap() {
            NostrConnectMessage::Response { result, error, .. } => (result, error),
            other => panic!("a response came back: {other:?}"),
        }
    }

    /// A daemon with one app connected through its pairing secret, the
    /// way a real one pairs: nothing but the plan has run.
    async fn daemon_with_a_connected_app() -> (Daemon<MemoryStore>, Keys, PublicKey) {
        use nostr::nips::nip46::NostrConnectMethod;
        let mut daemon = daemon().await;
        daemon.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;
        let bunker = daemon.bunker.as_ref().expect("armed").public_key();
        let secret = daemon.vault.outstanding()[0].secret.clone();
        let app = Keys::generate();
        let connect = request_from(
            &app,
            &bunker,
            NostrConnectMethod::Connect,
            vec![bunker.to_string(), secret],
        );
        assert!(matches!(
            daemon.plan_bunker_event(&connect),
            Some(crate::nostr::bunker::Plan::Paired { .. })
        ));
        (daemon, app, bunker)
    }

    #[tokio::test]
    async fn a_pairing_and_a_logout_are_recorded_by_their_own_plan() {
        use crate::nostr::bunker::Plan;
        let (mut daemon, app, bunker) = daemon_with_a_connected_app().await;
        // No window between the session and the record for a destroy
        // to land in.
        let hex = app.public_key().to_string();
        assert!(daemon.engine.apps().iter().any(|a| a.pubkey == hex), "the pairing is recorded");

        use nostr::nips::nip44::Nip44;
        let content =
            app.nip44_encrypt(&bunker, r#"{"id":"bye","method":"logout","params":[]}"#).unwrap();
        let logout = EventBuilder::new(Kind::NostrConnect, content)
            .tag(Tag::public_key(bunker))
            .finalize(&app)
            .unwrap();
        assert!(matches!(daemon.plan_bunker_event(&logout), Some(Plan::Ended { .. })));
        assert!(daemon.engine.apps().is_empty(), "the logout is recorded");
    }

    #[tokio::test]
    async fn an_approved_ask_does_not_run_for_an_app_that_has_gone() {
        use crate::nostr::bunker::Decision;
        use nostr::nips::nip46::NostrConnectMethod;
        let (mut daemon, app, bunker) = daemon_with_a_connected_app().await;
        let request = request_from(&app, &bunker, NostrConnectMethod::GetPublicKey, vec![]);
        let ask = daemon.plan_bunker_event(&request).unwrap();
        let delete = format!(r#"{{"cmd":"delete","app":"{}"}}"#, app.public_key());
        daemon.handle(decode(&delete).unwrap()).await;

        let answer = daemon.execute_bunker_event(ask, Decision::Allow).expect("a refusal");
        let (result, error) = read_answer(&app, &answer);
        assert_eq!(result, None, "the method ran for a deleted app");
        assert!(error.is_some());
    }

    #[tokio::test]
    async fn an_ask_made_to_one_identity_is_never_run_by_another() {
        use crate::nostr::bunker::Decision;
        use nostr::nips::nip46::NostrConnectMethod;
        let (mut daemon, app, bunker) = daemon_with_a_connected_app().await;
        let request = request_from(&app, &bunker, NostrConnectMethod::GetPublicKey, vec![]);
        let ask = daemon.plan_bunker_event(&request).unwrap();

        daemon.handle(decode(r#"{"cmd":"destroy","confirm":true}"#).unwrap()).await;
        daemon.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;
        // Even if the app has paired with the new identity since.
        daemon.bunker.as_mut().unwrap().seed([app.public_key()]);
        assert!(
            daemon.execute_bunker_event(ask, Decision::Allow).is_none(),
            "the new identity answered a request made to the old one"
        );
    }

    #[tokio::test]
    async fn waiting_asks_are_bounded_per_app_and_overall() {
        use nostr::nips::nip46::NostrConnectMethod;
        let mut daemon = daemon().await;
        daemon.handle(decode(SETUP).unwrap()).await;
        let bunker = daemon.bunker.as_ref().unwrap().public_key();
        let apps: Vec<Keys> = (0..6).map(|_| Keys::generate()).collect();
        for app in &apps {
            daemon.engine.pair_with_metadata(&app.public_key(), None, None, None, None);
            daemon.bunker.as_mut().unwrap().seed([app.public_key()]);
        }
        let engine = daemon.engine();
        let daemon = Arc::new(std::sync::Mutex::new(daemon));
        // Every ask is the same question, the case the prompt cap
        // never counted. Built by hand: the rate limit is not the
        // subject.
        let ask = |app: &Keys| {
            let request = request_from(app, &bunker, NostrConnectMethod::GetPublicKey, vec![]);
            let plan = crate::nostr::bunker::Plan::Ask {
                request,
                id: "ask".into(),
                method: NostrConnectMethod::GetPublicKey,
                params: vec![],
            };
            Daemon::spawn_ask(&daemon, engine.clone(), plan)
        };

        let mut waiting = Vec::new();
        for i in 0..32 {
            waiting.push(ask(&apps[0]).unwrap_or_else(|| panic!("ask {i} was refused")));
        }
        assert!(ask(&apps[0]).is_none(), "one app went past its share");
        // One app at its limit costs another nothing, until the
        // daemon's own limit.
        for app in &apps[1..4] {
            for _ in 0..32 {
                waiting.push(ask(app).expect("another app's share is its own"));
            }
        }
        assert_eq!(waiting.len(), 128);
        assert!(ask(&apps[4]).is_none(), "the daemon went past its limit");
        assert!(
            engine.log().iter().any(|e| e.app == apps[4].public_key().to_string()
                && e.method == "ask_limit"
                && e.note),
            "the refusal is in the log"
        );

        // Answering gives the places back. Every ask has joined its
        // app's card once the retries add up.
        for _ in 0..400 {
            if engine.prompts().iter().map(|p| p.retries).sum::<u64>() == 128 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        for prompt in engine.prompts() {
            engine.deny(&prompt.id).unwrap();
        }
        for ask in waiting {
            ask.join().unwrap();
        }
        let after = ask(&apps[0]).expect("answered asks free their places");
        for _ in 0..400 {
            if let Some(prompt) = engine.prompts().first() {
                engine.deny(&prompt.id).unwrap();
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        after.join().unwrap();
    }

    const SETUP: &str = r#"{"cmd":"setup","mode":{"how":"generate"}}"#;
    const DESTROY: &str = r#"{"cmd":"destroy","confirm":true}"#;

    async fn say(daemon: &mut Daemon<std::sync::Arc<MemoryStore>>, line: &str) {
        let answer = encode(&daemon.handle(decode(line).unwrap()).await);
        assert!(answer.contains("\"ok\":true"), "{line}: {answer}");
    }

    fn import_of(key: &SecretKey) -> String {
        format!(r#"{{"cmd":"setup","mode":{{"how":"import","secret":"{}"}}}}"#, key.to_secret_hex())
    }

    /// A daemon over a real state dir, and a trusted app paired to it.
    fn daemon_over(
        store: &std::sync::Arc<MemoryStore>,
        dir: &std::path::Path,
    ) -> Daemon<std::sync::Arc<MemoryStore>> {
        Daemon::new(Vault::new(store.clone()), Vec::new(), Some(dir.to_path_buf())).0
    }

    fn pair_trusted(daemon: &Daemon<std::sync::Arc<MemoryStore>>) -> PublicKey {
        let app = Keys::generate().public_key();
        daemon.engine.pair_with_metadata(&app, None, None, None, None);
        daemon.engine.set_level(&app.to_string(), super::super::policy::Level::Trust).unwrap();
        app
    }

    #[tokio::test]
    async fn destroy_takes_the_pairings_even_when_the_same_key_returns() {
        let (dir, store) = (tempfile::tempdir().unwrap(), Default::default());
        let key = SecretKey::generate();
        let mut daemon = daemon_over(&store, dir.path());
        say(&mut daemon, &import_of(&key)).await;
        let app = pair_trusted(&daemon);
        say(&mut daemon, DESTROY).await;
        assert!(daemon.engine.apps().is_empty(), "destroy kept a pairing");

        say(&mut daemon, &import_of(&key)).await;
        assert!(!daemon.bunker.as_ref().unwrap().is_paired(&app));
        // And on disk: a restart must not bring it back.
        drop(daemon);
        let mut daemon = daemon_over(&store, dir.path());
        daemon.startup_unlock().await.unwrap();
        assert!(daemon.engine.apps().is_empty());
    }

    #[tokio::test]
    async fn a_new_identity_after_a_lost_keyring_inherits_no_pairing() {
        for restart in [true, false] {
            let (dir, store) = (tempfile::tempdir().unwrap(), Default::default());
            let mut daemon = daemon_over(&store, dir.path());
            say(&mut daemon, SETUP).await;
            let app = pair_trusted(&daemon);
            let revoked = pair_trusted(&daemon);
            daemon.engine.revoke(&revoked.to_string());

            // The keyring is reset under the daemon: no destroy ran.
            store.remove().await.unwrap();
            if restart {
                daemon = daemon_over(&store, dir.path());
            } else {
                daemon.vault = Vault::new(store.clone());
            }
            say(&mut daemon, SETUP).await;

            let bunker = daemon.bunker.as_ref().unwrap();
            assert!(!bunker.is_paired(&app) && !bunker.is_paired(&revoked));
            let apps = daemon.engine.apps();
            assert_eq!(apps.len(), 1, "only the revoked app stays");
            assert_eq!(apps[0].pubkey, revoked.to_string());
            assert!(apps[0].revoked_at.is_some(), "and it stays revoked");
            // Un-revoking must not hand back what it held before.
            assert_eq!(apps[0].level, super::super::policy::Level::Ask);
            assert!(daemon.engine.log().iter().any(|e| e.app == app.to_string()
                && e.method == "identity"
                && e.verdict == "removed"));

            // The next start finds the same identity and changes nothing.
            let kept = pair_trusted(&daemon);
            drop(daemon);
            let mut daemon = daemon_over(&store, dir.path());
            daemon.startup_unlock().await.unwrap();
            assert!(daemon.bunker.as_ref().unwrap().is_paired(&kept));
        }
    }

    #[tokio::test]
    async fn the_same_key_after_a_lost_keyring_keeps_its_pairings() {
        let (dir, store) = (tempfile::tempdir().unwrap(), Default::default());
        let key = SecretKey::generate();
        let mut daemon = daemon_over(&store, dir.path());
        say(&mut daemon, &import_of(&key)).await;
        let app = pair_trusted(&daemon);
        store.remove().await.unwrap();
        let mut daemon = daemon_over(&store, dir.path());
        say(&mut daemon, &import_of(&key)).await;
        assert!(daemon.bunker.as_ref().unwrap().is_paired(&app));
    }

    #[tokio::test]
    async fn an_upgrade_ties_the_pairings_to_the_key_it_finds() {
        let (dir, store) = (tempfile::tempdir().unwrap(), Default::default());
        let mut daemon = daemon_over(&store, dir.path());
        say(&mut daemon, SETUP).await;
        let app = pair_trusted(&daemon);
        drop(daemon);
        // What an older version leaves: pairings, and no identity file.
        // It must also be able to read what this one writes.
        std::fs::remove_file(dir.path().join("identity")).expect("the identity is recorded");
        let text = std::fs::read_to_string(dir.path().join("apps.json")).unwrap();
        serde_json::from_str::<Vec<super::super::policy::Paired>>(&text).expect("a plain list");

        let mut daemon = daemon_over(&store, dir.path());
        daemon.startup_unlock().await.unwrap();
        assert!(daemon.bunker.as_ref().unwrap().is_paired(&app), "the upgrade kept the app");
        assert!(dir.path().join("identity").exists(), "and recorded the identity");
        drop(daemon);

        // A file that names no key cannot vouch for anyone.
        std::fs::write(dir.path().join("identity"), "garbage").unwrap();
        let mut daemon = daemon_over(&store, dir.path());
        daemon.startup_unlock().await.unwrap();
        assert!(!daemon.bunker.as_ref().unwrap().is_paired(&app));
    }

    #[tokio::test]
    async fn a_destroyed_identity_takes_its_approvals_and_prompts_with_it() {
        use super::super::bunker::{Decision, Gate};
        use nostr::nips::nip46::NostrConnectMethod;
        let (dir, store) = (tempfile::tempdir().unwrap(), Default::default());
        let key = SecretKey::generate();
        let mut daemon = daemon_over(&store, dir.path());
        say(&mut daemon, &import_of(&key)).await;
        let app = Keys::generate().public_key();
        let pair = |daemon: &Daemon<_>| {
            daemon.engine.pair_with_metadata(&app, None, None, None, None);
        };
        let ask = |daemon: &Daemon<_>, method: NostrConnectMethod| {
            let engine = daemon.engine.clone();
            tokio::spawn(async move { engine.decide(&app, &method, &[]).await })
        };
        let prompted = |daemon: &Daemon<_>| {
            let engine = daemon.engine.clone();
            async move {
                for _ in 0..200 {
                    if let Some(prompt) = engine.prompts().first() {
                        return prompt.id.clone();
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                panic!("no prompt was queued");
            }
        };

        pair(&daemon);
        let first = ask(&daemon, NostrConnectMethod::GetPublicKey);
        let id = prompted(&daemon).await;
        daemon.engine.approve(&id, Some(Duration::from_secs(3600))).unwrap();
        assert!(matches!(first.await.unwrap(), Decision::Allow));
        let waiting = ask(&daemon, NostrConnectMethod::Ping);
        prompted(&daemon).await;

        say(&mut daemon, DESTROY).await;
        assert!(daemon.engine.prompts().is_empty(), "a prompt outlived its identity");
        assert!(matches!(waiting.await.unwrap(), Decision::Deny(_)));

        // The same key and the same app, and still it has to ask.
        say(&mut daemon, &import_of(&key)).await;
        pair(&daemon);
        let again = ask(&daemon, NostrConnectMethod::GetPublicKey);
        prompted(&daemon).await;
        again.abort();
    }

    /// Break the pairing list the way a half-written disk would, and
    /// hand back the good text and the bad.
    fn damage_apps(dir: &std::path::Path) -> (String, String) {
        let good = std::fs::read_to_string(dir.join("apps.json")).unwrap();
        let bad = good[..good.len() / 2].to_string();
        std::fs::write(dir.join("apps.json"), &bad).unwrap();
        (good, bad)
    }

    #[tokio::test]
    async fn an_unrevoked_app_needs_a_fresh_uri_even_after_a_restart() {
        use nostr::nips::nip46::NostrConnectMethod;
        let (dir, store) = (tempfile::tempdir().unwrap(), Default::default());
        let mut daemon = daemon_over(&store, dir.path());
        say(&mut daemon, SETUP).await;
        let app = Keys::generate();
        let hex = app.public_key().to_string();
        daemon.engine.pair_with_metadata(&app.public_key(), None, None, None, None);
        daemon.engine.set_level(&hex, super::super::policy::Level::Trust).unwrap();
        say(&mut daemon, &format!(r#"{{"cmd":"revoke","app":"{hex}"}}"#)).await;
        say(&mut daemon, &format!(r#"{{"cmd":"unrevoke","app":"{hex}"}}"#)).await;
        let paired = |d: &Daemon<_>| d.bunker.as_ref().unwrap().is_paired(&app.public_key());
        assert!(!paired(&daemon));

        // Each of these arms the bunker from the saved list again.
        daemon.handle(Request::Lock).await;
        daemon.handle(Request::Unlock).await;
        assert!(!paired(&daemon), "unlocking paired it");
        drop(daemon);
        let mut daemon = daemon_over(&store, dir.path());
        daemon.startup_unlock().await.unwrap();
        assert!(!paired(&daemon), "restarting paired it");

        // With a live secret it pairs, and stays paired.
        let bunker = daemon.bunker.as_ref().unwrap().public_key();
        let secret = daemon.vault.outstanding()[0].secret.clone();
        let connect = request_from(
            &app,
            &bunker,
            NostrConnectMethod::Connect,
            vec![bunker.to_string(), secret],
        );
        let plan = daemon.plan_bunker_event(&connect);
        assert!(matches!(plan, Some(crate::nostr::bunker::Plan::Paired { .. })), "{plan:?}");
        drop(daemon);
        let mut daemon = daemon_over(&store, dir.path());
        daemon.startup_unlock().await.unwrap();
        assert!(paired(&daemon), "a fresh URI is the way back in, for good");
    }

    #[tokio::test]
    async fn a_damaged_pairing_list_is_kept_and_pairs_nothing() {
        use nostr::nips::nip46::NostrConnectMethod;
        let (dir, store) = (tempfile::tempdir().unwrap(), Default::default());
        let mut daemon = daemon_over(&store, dir.path());
        say(&mut daemon, SETUP).await;
        let kept = pair_trusted(&daemon);
        let revoked = Keys::generate();
        daemon.engine.pair_with_metadata(&revoked.public_key(), None, None, None, None);
        daemon.engine.revoke(&revoked.public_key().to_string());
        let status = encode(&daemon.handle(Request::Status).await);
        assert!(!status.contains("pairings_unreadable"), "a good list is not mentioned: {status}");
        drop(daemon);
        let (good, bad) = damage_apps(dir.path());

        let mut daemon = daemon_over(&store, dir.path());
        daemon.startup_unlock().await.unwrap();
        let status = encode(&daemon.handle(Request::Status).await);
        assert!(status.contains("pairings_unreadable"), "{status}");

        // The app whose revocation is in that file, with a live secret.
        let bunker = daemon.bunker.as_ref().unwrap().public_key();
        let secret = daemon.vault.outstanding()[0].secret.clone();
        let connect = request_from(
            &revoked,
            &bunker,
            NostrConnectMethod::Connect,
            vec![bunker.to_string(), secret.clone()],
        );
        match daemon.plan_bunker_event(&connect) {
            Some(crate::nostr::bunker::Plan::Answer(answer)) => {
                let (result, error) = read_answer(&revoked, &answer);
                assert_eq!(result, None);
                assert!(error.unwrap().contains("cannot pair"), "the refusal says why");
            }
            other => panic!("a connect is refused: {other:?}"),
        }
        for line in [
            r#"{"cmd":"mint"}"#.to_string(),
            format!(
                r#"{{"cmd":"connect","uri":"nostrconnect://{}?relay=wss://relay.example&secret=s"}}"#,
                Keys::generate().public_key()
            ),
        ] {
            let answer = encode(&daemon.handle(decode(&line).unwrap()).await);
            assert!(answer.contains("pairing list"), "{line}: {answer}");
        }
        // Everything that writes the list, and the flusher's period.
        daemon.engine.pair_with_metadata(&revoked.public_key(), None, None, None, None);
        daemon.handle(Request::Lock).await;
        daemon.handle(Request::Unlock).await;
        tokio::time::sleep(Duration::from_secs(6)).await;
        assert!(daemon.engine.apps().is_empty());
        assert_eq!(std::fs::read_to_string(dir.path().join("apps.json")).unwrap(), bad);
        drop(daemon);

        // Repaired, it is all back, and the secret was not spent.
        std::fs::write(dir.path().join("apps.json"), good).unwrap();
        let mut daemon = daemon_over(&store, dir.path());
        daemon.startup_unlock().await.unwrap();
        assert!(daemon.bunker.as_ref().unwrap().is_paired(&kept));
        assert!(!daemon.bunker.as_ref().unwrap().is_paired(&revoked.public_key()));
        assert_eq!(daemon.vault.outstanding()[0].secret, secret);
    }

    #[tokio::test]
    async fn a_list_repaired_after_its_identity_went_brings_no_pairing_back() {
        // Destroyed, then the same key again; and a lost keyring, then
        // a new key. Each happens while the list cannot be read.
        for destroyed in [true, false] {
            let (dir, store) = (tempfile::tempdir().unwrap(), Default::default());
            let key = SecretKey::generate();
            let mut daemon = daemon_over(&store, dir.path());
            say(&mut daemon, &import_of(&key)).await;
            pair_trusted(&daemon);
            let revoked = pair_trusted(&daemon);
            daemon.engine.revoke(&revoked.to_string());
            drop(daemon);
            let (good, bad) = damage_apps(dir.path());

            let mut daemon = daemon_over(&store, dir.path());
            if destroyed {
                daemon.startup_unlock().await.unwrap();
                say(&mut daemon, DESTROY).await;
                say(&mut daemon, &import_of(&key)).await;
            } else {
                store.remove().await.unwrap();
                say(&mut daemon, SETUP).await;
            }
            assert_eq!(std::fs::read_to_string(dir.path().join("apps.json")).unwrap(), bad);
            drop(daemon);

            std::fs::write(dir.path().join("apps.json"), good).unwrap();
            let mut daemon = daemon_over(&store, dir.path());
            daemon.startup_unlock().await.unwrap();
            let apps = daemon.engine.apps();
            assert_eq!(apps.len(), 1, "destroyed: {destroyed}: only the revoked app is back");
            assert_eq!(apps[0].pubkey, revoked.to_string());
            assert!(apps[0].revoked_at.is_some());
        }
    }

    /// A relay that accepts connections and never says a word, so the
    /// road's WebSocket handshake has nothing to finish on. It hangs
    /// up after `quiet`, so a daemon that waits for the road fails the
    /// test instead of hanging it. Returns its URL and the count of
    /// connections it has taken.
    fn mute_relay(quiet: Duration) -> (String, Arc<std::sync::atomic::AtomicUsize>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let taken = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = taken.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { return };
                count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                std::thread::spawn(move || {
                    std::thread::sleep(quiet);
                    drop(stream);
                });
            }
        });
        (url, taken)
    }

    #[tokio::test]
    async fn a_silent_relay_cannot_hold_up_any_verb_that_stops_the_bunker() {
        for verbs in [
            vec![r#"{"cmd":"lock"}"#],
            vec![r#"{"cmd":"unlock"}"#],
            vec![r#"{"cmd":"destroy","confirm":true}"#],
            vec!["rotate"],
        ] {
            let (url, taken) = mute_relay(Duration::from_secs(4));
            let mut daemon = Daemon::new(Vault::new(MemoryStore::default()), vec![url], None).0;
            daemon.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;
            for _ in 0..100 {
                if taken.load(std::sync::atomic::Ordering::SeqCst) > 0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            assert!(taken.load(std::sync::atomic::Ordering::SeqCst) > 0, "the road connected");

            // Unlock and rotate wrap nothing here that takes a second,
            // but unlock does derive a key: measure it against a
            // daemon with no relay rather than against a guess.
            let mut bare = Daemon::new(Vault::new(MemoryStore::default()), vec![], None).0;
            bare.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;
            for verb in &verbs {
                let mut took = Vec::new();
                for d in [&mut bare, &mut daemon] {
                    let start = std::time::Instant::now();
                    match *verb {
                        "rotate" => {
                            d.rotate().await.unwrap();
                        }
                        line => {
                            let answer = encode(&d.handle(decode(line).unwrap()).await);
                            assert!(answer.contains("\"ok\":true"), "{verb}: {answer}");
                        }
                    }
                    took.push(start.elapsed());
                }
                assert!(
                    took[1] < took[0] + Duration::from_secs(2),
                    "{verb} took {:?} with a silent relay, {:?} with none",
                    took[1],
                    took[0]
                );
            }
        }
    }

    #[tokio::test]
    async fn a_road_from_before_a_re_arm_cannot_report_on_the_new_one() {
        let url = "wss://relay.example".to_string();
        let mut daemon = daemon().await;
        daemon.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;
        daemon.relays = vec![url.clone()];
        // What a road from the first arming still holds.
        let old_road = daemon.status_tx.clone();
        daemon.handle(decode(r#"{"cmd":"lock"}"#).unwrap()).await;
        let _ = old_road.try_send(RelayStatus { url: url.clone(), state: RelayState::Connected });
        daemon.handle(decode(r#"{"cmd":"status"}"#).unwrap()).await;
        assert!(
            !daemon.relay_states.contains_key(&url),
            "a stopped road's report reached the status"
        );
    }

    /// A ping an app signed, dated as the test asks.
    fn ping_dated(app: &Keys, bunker: &PublicKey, created_at: u64) -> Event {
        use nostr::nips::nip44::Nip44;
        use nostr::nips::nip46::{NostrConnectMessage, NostrConnectMethod};
        let message = NostrConnectMessage::Request {
            id: "ping".into(),
            method: NostrConnectMethod::Ping,
            params: vec![],
        };
        let content = app.nip44_encrypt(bunker, &message.as_json()).unwrap();
        EventBuilder::new(Kind::NostrConnect, content)
            .custom_created_at(nostr::types::Timestamp::from(created_at))
            .tag(Tag::public_key(*bunker))
            .finalize(app)
            .unwrap()
    }

    #[tokio::test]
    async fn a_request_stays_answered_across_every_re_arm() {
        use crate::nostr::bunker::Plan;
        let mut daemon = daemon().await;
        daemon.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;
        let bunker_pubkey = daemon.bunker.as_ref().expect("armed").public_key();
        let request =
            ping_dated(&Keys::generate(), &bunker_pubkey, super::super::policy::unix_now());
        assert!(matches!(daemon.plan_bunker_event(&request), Some(Plan::Answer(_))));

        // Lock and unlock, twice: the history has to survive being
        // handed on more than once, and an unlock of an open vault.
        for verb in ["lock", "unlock", "unlock", "lock", "unlock"] {
            daemon.handle(decode(&format!(r#"{{"cmd":"{verb}"}}"#)).unwrap()).await;
            assert!(
                !matches!(daemon.plan_bunker_event(&request), Some(Plan::Answer(_))),
                "answered again after {verb}"
            );
        }
        daemon.rotate().await.unwrap();
        assert!(matches!(daemon.plan_bunker_event(&request), Some(Plan::Ignore)));
    }

    #[tokio::test]
    async fn a_request_from_before_the_daemon_started_is_dropped() {
        use crate::nostr::bunker::Plan;
        let store = std::sync::Arc::new(MemoryStore::default());
        let mut daemon = Daemon::new(Vault::new(store.clone()), Vec::new(), None).0;
        daemon.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;
        drop(daemon);

        let mut daemon = Daemon::new(Vault::new(store), Vec::new(), None).0;
        daemon.startup_unlock().await.unwrap();
        let bunker_pubkey = daemon.bunker.as_ref().expect("armed").public_key();
        let now = super::super::policy::unix_now();
        // Fresh by the window, but the last process may have answered it.
        let before = ping_dated(&Keys::generate(), &bunker_pubkey, now - 30);
        assert!(matches!(daemon.plan_bunker_event(&before), Some(Plan::Ignore)));
        let after = ping_dated(&Keys::generate(), &bunker_pubkey, now + 1);
        assert!(matches!(daemon.plan_bunker_event(&after), Some(Plan::Answer(_))));
    }

    #[tokio::test]
    async fn a_revoked_app_is_refused_midrun_not_repaired_by_its_own_traffic() {
        use nostr::nips::nip44::Nip44;
        use nostr::nips::nip46::{NostrConnectMessage, NostrConnectMethod};

        let mut daemon = daemon().await;
        daemon.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;

        let app_keys = Keys::generate();
        let app = app_keys.public_key();
        daemon.engine.pair_with_metadata(&app, None, None, None, None);

        // The app connects, so the bunker holds a live session too —
        // the engine's record is not the only place "paired" lives.
        let bunker_pubkey = daemon.bunker.as_ref().expect("armed").public_key();
        let secret = daemon
            .vault
            .secrets()
            .last()
            .expect("the armed vault's outstanding secret")
            .to_string();
        let connect = NostrConnectMessage::Request {
            id: "connect".into(),
            method: NostrConnectMethod::Connect,
            params: vec![bunker_pubkey.to_string(), secret],
        };
        let content = app_keys.nip44_encrypt(&bunker_pubkey, &connect.as_json()).unwrap();
        let connect_event = EventBuilder::new(Kind::NostrConnect, content)
            .tag(Tag::public_key(bunker_pubkey))
            .finalize(&app_keys)
            .unwrap();
        assert!(matches!(
            daemon.plan_bunker_event(&connect_event),
            Some(crate::nostr::bunker::Plan::Paired { .. })
        ));

        // The revoke verb takes the session with it, live: the next
        // request is a refusal, not a gate — and nothing the app does
        // afterwards re-pairs it.
        let revoke = format!(r#"{{"cmd":"revoke","app":"{}"}}"#, app);
        assert!(matches!(daemon.handle(decode(&revoke).unwrap()).await, Response::Ok(_)));
        let message = NostrConnectMessage::Request {
            id: "after-revoke".into(),
            method: NostrConnectMethod::GetPublicKey,
            params: vec![],
        };
        let content = app_keys.nip44_encrypt(&bunker_pubkey, &message.as_json()).unwrap();
        let request = EventBuilder::new(Kind::NostrConnect, content)
            .tag(Tag::public_key(bunker_pubkey))
            .finalize(&app_keys)
            .unwrap();
        match daemon.plan_bunker_event(&request) {
            Some(crate::nostr::bunker::Plan::Answer(response)) => {
                let plaintext = app_keys.nip44_decrypt(&bunker_pubkey, &response.content).unwrap();
                assert!(plaintext.contains("not paired"), "{plaintext}");
            }
            other => panic!("a revoked app is refused live, not gated: {other:?}"),
        }
        // And the engine's record did not come back from the ask —
        // it stayed the tombstone the person made.
        let apps = daemon.engine.apps();
        assert_eq!(apps.len(), 1);
        assert!(apps[0].revoked_at.is_some(), "the ask un-tombstoned a revoked app");
    }

    #[tokio::test]
    async fn a_deleted_app_is_gone_not_tombstoned_and_a_fresh_uri_pairs_it_again() {
        use nostr::nips::nip44::Nip44;
        use nostr::nips::nip46::{NostrConnectMessage, NostrConnectMethod};

        let mut daemon = daemon().await;
        daemon.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;

        let app_keys = Keys::generate();
        let app = app_keys.public_key();
        daemon.engine.pair_with_metadata(&app, None, None, None, None);

        // The app connects, so the delete has a live session to take.
        let bunker_pubkey = daemon.bunker.as_ref().expect("armed").public_key();
        let secret = daemon
            .vault
            .secrets()
            .last()
            .expect("the armed vault's outstanding secret")
            .to_string();
        let connect = NostrConnectMessage::Request {
            id: "connect".into(),
            method: NostrConnectMethod::Connect,
            params: vec![bunker_pubkey.to_string(), secret],
        };
        let content = app_keys.nip44_encrypt(&bunker_pubkey, &connect.as_json()).unwrap();
        let connect_event = EventBuilder::new(Kind::NostrConnect, content)
            .tag(Tag::public_key(bunker_pubkey))
            .finalize(&app_keys)
            .unwrap();
        assert!(matches!(
            daemon.plan_bunker_event(&connect_event),
            Some(crate::nostr::bunker::Plan::Paired { .. })
        ));

        // The delete takes the session with it, live: the next
        // request is a refusal, not a gate.
        let delete = format!(r#"{{"cmd":"delete","app":"{}"}}"#, app);
        assert!(matches!(daemon.handle(decode(&delete).unwrap()).await, Response::Ok(_)));
        let message = NostrConnectMessage::Request {
            id: "after-delete".into(),
            method: NostrConnectMethod::GetPublicKey,
            params: vec![],
        };
        let content = app_keys.nip44_encrypt(&bunker_pubkey, &message.as_json()).unwrap();
        let request = EventBuilder::new(Kind::NostrConnect, content)
            .tag(Tag::public_key(bunker_pubkey))
            .finalize(&app_keys)
            .unwrap();
        match daemon.plan_bunker_event(&request) {
            Some(crate::nostr::bunker::Plan::Answer(response)) => {
                let plaintext = app_keys.nip44_decrypt(&bunker_pubkey, &response.content).unwrap();
                assert!(plaintext.contains("not paired"), "{plaintext}");
            }
            other => panic!("a deleted app is refused live, not gated: {other:?}"),
        }

        // Deletion, not a tombstone: the record is gone outright.
        let apps = daemon.engine.apps();
        assert!(apps.is_empty(), "a deleted app leaves no record: {apps:?}");

        // And the way back needs no un-revoke: a freshly minted URI
        // pairs the same app again. Deletion forgot; it did not ban.
        daemon.handle(decode(r#"{"cmd":"mint"}"#).unwrap()).await;
        let fresh =
            daemon.vault.secrets().last().expect("the mint's outstanding secret").to_string();
        let reconnect = NostrConnectMessage::Request {
            id: "reconnect".into(),
            method: NostrConnectMethod::Connect,
            params: vec![bunker_pubkey.to_string(), fresh],
        };
        let content = app_keys.nip44_encrypt(&bunker_pubkey, &reconnect.as_json()).unwrap();
        let reconnect_event = EventBuilder::new(Kind::NostrConnect, content)
            .tag(Tag::public_key(bunker_pubkey))
            .finalize(&app_keys)
            .unwrap();
        assert!(matches!(
            daemon.plan_bunker_event(&reconnect_event),
            Some(crate::nostr::bunker::Plan::Paired { .. })
        ));
    }

    /// The pairing's steps are not atomic by nature — subscribe, pair,
    /// publish — so the Connect verb owes the machine a rollback when
    /// the last step fails: a handshake that reached no client pairs
    /// nobody, or the panel shows an app the engine honors and no
    /// client can complete. The pool is the part that can fail, so the
    /// test removes it and asks for the pairing anyway.
    #[tokio::test]
    async fn a_failed_publish_leaves_no_half_pairing() {
        let mut daemon = daemon().await;
        daemon.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;
        daemon.pool = None;
        let client = Keys::generate().public_key();
        let uri = format!("nostrconnect://{client}?relay=wss%3A%2F%2Frelay.example&secret=x");
        let response =
            daemon.handle(decode(&format!(r#"{{"cmd":"connect","uri":"{uri}"}}"#)).unwrap()).await;
        assert!(matches!(response, Response::Err(_)), "the publish failure must answer Err");
        assert!(
            daemon.engine.apps().is_empty(),
            "a handshake that reached no client pairs nobody: {:?}",
            daemon.engine.apps()
        );
        // The bunker's own session book is the third place the pairing
        // lived: a session the rollback forgets would route a request
        // over a declared relay to Ask and re-pair the app.
        let bunker = daemon.bunker.as_ref().expect("the armed bunker");
        assert!(!bunker.is_paired(&client), "the rollback evicts the session");
    }

    #[tokio::test]
    async fn connect_refuses_a_revoked_app_without_polluting_sessions() {
        let mut daemon = daemon().await;
        daemon.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;
        let client = Keys::generate().public_key();
        daemon.engine.pair_with_metadata(&client, None, None, None, None);
        daemon.handle(decode(&format!(r#"{{"cmd":"revoke","app":"{client}"}}"#)).unwrap()).await;

        let uri = format!("nostrconnect://{client}?relay=wss%3A%2F%2Frelay.example&secret=x");
        let response =
            daemon.handle(decode(&format!(r#"{{"cmd":"connect","uri":"{uri}"}}"#)).unwrap()).await;
        assert!(
            matches!(response, Response::Err(_)),
            "nostrconnect:// must refuse a revoked app: {response:?}"
        );
        let bunker = daemon.bunker.as_ref().expect("the armed bunker");
        assert!(
            !bunker.is_paired(&client),
            "refused nostrconnect:// must not insert the revoked pubkey into bunker.sessions"
        );
    }

    #[tokio::test]
    async fn a_failed_re_connect_preserves_an_already_paired_app() {
        let mut daemon = daemon().await;
        daemon.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;
        let client = Keys::generate().public_key();
        daemon.engine.pair_with_metadata(&client, Some("existing".into()), None, None, None);
        daemon.bunker.as_mut().expect("the armed bunker").seed([client]);
        daemon.pool = None;

        let uri = format!("nostrconnect://{client}?relay=wss%3A%2F%2Frelay.example&secret=x");
        let response =
            daemon.handle(decode(&format!(r#"{{"cmd":"connect","uri":"{uri}"}}"#)).unwrap()).await;
        assert!(matches!(response, Response::Err(_)), "publish failure still returns Err");
        assert!(
            daemon
                .engine
                .apps()
                .iter()
                .any(|a| a.pubkey == client.to_string() && a.revoked_at.is_none()),
            "a failed re-connect must not delete an already-paired app"
        );
        let bunker = daemon.bunker.as_ref().expect("the armed bunker");
        assert!(bunker.is_paired(&client), "the pre-existing session stays intact");
    }

    #[tokio::test]
    async fn a_failed_connect_leaves_an_unrevoked_app_waiting() {
        let mut daemon = daemon().await;
        daemon.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;
        let client = Keys::generate().public_key();
        daemon.engine.pair_with_metadata(&client, Some("existing".into()), None, None, None);
        daemon.engine.revoke(&client.to_string());
        daemon.engine.unrevoke(&client.to_string());
        daemon.pool = None;

        let uri = format!("nostrconnect://{client}?relay=wss%3A%2F%2Frelay.example&secret=x");
        let response =
            daemon.handle(decode(&format!(r#"{{"cmd":"connect","uri":"{uri}"}}"#)).unwrap()).await;
        assert!(matches!(response, Response::Err(_)));
        let apps = daemon.engine.apps();
        assert!(apps.len() == 1 && apps[0].needs_uri, "{apps:?}");
        daemon.handle(Request::Lock).await;
        daemon.handle(Request::Unlock).await;
        assert!(!daemon.bunker.as_ref().unwrap().is_paired(&client));
    }

    #[tokio::test]
    async fn a_revoked_app_stays_refused_after_a_restart() {
        use nostr::nips::nip44::Nip44;
        use nostr::nips::nip46::{NostrConnectMessage, NostrConnectMethod};

        let dir = tempfile::tempdir().unwrap();
        let store = std::sync::Arc::new(MemoryStore::default());
        let mut daemon =
            Daemon::new(Vault::new(store.clone()), Vec::new(), Some(dir.path().to_path_buf())).0;
        daemon.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;

        let app_keys = Keys::generate();
        let app = app_keys.public_key();
        daemon.engine.pair_with_metadata(&app, None, None, None, None);
        assert!(daemon.engine.revoke(&app.to_string()));
        drop(daemon);

        let mut daemon =
            Daemon::new(Vault::new(store), Vec::new(), Some(dir.path().to_path_buf())).0;
        daemon.startup_unlock().await.unwrap();

        let bunker_pubkey = daemon.bunker.as_ref().expect("armed").public_key();
        let message = NostrConnectMessage::Request {
            id: "after-revoke".into(),
            method: NostrConnectMethod::GetPublicKey,
            params: vec![],
        };
        let content = app_keys.nip44_encrypt(&bunker_pubkey, &message.as_json()).unwrap();
        let request = EventBuilder::new(Kind::NostrConnect, content)
            .tag(Tag::public_key(bunker_pubkey))
            .finalize(&app_keys)
            .unwrap();
        match daemon.plan_bunker_event(&request) {
            Some(crate::nostr::bunker::Plan::Answer(response)) => {
                let plaintext = app_keys.nip44_decrypt(&bunker_pubkey, &response.content).unwrap();
                assert!(plaintext.contains("not paired"), "{plaintext}");
            }
            other => panic!("a revoked app is refused, not gated: {other:?}"),
        }

        // GetPublicKey is refused by the engine's pairing record; the
        // tombstone on the bunker earns its keep one verb over, at
        // Connect — the pairing handshake itself, which the engine
        // never sees. The secret is live (the vault's own), so a
        // bunker that lost its tombstones to a restart would answer
        // Paired and hand a revoked app the keys back. This is the
        // assertion that caught the as_mut()-on-None bug: without the
        // tombstones riding in, Connect paired.
        let secret =
            daemon.vault.secrets().last().expect("the mint's outstanding secret").to_string();
        let connect = NostrConnectMessage::Request {
            id: "connect-after-revoke".into(),
            method: NostrConnectMethod::Connect,
            params: vec![bunker_pubkey.to_string(), secret],
        };
        let content = app_keys.nip44_encrypt(&bunker_pubkey, &connect.as_json()).unwrap();
        let connect_event = EventBuilder::new(Kind::NostrConnect, content)
            .tag(Tag::public_key(bunker_pubkey))
            .finalize(&app_keys)
            .unwrap();
        match daemon.plan_bunker_event(&connect_event) {
            Some(crate::nostr::bunker::Plan::Answer(response)) => {
                let plaintext = app_keys.nip44_decrypt(&bunker_pubkey, &response.content).unwrap();
                assert!(plaintext.contains("revoked"), "{plaintext}");
            }
            other => panic!("a revoked app's connect is refused, not paired: {other:?}"),
        }
    }

    /// A store behind a keyring that can be locked.
    #[derive(Clone, Default)]
    struct Keyring {
        store: std::sync::Arc<MemoryStore>,
        locked: std::sync::Arc<std::sync::atomic::AtomicBool>,
        crashed: std::sync::Arc<std::sync::atomic::AtomicBool>,
    }

    impl Keyring {
        fn set_locked(&self, locked: bool) {
            self.locked.store(locked, std::sync::atomic::Ordering::SeqCst);
        }
        fn is_locked(&self) -> bool {
            self.locked.load(std::sync::atomic::Ordering::SeqCst)
        }
    }

    impl crate::nostr::vault::SecretStore for Keyring {
        async fn load(&self) -> Result<Option<Vec<u8>>> {
            if self.is_locked() {
                return Err(anyhow!(crate::nostr::secrets::LOCKED_COLLECTION_MSG));
            }
            self.store.load().await
        }
        async fn save(&self, payload: &[u8]) -> Result<()> {
            self.store.save(payload).await
        }
        async fn remove(&self) -> Result<()> {
            self.store.remove().await
        }
        async fn keyring_locked(&self) -> Option<bool> {
            let crashed = self.crashed.load(std::sync::atomic::Ordering::SeqCst);
            (!crashed).then(|| self.is_locked())
        }
    }

    /// A signer with an identity, started while its keyring was locked,
    /// the way a fingerprint sign-in starts it.
    async fn started_behind_a_locked_keyring() -> (Daemon<Keyring>, Keyring) {
        let keyring = Keyring::default();
        let mut first = Daemon::new(Vault::new(keyring.clone()), vec![], None).0;
        first.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;
        keyring.set_locked(true);
        let mut daemon = Daemon::new(Vault::new(keyring.clone()), vec![], None).0;
        daemon.startup_unlock_with_retries(1, Duration::ZERO).await.unwrap_err();
        assert!(daemon.waiting);
        (daemon, keyring)
    }

    #[tokio::test]
    async fn a_keyring_opened_late_unlocks_the_signer() {
        let (mut daemon, keyring) = started_behind_a_locked_keyring().await;
        // Too early changes nothing and keeps waiting.
        assert!(daemon.late_unlock().await.is_err());
        assert!(daemon.waiting && !daemon.vault.is_unlocked());
        keyring.set_locked(false);
        assert!(daemon.late_unlock().await.unwrap().is_some());
        assert!(!daemon.waiting && daemon.vault.is_unlocked());
        // And only once: a lock after that stays.
        daemon.handle(Request::Lock).await;
        assert!(daemon.late_unlock().await.unwrap().is_none());
        assert!(!daemon.vault.is_unlocked());
    }

    /// The lock verb, the panel's and the inactivity window's, and a
    /// destroy: opening the keyring afterwards undoes none of them.
    #[tokio::test]
    async fn opening_the_keyring_never_undoes_a_lock() {
        let (mut daemon, keyring) = started_behind_a_locked_keyring().await;
        daemon.handle(Request::Lock).await;
        keyring.set_locked(false);
        assert!(daemon.late_unlock().await.unwrap().is_none());
        assert!(!daemon.vault.is_unlocked());

        let (mut daemon, keyring) = started_behind_a_locked_keyring().await;
        keyring.set_locked(false);
        daemon.handle(Request::Unlock).await;
        assert!(!daemon.waiting);
        daemon.with_inactivity(Some(Duration::ZERO));
        std::thread::sleep(Duration::from_millis(5));
        assert!(daemon.inactivity_expired());
        daemon.lock_switch();
        assert!(daemon.late_unlock().await.unwrap().is_none());
        assert!(!daemon.vault.is_unlocked());

        let (mut daemon, _keyring) = started_behind_a_locked_keyring().await;
        daemon.handle(Request::Destroy { confirm: true }).await;
        assert!(!daemon.waiting);
    }

    #[tokio::test]
    async fn a_keyring_that_cannot_answer_is_waited_for() {
        let keyring = Keyring::default();
        keyring.set_locked(true);
        keyring.crashed.store(true, std::sync::atomic::Ordering::SeqCst);
        let mut daemon = Daemon::new(Vault::new(keyring), vec![], None).0;
        daemon.startup_unlock_with_retries(1, Duration::ZERO).await.unwrap_err();
        assert!(daemon.waiting);
    }

    /// An open keyring is not worth waiting for. An account with no
    /// vault, behind an open one, has nothing to unlock.
    #[tokio::test]
    async fn an_open_keyring_with_no_vault_is_not_waited_for() {
        let mut daemon = Daemon::new(Vault::new(Keyring::default()), vec![], None).0;
        daemon.startup_unlock_with_retries(1, Duration::ZERO).await.unwrap_err();
        assert!(!daemon.waiting);
    }

    #[test]
    fn a_desktop_session_is_asked_for_its_password_once() {
        let dir = tempfile::tempdir().unwrap();
        let asked = dir.path().join("asked");
        assert!(first_ask(&asked, "session one"));
        assert!(!first_ask(&asked, "session one"), "a restarted daemon must not ask again");
        assert!(first_ask(&asked, "session two"));
        // No way to remember it, so no question.
        assert!(!first_ask(&dir.path().join("missing/asked"), "session one"));
    }

    /// Who gets the prompt: an account with a key, and not one that never
    /// had one or destroyed it.
    #[tokio::test]
    async fn only_an_account_with_an_identity_is_asked() {
        let dir = tempfile::tempdir().unwrap();
        let state = Some(dir.path().to_path_buf());
        let mut daemon = Daemon::new(Vault::new(Keyring::default()), vec![], state.clone()).0;
        assert!(!daemon.engine.has_identity());
        daemon.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;
        assert!(daemon.engine.has_identity());
        let restarted = Daemon::new(Vault::new(Keyring::default()), vec![], state.clone()).0;
        assert!(restarted.engine.has_identity(), "it has to survive a restart");
        daemon.handle(Request::Destroy { confirm: true }).await;
        assert!(!daemon.engine.has_identity());
        let restarted = Daemon::new(Vault::new(Keyring::default()), vec![], state).0;
        assert!(!restarted.engine.has_identity());
    }

    #[tokio::test]
    async fn the_switch_locks_an_idle_daemon_and_touch_resets_it() {
        async fn switched_daemon(window_secs: u64) -> Daemon<MemoryStore> {
            let mut daemon = daemon().await;
            daemon.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;
            daemon.with_inactivity(Some(Duration::from_secs(window_secs)));
            daemon
        }

        // Armed: the status names the switch and what remains of it.
        let mut daemon = switched_daemon(3600).await;
        let line = encode(&daemon.handle(decode(r#"{"cmd":"status"}"#).unwrap()).await);
        assert!(line.contains("inactivity"), "the status carries the switch: {line}");
        let vault = &decode_status_vault(&line);
        assert_eq!(vault["inactivity"]["window_secs"].as_u64(), Some(3600));
        assert!(vault["inactivity"]["remaining_secs"].as_u64().unwrap_or(0) > 3590, "{vault}");

        // The keep-alive resets the clock without unlocking.
        std::thread::sleep(Duration::from_millis(1200));
        let before = decode_status_vault(&encode(
            &daemon.handle(decode(r#"{"cmd":"status"}"#).unwrap()).await,
        ))["inactivity"]["remaining_secs"]
            .as_u64()
            .unwrap_or(0);
        assert!(matches!(
            daemon.handle(decode(r#"{"cmd":"touch"}"#).unwrap()).await,
            Response::Ok(OkResponse::Touch { .. })
        ));
        let after = decode_status_vault(&encode(
            &daemon.handle(decode(r#"{"cmd":"status"}"#).unwrap()).await,
        ))["inactivity"]["remaining_secs"]
            .as_u64()
            .unwrap_or(0);
        assert!(after > before, "a touch leaves more time on the clock: {before} → {after}");
        let line = encode(&daemon.handle(decode(r#"{"cmd":"status"}"#).unwrap()).await);
        assert!(line.contains("\"unlocked\":true"), "a touch did not lock: {line}");
    }

    // The guard is held across the handle's await on purpose: the ask
    // runs on the machine the test owns, and the watchdog's own beat
    // merely waits for the lock — there is no other task in this
    // test's runtime to starve.
    #[allow(clippy::await_holding_lock)]
    #[tokio::test]
    async fn the_watchdog_locks_when_the_window_passes() {
        let mut daemon = daemon().await;
        daemon.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;
        daemon.with_inactivity(Some(Duration::from_secs(1)));
        let daemon = std::sync::Arc::new(std::sync::Mutex::new(daemon));

        // The watchdog on a fast beat; the window is a second. Nobody
        // touches, so the switch closes on its own.
        Daemon::spawn_inactivity_watchdog(&daemon, Duration::from_millis(100));
        std::thread::sleep(Duration::from_millis(1400));

        let mut daemon = daemon.lock().expect("the daemon lock");
        let line = encode(&daemon.handle(decode(r#"{"cmd":"status"}"#).unwrap()).await);
        assert!(line.contains("\"unlocked\":false"), "the watchdog locked: {line}");
    }

    #[tokio::test]
    async fn a_switch_that_is_off_spawns_no_watchdog() {
        let daemon = std::sync::Arc::new(std::sync::Mutex::new(daemon().await));
        assert!(Daemon::spawn_inactivity_watchdog(&daemon, Duration::from_millis(100)).is_none());
    }

    #[tokio::test]
    async fn each_mint_is_its_own_door_and_the_connect_burns_it() {
        use nostr::nips::nip44::Nip44;
        use nostr::nips::nip46::{NostrConnectMessage, NostrConnectMethod};

        let mut daemon = daemon().await;
        daemon.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;

        // Two mints, two doors: the URIs differ, and each carries its
        // own secret.
        let first: serde_json::Value = serde_json::from_str(
            encode(&daemon.handle(decode(r#"{"cmd":"mint"}"#).unwrap()).await).trim(),
        )
        .unwrap();
        let second: serde_json::Value = serde_json::from_str(
            encode(&daemon.handle(decode(r#"{"cmd":"mint"}"#).unwrap()).await).trim(),
        )
        .unwrap();
        let first_uri = first["uri"].as_str().expect("a mint answers a uri").to_string();
        let second_uri = second["uri"].as_str().expect("a mint answers a uri").to_string();
        assert_ne!(first_uri, second_uri, "a mint is a new door, not the same one");
        assert!(first_uri.contains("secret="), "{first_uri}");

        // The connect that reads one door burns it: the second
        // connect with the same secret is refused, and the burned URI
        // stops being advertised.
        let app_keys = Keys::generate();
        let bunker_pubkey = daemon.bunker.as_ref().expect("armed").public_key();
        let secret = first_uri.split("secret=").nth(1).unwrap_or("").to_string();
        let connect = NostrConnectMessage::Request {
            id: "burn".into(),
            method: NostrConnectMethod::Connect,
            params: vec![bunker_pubkey.to_string(), secret.clone()],
        };
        let content = app_keys.nip44_encrypt(&bunker_pubkey, &connect.as_json()).unwrap();
        let connect_event = EventBuilder::new(Kind::NostrConnect, content)
            .tag(Tag::public_key(bunker_pubkey))
            .finalize(&app_keys)
            .unwrap();
        assert!(matches!(
            daemon.plan_bunker_event(&connect_event),
            Some(crate::nostr::bunker::Plan::Paired { .. })
        ));
        daemon.burn(&secret).await.unwrap();

        let stranger = Keys::generate();
        let content = stranger.nip44_encrypt(&bunker_pubkey, &connect.as_json()).unwrap();
        let replay = EventBuilder::new(Kind::NostrConnect, content)
            .tag(Tag::public_key(bunker_pubkey))
            .finalize(&stranger)
            .unwrap();
        match daemon.plan_bunker_event(&replay) {
            Some(crate::nostr::bunker::Plan::Answer(response)) => {
                let plaintext = stranger.nip44_decrypt(&bunker_pubkey, &response.content).unwrap();
                assert!(plaintext.contains("secret"), "{plaintext}");
            }
            other => panic!("a burned secret is refused: {other:?}"),
        }
    }

    #[tokio::test]
    async fn the_status_walks_the_whole_life_cycle() {
        let mut daemon = daemon().await;

        let no_vault = daemon.handle(decode(r#"{"cmd":"status"}"#).unwrap()).await;
        assert!(!encode(&no_vault).contains("\"exists\":true"));

        let generated =
            daemon.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;
        let line = encode(&generated);
        assert!(line.contains("\"pubkey\":\"npub1"), "setup answers with an npub: {line}");

        let locked = daemon.handle(decode(r#"{"cmd":"lock"}"#).unwrap()).await;
        assert!(encode(&locked).contains("\"ok\":true"));
        let status = daemon.handle(decode(r#"{"cmd":"status"}"#).unwrap()).await;
        let line = encode(&status);
        assert!(line.contains("\"exists\":true"));
        assert!(line.contains("\"unlocked\":false"));
        // A locked vault still names its identity — the blob carries the
        // public half in the clear for exactly this.
        assert!(line.contains("\"pubkey\":\"npub1"), "locked status names the npub: {line}");
        assert!(line.contains("\"relays\":["), "status names the relay set: {line}");

        daemon.handle(decode(r#"{"cmd":"unlock"}"#).unwrap()).await;
        let status = daemon.handle(decode(r#"{"cmd":"status"}"#).unwrap()).await;
        assert!(encode(&status).contains("\"unlocked\":true"));
    }

    #[tokio::test]
    async fn the_status_document_counts_its_sheds() {
        // The shed counter rides the status document as a gained field:
        // zero on a daemon whose pool dropped nothing, and a number a
        // surface or a doctor can grade when the wire outran the worker.
        // The pool-side flood test proves the count itself; this pins
        // the wire shape (#82's fix shape 1).
        let mut daemon = daemon().await;
        let line = encode(&daemon.handle(decode(r#"{"cmd":"status"}"#).unwrap()).await);
        let doc: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(doc["shed"].as_u64(), Some(0), "a fresh daemon has shed nothing: {line}");
    }

    #[tokio::test]
    async fn status_never_mistakes_a_dead_store_for_an_empty_one() {
        // A store that fails is the one status answer that must not be
        // rendered as a fact: "no vault" invites a setup that would be
        // refused, and the refusal would name a vault that exists.
        struct FailingStore;
        impl SecretStore for FailingStore {
            async fn load(&self) -> Result<Option<Vec<u8>>> {
                Err(anyhow!("the keyring is not answering"))
            }
            async fn save(&self, _: &[u8]) -> Result<()> {
                Err(anyhow!("the keyring is not answering"))
            }
            async fn remove(&self) -> Result<()> {
                Err(anyhow!("the keyring is not answering"))
            }
        }
        let mut daemon = Daemon::new(Vault::new(FailingStore), Vec::new(), None).0;
        let response = daemon.handle(decode(r#"{"cmd":"status"}"#).unwrap()).await;
        let line = encode(&response);
        assert!(line.contains("\"ok\":false"), "{line}");
        assert!(line.contains("couldn't read your key"), "{line}");
    }

    #[tokio::test]
    async fn setup_refuses_a_second_vault_and_import_rejects_junk() {
        let mut daemon = daemon().await;
        let request = r#"{"cmd":"setup","mode":{"how":"generate"}}"#;
        daemon.handle(decode(request).unwrap()).await;
        let second = daemon.handle(decode(request).unwrap()).await;
        assert!(encode(&second).contains("\"ok\":false"));

        let junk = daemon
            .handle(
                decode(r#"{"cmd":"setup","mode":{"how":"import","secret":"garbage"}}"#).unwrap(),
            )
            .await;
        assert!(encode(&junk).contains("\"ok\":false"));
    }

    #[tokio::test]
    async fn export_round_trips_through_import_and_refuses_locked_or_weak() {
        let mut daemon = daemon().await;
        daemon.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;
        let before = decode_status_vault(&encode(
            &daemon.handle(decode(r#"{"cmd":"status"}"#).unwrap()).await,
        ))["pubkey"]
            .as_str()
            .unwrap()
            .to_string();

        // Locked refuses before anything is wrapped — the CLI's
        // pre-check asks the same question for the same reason.
        daemon.handle(decode(r#"{"cmd":"lock"}"#).unwrap()).await;
        let locked = daemon
            .handle(decode(r#"{"cmd":"export","passphrase":"a licence to decode 4412"}"#).unwrap())
            .await;
        let line = encode(&locked);
        assert!(line.contains("\"ok\":false") && line.contains("locked"), "{line}");

        daemon.handle(decode(r#"{"cmd":"unlock"}"#).unwrap()).await;
        let weak = daemon
            .handle(decode(r#"{"cmd":"export","passphrase":"all letters no digits"}"#).unwrap())
            .await;
        let line = encode(&weak);
        assert!(
            line.contains("\"ok\":false"),
            "the strength gate holds on the daemon side too: {line}"
        );

        let good = daemon
            .handle(decode(r#"{"cmd":"export","passphrase":"a licence to decode 4412"}"#).unwrap())
            .await;
        let line = encode(&good);
        assert!(
            line.contains("ncryptsec1"),
            "the answer is the import surface's own format: {line}"
        );

        // The round trip is the whole point: what export wrote, import
        // eats back as the same identity. Destroy first, because a
        // second setup is refused — and the restore is exactly what a
        // person with a lost machine runs.
        let ncryptsec = serde_json::from_str::<serde_json::Value>(line.trim()).unwrap()
            ["ncryptsec"]
            .as_str()
            .unwrap()
            .to_string();
        daemon.handle(decode(r#"{"cmd":"destroy","confirm":true}"#).unwrap()).await;
        let restore = serde_json::json!({
            "cmd": "setup",
            "mode": {"how": "import", "secret": ncryptsec, "passphrase": "a licence to decode 4412"}
        })
        .to_string();
        let restored = daemon.handle(decode(&restore).unwrap()).await;
        let line = encode(&restored);
        assert!(line.contains("\"ok\":true"), "the exported key imports back: {line}");
        let after = decode_status_vault(&encode(
            &daemon.handle(decode(r#"{"cmd":"status"}"#).unwrap()).await,
        ))["pubkey"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(before, after, "the restored identity is the one exported");
    }

    #[tokio::test]
    async fn destroy_is_a_dry_run_until_confirmed() {
        let mut daemon = daemon().await;
        daemon.handle(decode(r#"{"cmd":"setup","mode":{"how":"generate"}}"#).unwrap()).await;

        let dry = daemon.handle(decode(r#"{"cmd":"destroy","confirm":false}"#).unwrap()).await;
        let line = encode(&dry);
        assert!(line.contains("unrecoverable"), "the dry run names the cost: {line}");
        let after_dry = daemon.handle(decode(r#"{"cmd":"status"}"#).unwrap()).await;
        assert!(encode(&after_dry).contains("\"exists\":true"), "a dry run destroys nothing");

        let gone = daemon.handle(decode(r#"{"cmd":"destroy","confirm":true}"#).unwrap()).await;
        assert!(encode(&gone).contains("\"ok\":true"));
        let status = daemon.handle(decode(r#"{"cmd":"status"}"#).unwrap()).await;
        assert!(encode(&status).contains("\"exists\":false"));
    }
}
