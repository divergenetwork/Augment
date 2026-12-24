//! `POST /register`: the registration, once, and what the tool asks of
//! the civilization.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use diverge_sdk::container_proxy::inside::register::request::Request;
use diverge_sdk::container_proxy::inside::register::response::Response;
use diverge_sdk::civilization::key;
use diverge_sdk::shared::containers::request::Which;
use diverge_sdk::shared::permission::{Grant, Reach, agents, civilizations, tools_templates, volumes};
use serde_json::{Value, json};

use crate::arguments::Arguments;
use crate::state::Shared;

/// What the tool asks of the civilization, and nothing else:
///
/// 1. **To make a tool template**, which is what installing a tool
///    from a template written out begins with.
/// 2. **To give the agent that has it any tool template, and to take
///    one from it.** Only that agent: it gives nothing to any other,
///    and takes nothing from any other.
/// 3. **To read the agent that has it**, which is how it knows which
///    tools the agent lists: see [`installed`](crate::installed).
/// 4. **To mount any volume.** A template that mounts a volume is made
///    only by one who may mount it.
/// 5. **To have any civilization it has a record of serve a request.** A
///    template that mounts a volume of another civilization's is made only
///    by one who may use that civilization. The program uses it for nothing
///    else, and the leave itself is wider than that use.
///
/// It asks to delete nothing, and for nothing over any other agent.
fn permissions() -> Vec<Grant> {
    vec![
        Grant::ToolsTemplates(tools_templates::Permission::Make(vec![tools_templates::Make::Create])),
        Grant::ToolsTemplates(tools_templates::Permission::Attach { actions: vec![tools_templates::Attach::Attach, tools_templates::Attach::Detach], within: tools_templates::Within::Any, agents: agents::Within::Attached }),
        Grant::Agents(agents::Permission::Over { actions: vec![agents::Over::Get], within: agents::Within::Attached }),
        Grant::Volumes(volumes::Permission::Over { actions: vec![volumes::Over::Mount], within: Reach::Any }),
        Grant::Civilizations(civilizations::Permission::Over { actions: vec![civilizations::Over::Relay], within: Reach::Any }),
    ]
}

/// The agent a registration says this tool is of: the one it installs
/// tools on. Its image's scope is `instance`, so the civilization registers
/// every tool of it with an agent as its owner, and the other arm is
/// never taken: it is there because the owner is read from a value
/// that has other shapes.
fn own(request: &Request) -> Result<key::Agent, String> {
    match &request.which {
        Which::Owner(key::Owner::Agent(agent)) => Ok(agent.clone()),
        _ => Err("Augment is one agent's own, and this registration names no agent as its owner".to_string()),
    }
}

/// `POST /register`. The rules:
///
/// 1. Arguments that are not [`Arguments`] are `400`, with why: this
///    is the only check of them there is, and what it says is what a
///    person reads as the tool's start error.
/// 2. A registration that names no agent as its owner is `400`: see
///    [`own`].
/// 3. A second registration is `409`, whatever it carries.
/// 4. Otherwise `200`, with [`permissions`]. This tool declares no
///    tools of its own.
pub async fn register(State(state): State<Shared>, Json(request): Json<Request>) -> Result<(StatusCode, Json<Response>), (StatusCode, Json<Value>)> {
    // Rule 1.
    serde_json::from_value::<Arguments>(request.arguments.clone()).map_err(|error| (StatusCode::BAD_REQUEST, Json(json!({ "kind": "arguments", "error": error.to_string() }))))?;
    // Rule 2.
    let own = own(&request).map_err(|why| (StatusCode::BAD_REQUEST, Json(json!({ "kind": "owner", "error": why }))))?;
    // Rule 3.
    if state.own.set(own).is_err() {
        return Err((StatusCode::CONFLICT, Json(json!({ "kind": "registered", "error": "already registered, and it never changes" }))));
    }
    // Rule 4.
    Ok((StatusCode::OK, Json(Response { dependencies: Vec::new(), permissions: permissions() })))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The whole of what the tool asks for, written out.
    #[test]
    fn the_tool_asks_for_these_five_and_nothing_else() {
        assert_eq!(
            serde_json::to_value(permissions()).expect("the grants are JSON"),
            json!([
                { "tools_templates": ["create"] },
                // Any tool template, and only the agent that has this tool.
                { "tools_templates": { "actions": ["attach", "detach"], "within": "any", "agents": "attached" } },
                { "agents": { "actions": ["get"], "within": "attached" } },
                { "volumes": { "actions": ["mount"], "within": "any" } },
                { "civilizations": { "actions": ["relay"], "within": "any" } },
            ])
        );
        // It deletes nothing, and changes no agent but in the tools it has.
        let asked = serde_json::to_string(&permissions()).expect("JSON");
        for never in ["delete", "edit", "exec", "message"] {
            assert!(!asked.contains(never), "{never}");
        }
    }

    fn registration(which: Value) -> Request {
        let mut request = json!({ "arguments": {}, "template": "77aa", "image": { "digest": "sha256:0000000000000000000000000000000000000000000000000000000000000000", "references": [] }, "kind": "tool" });
        request.as_object_mut().expect("an object").extend(which.as_object().expect("an object").clone());
        serde_json::from_value(request).expect("a registration")
    }

    #[test]
    fn the_tool_is_one_agents_own() {
        let agent = own(&registration(json!({ "owner": { "agent": { "template": "9f2c", "index": 2, "name": "helper" } } }))).expect("an agent's");
        assert_eq!((agent.template.as_str(), agent.index), ("9f2c", 2));
        assert!(own(&registration(json!({ "owner": "template" }))).is_err());
    }
}
