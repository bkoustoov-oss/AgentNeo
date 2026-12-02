# AgentNeo v5 Upgrade Plan — Logical Analysis Engine, Universal Connectors, Sub-Agents & Fresh-Machine Installers

> **Context:** Addresses the 4 core architectural gaps identified after v0.1 (`1. Limited connectors`, `2. Fresh-machine installer failures`, `3. True logical analysis vs simple thresholds`, `4. Dynamic sub-agent creation & orchestration`), building cleanly on the 6 bug fixes landed in `nlu.rs`, `supervisor.rs`, `adapters.rs`, and `auth.rs`.

---

## 1. True Logical Analysis Engine (`src/logic_engine.rs`)

### Why Current Code Falls Short
Currently, `src/archetypes.rs` evaluates **independent, single-row threshold checks** (`duration > max_ms`, `val > median + k*MAD`, `loss_pct > max_loss`, `speed > max_kmh`). It flags symptoms individually across layers instead of **deducing root causes** through logical inference.

### v5 Design: Forward-Chaining Deductive & Causal Engine
Replace isolated threshold outputs with a **3-stage deterministic reasoning pipeline**:

1. **Predicate Fact Base (`WorkingMemory`):**
   - Converts adapter slices across all layers into typed logical facts:
     - `Observed(entity, layer, attr, val, ts)`
     - `StateFault(entity, layer, state, dur_ms)`
     - `EnvelopeSpike(entity, layer, metric, val, upper)`
     - `ConservationLoss(entity, layer, in_val, out_val, loss_pct)`
     - `SpaceTimeBreach(entity, layer, speed_kmh, max_kmh)`

2. **Forward-Chaining Horn-Clause Rule Engine (`Premise₁ ∧ Premise₂ ∧ ... ⇒ Conclusion`):**
   - Declarative inference rules run to a fixed point (`max_iterations = 8`, 100% deterministic):
     - **Cross-Layer Root Cause:** `EnvelopeSpike(E, L7) ∧ StateFault(E, L4) ∧ ConservationLoss(E, L2) ⇒ RootCause(E, L2, "Lower-layer link/frame loss propagating up to TCP retransmits and L7 timeout")`
     - **Symptom Suppression:** Downstream deviations explained by a deduced `RootCause` at `Layer < N` are marked `DerivedSymptom(caused_by: RootCause)` rather than noisy duplicate root anomalies.
     - **Cross-Entity Blast-Radius Correlation:** `RootCause(E₁, L, R) ∧ SharesDependency(E₁, E₂, D) ∧ Fault(E₂) ⇒ CorrelatedIncident(D, [E₁, E₂])`
     - **Contradiction & Symmetry Checks:** `ClaimsSent(A, B, qty) ∧ ¬Received(B, A, qty) ⇒ AsymmetricLedgerContradiction(A, B)`

3. **Counterfactual & Structured Proof Output:**
   - Every conclusion outputs:
     - **Premise Chain** (`Fact 1 + Fact 2 + Fact 3`)
     - **Applied Rule ID**
     - **Root Cause vs. Secondary Symptoms**
     - **Counterfactual Justification** (*"Resolving L2 loss on `10.4.2.19` accounts for L4 retransmits and L7 504 latency."*).

---

## 2. Universal Real Connectors (Beyond HTTP + In-Memory JSON)

### Why Current Code Falls Short
Only `HttpApi` and `JsonFeed` execute today; `postgres`, `mysql`, `clickhouse`, `neo4j`, `bigquery`, `kafka`, `redis`, and `sap` are dormant stubs that return an error when invoked.

### v5 Design: 4 Executable Connector Families
1. **External Subprocess Adapter Runner (`AdapterBackend::StdioSubprocess`):**
   - Actually spawns and supervises Python (`adapters/python_sdk/`), Go, Node, or shell adapters speaking [adapter_protocol.json](file:///d:/koustoov/AgentNeo/protocol/adapter_protocol.json) over stdin/stdout JSON-RPC with timeouts and restart policies.
   - Immediately unlocks **Neo4j, Kafka, Redis, SAP OData, PCAP/Zeek**, and custom user scripts without bloating the Rust binary.
2. **Local File / Stream Watcher (`AdapterBackend::FileStream`):**
   - Watches **CSV, JSONL/NDJSON, Syslog, and Zeek/PCAP-JSON** files in place (streaming line-by-line, zero central database import).
3. **Native SQL Connector (`AdapterBackend::Sql`):**
   - Parameterized `SELECT-only` execution for **SQLite, PostgreSQL, MySQL, and ClickHouse HTTP** (ClickHouse & Postgres REST/wire with strict read-only guardrails and `LIMIT` caps).
4. **Live Connector Configurator in GUI (`2. Connect API / Data Source`):**
   - Tabbed connector setup for **HTTP/REST API**, **SQL Database (DSN + query/table)**, **Local File/Log Stream**, and **External Subprocess Command**.

---

## 3. Dynamic Sub-Agent Creation & Orchestration (`src/subagents.rs`)

### Why Current Code Falls Short
`Supervisor` currently executes one monolithic sequential loop (`ask_as`) and has no mechanism to **create, configure, run, or monitor specialized sub-agents** for concurrent investigation or continuous watching.

### v5 Design: Bounded Deterministic Sub-Agent System
1. **Sub-Agent Specification (`SubAgentSpec`):**
   - `id`, `name`, `role` (e.g. `l2_packet_watcher`, `courier_fraud_auditor`, `sap_ledger_reconciler`)
   - `profile_id` + `adapter_scope` (restricted subset of Context Tree nodes)
   - `archetypes` + `logic_rules`
   - `trigger` (`on_demand` | `on_deviation(layer, severity)` | `interval_secs`)
   - `max_steps` (hard determinism bound) & `clearance`
2. **Execution Model (Supervisor-Child Tree):**
   - **Auto-Spawned Investigation Sub-Agents:** When the main Supervisor detects a cross-layer anomaly or multi-entity breach, it spawns bounded parallel Tokio sub-agents (`tokio::spawn` with `JoinSet` + deterministic merge order by `subagent_id`) to investigate each suspect entity/layer concurrently and return typed `SubAgentReport`s.
   - **User-Created Persistent Sub-Agents:** Users can create specialized sub-agents from CLI (`agentneo subagent create ...`) or GUI (`POST /api/subagents`), trigger them on demand (`POST /api/subagents/:id/run`), inspect their findings (`GET /api/subagents`), or stop them (`DELETE /api/subagents/:id`).
   - **Polyglot Sub-Agents:** Any external subprocess implementing `protocol/adapter_protocol.json` + `run_task` can act as a supervised sub-agent.

---

## 4. Bulletproof Fresh-Machine Installers & Prebuilt GitHub Releases

### Why Current Installers Fail on Fresh Machines
1. `install.sh` and `install.ps1` look for a GitHub Release archive (`releases/latest/download/...`), **which does not exist yet** because no CI release workflow is configured.
2. When falling back to building from source, a fresh machine often lacks **`git`**, **`curl`**, a **C compiler/linker** (`gcc`/`build-essential` on Linux, Xcode CLT on macOS, MSVC Build Tools on Windows), or **`rustup`/`cargo`**, causing immediate failure.

### v5 Fix Plan
1. **GitHub Actions Multi-Platform Release CI (`.github/workflows/release.yml`):**
   - Builds and attaches static release archives on every `v*` tag (and manual dispatch) for:
     - `x86_64-pc-windows-msvc` (`.zip`)
     - `x86_64-unknown-linux-gnu` (`.tar.gz`)
     - `aarch64-unknown-linux-gnu` (`.tar.gz`)
     - `x86_64-apple-darwin` (`.tar.gz`)
     - `aarch64-apple-darwin` (`.tar.gz`)
   - Fresh machines pull a prebuilt binary in seconds with **zero** Rust/C++ toolchain prerequisites.
2. **Self-Bootstrapping Prerequisites in `install.sh` & `install.ps1`:**
   - **Windows (`install.ps1`):**
     - Checks prebuilt zip first; if missing, auto-installs missing `Git.Git`, `Rustlang.Rustup`, and `Microsoft.VisualStudio.2022.BuildTools` (C++ workload) via `winget` (or direct `rustup-init.exe` download), refreshes `PATH` in the current PowerShell process, builds `--release`, and verifies `agentneo --version`.
   - **Linux / macOS (`install.sh`):**
     - Supports `curl` or `wget` fallback.
     - Detects package manager (`apt-get`, `dnf`, `yum`, `pacman`, `apk`, `zypper`, `brew`) and automatically installs missing `git`, `curl`, C compiler (`build-essential`/`gcc`/Xcode CLT), `pkg-config`, and `rustup` before building `--release` and verifying `agentneo --version`.

---

## 5. Phased Execution Order

| Phase | Deliverable | Exit Criterion |
|---|---|---|
| **v5.1 — Release CI & Self-Bootstrapping Installers** | `.github/workflows/release.yml` + upgraded `install.sh` & `install.ps1` | Clean install verified on fresh Windows & Linux container without pre-installed Rust/Git |
| **v5.2 — Real Connectors** | `StdioSubprocess`, `FileStream` (CSV/JSONL/Log), and SQL/ClickHouse connectors + GUI wizard support | Live end-to-end query across HTTP API + CSV/Log file + Python subprocess adapter |
| **v5.3 — Logical Analysis Engine** | `src/logic_engine.rs` (WorkingMemory, Horn-clause forward chainer, Root-Cause vs Symptom DAG, Counterfactuals) | Multi-layer OSI & ERP tests emit 1 root cause + suppressed symptoms + causal proof graph |
| **v5.4 — Dynamic Sub-Agents** | `src/subagents.rs` + `/api/subagents` endpoints + GUI Sub-Agent Manager & Live Runner | User creates a custom sub-agent in GUI, runs parallel investigations, and audits all sub-agent traces |
