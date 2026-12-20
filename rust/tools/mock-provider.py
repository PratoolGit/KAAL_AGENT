#!/usr/bin/env python3
"""Deterministic OpenAI-compatible mock used for local development and UI QA.

Serves /v1/models, /v1/chat/completions (streaming and non-streaming) and
/v1/audio/speech. It never contacts the network and needs no credentials.
"""

import json
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

MODELS = [{"id": "kaal-mock-1", "object": "model", "created": 1_700_000_000, "owned_by": "kaal"}]


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def _json(self, payload, status=200):
        body = json.dumps(payload).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        if self.path.rstrip("/").endswith("/models"):
            self._json({"object": "list", "data": MODELS})
            return
        self._json({"error": {"message": "not found"}}, 404)

    def do_POST(self):
        length = int(self.headers.get("Content-Length", "0"))
        raw = self.rfile.read(length) if length else b"{}"
        path = self.path.split("?")[0]
        if path.endswith("/chat/completions"):
            try:
                request = json.loads(raw)
            except json.JSONDecodeError:
                request = {}
            self.chat(request)
            return
        if path.endswith("/audio/speech"):
            audio = b"ID3" + b"\x00" * 256
            self.send_response(200)
            self.send_header("Content-Type", "audio/mpeg")
            self.send_header("Content-Length", str(len(audio)))
            self.end_headers()
            self.wfile.write(audio)
            return
        if path.endswith("/audio/transcriptions"):
            self._json({"text": "This is a mock transcription."})
            return
        self._json({"error": {"message": "not found"}}, 404)

    def chat(self, request):
        messages = request.get("messages", [])
        last = ""
        for message in reversed(messages):
            if message.get("role") == "user":
                content = message.get("content")
                if isinstance(content, str):
                    last = content
                elif isinstance(content, list):
                    last = " ".join(
                        part.get("text", "") for part in content if isinstance(part, dict)
                    )
                break
        answer = (
            "KAAL mock provider received: "
            + (last[:160] or "(empty prompt)")
            + "\n\nThis response comes from the local mock so the full streaming, "
            "persistence and UI path can be verified without an API key."
        )
        if request.get("stream"):
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.send_header("Cache-Control", "no-cache")
            self.send_header("Connection", "close")
            self.end_headers()
            words = answer.split(" ")
            for index, word in enumerate(words):
                chunk = {
                    "id": "chatcmpl-mock",
                    "object": "chat.completion.chunk",
                    "created": int(time.time()),
                    "model": request.get("model", "kaal-mock-1"),
                    "choices": [
                        {
                            "index": 0,
                            "delta": {"content": (" " if index else "") + word},
                            "finish_reason": None,
                        }
                    ],
                }
                self.wfile.write(f"data: {json.dumps(chunk)}\n\n".encode())
                self.wfile.flush()
                time.sleep(0.012)
            usage = {
                "id": "chatcmpl-mock",
                "object": "chat.completion.chunk",
                "created": int(time.time()),
                "model": request.get("model", "kaal-mock-1"),
                "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}],
                "usage": {
                    "prompt_tokens": 24,
                    "completion_tokens": len(words),
                    "total_tokens": 24 + len(words),
                },
            }
            self.wfile.write(f"data: {json.dumps(usage)}\n\n".encode())
            self.wfile.write(b"data: [DONE]\n\n")
            self.wfile.flush()
            self.close_connection = True
            return
        self._json(
            {
                "id": "chatcmpl-mock",
                "object": "chat.completion",
                "created": int(time.time()),
                "model": request.get("model", "kaal-mock-1"),
                "choices": [
                    {
                        "index": 0,
                        "message": {"role": "assistant", "content": answer},
                        "finish_reason": "stop",
                    }
                ],
                "usage": {"prompt_tokens": 24, "completion_tokens": 40, "total_tokens": 64},
            }
        )


if __name__ == "__main__":
    import os
    import sys

    port = int(sys.argv[1]) if len(sys.argv) > 1 else int(os.environ.get("KAAL_MOCK_PORT", "18080"))
    server = ThreadingHTTPServer(("127.0.0.1", port), Handler)
    print(f"mock provider listening on http://127.0.0.1:{port}/v1", flush=True)
    server.serve_forever()
