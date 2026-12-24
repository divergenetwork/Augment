//! The MCP server at `/mcp`: the tools an agent calls.
//!
//! To add a tool: a parameters type, an entry in [`NAMES`] and in
//! [`all`], and an arm in [`answer`].

use std::sync::Arc;

use chrono::{DateTime, SecondsFormat, Utc};
use diverge_sdk::civilization::endpoints::tools::templates::Template;
use rmcp::model::{CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation, JsonObject, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use schemars::JsonSchema;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::NAME;
use crate::installed::{self, What};
use crate::state::Shared;

/// Every tool's name, in the order they are listed.
pub const NAMES: [&str; 3] = ["install", "uninstall", "list"];

/// Every member a tool template has, as it is written. One written
/// with any other is refused: a member that was misspelled is not left
/// out of the template without a word.
const MEMBERS: [&str; 10] = ["image", "extra_memory", "extra_disk", "arguments", "provider", "fuse_file_mounts", "fuse_directory_mounts", "agent_fuse_file_mounts", "agent_fuse_directory_mounts", "expose"];

/// A tool that takes nothing.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Nothing {}

/// What `install` takes: one of the two, and not both.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Install {
    /// The id of a tool template the civilization has: 64 lowercase
    /// hexadecimal characters. Not given with `template`.
    #[serde(default)]
    pub template_id: Option<String>,
    /// A tool template, written out: it is made where the civilization has
    /// none like it. Not given with `template_id`.
    #[serde(default)]
    pub template: Option<Template>,
}

/// What `uninstall` takes.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Uninstall {
    /// The tool's template, by its id, as `list` gives it.
    pub template_id: String,
}

/// Every tool, as `tools/list` states them.
///
/// A description is what an agent reads to decide whether to call the
/// tool and how: say what it does, what it answers and what it keeps.
pub fn all() -> Vec<Tool> {
    vec![
        tool::<Install>(
            "install",
            "Give the agent that calls this a tool, which it has from then on, as it has any tool: its MCP tools are there at once, named `<server>_<tool>`, where `<server>` is the name the tool's own server gives itself. \
             The tool is named one of two ways, and not both. `template_id` is the id of a tool template the civilization has, 64 lowercase hexadecimal characters. `template` is a tool template written out: `image`, its `digest` and optionally `references`, the registries that hold it; `extra_memory` and `extra_disk`, bytes beyond the image's own; and `arguments`, what the tool is made with, as its image's schema says. It may also say a `provider`, mounts and `expose`, as the civilization's own templates do. A template written out is made on the civilization where it has none like it, and found where it has: a template's id is a hash of what it says. Nothing is ever deleted. \
             Answers `template`, the id; `created`, whether a template was made; and `added`, whether the agent was given the tool now. Where the agent has a tool of that template already, `added` is false and nothing changes: the call is no failure. A tool is this tool's own, to `list` and to `uninstall`, only where this tool gave it: one the agent had already, from a person or from its own image, stays theirs. \
             It fails where `template` is no tool template, and where the civilization has no template of `template_id`.",
        ),
        tool::<Uninstall>(
            "uninstall",
            "Take off a tool this tool installed, by `template_id`, its template's id, as `list` gives it. Only what `install` gave is taken off: a tool the agent has from anyone else, or from its own image, is refused. One that someone else took off already is this tool's no longer, and is refused too. \
             The tool's MCP tools are gone from the agent at once. A tool no agent has any more is gone with its container and what it kept, which cannot be undone; its template stays on the civilization. An agent in the middle of a call into that tool keeps it: that is this tool's error, and it is asked again once the call is answered. \
             Answers `template`, the id, and `uninstalled`, true; and `still_has`, true, where the agent's image declares the same template, and so the agent has the tool still.",
        ),
        tool::<Nothing>(
            "list",
            "The tools this tool installed on the agent that calls it, and that the agent still has, as `tools`, the first installed first: each with `template`, its template's id, and `installed`, when. The tools the agent has from anyone else are not among them. One that someone took off the agent since it was installed is not listed, and is this tool's no longer. It takes no parameters.",
        ),
    ]
}

/// A time, as it is stated.
fn time(time: DateTime<Utc>) -> String {
    time.to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// What `install` is asked to install: one of the two, and not both.
/// `written` is `template` as it was written, where it was.
fn what(install: Install, written: Option<&Value>) -> Result<What, String> {
    match (install.template_id, install.template) {
        (Some(_), Some(_)) => Err("`template_id` and `template` are not given together: one names a template the civilization has, the other writes one out".to_string()),
        (None, None) => Err("one of `template_id` and `template` is given: the id of a tool template the civilization has, or a tool template written out".to_string()),
        (Some(id), None) => Ok(What::Id(id)),
        (None, Some(template)) => {
            if let Some(unknown) = written.and_then(Value::as_object).and_then(|members| members.keys().find(|member| !MEMBERS.contains(&member.as_str()))) {
                return Err(format!("`template` is no tool template: it has no member `{unknown}`. A tool template has {}", MEMBERS.map(|member| format!("`{member}`")).join(", ")));
            }
            Ok(What::Template(Box::new(template)))
        }
    }
}

/// Do what the tool `name` does with `arguments`.
async fn answer(state: &Shared, name: &str, arguments: JsonObject) -> Result<Value, String> {
    Ok(match name {
        "install" => {
            let written = arguments.get("template").cloned();
            let install = parameters::<Install>(arguments).map_err(|why| format!("{why}. `template`, where it is given, is a tool template: its `image`, `extra_memory`, `extra_disk` and `arguments` are required"))?;
            let done = installed::install(state, what(install, written.as_ref())?).await?;
            json!({ "template": done.template, "created": done.created, "added": done.added })
        }
        "uninstall" => {
            let Uninstall { template_id } = parameters(arguments)?;
            let still = installed::uninstall(state, &template_id).await?;
            let mut answer = json!({ "template": template_id.trim(), "uninstalled": true });
            if still {
                answer["still_has"] = json!(true);
            }
            answer
        }
        "list" => {
            let Nothing {} = parameters(arguments)?;
            json!({ "tools": installed::list(state).await?.iter().map(|installed| json!({ "template": installed.template, "installed": time(installed.installed) })).collect::<Vec<_>>() })
        }
        _ => return Err(format!("there is no tool named {name}")),
    })
}

/// Call the tool `name` with `arguments`. A tool's own failure is its
/// error result, for the agent to read.
async fn call(state: &Shared, name: &str, arguments: JsonObject) -> CallToolResult {
    match answer(state, name, arguments).await {
        Ok(value) => CallToolResult::structured(value),
        Err(why) => CallToolResult::error(vec![ContentBlock::text(why)]),
    }
}

/// A tool, its input schema the JSON Schema of its parameters.
fn tool<P: JsonSchema>(name: &'static str, description: &'static str) -> Tool {
    let schema = serde_json::to_value(schemars::schema_for!(P)).ok().and_then(|value| value.as_object().cloned()).unwrap_or_default();
    Tool::new(name, description, Arc::new(schema))
}

/// The call's arguments, read as the tool's parameters.
fn parameters<P: DeserializeOwned>(arguments: JsonObject) -> Result<P, String> {
    serde_json::from_value(Value::Object(arguments)).map_err(|error| format!("the parameters are not what this tool takes: {error}"))
}

/// The MCP server: one for each session the proxy opens, all sharing
/// the container's state.
#[derive(Clone)]
pub struct Server(pub Shared);

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_server_info(Implementation::new(NAME, env!("CARGO_PKG_VERSION")))
    }

    async fn list_tools(&self, _request: Option<PaginatedRequestParams>, _context: RequestContext<RoleServer>) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(all()))
    }

    async fn call_tool(&self, request: CallToolRequestParams, _context: RequestContext<RoleServer>) -> Result<CallToolResponse, ErrorData> {
        if !NAMES.contains(&request.name.as_ref()) {
            return Err(ErrorData::invalid_params(format!("there is no tool named {}", request.name), None));
        }
        Ok(CallToolResponse::from(call(&self.0, &request.name, request.arguments.clone().unwrap_or_default()).await))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::faked;
    use crate::tools::fake::id_of;

    fn object(value: Value) -> JsonObject {
        value.as_object().cloned().expect("an object")
    }

    fn written() -> Value {
        json!({ "image": { "digest": "sha256:aa", "references": [{ "registry": "registry.diverge.network", "name": "diverge/notes" }] }, "extra_memory": 0, "extra_disk": 0, "arguments": {} })
    }

    #[test]
    fn every_name_is_a_tool_and_no_description_breaks_a_line() {
        let tools = all();
        assert_eq!(tools.iter().map(|tool| tool.name.as_ref()).collect::<Vec<_>>(), NAMES);
        for tool in &tools {
            let description = tool.description.as_deref().unwrap_or_default();
            assert!(!description.is_empty() && !description.contains('\n') && !description.contains("  "), "{}: {description:?}", tool.name);
        }
    }

    #[test]
    fn every_member_a_template_has_is_one_it_may_be_written_with() {
        // The members the SDK's own template has, as its schema states them: these, and no other.
        let schema = serde_json::to_value(schemars::schema_for!(Template)).expect("JSON");
        let mut stated: Vec<&str> = schema["properties"].as_object().expect("properties").keys().map(String::as_str).collect();
        let mut members = MEMBERS.to_vec();
        stated.sort_unstable();
        members.sort_unstable();
        assert_eq!(stated, members);
        for required in ["image", "extra_memory", "extra_disk", "arguments"] {
            let mut missing = written();
            missing.as_object_mut().expect("an object").remove(required);
            assert!(serde_json::from_value::<Template>(missing).is_err(), "{required}");
        }
    }

    #[test]
    fn a_tool_is_named_by_an_id_or_by_a_template_and_not_both() {
        let asked = |value: Value| {
            let written = value.get("template").cloned();
            serde_json::from_value::<Install>(value).map_err(|error| error.to_string()).and_then(|install| what(install, written.as_ref()))
        };
        assert_eq!(asked(json!({ "template_id": "ab" })), Ok(What::Id("ab".to_string())));
        assert!(matches!(asked(json!({ "template": written() })), Ok(What::Template(_))));
        assert!(asked(json!({})).expect_err("neither").contains("one of"));
        assert!(asked(json!({ "template_id": "ab", "template": written() })).expect_err("both").contains("not given together"));
        // What is no template: a member missing, and a member it has none of.
        assert!(asked(json!({ "template": { "image": { "digest": "sha256:aa" } } })).is_err());
        let mut misspelled = written();
        misspelled["extra_memroy"] = json!(1024);
        assert!(asked(json!({ "template": misspelled })).expect_err("misspelled").contains("no member `extra_memroy`"));
        assert!(asked(json!({ "template_id": "ab", "agent": "main" })).is_err());
    }

    #[tokio::test]
    async fn the_tools_install_list_and_uninstall() {
        let (state, fake) = faked();
        let called = |name: &'static str, arguments: Value| {
            let state = state.clone();
            async move { answer(&state, name, object(arguments)).await }
        };
        assert_eq!(called("list", json!({})).await, Ok(json!({ "tools": [] })));
        let id = id_of(&serde_json::from_value(written()).expect("a template"));
        assert_eq!(called("install", json!({ "template": written() })).await, Ok(json!({ "template": id, "created": true, "added": true })));
        assert_eq!(called("install", json!({ "template_id": id })).await, Ok(json!({ "template": id, "created": false, "added": false })));
        let listed = called("list", json!({})).await.expect("a list");
        assert_eq!(listed["tools"][0]["template"], json!(id));
        assert!(listed["tools"][0]["installed"].as_str().is_some_and(|installed| installed.ends_with('Z')) && listed["tools"].as_array().is_some_and(|tools| tools.len() == 1));
        // A template that is none, and an id the civilization has no template of.
        assert!(called("install", json!({ "template": { "digest": "sha256:aa" } })).await.expect_err("no template").contains("is a tool template"));
        assert!(called("install", json!({ "template_id": "cd".repeat(32) })).await.expect_err("no such id").contains("has no tool template of the id"));
        assert_eq!(called("uninstall", json!({ "template_id": id })).await, Ok(json!({ "template": id, "uninstalled": true })));
        assert!(called("uninstall", json!({ "template_id": id })).await.is_err());
        assert_eq!(*fake.changes.lock().expect("changes"), [format!("+{id}"), format!("-{id}")]);
        // A parameter no tool takes is refused.
        assert!(called("list", json!({ "all": true })).await.is_err() && called("uninstall", json!({})).await.is_err());
    }
}
