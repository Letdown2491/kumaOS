//! The Secret Service, spoken directly.
//!
//! The vault stores through the login collection of `org.freedesktop.secrets`,
//! spoken here through zbus 6 — deliberately without the oo7 client crate,
//! whose dependency family (the standalone zvariant 5.x crates) RustSec has
//! declared unmaintained (#51), and whose release cadence would put this
//! tree's wall on someone else's calendar. The spec-level API is the contract
//! both daemons serve — gnome-keyring today, oo7-daemon from Fedora 45 — and
//! the three operations the vault needs are the whole client.
//!
//! One new connection per operation, as oo7 did before: vault operations are
//! rare (setup, unlock, destroy), and a held D-Bus connection is one more
//! file descriptor for the hardened unit to justify.
//!
//! PAM unlocks the login collection at greetd with the typed password. A
//! fingerprint sign-in has none to give it, so [`UnlockWait`] can ask
//! for it, with the keyring's own prompt: the password never passes through
//! here. Nothing else prompts. Any other reply that arrives as a prompt path
//! instead of a real object is an error.

use std::collections::HashMap;
use std::pin::Pin;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use zbus::export::futures_core::Stream;
use zbus::proxy::SignalStream;
use zbus::{Connection, ObjectPath, OwnedObjectPath, OwnedVariant, Proxy, Variant};

const SERVICE: &str = "org.freedesktop.secrets";
const SERVICE_PATH: &str = "/org/freedesktop/secrets";
const SERVICE_IFACE: &str = "org.freedesktop.Secret.Service";
const COLLECTION_IFACE: &str = "org.freedesktop.Secret.Collection";
const ITEM_IFACE: &str = "org.freedesktop.Secret.Item";
const PROMPT_IFACE: &str = "org.freedesktop.Secret.Prompt";
const DEFAULT_COLLECTION: &str = "default";
/// How often a signer that started locked looks at the keyring again.
pub(crate) const UNLOCK_BEAT: Duration = Duration::from_secs(5);
const CONTENT_TYPE: &str = "application/octet-stream";

/// The spec's empty path, "/". What it means depends on what was asked
/// for: where an object was expected (a collection, a new item) it means
/// a prompt is needed first; where a prompt was expected (a delete) it
/// means none is. The gate expects PAM to have done the unlocking.
fn is_empty_path(path: &str) -> bool {
    path == "/"
}

async fn connect() -> Result<Connection> {
    let conn = zbus::Connection::session().await.context("cannot reach the session bus")?;
    // The caller-record beat, and the reason the 45.7.2 settle-ladder
    // guard could not work: the daemon keeps a record of each caller —
    // the caller's PKCS#11 session — keyed on the caller's unique bus
    // name, and creates that record from an idle callback (upstream
    // #190). An OpenSession that arrives before the idle callback has
    // run finds no client record, and the 51.x assertion cascade
    // (`get_pkcs11_session: assertion 'client' failed`, then
    // `plain_negotiate` building a GVariant from NULL) aborts the
    // daemon — taking the PAM unlock it holds down with it. The race is
    // microseconds on THIS connection, not seconds on the daemon: the
    // same +4s ask that won one boot lost the next, and no settle of
    // the daemon's age can guard it. The beat gives the daemon's event
    // loop the idle turn that creates the record before the first ask
    // goes out — several orders of magnitude wider than the window.
    // One new connection per operation makes the beat per operation,
    // and vault operations are rare enough that it is inaudible.
    tokio::time::sleep(Duration::from_millis(300)).await;
    Ok(conn)
}

async fn service_proxy(conn: &Connection) -> Result<Proxy<'_>> {
    Proxy::new(conn, SERVICE, SERVICE_PATH, SERVICE_IFACE)
        .await
        .context("cannot address the Secret Service")
}

/// A plain session opened on the service. The secret struct every read and
/// write carries names the session it belongs to; "plain" wraps nothing — the
/// spec's input for it is an empty string — and the wall, not the wire, is
/// where this vault keeps its security.
async fn open_session(conn: &Connection) -> Result<OwnedObjectPath> {
    let service = service_proxy(conn).await?;
    let (_, session): (OwnedVariant, OwnedObjectPath) = service
        .call("OpenSession", &("plain", Variant::from("")))
        .await
        .context("cannot open a Secret Service session")?;
    Ok(session)
}

/// The default collection: the login keyring the spec's `default` alias
/// names. Absent is an error, not a prompt — a machine with no default
/// collection has no keyring wall at all.
async fn default_collection(conn: &Connection) -> Result<OwnedObjectPath> {
    let service = service_proxy(conn).await?;
    let collection: OwnedObjectPath = service
        .call("ReadAlias", &DEFAULT_COLLECTION)
        .await
        .context("cannot read the default collection alias")?;
    if is_empty_path(collection.as_str()) {
        bail!("the Secret Service names no default collection");
    }
    Ok(collection)
}

async fn item_proxy<'a>(conn: &'a Connection, path: &'a OwnedObjectPath) -> Result<Proxy<'a>> {
    Proxy::new(conn, SERVICE, path, ITEM_IFACE)
        .await
        .with_context(|| anyhow!("cannot address a Secret Service item ({path})"))
}

/// The items matching the attributes, exactly as the spec matches: every
/// attribute must be present and equal. Searched through the service, so a
/// locked collection answers the same as an empty one — which is why
/// `load` never trusts an empty search on its own: it asks the collection's
/// own `Locked` property before believing `None`.
///
/// The reply's shape is the daemon's dialect: the spec says one array, and
/// gnome-keyring answers a structure of two — the second never filled. Both
/// read the same way: the first array is the answer.
async fn search_items(
    conn: &Connection,
    attributes: &HashMap<String, String>,
) -> Result<Vec<OwnedObjectPath>> {
    let service = service_proxy(conn).await?;
    let reply = service
        .call_method("SearchItems", &(attributes,))
        .await
        .context("cannot search the Secret Service")?;
    let items = match reply.body().signature().to_string().as_str() {
        "ao" => {
            let (items,): (Vec<OwnedObjectPath>,) = reply.body().deserialize()?;
            items
        }
        "(aoao)" => {
            let (items, _): (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) =
                reply.body().deserialize()?;
            items
        }
        other => bail!("the Secret Service answered SearchItems with an unknown shape ({other})"),
    };
    Ok(items)
}

/// The item to read when a search answers more than one: the one written
/// last. `save` leaves one item, but a daemon can make a second behind its
/// back: oo7's migration of a gnome-keyring keyring adds `xdg:schema` to
/// every item, so the next save's replace finds no exact match and creates
/// a new item beside the migrated one, and the search matches both (#43).
/// Reading the first match then read the stale copy, and every change made
/// after the migration was lost at the next start. A `Modified` that can't
/// be read counts as oldest, so a readable newer item always wins.
async fn newest_item(
    conn: &Connection,
    items: Vec<OwnedObjectPath>,
) -> Result<Option<OwnedObjectPath>> {
    if items.len() < 2 {
        return Ok(items.into_iter().next());
    }
    let mut dated = Vec::with_capacity(items.len());
    for item in items {
        let modified = match item_proxy(conn, &item).await {
            Ok(proxy) => proxy.get_property::<u64>("Modified").await.unwrap_or(0),
            Err(_) => 0,
        };
        dated.push((item, modified));
    }
    Ok(pick_newest(dated))
}

/// The newest of several dated items. A tie goes to the later one in the
/// search's order: `Modified` counts whole seconds, and both gnome-keyring
/// and oo7 list a collection's items in the order they were made, so the
/// later is the one a save wrote after a migration.
fn pick_newest<T>(dated: Vec<(T, u64)>) -> Option<T> {
    let mut newest: Option<(T, u64)> = None;
    for (item, modified) in dated {
        if newest.as_ref().is_none_or(|(_, best)| modified >= *best) {
            newest = Some((item, modified));
        }
    }
    newest.map(|(item, _)| item)
}

/// The matches a save leaves behind: every other item in the collection it
/// just wrote to. The search covers every collection on the bus, and an
/// item in another keyring is not the save's to delete.
fn strays<'a>(matches: &'a [OwnedObjectPath], kept: &OwnedObjectPath) -> Vec<&'a OwnedObjectPath> {
    let collection = kept.as_str().rsplit_once('/').map_or("", |(collection, _)| collection);
    matches
        .iter()
        .filter(|item| *item != kept)
        .filter(|item| item.as_str().rsplit_once('/').map(|(c, _)| c) == Some(collection))
        .collect()
}

/// Delete one item. A prompt path of "/" is the spec's "nothing to prompt
/// for": the delete is done. A real prompt path means the item sits behind
/// a lock the gate expects PAM to have opened already.
async fn delete_item(conn: &Connection, item: &OwnedObjectPath) -> Result<()> {
    let proxy = item_proxy(conn, item).await?;
    // One OUT arg marshals bare — no wrapper tuple.
    let prompt: OwnedObjectPath = proxy
        .call("Delete", &())
        .await
        .with_context(|| anyhow!("the keyring refused the delete ({item})"))?;
    if !is_empty_path(prompt.as_str()) {
        bail!("deleting the key would need a keyring password prompt, but the keyring should already be unlocked from logging in");
    }
    Ok(())
}

/// The bytes of an item's secret, read through the session.
async fn item_secret(
    conn: &Connection,
    item: &OwnedObjectPath,
    session: &ObjectPath<'_>,
) -> Result<Vec<u8>> {
    let proxy = item_proxy(conn, item).await?;
    let secret: (OwnedObjectPath, Vec<u8>, Vec<u8>, String) = proxy
        .call("GetSecret", &(session,))
        .await
        .with_context(|| anyhow!("the keyring item would not open ({item})"))?;
    Ok(secret.2)
}

/// Whether the default collection is locked. This is the empty search's
/// second opinion: the service answers a locked collection and a missing
/// vault with the same no-items, and the two could not be more different
/// — one means "nothing was ever stored", the other means "the wall is
/// shut". gnome-keyring 51.x makes the distinction daily: when the
/// PAM-unlocked daemon dies at session start, the DBus-activated
/// replacement comes up locked, and reading that as "no vault" would
/// advise a setup that would overwrite a key nobody can see.
async fn default_collection_locked(conn: &Connection) -> Result<bool> {
    let collection = default_collection(conn).await?;
    let proxy = Proxy::new(conn, SERVICE, collection.as_ref(), COLLECTION_IFACE)
        .await
        .context("cannot address the default collection")?;
    proxy
        .get_property::<bool>("Locked")
        .await
        .context("cannot read the default collection's lock state")
}

/// The lock's message, named once: the vault-read bail below and the
/// doctor's road-finder both speak it, and two copies of one sentence
/// drift. The doctor matches on this string — it is this layer's own
/// contract, not an upstream's mood. Public because the doctor reads
/// it from the bin side of the crate line.
pub const LOCKED_COLLECTION_MSG: &str = "the login keyring is locked, so the Nostr key can't be \
 read. Unlock the keyring and try again";

/// Load the payload, or `None` when no vault exists here yet. A locked
/// collection is neither: the empty search it answers is an error naming
/// the lock, so no caller mistakes a shut wall for an empty store.
pub async fn load(attributes: &HashMap<String, String>) -> Result<Option<Vec<u8>>> {
    let conn = connect().await?;
    let session = open_session(&conn).await?;
    let items = search_items(&conn, attributes).await?;
    match newest_item(&conn, items).await? {
        Some(item) => Ok(Some(item_secret(&conn, &item, &session).await?)),
        None => {
            if default_collection_locked(&conn).await? {
                bail!("{LOCKED_COLLECTION_MSG}");
            }
            Ok(None)
        }
    }
}

/// The default collection's lock state, asked fresh: what the status
/// document carries when the vault is locked, so advice can tell a
/// shut vault from a shut session. A private function above answers
/// for a connection it already holds; this is the standalone ask.
pub(crate) async fn collection_locked() -> Result<bool> {
    let conn = connect().await?;
    default_collection_locked(&conn).await
}

/// A wait for the default collection to be unlocked, by anything. It has
/// one connection throughout, so a long wait does not keep opening new
/// ones, and because a prompt needs the one that showed it.
pub(crate) struct UnlockWait {
    conn: Connection,
    prompt: Option<ShownPrompt>,
}

/// A prompt on the screen: its `Completed` signal, and the unique bus name
/// of the keyring that is showing it.
struct ShownPrompt {
    completed: SignalStream<'static>,
    keyring: String,
}

impl UnlockWait {
    pub(crate) async fn start() -> Result<Self> {
        Ok(Self { conn: connect().await?, prompt: None })
    }

    /// Answers true when the collection is unlocked, and false once
    /// `wanted` does. A locked one shows the password prompt if `may_ask`
    /// says so, and that is asked only then. Canceling the prompt only
    /// leaves the wait.
    pub(crate) async fn unlocked(
        &mut self,
        may_ask: impl FnOnce() -> bool,
        wanted: impl Fn() -> bool,
    ) -> Result<bool> {
        if wanted() && default_collection_locked(&self.conn).await? && may_ask() {
            if let Err(e) = self.ask().await {
                eprintln!("kuma-nostrd: {e:#}");
            }
        }
        while wanted() {
            if !default_collection_locked(&self.conn).await? {
                return Ok(true);
            }
            tokio::time::sleep(UNLOCK_BEAT).await;
        }
        Ok(false)
    }

    /// Show the keyring's own password prompt.
    async fn ask(&mut self) -> Result<()> {
        let collection = default_collection(&self.conn).await?;
        let service = service_proxy(&self.conn).await?;
        let (_, path): (Vec<OwnedObjectPath>, OwnedObjectPath) = service
            .call("Unlock", &(vec![collection],))
            .await
            .context("cannot ask the keyring to unlock")?;
        // "/" here means it needed no prompt.
        if path.as_str() == "/" {
            return Ok(());
        }
        let keyring = keyring_owner(&self.conn).await?;
        let prompt = Proxy::new(&self.conn, SERVICE, path, PROMPT_IFACE)
            .await
            .context("cannot address the keyring's prompt")?;
        let completed =
            prompt.receive_signal("Completed").await.context("cannot follow the prompt")?;
        // Kept even if the call fails: the prompt may be up anyway.
        self.prompt = Some(ShownPrompt { completed, keyring });
        prompt.call("Prompt", &("",)).await.context("cannot show the keyring's prompt")
    }

    /// Stay connected until the prompt is answered or canceled. When its
    /// caller is gone, gnome-keyring 51 finishes a prompt with objects it
    /// has already freed. Its `Dismiss` is no way out: it leaves the
    /// window up. A keyring that stopped took its prompt with it.
    pub(crate) async fn finish(mut self) {
        let Some(mut prompt) = self.prompt.take() else { return };
        loop {
            let completed =
                std::future::poll_fn(|cx| Pin::new(&mut prompt.completed).poll_next(cx));
            if tokio::time::timeout(UNLOCK_BEAT, completed).await.is_ok()
                || keyring_owner(&self.conn).await.ok().as_ref() != Some(&prompt.keyring)
            {
                return;
            }
        }
    }
}

/// The unique bus name of the running keyring.
async fn keyring_owner(conn: &Connection) -> Result<String> {
    let bus = zbus::fdo::DBusProxy::new(conn).await.context("cannot address the session bus")?;
    let name = SERVICE.try_into().context("naming the Secret Service")?;
    Ok(bus.get_name_owner(name).await.context("the keyring is not running")?.to_string())
}

/// Write the payload, replacing whatever was there. The replace only
/// matches an item whose attributes are exactly these, so any other
/// matching item in the same collection is deleted after the write: one vault item, whatever
/// a daemon's migration added to the old one (#43). Written first, swept
/// second, so a failure part-way leaves a newer item, never none.
pub async fn save(label: &str, attributes: &HashMap<String, String>, payload: &[u8]) -> Result<()> {
    let conn = connect().await?;
    let session = open_session(&conn).await?;
    let collection = default_collection(&conn).await?;

    let mut properties: HashMap<&str, Variant> = HashMap::new();
    properties.insert("org.freedesktop.Secret.Item.Label", Variant::from(label));
    properties.insert("org.freedesktop.Secret.Item.Attributes", Variant::from(attributes.clone()));
    let secret = (session.as_ref(), Vec::<u8>::new(), payload.to_vec(), CONTENT_TYPE);

    let collection_proxy = Proxy::new(&conn, SERVICE, collection.as_ref(), COLLECTION_IFACE)
        .await
        .context("cannot address the default collection")?;
    let (item, _prompt): (OwnedObjectPath, OwnedObjectPath) = collection_proxy
        .call("CreateItem", &(properties, secret, true))
        .await
        .context("the keyring refused to store the key")?;
    if is_empty_path(item.as_str()) {
        // A prompt path where the item was expected means the collection
        // would have to be unlocked first. The gate expects PAM to have
        // done it.
        bail!("the login collection is locked; the gate expects PAM to have unlocked it at greetd");
    }
    let matches = search_items(&conn, attributes).await?;
    for stray in strays(&matches, &item) {
        delete_item(&conn, stray).await?;
    }
    Ok(())
}

/// Forget the matching items entirely. Every match is deleted: the vault is
/// one item per collection by its own ruling, but the delete sweeps what the
/// search answers, so a stray cannot survive as a silent shadow vault.
pub async fn remove(attributes: &HashMap<String, String>) -> Result<()> {
    let conn = connect().await?;
    let _session = open_session(&conn).await?;
    let items = search_items(&conn, attributes).await?;
    for item in &items {
        delete_item(&conn, item).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(p: &str) -> OwnedObjectPath {
        OwnedObjectPath::try_from(p).unwrap()
    }

    /// After oo7 migrated a gnome-keyring keyring, the search matched the
    /// migrated item first and the vault's own later item second, and the
    /// first was the stale one (#43). The newest is read, whatever the order.
    #[test]
    fn several_matches_read_the_newest() {
        assert_eq!(pick_newest::<&str>(vec![]), None);
        assert_eq!(pick_newest(vec![("only", 0)]), Some("only"));
        assert_eq!(pick_newest(vec![("migrated", 100), ("saved", 200)]), Some("saved"));
        assert_eq!(pick_newest(vec![("saved", 200), ("migrated", 100)]), Some("saved"));
        // an unreadable date counts as 0, so a dated item wins over it
        assert_eq!(pick_newest(vec![("unknown", 0), ("dated", 5)]), Some("dated"));
        // a tie goes to the later item, the one made after the migration
        assert_eq!(pick_newest(vec![("migrated", 7), ("saved", 7)]), Some("saved"));
        assert_eq!(pick_newest(vec![("unknown", 0), ("also unknown", 0)]), Some("also unknown"));
    }

    #[test]
    fn a_save_sweeps_every_match_but_its_own() {
        let (old, new) = (
            path("/org/freedesktop/secrets/collection/login/1"),
            path("/org/freedesktop/secrets/collection/login/2"),
        );
        assert_eq!(strays(&[old.clone(), new.clone()], &new), [&old]);
        assert_eq!(strays(&[new.clone(), old.clone()], &new), [&old]);
        assert!(strays(std::slice::from_ref(&new), &new).is_empty());
        // a daemon that did not list the new item yet still loses the old one
        assert_eq!(strays(std::slice::from_ref(&old), &new), [&old]);
        // a copy in another keyring is not the save's to delete
        let elsewhere = path("/org/freedesktop/secrets/collection/backup/1");
        assert_eq!(strays(&[old.clone(), elsewhere, new.clone()], &new), [&old]);
    }

    /// The live proof: save, load back, and remove, against whatever daemon
    /// answers the session bus. Throwaway attributes, so the proof can never
    /// touch the real vault item — different keys, different search. Ignored
    /// by default because CI has no session bus; run on hardware (or in a
    /// container with the session socket mounted):
    /// `cargo test -- --ignored live_secret_service`
    #[tokio::test]
    #[ignore = "live: needs a session bus with a Secret Service behind it"]
    async fn live_secret_service_roundtrip() {
        let attributes: HashMap<String, String> =
            [("app", "kuma-live-proof"), ("account", "throwaway")]
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();

        save("kuma live proof", &attributes, b"the roundtrip bytes")
            .await
            .expect("save against the live Secret Service");
        let loaded = load(&attributes).await.expect("load against the live Secret Service");
        assert_eq!(loaded.as_deref(), Some(b"the roundtrip bytes".as_slice()));

        // oo7's migration adds attributes to an item (#43); a save must
        // still leave one item, and a load must read the newest.
        let mut migrated = attributes.clone();
        migrated.insert("xdg:schema".to_string(), "org.freedesktop.Secret.Generic".to_string());
        save("kuma live proof", &migrated, b"the migrated bytes")
            .await
            .expect("the migrated shape");
        tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
        save("kuma live proof", &attributes, b"the newer bytes").await.expect("save over it");
        let conn = connect().await.unwrap();
        assert_eq!(
            search_items(&conn, &attributes).await.unwrap().len(),
            1,
            "the save left a stray"
        );
        let loaded = load(&attributes).await.expect("load after the sweep");
        assert_eq!(loaded.as_deref(), Some(b"the newer bytes".as_slice()));

        remove(&attributes).await.expect("remove against the live Secret Service");
        let gone = load(&attributes).await.expect("load after remove");
        assert_eq!(gone, None, "the proof item survived its own delete");
    }
}
