# AgentNeo v3 — The "Otto Cycle" Principle Engine: Company-Agile Deterministic Reasoning

> **Version note:** This document evolves **v2** ([project-direction-analysis-v2-federated-context-tree.md](file:///d:/koustoov/AgentNeo/project-direction-analysis-v2-federated-context-tree.md)) into **v3**.  
> v2 established the **Context Tree ("Police Nodes")**, **Torrent-style Supervisor**, **Polyglot Mix (Erlang + Rust + Python)**, and **Composable Loop**.  
> **v3** solves the core agility problem: *How does one deterministic core adapt to any company (e.g., Network Traffic Analysis, Telecom CDR, Finance/SAP) and detect anomalies without rewriting the engine?*

---

## 1. The Core Insight: The "Otto Cycle" Principle

If you understand the **Otto Cycle** (Intake → Compression → Combustion → Exhaust, plus thermodynamic & mechanical bounds), you understand **every petrol car in the world**. Different manufacturers customize displacement, turbocharging, fuel injection, and sensor tolerances—but the **governing principle is identical**.

Most enterprise AI/analytics tools fail because they try to learn a company's behavior from scratch (probabilistic black-box ML/LLMs) or hardcode brittle per-company SQL scripts.

**AgentNeo v3 flips this:**
1. **Universal System Principles ("Archetypes")** define *what ideal behavior looks like* for a class of systems.
2. **Company Binding Profiles ("Spec Sheets")** map a specific company's messy data sources (packets, logs, DBs, ERPs) and local tolerances onto those principles.
3. **Deterministic Anomaly Detection** is simply:
   $$\text{Anomaly} = \Delta(\text{Observed Reality},\ \text{Ideal Reference Model}) \quad \text{beyond Company Tolerance}$$

Because the principle is invariant, **AgentNeo adapts to any company by changing bindings and tolerances—not engine code.**

---

## 2. The 3-Layer Agile Architecture

```
┌─────────────────────────────────────────────────────────────────────────┐
│ LAYER 1: UNIVERSAL PRINCIPLE ARCHETYPES (Built once in AgentNeo Core)   │
│  • Flow Conservation   • Protocol/State Lifecycle   • Space-Time Bounds │
│  • Ratio/Parity Laws   • Baseline Envelope          • Graph/Topology    │
└───────────────────────────────────┬─────────────────────────────────────┘
                                    │ binds to
┌───────────────────────────────────▼─────────────────────────────────────┐
│ LAYER 2: COMPANY BINDING PROFILE (Agile per-company config/spec sheet)  │
│  • Data Scope (Context Tree nodes: pcap, Zeek, syslog, Postgres, SAP)   │
│  • Role Mapping (src_ip -> actor_a, bytes_in -> flow_in, ts -> clock)   │
│  • Custom Tolerances & Rules (max_rtt=120ms, allowed_ports=[80,443])    │
└───────────────────────────────────┬─────────────────────────────────────┘
                                    │ executes over
┌───────────────────────────────────▼─────────────────────────────────────┐
│ LAYER 3: FEDERATED ADAPTERS & CONTEXT TREE (Erlang + Rust + Python)     │
│  • Query-and-response routing ("Police Nodes") — use data, don't store  │
│  • Lazy-activated connectors (packets, logs, SQL, graph, streaming)     │
└─────────────────────────────────────────────────────────────────────────┘
```

---

## 3. Universal Principle Archetypes (The "Otto Cycles" of Data)

Instead of 1,000 company-specific rules, almost every operational/forensic domain reduces to a small library of **first-principles archetypes**:

| Archetype | Ideal Principle (Invariant) | Example: Network Traffic Analysis | Example: Telecom / Enterprise |
|---|---|---|---|
| **1. Flow Conservation** | `sum(inputs) ≈ sum(outputs) + known_loss` | Packets/bytes sent by host A ≈ received/forwarded by router B | Billed minutes ≈ switch CDRs; inventory in ≈ out + stock |
| **2. State Lifecycle** | Valid state transitions & step timeouts (`S1 → S2 → S3`) | TCP `SYN → SYN-ACK → ACK` without half-open floods or orphaned resets | Call `SETUP → RING → ANSWER → RELEASE`; Order → Invoice → Pay |
| **3. Space-Time Continuity** | Entity cannot traverse distance `d` in time `Δt` above `v_max` | Same session/token active from two distant ASNs within 2 seconds | Same SIM/IMEI hitting towers 500 km apart in 3 minutes |
| **4. Baseline Envelope** | Observed metric stays within deterministic historical band (e.g., rolling median ± k·IQR) | Traffic volume/entropy at 03:00 vs. company's 03:00 historical profile | Sudden 10x spike in international calls or failed logins |
| **5. Structural / Graph Parity** | Expected edge symmetry, degree bounds, no forbidden paths | Internal DB server suddenly initiating outbound connections to unknown external IPs | Dormant account suddenly fanning out to 200 new recipients |

**Why this is agile:**  
If a company is in **Network Traffic Analysis**, they activate Archetypes **1, 2, 4, and 5**, point them at their **Packet + Log Adapters**, and immediately get deterministic, explainable anomaly detection.

---

## 4. Walkthrough: Network Traffic Analysis Company (Same Core, Zero Code Change)

Suppose a user deploys AgentNeo at a network security/traffic company with **PCAP/NetFlow**, **Zeek/Firewall logs**, and a **CMDB asset DB**:

1. **Adapters Join the Context Tree:**
   - `pcap_flow_adapter` registers index: `{ concepts: [src_ip, dst_ip, bytes, packets, flags, ts] }`
   - `syslog_adapter` registers index: `{ concepts: [host, auth_event, severity, ts] }`
   - `cmdb_adapter` registers index: `{ concepts: [ip, asset_tier, owner, allowed_ports] }`
2. **Company Binding Manifest ("Spec Sheet"):**
   - Maps `pcap.src_ip → actor_a`, `pcap.dst_ip → actor_b`, `pcap.flags → lifecycle_state`, `cmdb.allowed_ports → policy_set`.
   - Sets company tolerances: `syn_ack_timeout_ms = 500`, `baseline_iqr_k = 3.0`.
3. **User Asks:** *"Check east-west traffic anomalies in Subnet 10.4.x.x over the last 2 hours and explain why."*
4. **Deterministic Loop Executes:**
   - **Need Extraction:** Scope = `10.4.0.0/16`, Window = `now - 2h`, Mode = `Anomaly + Trace`.
   - **Context Tree Walk:** Queries Police Nodes → routes to `pcap_flow_adapter` + `cmdb_adapter` (leaves `syslog_adapter` dormant unless needed).
   - **Ideal vs. Observed Comparison:**
     - Runs **State Lifecycle** → finds 4,200 `SYN` without `ACK` from `10.4.2.19` (violates `syn_ack_timeout_ms`).
     - Runs **Structural Parity** → `10.4.2.19` is contacting port `445` on 38 hosts, violating `cmdb.allowed_ports`.
   - **Bounded Drill-Down Loop:** Anomaly fires on `10.4.2.19` → supervisor automatically activates `syslog_adapter` for `host = 10.4.2.19` in the same 2h window to gather correlated auth failures.
5. **Deterministic Output:**
   - **Logical Proof Chain:** `Ideal (Allowed Ports & Lifecycle) + Observed (38x port 445 SYN-only + 14 failed SSH logins) + Tolerance (0 allowed) → Conclusion: Lateral Scan / Port-Sweep Anomaly on 10.4.2.19`.
   - **Full Parse & Execution Trace** (`trace_id`) for auditability.

---

## 5. Rethinking the Composable IR (Dual-Plane Operators)

In v2, the IR only had relational data operators. To make v3 truly agile across any company, the **Composable IR** needs **two planes**:

1. **Data Plane Operators** (fetch & shape across any adapter):
   - `fetch(node, slice_spec)`
   - `filter(predicates)`
   - `correlate(left, right, key, window)` *(works across SQL, logs, graphs, packets)*
   - `window(tumbling | sliding, duration)`
   - `aggregate(group_by, metrics)`

2. **Principle Plane Operators** (ideal vs. observed reasoning):
   - `bind_archetype(archetype_id, role_map, tolerances)`
   - `compute_ideal(archetype, historical_slice | invariant_spec)`
   - `diff_ideal(observed, ideal)` → emits typed `Deviation` records
   - `drill_down_if(deviation_predicate, next_node, max_depth)` *(the bounded deterministic loop)*
   - `emit_proof(observed, ideal, rule, conclusion)`

**Key property:** Neither plane contains company-specific logic. All company agility lives in the **Binding Profile + Context Tree Manifests**.

---

## 6. Honest Critique of v3 (What Makes This Hard—and Worth It)

This is genuinely out-of-the-box, and there are **two hard engineering truths** to respect so it doesn't stay theoretical:

1. **The "Ideal" Has Two Different Sources:**
   - **Hard Invariants** (e.g., TCP state machine, `A + B = C`, speed-of-travel bounds) are universal and exact.
   - **Behavioral Ideals** (e.g., *"what is normal traffic for this specific company on a Tuesday night?"*) cannot be hardcoded—they must be computed **deterministically** from the company's own historical windows (rolling quantiles/medians/ratios, zero black-box ML).

2. **Log & Packet Adapters Must Normalize Schema at the Edge:**
   - The core engine should never write regexes for raw Cisco syslog or PCAP bytes.
   - Each **Python/Rust Edge Adapter** is responsible for exposing a clean, typed virtual table/stream (`describe_index()`), so the Core Engine can bind *any* company's telemetry to an Archetype cleanly.

---

## 7. Next Milestone (Proving Agility)

To prove this isn't just a nice theory, the sharpest next step is a **2-Domain Agility Spec** (still docs, before code):
- Define **1 Core IR + 2 Archetypes** (e.g., `State Lifecycle` + `Baseline Envelope`) and test-map them on paper against **two completely different companies**:
  1. **Network Traffic Analysis** (packets + logs + CMDB)
  2. **Telecom CDR / Fraud** (calls + cells + subscribers)
- If the **exact same IR operators** handle both without changing a single core rule, the "Otto Cycle" architecture is proven.
