# MCP (Model Context Protocol)

## Transports

- **stdio** — KAAL spawns the server and speaks JSON-RPC over stdin/stdout.
- **streamable HTTP** — POST JSON-RPC accepting `application/json` or `text/event-stream`.

## Lifecycle

```
add → initialize → tools/list → register tools → tools/call (permission-checked) → shutdown
```

- Configuration lives in `mcp_servers` with enable/disable and trust flags.
- Tools are namespaced `mcp.<server>.<tool>` and appear in the tool registry.
- A crash marks the server stopped; `start` reconnects and rediscovers tools.
- Untrusted servers always require approval, even in `assist` mode.

## Example

```json
{ "name": "filesystem", "transport": "stdio",
  "command": "npx", "args": ["-y", "@modelcontextprotocol/server-filesystem", "C:\\Users"] }
```

Servers are optional external dependencies; KAAL runs without any.

## Security

Only add servers you trust — they run with your privileges. Tool results are untrusted
data. HTTP server secrets belong in the vault and are injected as headers at call time.
