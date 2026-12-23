//! What every door of the program shares.

use std::sync::{Arc, OnceLock};

use diverge_sdk::container_proxy::inside::Client;
use diverge_sdk::civilization::key;
use tokio::sync::Mutex;

use crate::store::Store;
use crate::tools::Tools;

/// The container's own: its client of the proxy beside it, the civilization
/// it asks, its database, and the agent it is of.
#[derive(Default)]
pub struct State {
    /// The proxy, as one client: the civilization and Postgres.
    pub client: Client,
    /// What the tools are asked of: the civilization, over a connection kept.
    pub tools: Tools,
    /// The tools Augment installed.
    pub store: Store,
    /// The agent this tool is of, from its registration: the one it
    /// installs tools on.
    pub own: OnceLock<key::Agent>,
    /// Held by whichever call is installing, uninstalling or listing:
    /// one thing is done at a time.
    pub turn: Mutex<()>,
}

/// The state, shared.
pub type Shared = Arc<State>;

/// A tool whose civilization is a fake and whose database is in memory, for
/// a test, of the agent 2 of the template `aa11`: the tool, and the
/// fake.
#[cfg(test)]
pub fn faked() -> (Shared, Arc<crate::tools::fake::Fake>) {
    let fake = Arc::new(crate::tools::fake::Fake::default());
    let state = Arc::new(State { tools: Tools::of(fake.clone()), store: Store::memory(), ..State::default() });
    let own = serde_json::from_value(serde_json::json!({ "template": "aa11", "index": 2, "name": "main" })).expect("an agent");
    state.own.set(own).expect("set once");
    (state, fake)
}
