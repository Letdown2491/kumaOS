//! The NIP-46 relay's core: what the Go original does, in the language
//! the layer speaks.
//!
//! The relay is deliberately small — it is not a general Nostr relay
//! and does not pretend to be one. It carries only signing traffic
//! (kinds 24133 and 24135), verifies signatures before holding
//! anything, keeps it in memory only, evicts it after ten minutes, and
//! rate-limits by pubkey — the original's unit, not the connection's,
//! because the pubkey is what an app is and a reconnect must not
//! refresh a flood's budget. The defaults are the Go original's own
//! (a one-minute accept window, ten minutes of retention, a hundred
//! events a minute), and the binary exposes each as a flag so the
//! interop lane can configure both implementations to one shape and
//! assert the same behavior. Everything here is clock-injectable so
//! the offline suite can test those behaviors without waiting ten real
//! minutes for anything; the binary at the other end of the module
//! tree is a thin server over these types.
//!
//! What a relay never does, and why the signer trusts it: it never
//! listens for anything but these two kinds, it never touches disk, it
//! decrypts nothing (the payloads are NIP-44 end to end), and it never
//! holds a key. The metadata it necessarily sees — which app asked
//! which bunker, how often — is the trust fact concepts.md discloses.

use std::collections::{HashSet, VecDeque};

use nostr::event::Event;
use nostr::key::PublicKey;

/// The kinds the relay carries: signing requests and answers. An event
/// of any other kind is refused at the door.
pub const CARRIED_KINDS: [u16; 2] = [24133, 24135];

/// How long an event stays in memory after arriving, in minutes. Ten
/// is the Go original's default: enough for a phone on bad network to
/// come back and read its answer, short enough that the relay holds
/// nothing worth subpoenaing.
pub const EVENT_TTL_MINUTES: u64 = 10;

/// How far an event's `created_at` may sit from the relay's now, in
/// minutes, before the door refuses it. One minute each way is the Go
/// original's default, and the comparison is strict at the edges the
/// way `IsInTimeWindow` is: a timestamp exactly `window` away is
/// outside.
pub const ACCEPT_WINDOW_MINUTES: u64 = 1;

/// The rate limit's default, per pubkey per minute — the Go original's
/// number.
pub const RATE_LIMIT_PER_MINUTE: usize = 100;

/// The largest `limit` a subscription may ask for — the Go original's
/// NIP-11 MaxLimit; larger asks are clamped.
pub const MAX_LIMIT: usize = 100;

/// The event store's hard ceiling. Per-pubkey budgets bound one key;
/// the aggregate is bounded only here, and without it a flood of
/// throwaway keys grows the store at (keys × rate) for the whole TTL.
/// A real relay's occupancy — a handful of bunkers trading
/// single-digit events per minute — sits four orders of magnitude
/// under it.
pub const MAX_EVENTS: usize = 50_000;

/// The store's byte ceiling, beside the count ceiling: a count alone
/// caps at 50,000 × the 1 MiB frame cap — a ~48 GiB worst case the
/// memory audit priced — while the unit's `MemoryMax=256M` is the
/// real ceiling and would OOM the relay to enforce it. 64 MiB for
/// the store leaves the unit budget to threads and queues, and is
/// still four orders of magnitude above honest occupancy.
pub const MAX_STORE_BYTES: usize = 64 * 1024 * 1024;

/// The door's config: the three numbers an operator or the interop
/// lane can set, and the defaults the original carries.
#[derive(Debug, Clone, Copy)]
pub struct RelayConfig {
    pub ttl_secs: u64,
    pub accept_window_secs: u64,
    pub rate_limit: usize,
}

impl Default for RelayConfig {
    fn default() -> Self {
        Self {
            ttl_secs: EVENT_TTL_MINUTES * 60,
            accept_window_secs: ACCEPT_WINDOW_MINUTES * 60,
            rate_limit: RATE_LIMIT_PER_MINUTE,
        }
    }
}

impl RelayConfig {
    /// The door's first questions — signature, kind, timestamp window
    /// — asked before the rate limiter spends anything, the same order
    /// the Go pipeline answers in: a stale event does not consume a
    /// flood's budget, and an unsigned one does not reach the window.
    /// The `now` is the relay's own clock, passed so the suite can
    /// wind it. It needs nothing the store holds, so the relay asks it
    /// first: a signature check under the store's lock made every
    /// connection wait for each forged event.
    pub fn admission(&self, event: &Event, now: u64) -> Result<(), Rejected> {
        if event.verify().is_err() {
            return Err(Rejected::Signature);
        }
        if !CARRIED_KINDS.contains(&event.kind.as_u16()) {
            return Err(Rejected::Kind(event.kind.as_u16()));
        }
        // The window is strict at the edges, the way IsInTimeWindow is:
        // a timestamp exactly one window away is outside it.
        let created = event.created_at.as_secs();
        let window = self.accept_window_secs;
        let inside = created > now.saturating_sub(window) && created < now + window;
        if !inside {
            return Err(Rejected::Timestamp);
        }
        Ok(())
    }
}

/// Why the door refused an event. `Duplicate` is not a refusal — it is
/// an acceptance that remembers — and the OK reply's boolean says so.
#[derive(Debug, PartialEq)]
pub enum Rejected {
    /// Not a kind this relay carries.
    Kind(u16),
    /// `created_at` outside the window in either direction.
    Timestamp,
    /// The signature does not verify, or the id does not match the
    /// content — khatru refuses both before storing, and so does this.
    Signature,
    /// The event is already held; nothing was added.
    Duplicate,
}

/// One held event, with the relay's own clock at its arrival — the TTL
/// runs on arrival time, not the event's `created_at`, because the
/// sender's clock is the one thing this relay does not trust.
#[derive(Debug, Clone)]
pub struct Stored {
    pub event: Event,
    received_at: u64,
    /// The event's serialized size, priced once at insert — the byte
    /// budget below spends it, and pricing a stored event after the
    /// fact would mean re-serializing it on every eviction beat.
    bytes: usize,
}

/// The subscription filter subset the bunker flow uses: kinds, the
/// `#p` addresses, and the time bounds. The full NIP-01 grammar is
/// deliberately out of scope — the daemon's subscription is the shape
/// this must serve, and a relay that implements everything is a relay
/// with a filter bug nobody can find.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RelayFilter {
    pub kinds: Vec<u16>,
    pub p: Vec<PublicKey>,
    pub authors: Vec<PublicKey>,
    pub ids: Vec<String>,
    pub since: Option<u64>,
    pub until: Option<u64>,
    pub limit: Option<usize>,
    /// True when a present filter constraint (`kinds`, `#p`, `authors`,
    /// or `ids`) parsed to zero valid entries — e.g. an explicit `[]` or
    /// all out-of-range/malformed values. Without this flag, an empty
    /// Vec collapses into "unconstrained wildcard" in `matches`.
    pub unsatisfiable: bool,
}

impl RelayFilter {
    /// Parse the JSON object of a REQ frame. Unknown keys are ignored,
    /// because a filter that rejects its own superset would make the
    /// bunker miss requests the day the daemon learns a new key.
    pub fn from_json(value: &serde_json::Value) -> Self {
        let kinds_present = value.get("kinds").is_some();
        let kinds: Vec<u16> = value
            .get("kinds")
            .and_then(|v| v.as_array())
            // try_from, not `as`: `as` truncates, and 65536 + 24133
            // would alias the bunker's own kind past the door.
            .map(|a| {
                a.iter().filter_map(|v| v.as_u64().and_then(|k| u16::try_from(k).ok())).collect()
            })
            .unwrap_or_default();
        let p_present = value.get("#p").is_some();
        let p: Vec<PublicKey> = value
            .get("#p")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str())
                    .filter_map(|s| PublicKey::parse(s).ok())
                    .collect()
            })
            .unwrap_or_default();
        let authors_present = value.get("authors").is_some();
        let authors: Vec<PublicKey> = value
            .get("authors")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str())
                    .filter_map(|s| PublicKey::parse(s).ok())
                    .collect()
            })
            .unwrap_or_default();
        let ids_present = value.get("ids").is_some();
        let ids: Vec<String> = value
            .get("ids")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        let since = value.get("since").and_then(|v| v.as_u64());
        let until = value.get("until").and_then(|v| v.as_u64());
        let limit = value.get("limit").and_then(|v| v.as_u64()).map(|l| l as usize);
        let unsatisfiable = (kinds_present && kinds.is_empty())
            || (p_present && p.is_empty())
            || (authors_present && authors.is_empty())
            || (ids_present && ids.is_empty());
        Self { kinds, p, authors, ids, since, until, limit, unsatisfiable }
    }

    /// The REQ-side door, and the Go original's `rejectFilter` spelled
    /// the same way: a filter that could match NIP-46 traffic — an open
    /// kinds list counts, because what this relay stores IS NIP-46 —
    /// must be scoped by authors, #p, or ids, so nobody harvests a
    /// firehose of everyone's signing traffic. A filter that matches
    /// nothing the relay stores is allowed and answers empty: standard
    /// relay behavior, and what lets relay monitors measure latency.
    pub fn reject_reason(&self) -> Option<&'static str> {
        let matches_nip46 =
            self.kinds.is_empty() || self.kinds.iter().any(|k| *k == 24133 || *k == 24135);
        let scoped = !self.authors.is_empty() || !self.p.is_empty() || !self.ids.is_empty();
        if matches_nip46 && !scoped {
            return Some("blocked: NIP-46 queries must be scoped by authors, #p, or ids");
        }
        None
    }

    /// Whether an event answers this subscription.
    pub fn matches(&self, event: &Event) -> bool {
        let event_p: Vec<PublicKey> = event.tags.public_keys().collect();
        self.matches_with(event, &event_p)
    }

    /// The same match with the event's p-tag keys precomputed by the
    /// caller. The broadcast walk evaluates many filters against one
    /// event, and the nostr crate's `public_keys()` re-parses hex on
    /// every walk — the walk pays that once here instead of once per
    /// filter, which at the advertised caps was the performance
    /// audit's second per-broadcast tax.
    pub fn matches_with(&self, event: &Event, event_p: &[PublicKey]) -> bool {
        if self.unsatisfiable {
            return false;
        }
        if !self.kinds.is_empty() && !self.kinds.contains(&event.kind.as_u16()) {
            return false;
        }
        // Every scoping field the door accepts, the match enforces —
        // a field parsed and then ignored is a firehose ticket: a
        // subscription naming one dead `id` (or one unrelated
        // `author`) would pass the scoping door and match everything
        // the relay holds, in replay and live alike.
        if !self.authors.is_empty() && self.authors.iter().all(|a| *a != event.pubkey) {
            return false;
        }
        // The hex form is rendered once per evaluation, not once per
        // held id: the ids filter may name thousands, and an
        // allocation per held id per event was the audit's first
        // per-broadcast tax.
        if !self.ids.is_empty() {
            let id_hex = event.id.to_string();
            if !self.ids.contains(&id_hex) {
                return false;
            }
        }
        if !self.p.is_empty() && !self.p.iter().any(|p| event_p.iter().any(|tag| tag == p)) {
            return false;
        }
        let created = event.created_at.as_secs();
        if let Some(since) = self.since {
            if created < since {
                return false;
            }
        }
        if let Some(until) = self.until {
            if created > until {
                return false;
            }
        }
        true
    }
}

/// The in-memory event store: what the relay is, minus the sockets.
/// The lock is the caller's; this type is the memory and the rules.
pub struct EventStore {
    events: Vec<Stored>,
    /// Dedup ids, beside the Vec: the linear scan this replaces ran
    /// against up to MAX_EVENTS held ids per insert under the store's
    /// one global mutex — the concurrency audit's CPU-amplification
    /// finding. Kept in unison with `events` by construction: every
    /// removal path rebuilds it, removals are already O(n) drains, so
    /// the rebuild adds no order of magnitude.
    seen: HashSet<nostr::event::EventId>,
    /// Running sum of `events[*].bytes`, maintained at insert and
    /// every removal — the byte budget reads it in O(1) instead of
    /// re-summing 50,000 events per shed.
    bytes_held: usize,
    config: RelayConfig,
}

impl Default for EventStore {
    fn default() -> Self {
        Self::new(RelayConfig::default())
    }
}

impl EventStore {
    pub fn new(config: RelayConfig) -> Self {
        Self { events: Vec::new(), seen: HashSet::new(), bytes_held: 0, config }
    }

    /// `RelayConfig::admission`, for a caller that holds the store.
    pub fn admission(&self, event: &Event, now: u64) -> Result<(), Rejected> {
        self.config.admission(event, now)
    }

    /// The door's numbers, for asking its first questions without
    /// holding the store.
    pub fn config(&self) -> RelayConfig {
        self.config
    }

    /// Hold the event: dedup, then store. The admission questions have
    /// already been asked; they are cheap to re-ask and this entry
    /// point stays a complete door for callers that have no separate
    /// rate gate between the two beats.
    pub fn insert(&mut self, event: Event, now: u64) -> Result<bool, Rejected> {
        self.admission(&event, now)?;
        self.insert_admitted(event, now)
    }

    /// The door's second half, for a caller standing between admission
    /// and here holding the answers: dedup and store, no re-verify.
    /// The relay's per-event path is exactly that caller — admission,
    /// then the pubkey's budget, then this — and one schnorr per event
    /// is its ceiling, not two.
    pub fn insert_admitted(&mut self, event: Event, now: u64) -> Result<bool, Rejected> {
        if self.seen.contains(&event.id) {
            return Err(Rejected::Duplicate);
        }
        // The size is priced once, here: the byte budget below spends
        // it, and a stored event's serialized length is the honest
        // measure of what holding it costs.
        let bytes = serde_json::to_vec(&event).map(|v| v.len()).unwrap_or(0);
        self.events.push(Stored { event, received_at: now, bytes });
        self.seen.insert(self.events[self.events.len() - 1].event.id);
        self.bytes_held += bytes;
        // The per-pubkey budget bounds one key, not the aggregate: a
        // flood of throwaway keys is bounded only here. The cap sheds
        // the oldest received — arrival order is push order, so the
        // front is the oldest — which turns "the relay dies of memory"
        // into "the flood's oldest events age out early". A real relay
        // carries single-digit connections of single-event-per-minute
        // traffic; the cap is orders of magnitude above that.
        // Two ceilings shed the same way, whichever binds first:
        // count (MAX_EVENTS) and bytes (MAX_STORE_BYTES). A stored
        // event cannot exceed the 1 MiB frame cap, so the byte shed
        // always terminates above empty.
        let mut excess = self.events.len().saturating_sub(MAX_EVENTS);
        while excess > 0 || self.bytes_held > MAX_STORE_BYTES {
            let dropped = self.events.remove(0);
            self.seen.remove(&dropped.event.id);
            self.bytes_held = self.bytes_held.saturating_sub(dropped.bytes);
            excess = excess.saturating_sub(1);
        }
        Ok(true) // fresh, held
    }

    /// Drop everything older than the TTL. Called on the eviction
    /// beat; also cheap enough to call before every query.
    pub fn evict(&mut self, now: u64) {
        let ttl = self.config.ttl_secs;
        let before = self.events.len();
        self.events.retain(|stored| now.saturating_sub(stored.received_at) < ttl);
        if self.events.len() != before {
            self.seen = self.events.iter().map(|s| s.event.id).collect();
            self.bytes_held = self.events.iter().map(|s| s.bytes).sum();
        }
    }

    /// The events matching a filter, newest first, newest `limit` —
    /// the Go store's replay order, because a reconnecting client
    /// wants the freshest answer first and a limit that kept the
    /// oldest would keep the stalest.
    pub fn query(&self, filter: &RelayFilter) -> Vec<Event> {
        // Sort and truncate on references; only the kept events are
        // cloned. Cloning every match and truncating after gave a
        // `limit` query a cost of O(matches) clones to send O(limit)
        // events — under the same mutex every insert contends on.
        let mut matched: Vec<&Stored> =
            self.events.iter().filter(|stored| filter.matches(&stored.event)).collect();
        matched.sort_by_key(|stored| std::cmp::Reverse(stored.event.created_at.as_secs()));
        let limit = filter.limit.unwrap_or(MAX_LIMIT).min(MAX_LIMIT);
        matched.truncate(limit);
        matched.into_iter().map(|stored| stored.event.clone()).collect()
    }

    /// How many events are held — the eviction beat's reason to run.
    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }
}

/// A connection's admission budget: a sliding window of the last
/// minute. A bunker and its apps exchange single-digit requests per
/// minute; thirty is a ceiling a real client never touches and a flood
/// cannot sit under. `admit` answers whether this event may pass.
pub struct RateLimiter {
    budget: VecDeque<u64>,
    capacity: usize,
}

impl RateLimiter {
    /// Thirty events in a sliding minute: a ceiling a real bunker
    /// client never touches and a flood cannot sit under.
    pub fn new() -> Self {
        Self::with_capacity(30)
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self { budget: VecDeque::new(), capacity }
    }

    pub fn admit(&mut self, now: u64) -> bool {
        let window_start = now.saturating_sub(60);
        while self.budget.front().is_some_and(|at| *at < window_start) {
            self.budget.pop_front();
        }
        if self.budget.len() >= self.capacity {
            return false;
        }
        self.budget.push_back(now);
        true
    }

    /// When this limiter last admitted anything, if ever. The relay's
    /// sweeper reads it to tell a live key from a flood's throwaway:
    /// past the idle floor, the window has expired either way, so
    /// removing the entry is invisible to an honest client.
    pub fn last_seen(&self) -> Option<u64> {
        self.budget.back().copied()
    }
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nostr::prelude::*;

    /// A kind 24133 request from a real keypair: the only shape the
    /// relay is in the business of holding.
    fn request_event(kind: u16, minutes_ago: u64) -> Event {
        let keys = Keys::generate();
        let created = Timestamp::from(Timestamp::now().as_secs() - minutes_ago * 60);
        EventBuilder::new(Kind::from_u16(kind), "payload")
            .tag(Tag::public_key(Keys::generate().public_key()))
            .custom_created_at(created)
            .finalize(&keys)
            .unwrap()
    }

    fn held(event: &Event, now: u64) -> Result<bool, Rejected> {
        let mut store = EventStore::new(RelayConfig::default());
        store.insert(event.clone(), now)
    }

    /// The door accepts authors/ids scoping, so the match has to
    /// enforce it: a filter scoped by a field that `matches` then
    /// ignores is a firehose ticket — one dead `id` or one unrelated
    /// `author` passes the scoping door and matches every held event,
    /// in replay and live alike. Found by adversarial review of the
    /// Batch A sources.
    #[test]
    fn a_scoped_filter_enforces_the_field_its_scoping_names() {
        let now = Timestamp::now().as_secs();
        let event = request_event(24133, 0);
        let stranger = Keys::generate().public_key();

        let authors =
            RelayFilter { kinds: vec![24133], authors: vec![stranger], ..Default::default() };
        assert!(!authors.matches(&event), "another author's event is not mine");
        // The author's own filter still matches its own event.
        let own =
            RelayFilter { kinds: vec![24133], authors: vec![event.pubkey], ..Default::default() };
        assert!(own.matches(&event));

        let ids = RelayFilter {
            kinds: vec![24133],
            ids: vec!["deadbeef".to_string()],
            ..Default::default()
        };
        assert!(!ids.matches(&event), "an id that names nothing matches nothing");
        let _ = now;
    }

    /// `as u16` truncates, and 65536 + 24133 would alias the bunker's
    /// own kind past the scoping door on the strength of a wrapped
    /// integer. The parse drops what a u16 cannot hold, and a present
    /// filter array that yields zero valid entries stays unsatisfiable
    /// rather than collapsing into an unconstrained wildcard.
    #[test]
    fn an_out_of_range_kind_does_not_alias_the_bunker_s() {
        let bunker = Keys::generate().public_key();
        let event = EventBuilder::new(Kind::from_u16(24133), "payload")
            .tag(Tag::public_key(bunker))
            .finalize(&Keys::generate())
            .unwrap();

        let filter = RelayFilter::from_json(&serde_json::json!({ "kinds": [65536 + 24133] }));
        assert!(filter.kinds.is_empty(), "the out-of-range kind is dropped, not aliased");
        assert!(filter.unsatisfiable);
        assert!(!filter.matches(&event), "out-of-range kind must not collapse to wildcard");

        let scoped_bad_kind = RelayFilter::from_json(&serde_json::json!({
            "kinds": [65536 + 24133],
            "#p": [bunker.to_string()],
        }));
        assert!(
            !scoped_bad_kind.matches(&event),
            "scoped filter with only out-of-range kinds must match nothing"
        );

        let bad_author = RelayFilter::from_json(&serde_json::json!({
            "kinds": [24133],
            "#p": [bunker.to_string()],
            "authors": ["not-a-pubkey"],
        }));
        assert!(
            !bad_author.matches(&event),
            "invalid author list must not widen to match all authors"
        );

        let empty_kinds = RelayFilter::from_json(&serde_json::json!({
            "kinds": [],
            "#p": [bunker.to_string()],
        }));
        assert!(!empty_kinds.matches(&event), "explicit empty kinds array matches nothing");

        let filter = RelayFilter::from_json(&serde_json::json!({ "kinds": [24133] }));
        assert_eq!(filter.kinds, vec![24133], "the ordinary kind parses");
        assert!(!filter.unsatisfiable);
    }

    #[test]
    fn the_door_carries_only_signing_traffic() {
        let now = Timestamp::now().as_secs();
        assert!(held(&request_event(24133, 0), now).is_ok());
        assert!(held(&request_event(24135, 0), now).is_ok());
        assert_eq!(
            held(&request_event(1, 0), now).unwrap_err(),
            Rejected::Kind(1),
            "a text note is not the relay's business"
        );
        assert_eq!(
            held(&request_event(0, 0), now).unwrap_err(),
            Rejected::Kind(0),
            "a profile write is not the relay's business"
        );
    }

    #[test]
    fn the_timestamp_window_refuses_stale_and_future_alike() {
        let now = Timestamp::now().as_secs();
        // Two minutes old: outside the one-minute default window.
        assert_eq!(held(&request_event(24133, 2), now).unwrap_err(), Rejected::Timestamp);
        // Thirty seconds old — i.e. fresh — is inside it.
        assert!(held(&request_event(24133, 0), now).is_ok());
        // The future beyond the window is the same refusal — a replay
        // from a clock-lying sender.
        assert_eq!(
            held(&request_event(24133, 0), now + ACCEPT_WINDOW_MINUTES * 60 + 1).unwrap_err(),
            Rejected::Timestamp
        );
        // The edge is strict: exactly one window away is outside, the
        // way IsInTimeWindow's Before/After are strict.
        let mut store =
            EventStore::new(RelayConfig { accept_window_secs: 60, ..RelayConfig::default() });
        let edge = EventBuilder::new(Kind::from_u16(24133), "payload")
            .tag(Tag::public_key(Keys::generate().public_key()))
            .custom_created_at(Timestamp::from(now - 60))
            .finalize(&Keys::generate())
            .unwrap();
        assert_eq!(store.insert(edge, now).unwrap_err(), Rejected::Timestamp);
    }

    #[test]
    fn a_forged_signature_is_refused_before_anything_else() {
        // A real event with its content tampered after signing: the id
        // no longer matches the content, and the door's first question
        // is the signature's.
        let mut event = request_event(24133, 0);
        event.content = "tampered".to_string();
        let now = Timestamp::now().as_secs();
        assert_eq!(held(&event, now).unwrap_err(), Rejected::Signature);
    }

    #[test]
    fn the_window_and_ttl_carry_the_config_the_lane_sets() {
        // The interop lane configures both implementations to one
        // shape; the store honors it.
        let mut store =
            EventStore::new(RelayConfig { accept_window_secs: 300, ..RelayConfig::default() });
        let now = Timestamp::now().as_secs();
        // Four minutes old: outside one minute, inside five.
        assert!(store.insert(request_event(24133, 4), now).is_ok());
    }

    #[test]
    fn ttl_eviction_forgets_exactly_what_expired() {
        let mut store = EventStore::new(RelayConfig::default());
        let now = Timestamp::now().as_secs();
        store.insert(request_event(24133, 0), now).unwrap();
        store.insert(request_event(24133, 0), now + 1).unwrap();

        // Nine minutes later both are still held; eleven and neither.
        store.evict(now + 9 * 60);
        assert_eq!(store.len(), 2);
        store.evict(now + 11 * 60);
        assert_eq!(store.len(), 0, "ten minutes is the whole memory of the relay");
    }

    #[test]
    fn a_duplicate_is_recognized_and_not_held_twice() {
        let mut store = EventStore::new(RelayConfig::default());
        let event = request_event(24133, 0);
        let now = Timestamp::now().as_secs();
        assert!(store.insert(event.clone(), now).unwrap());
        assert_eq!(store.insert(event, now).unwrap_err(), Rejected::Duplicate);
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn query_matches_kinds_and_addresses_and_bounds() {
        let mut store = EventStore::new(RelayConfig::default());
        let now = Timestamp::now().as_secs();
        let bunker = Keys::generate().public_key();
        let other = Keys::generate().public_key();

        let addressed = EventBuilder::new(Kind::from_u16(24133), "payload")
            .tag(Tag::public_key(bunker))
            .finalize(&Keys::generate())
            .unwrap();
        let stray = EventBuilder::new(Kind::from_u16(24133), "payload")
            .tag(Tag::public_key(other))
            .finalize(&Keys::generate())
            .unwrap();
        store.insert(addressed.clone(), now).unwrap();
        store.insert(stray, now).unwrap();

        // The daemon's subscription: the bunker's requests, addressed
        // to it.
        let filter = RelayFilter { kinds: vec![24133], p: vec![bunker], ..Default::default() };
        let matched = store.query(&filter);
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].id, addressed.id);
        assert!(matched[0].tags.public_keys().any(|tag| tag == bunker));

        // The replay order is newest-first, the Go store's own: a
        // reconnecting client wants the freshest answer first. The
        // created_at is set explicitly because two events in one test
        // second tie otherwise, and the order of a tie is nobody's.
        let newer = EventBuilder::new(Kind::from_u16(24133), "newer")
            .tag(Tag::public_key(bunker))
            .custom_created_at(Timestamp::from(now + 10))
            .finalize(&Keys::generate())
            .unwrap();
        store.insert(newer.clone(), now + 5).unwrap();
        let matched = store.query(&filter);
        assert_eq!(matched[0].id, newer.id, "newest first");
        assert_eq!(matched.len(), 2);
    }

    #[test]
    fn the_rate_limiter_admits_a_burst_and_refuses_a_flood() {
        let mut limiter = RateLimiter::with_capacity(30);
        let now = Timestamp::now().as_secs();
        for _ in 0..30 {
            assert!(limiter.admit(now), "the first thirty of a minute pass");
        }
        assert!(!limiter.admit(now), "the thirty-first in the same minute waits");

        // A minute later the window has slid: the budget is whole.
        assert!(limiter.admit(now + 61));
    }
}
