# AgentNeo v2 — Federated Context Tree, Composable Deterministic Loop & Polyglot Supervisor

> **Version note:** This document rethinks and supersedes the v1 assumptions in [project-direction-analysis-and-foss-agent-review.md](file:///d:/koustoov/AgentNeo/project-direction-analysis-and-foss-agent-review.md) based on architectural feedback. v1 assumed a centralized ingestion store (DuckDB) and fixed per-intent templates. **v2** models AgentNeo as a **federated, index-only supervisor** ("supreme boss") that routes queries across a **Context Tree** and **composes** custom deterministic plans on demand.

---

## 1. Where v1 Missed the Mark (Honest Rethink)

1. **v1 assumed "ingest & normalize everything first."**  
   That repeats the LLM/RAG mistake—scraping and duplicating huge datasets just to search a needle in a haystack.
   - **v2 shift:** **Use data, do not store it.** Store only a minimal, context-based **Tree Index** of trusted pointers ("police nodes") that know *who* holds *what* and *where* to ask next.

2. **v1 assumed "1 intent = 1 hardcoded SQL template."**  
   Users do not ask creative/probabilistic questions, but they *do* ask for **$N$ different customizations** of the same underlying datasets. You cannot hardcode every possible combination.
   - **v2 shift:** **Identify needs → compose deterministically.** Instead of picking one rigid template, the engine extracts the user's customization primitives (entities, filters, joins, aggregations, transforms, anomaly checks) and **composes** a valid deterministic plan from algebraic building blocks.

3. **v1 assumed "shrink to Python + DuckDB only."**  
   AgentNeo originated from an enterprise telecom deployment and is becoming FOSS—not by stripping out enterprise connectors, but by making **all connectors modular and lazy-activated** across a **polyglot mix environment** (Rust + Erlang + Python), where each language does what it is best at.

---

## 2. The Four Pillars of AgentNeo v2

### Pillar 1: Context Tree & Trusted Node Routing ("Police Nodes")

Instead of copying raw structured or unstructured data into a central warehouse, AgentNeo maintains a **minimal Context Tree** in memory/index:

```
[Root: AgentNeo Context Tree]
 ├── [Domain: Telecom / CDR] ──► (trust: verified, adapter: postgres_cdr)
 │     ├── [Index: msisdn_range / cell_id]
 │     └── [Index: tower_geo] ──► (adapter: clickhouse_geo)
 ├── [Domain: Graph / Entities] ──► (adapter: neo4j_links)
 ├── [Domain: Enterprise ERP] ──► (adapter: sap_custom)
 └── [Domain: Web / Unstructured] ──► (adapter: live_query_node)
```

- **Minimal, context-based memory:** Each tree node stores *only* index metadata (what concepts, key ranges, entity types, or capabilities live there) and routing pointers—never the payload itself.
- **Trusted Signposts ("Police Nodes"):** When the agent does not know where a piece of data lives, it does not scan everything; it queries the **trusted node** at the relevant branch, receives the exact next hop or sub-index, and follows it deterministically.
- **Use, don't store:** Data is fetched/streamed at query time from the authoritative source and discarded after rendering/auditing (except when explicitly cached or audited by policy).
- **Future Trust Layer:** Each node carries a trust/clearance profile (and later, verification/attestation of node honesty—handling *"the police's intention"*).

---

### Pillar 2: Composable Deterministic Loop (Needs → Customization)

An LLM looping agent *guesses* its next tool call. AgentNeo's deterministic loop **resolves needs and composes**:

```
User Request (Custom data view / anomaly check)
   │
   ▼
[1. NEED EXTRACTION] ──► Deterministic NLU: identify entities, metrics,
   │                     transforms, time bounds, output shape, mode (Audit | Anomaly)
   ▼
[2. CONTEXT TREE LOOKUP] ──► Walk tree nodes (query-and-response) to locate
   │                         which active/dormant adapters hold the required pieces
   ▼
[3. CLARIFY IF AMBIGUOUS] ──► Tie or missing bound? Ask user, save to session
   │
   ▼
[4. PLAN COMPOSITION] ──► Assemble a custom DAG from deterministic operators:
   │                      Scan -> Filter -> Join/Correlate -> Transform -> Aggregate -> AnomalyRule
   ▼
[5. SUPERVISED EXECUTION] ──► Dispatch sub-plans to adapters, merge by spec,
   │                          optionally trigger bounded drill-down rules (if Anomaly Mode)
   ▼
[6. RENDER + TRACE] ──► Output table / chart / map / logical reasoning chain + full trace_id
```

Because Step 4 **composes** operators rather than picking one static file, $N$ different user customizations over the same datasets work without hardcoding $N$ templates.

---

### Pillar 3: AgentNeo as "Supreme Boss" (Torrent-Style Supervisor)

AgentNeo acts as the **central supervisor and tracker**, not a database:

- **Adapter Discovery (Query & Response):** Just like a BitTorrent peer/tracker network where no single peer holds everything, AgentNeo queries registered adapters (*"who has `msisdn` + `SAP invoice` for this window?"*), gets deterministic capability responses, and coordinates assembly.
- **Health & Lifecycle Supervision:** AgentNeo monitors adapter heartbeats, timeouts, row/key caps, and circuit breakers. A failing or slow adapter is isolated without crashing the supervisor.
- **On-Demand Activation:** Connectors for **MySQL, Postgres, ClickHouse, Neo4j, BigQuery, Redis, Kafka, WORM Audit Store, SAP, Web Scrapers** live in the registry as dormant plugins and are **activated only when a query/tree route needs them**.
- **Adapts, Never Rejects Unnecessarily:** If a user brings a custom system (e.g., SAP or an internal REST API), they implement the small **Adapter Contract** (`describe_index()`, `estimate()`, `execute_slice()`), and AgentNeo immediately integrates it into the Context Tree.

---

### Pillar 4: Polyglot Mix Environment (Right Tool per Layer)

Rather than forcing one language everywhere, AgentNeo splits cleanly by strength:

| Layer | Language | Why |
|---|---|---|
| **Supervisor & Distributed Router** | **Erlang / OTP** (or Elixir) | Supervision trees, fault isolation, massive concurrent query-response orchestration, hot code/config reload, adapter lifecycle monitoring. |
| **NLU, Context Tree & IR Compiler** | **Rust** | Deterministic FST/trie lexicon, bounded edit-distance, ultra-fast Context Tree traversal, type-safe composable IR & SQL/plan emission. |
| **Connectors, Scrapers & Rule Packs** | **Python** | Unmatched ecosystem for DB drivers (ClickHouse, Neo4j, BigQuery, SAP, Kafka), unstructured parsers/scrapers, and statistical/logical anomaly rules. |

**The Glue (Critical Boundary):**  
All three layers communicate over one clean, versioned **Adapter & Core Protocol** (e.g., **gRPC / Arrow Flight** or **MsgPack over stdio/Unix sockets**). That means a FOSS contributor can write a new connector or anomaly pack in **Python** (or Rust/Go) without ever touching Erlang or Rust internals.

---

## 3. Honest Engineering Challenges in v2 (To Solve Early)

This architecture is much more original and powerful than v1, and it introduces three real engineering problems we must design for explicitly:

1. **The Composable IR Boundary:**  
   To handle $N$ customizations without an LLM, the IR cannot be free-form—it needs a **clean, closed set of composable operators** (e.g., `fetch`, `filter`, `project`, `join`, `aggregate`, `window`, `correlate`, `rule_eval`) plus adapter capability flags (so the planner knows whether an adapter supports pushdown `filter`/`aggregate` or only raw `fetch`).

2. **Cross-Adapter Joins Without a Central Warehouse:**  
   If Source A is Postgres and Source B is Neo4j or a live web endpoint, joining them requires deterministic **key-shipping / staged semi-joins** (with strict `key_cap` limits) coordinated by the supervisor—matching the `n:1` pushdown and `n:n` staged rules already drafted in [deterministic-nlu-agent-full-pseudocode-architecture.md](file:///d:/koustoov/AgentNeo/deterministic-nlu-agent-full-pseudocode-architecture.md).

3. **Context Tree Freshness & Node Trust:**  
   Because data is not stored centrally, the Context Tree relies on adapters publishing accurate index manifests. Adapters need a lightweight **manifest sync / heartbeat** so stale tree pointers don't route queries to dead or renamed fields—and each node needs explicit **AuthZ + trust metadata** (*"police node verification"*).

---

## 4. Suggested Next Step (No Git Yet — Docs First)

Before writing code, the cleanest next step is to define the **two core contracts** that make this entire polyglot system click together:

1. **The Context Tree & Adapter Protocol (`v2-protocol-spec.md`):** Exact message schemas for `register_node`, `query_index`, `execute_slice`, and `health_heartbeat` across Erlang ↔ Rust ↔ Python.
2. **The Composable IR & Anomaly Rule Spec (`v2-composable-ir-spec.md`):** The exact operator algebra that turns user intent into $N$ deterministic customizations + Premise→Rule→Conclusion anomaly chains.
