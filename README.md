# AgentNeo

> **Deterministic, Zero-Copy, Company-Agile NLU & Anomaly Reasoning Supervisor**  
> *"Grab none, watch everyone."*

**AgentNeo** is a 100% deterministic (no-LLM) reasoning and observability supervisor. Instead of scraping or duplicating raw company data into a central warehouse, AgentNeo maintains a minimal **Context Tree** of trusted index pointers ("Police Nodes"), watches through a company's existing internal debug/data APIs and databases on demand, and detects anomalies by comparing **Observed Reality** against **Ideal Reference Models** (the *"Otto Cycle"* principle).

---

## Key Capabilities

- **Zero-Copy Connectors ("Grab None, Watch Everyone"):** Live **HTTP/REST APIs** (Bearer, API Key, Basic, OAuth2 Client Credentials, self-signed TLS), **Local File/Log Streams** (CSV, JSONL/NDJSON, JSON, Syslog), **Read-Only SQL** (ClickHouse HTTP, Postgres, MySQL, SQLite), and **External Subprocess SDKs** (Python/Go/Node via `protocol/adapter_protocol.json`).
- **Forward-Chaining Deductive Logic Engine (`src/logic_engine.rs`):** Evaluates invariants + baselines and runs Horn-clause causal inference across layers to pinpoint **Root Causes**, suppress derived downstream symptoms, and emit counterfactual justifications.
- **Dynamic Sub-Agents (`src/subagents.rs`):** Create, run, and audit scoped deterministic investigation sub-agents (in-process or external subprocess workers) directly from the UI or REST API (`/api/subagents`).
- **Fresh-Machine Cross-Platform Installers + Release CI:** Self-bootstrapping `install.ps1` / `install.sh` (auto-installs missing `git`, `curl`, C/C++ build tools, and `rustup` if prebuilt binary isn't used) + `.github/workflows/release.yml` for Windows, Linux, and macOS binaries.
- **Deterministic NLU & Bounded Loop:** Plain-English questions compile into a **Dual-Plane Composable IR** (Data Plane + Principle Plane). Ambiguous queries return typed **Clarify** options; unsupported queries return **Reject** with nearest capabilities—never silent guesses.
- **Otto-Cycle Principle Archetypes:** Universal invariants + deterministic historical baselines (median + k·MAD) that adapt to any company via lightweight **Binding Profiles**:
  - `StateLifecycle` (valid transitions & step timeouts)
  - `BaselineEnvelope` (deterministic historical outlier bands)
  - `FlowConservation` (`inputs ≈ outputs + tolerance`)
  - `SpaceTimeContinuity` (physical/logical speed bounds)
- **Cross-Layer Causal Drill-Down:** Automatically walks down layered stacks (e.g., OSI `L7 HTTP → L4 TCP → L2 Ethernet`, or `Order → Dispatch → GPS`) to pinpoint root causes.
- **Dual-Mode Output:**
  - **Audit Mode:** Full parse, Context Tree route, and IR trace (`trace_id`) + append-only `worm_audit.jsonl`.
  - **Anomaly Mode:** Explicit `Ideal + Observed + Tolerance → Conclusion` logical proof chains.
- **Built-in Web Control & Monitor GUI:** Configure company bindings, attach live internal debug HTTP APIs, watch the bounded loop, click clarification chips, and inspect proofs/traces.

---

## Documentation & SOP

- **[Standard Operating Procedure (SOP.md)](SOP.md)** — Step-by-step operator guide covering installation, securing AgentNeo with RBAC tokens, connecting authenticated corporate APIs, running Otto-Cycle checks, and troubleshooting.

---

## Quick Install & Run (Windows / Linux / macOS)

### Windows (PowerShell)
```powershell
irm https://raw.githubusercontent.com/bkoustoov-oss/AgentNeo/main/install.ps1 | iex
```

### Linux / macOS
```sh
curl -fsSL https://raw.githubusercontent.com/bkoustoov-oss/AgentNeo/main/install.sh | sh
agentneo gui --port 8420
```

### From Source (Rust 1.75+)
```sh
git clone https://github.com/bkoustoov-oss/AgentNeo.git
cd AgentNeo
cargo run --release -- gui --port 8420 --open
```

Then open **http://127.0.0.1:8420** in your browser.

### CLI Usage & API Authentication
```sh
# Launch GUI with inbound User API Auth & Role-Based Clearance
agentneo gui --port 8420 --api-token "my-admin-secret"
# Or multi-role tokens (token:user_id:clearance):
agentneo gui --port 8420 --role-token "tok_bob:bob:public" --role-token "tok_alice:alice:restricted"

# Run Network OSI cross-layer anomaly check
agentneo ask "Check anomalies in network traffic" --profile network_osi --mode anomaly

# Run Logistics / Space-Time check
agentneo ask "Check delivery order anomalies" --profile logistics_cdr --mode anomaly

# Run Audit / Trace mode
agentneo ask "Audit trace for ORD-102" --profile logistics_cdr --mode audit
```

---

## Polyglot Architecture & Protocol

- **`core/` (`src/`):** Rust deterministic NLU, Context Tree, Dual-Plane IR compiler, Otto-Cycle Archetypes, and Axum Web GUI.
- **`protocol/adapter_protocol.json`:** Language-agnostic JSON contract (`describe_index`, `query_slice`, `health`).
- **`adapters/python_sdk/`:** 30-line Python SDK template for custom stdio/HTTP edge adapters.
- **`supervisor/erlang_otp/`:** Erlang/OTP supervisor blueprint for distributed fault-isolated orchestration.

---

## License

Published under the **Affero General Public License v2.0 (AGPL-2.0)** — see [LICENSE](LICENSE).
