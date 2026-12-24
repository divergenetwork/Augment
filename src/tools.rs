//! The civilization, as this tool asks of it: a tool template made, the
//! tools its agent has read, and one given to the agent or taken from
//! it.
//!
//! The rules:
//!
//! 1. **A template is named by what it says.** Its id is a hash of it,
//!    so making one the civilization has already makes nothing, and answers
//!    the same id. The civilization says which it was.
//! 2. **An agent has a tool two ways**: its record lists the tool's
//!    template, or its image declares it. Only what its record lists
//!    is given and taken here.
//! 3. **Giving and taking are a change to what the agent's record
//!    lists**, of one template, by its id. The civilization judges it by
//!    this tool's leave to give and take tools, so the agent is
//!    changed in or out of a run alike.
//! 4. **What the civilization would not do is said as it said it**: see
//!    [`Refused`].

use diverge_sdk::container_proxy::inside::Client;
use diverge_sdk::civilization::endpoints::agents;
use diverge_sdk::civilization::endpoints::tools::templates::{self, Template};
use diverge_sdk::civilization::key;
use diverge_sdk::civilization::patch::Operation;
use diverge_sdk::civilization::reference;

use crate::civilization::Civilization;

/// The tools an agent has: rule 2.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Had {
    /// The templates its record lists, by id.
    pub listed: Vec<String>,
    /// The templates its image declares, by id.
    pub declared: Vec<String>,
}

impl Had {
    /// Whether the agent has a tool of the template `id`, either way.
    pub fn has(&self, id: &str) -> bool {
        self.listed.iter().chain(&self.declared).any(|had| had == id)
    }
}

/// What giving the agent a tool, or taking one, came to, where it was
/// not done: rule 4.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The agent has a call or a read into that tool unanswered: the
    /// civilization takes no tool from an agent in the middle of one.
    Active,
    /// The civilization does not let this tool do it.
    Forbidden,
    /// The civilization has no tool template of that id.
    NoTemplate,
    /// The civilization has no such agent.
    NoAgent,
    /// Anything else, in the civilization's words.
    Failed(String),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::Active => f.write_str("the agent has a call or a read into that tool unanswered, and a tool is not taken from an agent in the middle of one: ask again once it is answered"),
            Refused::Forbidden => f.write_str("the civilization does not let this tool give its agent that tool, or take it"),
            Refused::NoTemplate => f.write_str("the civilization has no tool template of that id"),
            Refused::NoAgent => f.write_str("the civilization has no record of the agent this tool is of"),
            Refused::Failed(why) => f.write_str(why),
        }
    }
}

/// How a request names the agent.
fn named(agent: &key::Agent) -> reference::Agent {
    reference::Agent::TemplateIndex { template: agent.template.clone(), index: agent.index }
}

/// The path of the tool template `id` among an agent's `tools`.
fn path(id: &str) -> String {
    format!("/tools/{id}")
}

/// What the tools are asked of: the civilization, or in a test, a fake.
#[derive(Default)]
pub struct Tools {
    /// The civilization, over the connection kept.
    civilization: Civilization,
    /// A fake, which a test plays the civilization's part through: asked in
    /// the civilization's place, where there is one.
    #[cfg(test)]
    fake: Option<std::sync::Arc<fake::Fake>>,
}

impl Tools {
    /// Make the template, or find it made: rule 1. Its id, and whether
    /// it was new.
    pub async fn make(&self, client: &Client, template: Template) -> Result<(String, bool), String> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return fake.make(template);
        }
        use templates::create::client::execute::execute;
        use templates::create::client::request::Frame as Request;
        use templates::create::server::response::Frame as Answer;
        let request = Request { template, relay: None };
        let answered = self
            .civilization
            .open(client, "the tool template", |handle| {
                let request = request.clone();
                async move { execute(&handle, &request).await }
            })
            .await?;
        match answered {
            Answer::Created(id) => Ok((id, true)),
            Answer::Exists(id) => Ok((id, false)),
            Answer::Forbidden => Err("the civilization does not let this tool make that tool template: it mounts a volume, or names a civilization, that this tool may not use".to_string()),
            Answer::Error(error) => Err(format!("the civilization did not make the tool template: {}", error.0)),
        }
    }

    /// The tools `agent` has: rule 2.
    pub async fn had(&self, client: &Client, agent: &key::Agent) -> Result<Had, String> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return fake.had();
        }
        use agents::get::client::execute::execute;
        use agents::get::client::request::Frame as Request;
        use agents::get::server::response::Frame as Answer;
        let request = Request { agent: named(agent), relay: None };
        let answered = self
            .civilization
            .open(client, "the agent", |handle| {
                let request = request.clone();
                async move { execute(&handle, &request).await }
            })
            .await?;
        match answered {
            Answer::Found(agents::list::server::response::Item::Agent(record)) => Ok(Had { listed: record.tools.into_keys().collect(), declared: record.dependencies }),
            // An agent deleted, still held elsewhere, is not had.
            Answer::Found(agents::list::server::response::Item::Deleted(_)) | Answer::NotFound => Err("the civilization has no record of the agent this tool is of".to_string()),
            Answer::Forbidden => Err("the civilization does not let this tool read the agent it is of".to_string()),
            Answer::Error(error) => Err(format!("the civilization could not read the agent: {}", error.0)),
        }
    }

    /// One change to the tools the record of `agent` lists, of the
    /// tool template `id`: rules 3 and 4.
    async fn change(&self, client: &Client, agent: &key::Agent, id: &str, operation: Operation) -> Result<(), Refused> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return fake.change(id, &operation);
        }
        use agents::edit::client::execute::execute;
        use agents::edit::client::request::Frame as Request;
        use agents::edit::server::response::{Frame as Answer, ToolRefusal};
        let request = Request { agent: named(agent), patch: vec![operation], relay: None };
        let answered = self
            .civilization
            .open(client, "the agent", |handle| {
                let request = request.clone();
                async move { execute(&handle, &request).await }
            })
            .await
            .map_err(Refused::Failed)?;
        match answered {
            Answer::Edited => Ok(()),
            Answer::PartlyEdited { failed } => Err(match failed.into_iter().find(|failure| failure.template == id).map(|failure| failure.reason) {
                Some(ToolRefusal::Active) => Refused::Active,
                Some(ToolRefusal::Forbidden) => Refused::Forbidden,
                Some(ToolRefusal::NotFound) => Refused::NoTemplate,
                Some(ToolRefusal::Error(error)) => Refused::Failed(error.0.to_string()),
                None => Refused::Failed("the civilization did not say what came of it".to_string()),
            }),
            Answer::NotFound => Err(Refused::NoAgent),
            Answer::Forbidden => Err(Refused::Forbidden),
            Answer::Active => Err(Refused::Active),
            Answer::InUse => Err(Refused::Failed("the civilization says a name is taken, and no name was given".to_string())),
            Answer::Error(error) => Err(Refused::Failed(error.0.to_string())),
        }
    }

    /// Give `agent` the tool of the template `id`: its record lists it
    /// from now on, and the tool is there.
    pub async fn give(&self, client: &Client, agent: &key::Agent, id: &str) -> Result<(), Refused> {
        self.change(client, agent, id, Operation::Add { path: path(id), value: serde_json::json!({}) }).await
    }

    /// Take the tool of the template `id` from `agent`: its record
    /// lists it no more, and a tool nothing has is gone.
    pub async fn take(&self, client: &Client, agent: &key::Agent, id: &str) -> Result<(), Refused> {
        self.change(client, agent, id, Operation::Remove { path: path(id) }).await
    }
}

/// The civilization's part, played by a test.
#[cfg(test)]
pub mod fake {
    use std::collections::BTreeSet;
    use std::hash::{Hash as _, Hasher as _};
    use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

    use super::*;

    /// A civilization with one agent, whose tools the test sets and reads,
    /// and the tool templates it has.
    #[derive(Default)]
    pub struct Fake {
        /// The templates the civilization has, by id.
        pub templates: Mutex<BTreeSet<String>>,
        /// What the agent's record lists.
        pub listed: Mutex<Vec<String>>,
        /// What the agent's image declares.
        pub declared: Mutex<Vec<String>>,
        /// What the next change is refused with, where it is to be.
        pub refusal: Mutex<Option<Refused>>,
        /// Whether the agent's record cannot be read.
        pub unreadable: Mutex<bool>,
        /// Every change made, in order: `+id` and `-id`.
        pub changes: Mutex<Vec<String>>,
    }

    fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The id the fake names a template by: the same for the same
    /// template, and 64 hexadecimal characters, as the civilization's is.
    pub fn id_of(template: &Template) -> String {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        serde_json::to_string(template).expect("JSON").hash(&mut hasher);
        format!("{:016x}", hasher.finish()).repeat(4)
    }

    impl Tools {
        /// What asks `fake`, and no civilization.
        pub fn of(fake: Arc<Fake>) -> Tools {
            Tools { fake: Some(fake), ..Tools::default() }
        }
    }

    impl Fake {
        /// Make a template, or find it made.
        pub fn make(&self, template: Template) -> Result<(String, bool), String> {
            let id = id_of(&template);
            let created = held(&self.templates).insert(id.clone());
            Ok((id, created))
        }

        /// The agent's tools, or that they cannot be read.
        pub fn had(&self) -> Result<Had, String> {
            if *held(&self.unreadable) {
                return Err("the civilization could not read the agent: it is not there".to_string());
            }
            Ok(Had { listed: held(&self.listed).clone(), declared: held(&self.declared).clone() })
        }

        /// One change, or its refusal: a template the civilization has none
        /// of is not given.
        pub fn change(&self, id: &str, operation: &Operation) -> Result<(), Refused> {
            if let Some(refused) = held(&self.refusal).take() {
                return Err(refused);
            }
            let mut listed = held(&self.listed);
            match operation {
                Operation::Add { .. } => {
                    if !held(&self.templates).contains(id) {
                        return Err(Refused::NoTemplate);
                    }
                    if !listed.iter().any(|had| had == id) {
                        listed.push(id.to_string());
                    }
                    held(&self.changes).push(format!("+{id}"));
                }
                Operation::Remove { .. } => {
                    listed.retain(|had| had != id);
                    held(&self.changes).push(format!("-{id}"));
                }
                _ => return Err(Refused::Failed("a change this tool does not make".to_string())),
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_tool_is_given_and_taken_by_its_templates_id_among_the_agents_tools() {
        assert_eq!(path("abc"), "/tools/abc");
        assert_eq!(serde_json::to_value(Operation::Add { path: path("abc"), value: json!({}) }).expect("JSON"), json!({ "op": "add", "path": "/tools/abc", "value": {} }));
        assert_eq!(serde_json::to_value(Operation::Remove { path: path("abc") }).expect("JSON"), json!({ "op": "remove", "path": "/tools/abc" }));
        let agent: key::Agent = serde_json::from_value(json!({ "template": "aa11", "index": 2, "name": "main" })).expect("an agent");
        // The agent is named by its template and its number, never by a name that may change.
        assert_eq!(serde_json::to_value(named(&agent)).expect("JSON"), json!({ "template": "aa11", "index": 2 }));
    }

    #[test]
    fn an_agent_has_what_its_record_lists_and_what_its_image_declares() {
        let had = Had { listed: vec!["cd".to_string()], declared: vec!["ef".to_string()] };
        assert!(had.has("cd") && had.has("ef") && !had.has("gh"));
        assert!(Refused::Active.to_string().contains("unanswered") && Refused::NoTemplate.to_string().contains("no tool template"));
    }
}
