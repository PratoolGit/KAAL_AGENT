# Computer control (Windows)

| Tool | Category | Notes |
| --- | --- | --- |
| `computer.screenshot` | `screenshot` | GDI capture, PNG saved, base64 preview |
| `computer.ocr` | `screenshot` | screenshot → vision model → text |
| `computer.windows` | `read_only` | handle, title, process, bounds |
| `computer.uia` | `read_only` | UI Automation tree (names, types, bounds) |
| `computer.uia_invoke` | `input_control` | invoke a named control |
| `computer.launch` | `app_launch` | launch an app or open a URL |
| `computer.type` | `input_control` | type into the focused window |
| `computer.keys` | `input_control` | chords such as `ctrl+s`, `alt+tab` |
| `computer.mouse` | `input_control` | click at coordinates |
| `computer.clipboard` | `read_only` / `file_modify` | read or replace clipboard text |

## Design

- Structured first: prefer UI Automation over coordinates; OCR is the fallback.
- Input control and app launch default to `ask`; admin actions never auto-approve.
- Every call is audited with category, target and outcome.
- Non-Windows builds return `Unsupported` instead of silently doing nothing.

## Limitations

- Capture uses GDI (works over RDP). Windows Graphics Capture is not wired yet; HDR and
  protected content may be black.
- UIA reads are depth-limited.
- Coordinate clicks use the primary monitor DPI scale.
