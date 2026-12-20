"""Minimal MCP stdio server used by KAAL's tests (newline-delimited JSON-RPC)."""
import json
import sys

TOOLS = [
    {
        "name": "echo",
        "description": "Echo the provided text",
        "inputSchema": {
            "type": "object",
            "properties": {"text": {"type": "string"}},
            "required": ["text"],
        },
    },
    {
        "name": "add",
        "description": "Add two numbers",
        "inputSchema": {
            "type": "object",
            "properties": {"a": {"type": "number"}, "b": {"type": "number"}},
            "required": ["a", "b"],
        },
    },
]


def respond(request_id, result=None, error=None):
    message = {"jsonrpc": "2.0", "id": request_id}
    if error is not None:
        message["error"] = error
    else:
        message["result"] = result
    sys.stdout.write(json.dumps(message) + "\n")
    sys.stdout.flush()


for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    request = json.loads(line)
    method = request.get("method")
    request_id = request.get("id")
    params = request.get("params") or {}
    if method == "initialize":
        respond(
            request_id,
            {
                "protocolVersion": "2025-06-18",
                "capabilities": {"tools": {}, "resources": {}},
                "serverInfo": {"name": "mock", "version": "1.0.0"},
            },
        )
    elif method == "notifications/initialized":
        continue
    elif method == "tools/list":
        respond(request_id, {"tools": TOOLS})
    elif method == "tools/call":
        name = params.get("name")
        arguments = params.get("arguments") or {}
        if name == "echo":
            respond(request_id, {"content": [{"type": "text", "text": arguments.get("text", "")}]})
        elif name == "add":
            total = float(arguments.get("a", 0)) + float(arguments.get("b", 0))
            respond(request_id, {"content": [{"type": "text", "text": str(total)}]})
        else:
            respond(request_id, error={"code": -32601, "message": f"unknown tool {name}"})
    elif method == "resources/list":
        respond(request_id, {"resources": [{"uri": "mock://greeting", "name": "greeting", "mimeType": "text/plain"}]})
    elif method == "resources/read":
        respond(request_id, {"contents": [{"uri": params.get("uri"), "text": "hello from mock resource"}]})
    elif method == "ping":
        respond(request_id, {})
    else:
        respond(request_id, error={"code": -32601, "message": f"unknown method {method}"})
