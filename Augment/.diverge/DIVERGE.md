---
{
  "type": "tool",
  "name": "augment",
  "description": "Lets an agent give itself tools: it installs one by its template, and takes off again what it installed.",
  "schema": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "title": "Arguments",
    "description": "Augment takes no arguments: `{}`. Any member is refused.",
    "type": "object",
    "additionalProperties": false
  },
  "memory": 134217728,
  "disk": 268435456,
  "mode": "lazy",
  "scope": "instance"
}
---
# Augment

Lets an agent give itself tools. The agent installs a tool on itself,
by a tool template's id or by a whole template, and takes off again
what it installed.

It has not been run against a live civilization yet.

## Before you start

**An agent with Augment can come to have any tool.** It may install
any tool template your civilization has, and make a template of any tool
image. Give Augment only to an agent you would give every tool to.

## Setting it up

```bash
diverge run tools templates create '{
  "image": {"digest": "sha256:<this image's digest>",
            "references": [{"registry": "registry.diverge.network", "name": "diverge/augment"}]},
  "extra_memory": 0,
  "extra_disk": 0,
  "arguments": {}
}'
# {"created":"<tool template id>"}
diverge run agents edit '{"agent":{"name":"<agent>"},"patch":[{"op":"add","path":"/tools/<tool template id>","value":{}}]}'
```

It takes no arguments, so every agent given this image has the same
tool template, and an Augment of its own.

## What an agent does with it

An agent sees each tool as `augment_<name>`.

| tool | what it does |
|---|---|
| `install` | gives the agent a tool, by a tool template's id or by a template written out |
| `uninstall` | takes off a tool it installed |
| `list` | the tools it installed that the agent still has |

A tool the agent installs is on the agent's record, as one you give it
with `agents edit` is, and the agent has it at once.

- **A template written out is created on your civilization** where there is
  none like it. Augment never deletes a template: one the agent made
  stays until you delete it.
- **Augment takes off only what it installed.** A tool you gave the
  agent, or one the agent's image declares, is not listed by it and is
  not uninstalled by it.
- **You may take off a tool it installed**, with `agents edit`. Augment
  then no longer lists it.
- **Uninstalling a tool no other agent has deletes it**, with what it
  kept.

## What it is allowed to do

- To create tool templates.
- To give the agent that has it any tool template on the civilization, and
  to take one off it. It changes no other agent.
- To read that agent's record.
- To mount any volume, and to use any record of another civilization
  (`relay`). A template that mounts a volume, or a volume of another
  civilization's, is created only by one allowed both. Augment uses them for
  nothing else.

It deletes nothing.

## What it keeps

Which tools it installed, for as long as the agent has Augment. Take
Augment off the agent and that is gone: the tools it installed stay on
the agent, and are taken off with `agents edit`.

## If it does not work

| what you see | why, and what to do |
|---|---|
| `install` says the civilization has no tool template of the id | The id is of no template on this civilization. Have the agent give the template written out, or create it with `tools templates create` |
| `install` answers `"added": false` | The agent has that tool already. Nothing was changed, and the tool is not Augment's to uninstall |
| `uninstall` says Augment did not install the tool | It came from you or from the agent's image, or someone took it off since. Take it off with `agents edit` |
| `uninstall` says a call into the tool is unanswered | The agent is in the middle of using that tool. Have it uninstall once the call is answered |
| `uninstall` answers `"still_has": true` | The agent's image declares the same tool, so the agent keeps it |

## Source

[github.com/divergenetwork/Augment](https://github.com/divergenetwork/Augment)
