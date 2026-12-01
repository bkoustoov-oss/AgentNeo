# AgentNeo — Final Implementation Plan

> **Architecture lineage:** Synthesizes [deterministic-nlu-agent-full-pseudocode-architecture.md](file:///d:/koustoov/AgentNeo/deterministic-nlu-agent-full-pseudocode-architecture.md) and **v1–v4** ([v4](file:///d:/koustoov/AgentNeo/project-direction-analysis-v4-layered-grab-none-watch-everyone.md)) into an actionable build plan.  
> **Core Principle:** *"Grab none, watch everyone."* AgentNeo stores no raw company data. It connects to a company's existing internal debug/data APIs and databases via lazy-activated adapters, routes deterministically through a Context Tree ("Police Nodes"), and reasons via **Ideal vs. Observed** Archetypes.

---

## 1. The Final Piece: Internal APIs Solve the Binding Bottleneck

Every company already has internal debug, telemetry, or query APIs (REST, OpenAPI/Swagger, GraphQL, gRPC, SQL endpoints). Instead of writing custom raw-file parsers for every enterprise:

- AgentNeo provides a **Universal API/DB Bridge** (`adapters/api_bridge`) that reads an endpoint's schema/OpenAPI spec (or SQL catalog), registers its capabilities into the **Context Tree**, and queries it **live on demand**.
- The user only supplies a lightweight **Company Binding Profile** (mapping endpoint fields → Archetype roles + local tolerances).
- **Result:** Zero data duplication, minimal onboarding friction, and 100% deterministic observation through the company's own eyes.

---

## 2. Target Repository Structure (FOSS-Ready)

```text
AgentNeo/
├── protocol/                  # Language-agnostic Adapter & Core contracts (Proto / JSON-Schema)
│   ├── adapter.proto          # describe_index(), query_slice(), health()
│   └── ir.schema.json         # Dual-plane Composable IR + Proof schema
├── core/                      # Rust: NLU, Context Tree, Composable IR compiler, Archetypes
│   ├── nlu/                   # Normalizer, FST/trie lexicon, bounded edit-dist, slot filler
│   ├── context_tree/          # Police-node router, layer hierarchy, trust/AuthZ metadata
│   ├── ir/                    # Data-plane + Principle-plane operators
│   └── archetypes/            # Flow Conservation, State Lifecycle, Space-Time, Baseline, Parity
├── supervisor/                # Erlang/OTP (or Elixir): Torrent-style tracker, supervision trees
│   ├── registry/              # Lazy adapter activation, heartbeats, circuit breakers
│   └── loop/                  # Bounded deterministic drill-down & cross-layer coordinator
├── adapters/                  # Python (and Rust): On-demand edge connectors
│   ├── api_bridge/            # Generic REST / OpenAPI / internal debug API watcher
│   ├── sql/                   # Postgres, MySQL, ClickHouse, BigQuery
│   ├── graph_stream/          # Neo4j, Kafka, Redis
│   └── custom/                # SAP, PCAP/Zeek, web/unstructured extractors
├── bindings/                  # Company Spec Sheets (YAML/JSON) — zero core code
│   ├── examples/
│   │   ├── network_osi.yaml   # Packet/log debug API binding
│   │   └── logistics_cdr.yaml # Delivery / telecom CDR binding
├── ui/                        # Optional Web Control Plane (scope, live loop monitor, proofs)
└── docs/                      # Architecture specs (v1–v4) & contributor guides
```

---

## 3. Phased Implementation Plan

### Phase 1 — The Analytical Brain & Protocol (`core/` + `protocol/`)
**Goal:** Build the deterministic engine and dual-plane IR in isolation (no external DBs yet).

- **Deliverables:**
  1. Define `adapter.proto` / JSON-RPC contract (`describe_index`, `query_slice`, `health`).
  2. Implement the **NLU Pipeline** (`normalize → tag → score → fill_slots → clarify/reject`) using FST/trie + fixed thresholds.
  3. Implement the **Context Tree** with layered nodes (`parent_layer` / `child_layer`) and trust/AuthZ tags.
  4. Implement **3 Universal Archetypes** first:
     - `State Lifecycle` (valid transitions & step timeouts)
     - `Baseline Envelope` (deterministic rolling median / IQR bands from historical windows)
     - `Flow Conservation` (`inputs ≈ outputs + known_loss`)
  5. Implement **Dual-Mode Output**:
     - **Audit Mode:** Full parse + execution trace (`trace_id`).
     - **Anomaly Mode:** `Ideal + Observed + Tolerance → Logical Proof Chain`.
- **Exit Criterion:** Given mock JSON adapter responses in memory, the engine deterministically parses a question, composes an IR DAG, detects an anomaly, and outputs a byte-identical proof + trace.

---

### Phase 2 — The Eyes: API Bridge & First Connectors (`adapters/`)
**Goal:** Prove *"grab none, watch everyone"* against live data sources without storing raw data.

- **Deliverables:**
  1. Build the **Internal API Bridge** (Python): point it at any REST/OpenAPI internal debug endpoint, auto-generate an index manifest for the Context Tree, and execute filtered/windowed slices on demand.
  2. Build **1 SQL Connector** (Postgres or ClickHouse) with `SELECT-only`, parameterized query emission, and `key_cap` / timeout guards.
  3. Implement **Lazy Activation**: adapters stay dormant until a Context Tree route requires them.
- **Exit Criterion:** AgentNeo answers live queries and anomaly checks by watching an internal HTTP debug API + 1 SQL DB, storing **zero** raw rows locally.

---

### Phase 3 — The "Otto Cycle" Proving Ground (2-Domain Agility Test)
**Goal:** Prove that **one** core analytical brain adapts to completely different companies via Binding Profiles alone.

- **Deliverables:**
  1. Create `bindings/examples/network_osi.yaml` (e.g., packet/flow + syslog debug API, testing cross-layer L7 → L4 → L2 drill-down).
  2. Create `bindings/examples/logistics_cdr.yaml` (e.g., order/dispatch or telecom CDR API/DB, testing Space-Time Continuity + Lifecycle).
  3. Build a 50-question deterministic test suite covering both domains (including ambiguous questions that must return `CLARIFY`, and out-of-scope questions that must return `REJECT`).
- **Exit Criterion:** **100% pass rate** on both domains using the **exact same `core/` binary**—zero domain-specific `if/else` branches in core code.

---

### Phase 4 — The "Supreme Boss" Supervisor & Polyglot Scale (`supervisor/`)
**Goal:** Harden orchestration, fault isolation, and enterprise security.

- **Deliverables:**
  1. Implement the **Erlang/OTP Supervisor** managing Rust core workers and Python adapters over the `protocol/` boundary.
  2. Add **Bounded Cross-Layer Drill-Down** (`drill_down_layer` with `max_depth` and per-source timeouts).
  3. Add **AuthZ & Node Trust Enforcement** at plan time (unauthorized fields never queried; untrusted nodes flagged).
  4. Add **WORM Audit Store** + **Miss-Capture Loop** (every `REJECT`/`CLARIFY` logged for lexicon/binding growth).
  5. Expand dormant connector pack: MySQL, Neo4j, BigQuery, Kafka, Redis, SAP template.
- **Exit Criterion:** 24-hour soak test with simulated adapter crashes (supervisor restarts isolated adapter without dropping active sessions) and verified byte-identical trace replay.

---

### Phase 5 — Optional Control UI & FOSS Release (`ui/` + `docs/`)
**Goal:** Make AgentNeo easy to adopt, monitor, and contribute to on GitHub.

- **Deliverables:**
  1. **Optional Web UI** (acts strictly as a control/monitor plane):
     - Data Scope & Adapter Toggle panel (activate/configure connectors & bindings).
     - Live Bounded-Loop Monitor (watch the agent walk Context Tree "Police Nodes" in real time).
     - Conversation Strip with Clarification Chips + Result Canvas (tables, charts, maps, Proof Chains) + Trace Replay.
  2. **FOSS Contributor Kits:**
     - *"Write a Custom Adapter in 30 Lines"* (Python template).
     - *"Write a Company Binding Profile in 10 Minutes"* (YAML/JSON validator CLI).
- **Exit Criterion:** A new user can `git clone`, point AgentNeo at their own local debug API or sample DB, and run both Audit and Anomaly modes in under 5 minutes.

---

## 4. Day-1 Execution Rule

To avoid stalling on multi-language plumbing before the brain works:
1. Build **Phase 1 + Phase 2 + Phase 3** first using the **clean `protocol/` boundary** (Rust core + Python API/DB adapters over stdio/gRPC).
2. Wire in the **Erlang/OTP `supervisor/`** in **Phase 4** once the 2-Domain Otto Cycle test is already passing.

That way, you get a working, demonstrable deterministic brain early—and scale cleanly into the full polyglot architecture without rework.
