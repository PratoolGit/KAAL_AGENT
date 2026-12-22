# MCP (Model Context Protocol)

## Transports

- **stdio** — KAAL spawns the server and speaks JSON-RPC over stdin/stdout.
- **streamable HTTP** — POST JSON-RPC accepting `application/json` or `text/event-stream`.

## Lifecycle

```
add → validate → initialize → tools/list → register tools → tools/call → shutdown
                                    ↑                              |
                                    └──── reconnect (stop/start) ──┘
```

| Step | Endpoint | Effect |
| --- | --- | --- |
| Add | `POST /api/mcp` | validates, saves, starts, registers tools |
| List | `GET /api/mcp` | servers with `running` and per-server `toolCount`, plus every MCP tool |
| Stop | `POST /api/mcp/{id}/stop` | shuts the server down **and removes its tools** |
| Reconnect | `POST /api/mcp/{id}/reconnect` | stop + start in one call, picks up a new command, env or token |
| Remove | `DELETE /api/mcp/{id}` | stops and deletes the row |

- Tools are namespaced `mcp.<server>.<tool>`; `kaal_mcp::tool_prefix` owns that
  shape so the registry and the API agree on what belongs to which server.
- A stopped or crashed server keeps no callable schema: the agent can only use
  what is currently running. `toolCount` in the UI makes that visible.
- Untrusted servers always require approval, even in `assist` mode.
- Reconnect never duplicates registrations: the registry is keyed by tool name.

## Validation

`POST /api/mcp` refuses a configuration before anything is spawned:

- a server name is required;
- a stdio server needs a command, an HTTP server needs a URL;
- remote URLs must be `https://` (or `http://127.0.0.1` / `http://localhost` for a
  local sidecar). This keeps a mistyped or hostile URL from becoming a request to
  an arbitrary host — the same rule `kaal_mcp::validate_config` applies.

## Example

```json
{ "name": "filesystem", "transport": "stdio",
  "command": "npx", "args": ["-y", "@modelcontextprotocol/server-filesystem", "C:\\Users"] }
```

Servers are optional external dependencies; KAAL runs without any.

## Diagnostics

- `GET /api/mcp` is the diagnostic view: transport, running state, tool count and
  the current tool list.
- A failed start returns the transport's error (process exit, HTTP status, JSON-RPC
  error) to the UI instead of silently marking the server enabled, and leaves the
  row disabled so it is not retried in a loop at startup.
- `cargo test -p kaal-api --test mcp` drives a real stdio server subprocess through
  add → reconnect → stop → delete and asserts the tool registry follows.

## Security

Only add servers you trust — they run with your privileges. Tool results are
untrusted data. HTTP server secrets belong in the vault and are injected as
headers at call time.
