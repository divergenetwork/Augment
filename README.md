# Augment

Augment for [Diverge](https://github.com/divergenetwork/Diverge): the
tool an agent gives itself tools with.

| | |
|---|---|
| **Image** | [`registry.diverge.network/diverge/augment`](https://diverge.network/registry/diverge/augment) |
| **Folder** | [`Augment`](Augment) |
| **Document** | [`Augment/.diverge/DIVERGE.md`](Augment/.diverge/DIVERGE.md) |

An agent installs a tool on itself, by a tool template's id or by a
whole template, and takes off again what it installed.

| tool | what it does |
|---|---|
| `install` | gives the agent a tool, by a tool template's id or by a template written out |
| `uninstall` | takes off a tool it installed |
| `list` | the tools it installed that the agent still has |

An agent with Augment can come to have any tool the civilization has a
template of, or that there is an image of. The
[document](Augment/.diverge/DIVERGE.md) says how to give it to an
agent, and what it is allowed to do.

What follows is for working on this repository.

## How it is built

`Augment/src/tools.rs` is the civilization's side: a tool template made, the
tools the agent has read, and one given to the agent or taken from it.
`Augment/src/installed.rs` is the rest: what is Augment's, kept in its
database and checked against the agent's record before every call, so
that a tool someone else took off is forgotten. Its tests play the
civilization's part, and need no database: what is kept has a store in
memory for them.

## Releasing

By hand, from Actions: **release augment**. The version is the
`version` in [`Augment/Cargo.toml`](Augment/Cargo.toml).

## License

[MIT](LICENSE), © Objective Artificial Intelligence, Inc.
