# `kaal_leaf` — Standalone Blood Gate 2 Leaf Package

This directory holds two pure, zero-allocation, caller-owned-buffer leaf functions written in [Blood](https://github.com/anomalyco/blood) (`v0.0.26`) for KAAL Gate 2 verification.

**Important:** This package is **standalone**. It is intentionally *not* referenced from `rust/Cargo.toml` or any Rust crate so default `cargo build` / `cargo test` workflows never require the Blood toolchain.

## Rust Fallback

The default KAAL runtime uses pure Rust implementations (for example, `rust/crates/kaal-agent/src/system1.rs` for System 1 command routing). `kaal_leaf` is an optional C-ABI leaf library intended for opt-in differential verification and future Gate 3 FFI evaluation behind a feature flag.

## Exported Functions

See [kaal_leaf.h](kaal_leaf.h) for the generated C header.

### `kaal_leaf_system1_classify(const uint8_t *input_ptr, size_t input_len) -> int32_t`

Deterministic, case-insensitive ASCII System 1 command classifier (trims leading/trailing ASCII whitespace and trailing `.` / `!`). Escalates (`0`) on empty/`(NULL, 0)`, unknown commands, multi-step markers (`;`, `and then`, `after that`), or consequential words (`delete`, `remove`, `send`, `email`, `buy`, `pay`, `format`, `rm` with word boundaries).

| Code | Meaning | Matched phrases |
| ---: | --- | --- |
| `0` | Escalate | empty, unknown, consequential, multi-step |
| `1` | Stop | `stop`, `cancel`, `halt`, `emergency stop` |
| `2` | Pause | `pause`, `hold` |
| `3` | Resume | `resume`, `continue` |
| `4` | TakeOver | `take over`, `takeover` |
| `5` | Screenshot | `screenshot`, `take a screenshot`, `capture screen` |
| `6` | ListWindows | `list windows`, `show windows` |

### `kaal_leaf_secret_scan(const uint8_t *input_ptr, size_t input_len) -> int32_t`

Single-pass byte-level secret prefix scanner (case-sensitive). Returns the first matching code or `0` if clean.

| Code | Prefix |
| ---: | --- |
| `0` | clean |
| `1` | `sk-` |
| `2` | `Bearer ` |
| `3` | `AIza` |
| `4` | `ya29.` |
| `5` | `PRIVATE KEY` |

## FFI Safety Contract

Foreign callers must:
1. Call `blood_thread_enter()` once per thread before calling exported functions and `blood_thread_leave()` before thread exit.
2. Check `blood_last_trap_code() == 0` immediately after every call; a non-zero value indicates the call trapped and returned a zero sentinel.
3. Uphold the read-only slice immutability contract documented at the top of `kaal_leaf.h`.

## Build & Test

Do **not** commit compiled `.so` binaries or build artifacts into this directory. Write outputs to a scratch/target directory outside git:

```bash
# Type-check and run Blood unit tests
blood check
blood test

# Build portable x86-64 release cdylib + C header
BLOOD_CPU=x86-64 blood build \
  --emit cdylib \
  --emit-header /tmp/blood-leaf-build/kaal_leaf.h \
  -o /tmp/blood-leaf-build/libkaal_leaf.so \
  --release
```

Note on `BLOOD_CPU=x86-64`: pinning the baseline microarchitecture avoids host-specific AVX/native instructions so the resulting `.so` runs portably across x86-64 hosts.

## Gate 2 Verification Snapshot

- Compiler: `blood 0.0.26 (#9278c48e, store vintage #33f2e756)`
- `blood check`: `ok: check`
- `blood test`: `4 passed, 0 failed`
- Artifact: `libkaal_leaf.so` (`112,752` bytes / ~111 KiB release, `BLOOD_CPU=x86-64`)
- Differential check (Python `ctypes` + `blood_last_trap_code() == 0` after every call): **54/54** vectors matched (34 System 1 + 20 secret scan, including `(NULL, 0)`), `0` mismatches, `0` traps
- 10,000-call latency via Python `ctypes` (includes FFI marshaling + trap check per call):
  - `kaal_leaf_system1_classify`: `25.357 ms` (`2,535.7 ns/call`)
  - `kaal_leaf_secret_scan`: `20.677 ms` (`2,067.7 ns/call`)
