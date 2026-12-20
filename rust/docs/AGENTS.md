
## Specialized roles

`crates/kaal-agent/src/roles.rs` defines nine built-in roles. A role is a named,
least-privilege slice of the tool registry plus its own step budget:

| Role | Tools | Writes | Steps |
| --- | --- | --- | --- |
| `planner` | memory.search, fs.list, fs.read, time.now | no | 8 |
| `research` | web.fetch, memory.*, fs.read, fs.list, time.now | no | 12 |
| `verifier` | fs.read, fs.list, shell.exec, memory.search, time.now | no | 10 |
| `files` | fs.*, memory.search, time.now | yes | 14 |
| `coding` | fs.*, shell.exec, memory.*, web.fetch, clipboard.* | yes | 20 |
| `browser` | browser.*, web.fetch, memory.*, time.now | no | 16 |
| `computer` | computer.*, memory.search, time.now | no | 18 |
| `data` | fs.read, fs.list, shell.exec, memory.*, time.now | no | 14 |
| `automation` | fs.*, shell.exec, web.fetch, memory.*, time.now | yes | 16 |

Scoping happens in Rust before the provider call: the model never receives the
schema of a tool its role cannot call. `GET /api/agents` lists the roles with the
tools that are actually registered, and `POST /api/chat` accepts
`{"agent": "<role id>"}` to run a turn through that role. Omitting `agent` keeps
the full assistant toolset.
