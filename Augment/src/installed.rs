//! Installing a tool on the agent, taking one off, and listing: what
//! Augment did, and what is Augment's.
//!
//! The rules:
//!
//! 1. **A tool is installed by its template's id, or by a template
//!    written out.** One written out is made on the civilization where it
//!    has none like it, and found where it has: see
//!    [`tools`](crate::tools). Augment makes templates, and never
//!    deletes one.
//! 2. **A tool is Augment's where Augment gave it to the agent**, and
//!    only then. What the agent has from anyone else, or from its own
//!    image, is never Augment's: installing it again goes through, and
//!    changes nothing.
//! 3. **Only what is Augment's is listed, and only that is taken
//!    off.**
//! 4. **What is Augment's is kept in the database, and checked against
//!    the agent before anything is done**: [`checked`]. Anyone may
//!    take a tool off an agent, Augment's among them. One the agent no
//!    longer lists is forgotten then, and is Augment's no longer.
//! 5. **A tool is kept as Augment's before the agent is given it**,
//!    and forgotten again where it could not be given. One kept by a
//!    container that stopped between the two is a tool the agent does
//!    not list, which the next check forgets.
//! 6. **Where the agent cannot be read, nothing is forgotten**, and
//!    nothing is done.
//! 7. **One thing is done at a time.** A second call waits for the
//!    first, so that what is checked is what is acted on.

use diverge_sdk::civilization::endpoints::tools::templates::Template;
use diverge_sdk::civilization::key;

use crate::state::Shared;
use crate::store::Installed;
use crate::tools::{Had, Refused};

/// What a tool is installed by: rule 1.
#[derive(Debug, Clone, PartialEq)]
pub enum What {
    /// A template the civilization has, by its id.
    Id(String),
    /// A template written out.
    Template(Box<Template>),
}

/// What an install came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    /// The template, by id.
    pub template: String,
    /// Whether a template was made, and was not there before.
    pub created: bool,
    /// Whether the agent was given the tool now. It was not where it
    /// had it already.
    pub added: bool,
}

/// Whether `id` reads as a template's id: 64 lowercase hexadecimal
/// characters.
pub fn is_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// That `id` is no template's id.
fn not_an_id(id: &str) -> String {
    format!("`template_id` is a tool template's id, 64 lowercase hexadecimal characters, and {id:?} is not: the civilization has no template of it")
}

/// The agent this tool is of.
fn own(state: &Shared) -> Result<&key::Agent, String> {
    state.own.get().ok_or_else(|| "the tool is not registered yet, so it has no agent".to_string())
}

/// The agent's tools, and what is Augment's among them, each thing of
/// Augment's that the agent no longer lists forgotten: rules 4 and 6.
async fn checked(state: &Shared, agent: &key::Agent) -> Result<(Had, Vec<Installed>), String> {
    // Rule 6: read first, and nothing forgotten where it cannot be.
    let had = state.tools.had(&state.client, agent).await?;
    let mut mine = Vec::new();
    for installed in state.store.all(&state.client).await? {
        match had.listed.contains(&installed.template) {
            true => mine.push(installed),
            false => state.store.forget(&state.client, &installed.template).await?,
        }
    }
    Ok((had, mine))
}

/// `install`: rules 1, 2 and 5.
pub async fn install(state: &Shared, what: What) -> Result<Done, String> {
    let _turn = state.turn.lock().await;
    let agent = own(state)?;
    let (had, _) = checked(state, agent).await?;
    let (template, created) = match what {
        What::Id(id) => {
            let id = id.trim().to_string();
            if !is_id(&id) {
                return Err(not_an_id(&id));
            }
            (id, false)
        }
        What::Template(template) => state.tools.make(&state.client, *template).await?,
    };
    // Rule 2: what the agent has already is left as it is, whoever gave it.
    if had.has(&template) {
        return Ok(Done { template, created, added: false });
    }
    // Rule 5.
    state.store.keep(&state.client, &template).await?;
    if let Err(refused) = state.tools.give(&state.client, agent, &template).await {
        let _ = state.store.forget(&state.client, &template).await;
        return Err(match refused {
            Refused::NoTemplate => format!("the civilization has no tool template of the id {template}: nothing was installed. A template is made by giving `template`, written out, in place of `template_id`"),
            other => format!("the tool was not installed: {other}"),
        });
    }
    Ok(Done { template, created, added: true })
}

/// `uninstall`: rule 3. Whether the agent has the tool still, which it
/// does where its image declares the same template.
pub async fn uninstall(state: &Shared, id: &str) -> Result<bool, String> {
    let _turn = state.turn.lock().await;
    let agent = own(state)?;
    let id = id.trim();
    if !is_id(id) {
        return Err(not_an_id(id));
    }
    let (had, mine) = checked(state, agent).await?;
    if !mine.iter().any(|installed| installed.template == id) {
        return Err(format!("Augment did not install a tool of the template {id}, or it was taken off since: it takes off only what it installed, and `list` lists that"));
    }
    match state.tools.take(&state.client, agent, id).await {
        Ok(()) => {}
        Err(refused) => return Err(format!("the tool was not uninstalled: {refused}. Nothing was done")),
    }
    state.store.forget(&state.client, id).await?;
    Ok(had.declared.iter().any(|declared| declared == id))
}

/// `list`: rules 3 and 4.
pub async fn list(state: &Shared) -> Result<Vec<Installed>, String> {
    let _turn = state.turn.lock().await;
    let agent = own(state)?;
    Ok(checked(state, agent).await?.1)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;

    use super::*;
    use crate::state::faked;
    use crate::tools::fake::{Fake, id_of};

    /// A tool template of the image `digest`.
    fn template(digest: &str) -> Template {
        serde_json::from_value(json!({ "image": { "digest": digest }, "extra_memory": 0, "extra_disk": 0, "arguments": {} })).expect("a template")
    }

    fn written(digest: &str) -> What {
        What::Template(Box::new(template(digest)))
    }

    /// The templates Augment holds as its own, as kept.
    fn kept(state: &Shared) -> Vec<String> {
        state.store.held().installed.iter().map(|installed| installed.template.clone()).collect()
    }

    fn listed(fake: &Arc<Fake>) -> Vec<String> {
        fake.listed.lock().expect("listed").clone()
    }

    #[test]
    fn an_id_is_sixty_four_lowercase_hexadecimal_characters() {
        assert!(is_id(&"ab".repeat(32)) && is_id(&"0".repeat(64)));
        for wrong in ["", "abc", &"AB".repeat(32), &"ab".repeat(33), &"zz".repeat(32), "sha256:ab"] {
            assert!(!is_id(wrong), "{wrong}");
        }
    }

    #[tokio::test]
    async fn a_tool_is_installed_by_a_template_written_out_made_where_there_is_none() {
        let (state, fake) = faked();
        let id = id_of(&template("sha256:aa"));
        assert_eq!(install(&state, written("sha256:aa")).await, Ok(Done { template: id.clone(), created: true, added: true }));
        assert_eq!((listed(&fake), kept(&state)), (vec![id.clone()], vec![id.clone()]));
        // The same template is the same id: found, nothing made, and the agent has it already.
        assert_eq!(install(&state, written("sha256:aa")).await, Ok(Done { template: id.clone(), created: false, added: false }));
        assert_eq!(*fake.changes.lock().expect("changes"), [format!("+{id}")]);
        // One the civilization has already, from anyone: found, and given.
        let other = template("sha256:bb");
        fake.make(other.clone()).expect("made by someone else");
        assert_eq!(install(&state, written("sha256:bb")).await, Ok(Done { template: id_of(&other), created: false, added: true }));
        assert_eq!(list(&state).await.expect("listed").iter().map(|installed| installed.template.clone()).collect::<Vec<_>>(), [id, id_of(&other)]);
    }

    #[tokio::test]
    async fn a_tool_is_installed_by_an_id_the_civilization_has_a_template_of_and_by_no_other() {
        let (state, fake) = faked();
        let (id, _) = fake.make(template("sha256:aa")).expect("made");
        assert_eq!(install(&state, What::Id(format!("  {id} "))).await, Ok(Done { template: id.clone(), created: false, added: true }));
        assert_eq!(kept(&state), std::slice::from_ref(&id));
        // An id the civilization has no template of: refused, and nothing kept of it.
        let unknown = "cd".repeat(32);
        let refused = install(&state, What::Id(unknown.clone())).await.expect_err("no such template");
        assert!(refused.contains("has no tool template of the id") && refused.contains("nothing was installed"), "{refused}");
        assert_eq!((kept(&state), listed(&fake)), (vec![id.clone()], vec![id.clone()]));
        // What is no id at all is refused before the civilization is asked to give anything.
        assert!(install(&state, What::Id("my-tool".to_string())).await.expect_err("not an id").contains("is not"));
        assert_eq!(fake.changes.lock().expect("changes").len(), 1);
    }

    #[tokio::test]
    async fn what_the_agent_has_from_anyone_else_goes_through_and_is_not_augments() {
        let (state, fake) = faked();
        let (given, _) = fake.make(template("sha256:aa")).expect("made");
        let (declared, _) = fake.make(template("sha256:bb")).expect("made");
        // A person listed one on the agent, and its image declares another.
        fake.listed.lock().expect("listed").push(given.clone());
        fake.declared.lock().expect("declared").push(declared.clone());
        for id in [&given, &declared] {
            assert_eq!(install(&state, What::Id(id.clone())).await, Ok(Done { template: id.clone(), created: false, added: false }));
        }
        // Nothing was changed, nothing is Augment's, and neither is taken off by it.
        assert!(fake.changes.lock().expect("changes").is_empty() && kept(&state).is_empty());
        assert_eq!(list(&state).await, Ok(Vec::new()));
        for id in [&given, &declared] {
            assert!(uninstall(&state, id).await.expect_err("not Augment's").contains("Augment did not install"));
        }
        assert_eq!(listed(&fake), [given]);
    }

    #[tokio::test]
    async fn only_what_augment_installed_is_taken_off() {
        let (state, fake) = faked();
        let (mine, _) = fake.make(template("sha256:aa")).expect("made");
        install(&state, What::Id(mine.clone())).await.expect("installed");
        // In the middle of a call into it: refused by the civilization, and nothing changes.
        *fake.refusal.lock().expect("refusal") = Some(Refused::Active);
        let refused = uninstall(&state, &mine).await.expect_err("active");
        assert!(refused.contains("unanswered") && refused.contains("Nothing was done"), "{refused}");
        assert_eq!((kept(&state), listed(&fake)), (vec![mine.clone()], vec![mine.clone()]));
        // Then it is taken off, and forgotten; the template is left.
        assert_eq!(uninstall(&state, &mine).await, Ok(false));
        assert!(kept(&state).is_empty() && listed(&fake).is_empty() && fake.templates.lock().expect("templates").contains(&mine));
        assert!(uninstall(&state, &mine).await.is_err());
        // One the agent's image declares too is taken off the list, and the agent has the tool still.
        install(&state, What::Id(mine.clone())).await.expect("installed");
        fake.declared.lock().expect("declared").push(mine.clone());
        assert_eq!(uninstall(&state, &mine).await, Ok(true));
        assert!(uninstall(&state, "not-an-id").await.expect_err("not an id").contains("is not"));
    }

    #[tokio::test]
    async fn a_tool_of_augments_taken_off_from_outside_is_augments_no_longer() {
        let (state, fake) = faked();
        let (first, _) = fake.make(template("sha256:aa")).expect("made");
        let (second, _) = fake.make(template("sha256:bb")).expect("made");
        install(&state, What::Id(first.clone())).await.expect("installed");
        install(&state, What::Id(second.clone())).await.expect("installed");
        // Someone takes one of them off the agent, with no word to Augment.
        fake.listed.lock().expect("listed").retain(|id| *id != first);
        // It is gone from the list, forgotten, and cannot be uninstalled.
        assert_eq!(list(&state).await.expect("listed").iter().map(|installed| installed.template.clone()).collect::<Vec<_>>(), std::slice::from_ref(&second));
        assert_eq!(kept(&state), std::slice::from_ref(&second));
        assert!(uninstall(&state, &first).await.expect_err("gone").contains("taken off since"));
        // Someone puts it back: it is theirs now, and installing it changes nothing.
        fake.listed.lock().expect("listed").push(first.clone());
        assert_eq!(install(&state, What::Id(first.clone())).await, Ok(Done { template: first.clone(), created: false, added: false }));
        assert_eq!(kept(&state), [second]);
        assert!(uninstall(&state, &first).await.is_err());
    }

    #[tokio::test]
    async fn what_was_kept_and_never_given_is_forgotten_at_the_next_check() {
        let (state, fake) = faked();
        let (id, _) = fake.make(template("sha256:aa")).expect("made");
        // As a container that stopped between keeping and giving leaves it.
        state.store.held().installed.push(Installed { template: id.clone(), installed: chrono::Utc::now() });
        assert_eq!(list(&state).await, Ok(Vec::new()));
        assert!(kept(&state).is_empty());
        // And it is installed as anything is.
        assert_eq!(install(&state, What::Id(id.clone())).await, Ok(Done { template: id, created: false, added: true }));
    }

    #[tokio::test]
    async fn where_the_agent_cannot_be_read_nothing_is_forgotten_and_nothing_done() {
        let (state, fake) = faked();
        let (id, _) = fake.make(template("sha256:aa")).expect("made");
        install(&state, What::Id(id.clone())).await.expect("installed");
        *fake.unreadable.lock().expect("unreadable") = true;
        assert!(list(&state).await.is_err() && uninstall(&state, &id).await.is_err() && install(&state, written("sha256:bb")).await.is_err());
        assert_eq!((kept(&state), fake.changes.lock().expect("changes").len()), (vec![id.clone()], 1));
        // Nor where what is kept cannot be: a tool is not given that could not be kept as Augment's.
        *fake.unreadable.lock().expect("unreadable") = false;
        state.store.held().broken = true;
        assert!(install(&state, written("sha256:bb")).await.is_err());
        assert_eq!(listed(&fake), [id]);
    }

    #[tokio::test]
    async fn a_tool_the_civilization_would_not_give_is_not_kept() {
        let (state, fake) = faked();
        let (id, _) = fake.make(template("sha256:aa")).expect("made");
        *fake.refusal.lock().expect("refusal") = Some(Refused::Forbidden);
        assert!(install(&state, What::Id(id.clone())).await.expect_err("forbidden").contains("was not installed"));
        assert!(kept(&state).is_empty() && listed(&fake).is_empty());
    }
}
