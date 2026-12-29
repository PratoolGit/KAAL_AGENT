# KAAL NOVA — Blood Gate 1 Empirical Assessment

- **Date:** 2026-12-29
- **Status:** Gate 1 **COMPLETED** (`VERIFIED` on Linux x86-64); Windows x86-64 ABI **`IMPLEMENTED-UNVERIFIED` / `BLOCKED`**
- **Recommendation:** **CONDITIONAL GO** for Gate 2 — pure, stateless, caller-owned-buffer leaf components only, behind a **default-OFF** Cargo feature flag with mandatory pure-Rust fallback and differential tests.

---

## 1. Upstream Artifact & Release Verification

| Field | Value |
|---|---|
| Upstream repository | `anomalyco/blood` |
| Release tag | `v0.0.26` |
| Reported compiler version | `blood 0.0.26 (#9278c48e, store vintage #33f2e756)` |
| License | `MIT` |
| Published timestamp | `2026-12-28T19:13:20Z` |
| Linux x86-64 asset | `blood-0.0.26-linux-x86_64.tar.gz` (144,212,448 bytes) |
| Linux SHA-256 | `48d8559540831112ae35d5699db990eec5176566eee8e3ac29505fd34e62c1e6` (`sha256sum -c`: **OK**) |
| Windows x86-64 asset *(untested on this VM)* | `blood-0.0.26-windows-x86_64.zip` (127,526,587 bytes) |
| Windows SHA-256 | `99ce754484151e748bb0a02d67c5e2889c25ba56f1b1a805a28bc4d96d3f3cbb` |

---

## 2. Spike Host Environment

- **OS:** Ubuntu 24.04.5 LTS (`Linux 6.18.65 x86-64`)
- **CPU:** 4× Intel Xeon @ 2.30 GHz (`sse4_2`, `avx2`, `fma`)
- **Toolchains:** `clang 18.1.3`, `gcc 13.3.0`, `rustc 1.100.0` (no `ld.lld` installed)
- **CLI verbs (18):** `new`, `pkg`, `cache`, `toolchain`, `update`, `lsp`, `load`, `check`, `lint`, `test`, `bench`, `show`, `build`, `run`, `profile`, `map`, `guide`, `rewrite` *(note: no `blood fmt`)*

---

## 3. Windows Bootstrap Notes (`windows-bootstrap.md`)

- Experimental in `0.x` targeting `x86_64-pc-windows-msvc`.
- Prerequisites: Clang 16+, `lld-link.exe`, Visual Studio C++ Build Tools + Windows 10/11 SDK, and `pwsh`.
- Requires `BLOOD_CPU=x86-64` for non-AVX2 CPU portability.
- Upstream explicitly notes C ABI proofs were **not** re-run since the store rewrite.

---

## 4. Empirical Test Results (Linux x86-64)

### Test A — Standalone Executable (EXE)

| Check / Build Variant | Result |
|---|---|
| `blood check` | `0.16s` |
| `blood test` (VM) | `4.69s` |
| `blood test --engine native` | `0.68s` |
| `--dev` build | `1.14s` (`1.1 MB`) |
| `--release` build | `1.55s` (`174,424 B`, links only `libc.so.6`) |
| `--release --symbols` build | `1.92s` (`915,216 B`, 6 `.debug_*` sections) |
| `BLOOD_CPU=x86-64` | `108,888 B` (`0` VEX/AVX2 ops vs `520` default) |
| `--lto thin` | `170,328 B` |
| Standalone `div_by_zero` trap | Exits with code `101` |

### Test B — C-ABI `cdylib` + Header & `staticlib`

- **`cdylib` + header -> Rust:** Built in `2.55s`, `137,328 B` (`135 KB`), links only `libc.so.6`.
  - 6 exported `kaal_*` functions.
  - 5 exported runtime symbols: `blood_thread_enter`, `blood_thread_leave`, `blood_last_trap_code`, `blood_last_trap_msg`, `blood_cdylib_last_trap`.
- **`staticlib` (`--rt-prefix kaal_brt`):** `626,292 B`, clean symbol prefixing.
- **Portable ISA (`BLOOD_CPU=x86-64` `cdylib`):** `0` VEX ops vs `231` default.

### Test C2 — Trap Containment Across FFI (Child Rust Subprocesses)

All 6 trap classes returned the `0` sentinel, **survived (`exit 0`)**, set `blood_cdylib_last_trap() == 1`, and executed a follow-up `add(20, 22) == 42` with `trap_code=0`:

| Trap Class | Trap Code | Returned | Process Exit | Follow-up `add(20, 22)` |
|---|---|---|---|---|
| `div_by_zero` | `2` | `0` sentinel | `0` (survived) | `42` (`trap_code=0`) |
| `integer_overflow` | `1` | `0` sentinel | `0` (survived) | `42` (`trap_code=0`) |
| `bounds_check` | `4` | `0` sentinel | `0` (survived) | `42` (`trap_code=0`) |
| `(NULL, 5)` | `9` | `0` sentinel | `0` (survived) | `42` (`trap_code=0`) |
| Overlapping `mut` slices | `9` | `0` sentinel | `0` (survived) | `42` (`trap_code=0`) |
| `add` overflow | `1` | `0` sentinel | `0` (survived) | `42` (`trap_code=0`) |

> **Mandatory Rust wrapper invariant:** Check `blood_last_trap_code() != 0` immediately on the **same thread** after every FFI call; never rely solely on sentinel return values.

### Test C3 — Multithreaded Trap Isolation

- **Workload:** 8 threads × 2,000 rounds with mid-run `div_by_zero` trap injected on thread 3.
- **Result:** **8/8 threads passed**, zero cross-thread trap leakage.

### Test C4 — FFI Latency (10,000 Calls, Release)

| Exported Function | Latency |
|---|---|
| `kaal_add_checked` | `16.3 ns/call` (`17.2 ns/call` at 100k calls) |
| `kaal_classify_bytes` (`66 B`) | `45.4 ns/call` |
| `kaal_redact_into` (`66 B` → `128 B`) | `121.9 ns/call` |
| `kaal_hash_with_alloc` (`66 B`) | `212.1 ns/call` |

### Test D — Ecosystem & Tooling

- `blood lsp --stdio`: responds with hover, go-to-definition, document symbols, and folding ranges.
- Formatter: no `blood fmt` subcommand in `v0.0.26`.
- Sanitizer/hardening flags: `--asan`, `--tsan`, `--ubsan`, `--guard` flags are present in CLI help (not invoked in Gate 1).

---

## 5. Gate 1 Decision & Gate 2 Preconditions

- **Decision:** **CONDITIONAL GO** for **Gate 2**.
- **Allowed scope (Gate 2):** Pure, stateless, caller-owned-buffer leaf components only, compiled behind a **default-OFF** Cargo feature flag with:
  1. Mandatory pure-Rust fallback implementation as the default.
  2. Differential test suite proving exact parity between Blood and pure-Rust paths.
  3. Same-thread `blood_last_trap_code() != 0` verification on every FFI call.
  4. `BLOOD_CPU=x86-64` portable target baseline for distributed binaries.
- **Blocking requirement before shipping Windows builds:** Windows x86-64 remains **`IMPLEMENTED-UNVERIFIED` / `BLOCKED`** until `tools/verify/windows-abi/run_proof_windows.ps1` passes on real Windows (`x86_64-pc-windows-msvc`), since upstream `v0.0.26` has not re-run C ABI proofs after the store rewrite.
