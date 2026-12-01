# Full System Architecture

A single-document blueprint for the complete platform: a multi-database data platform where users ask plain-English questions, a **deterministic NLU agent** (no LLM) compiles them into queries across heterogeneous DBs, and answers come back as tables, summaries, charts, or maps in one working pane. The agent is one subsystem here; this document covers everything around it too.

---

## 1. Bird's-Eye View

```mermaid
flowchart TB
    subgraph CLIENT["Client Layer"]
        UI[Web / Desktop working pane<br>chat + tables + charts + maps]
    end
    subgraph GATE["Access Layer"]
        GW[API Gateway / AuthZ]
        SESS[Session Store]
    end
    subgraph CORE["Agent Core (deterministic)"]
        NLU[NLU Engine<br>normalize, tag, score, slots]
        PLN[Query Planner]
        RND[Renderers]
    end
    subgraph DATA["Data Layer"]
        CAT[Catalog + Metadata Sync]
        GZ[Gazetteer Builder]
        EX1[Postgres Executor]
        EX2[MySQL Executor]
        EX3[BigQuery Executor]
        MAT[Pre-materialization Jobs]
    end
    subgraph OPS["Platform Ops"]
        LOG[Trace & Miss Logs]
        AUD[Audit Store]
        CFG[Config Store<br>lexicon, intents, templates]
        MON[Metrics & Health]
    end
    UI --> GW --> SESS --> NLU --> PLN
    PLN --> EX1 & EX2 & EX3
    EX1 & EX2 & EX3 --> RND --> UI
    CAT --> PLN
    GZ --> NLU
    MAT --> EX1 & EX2 & EX3
    CFG --> NLU & PLN & RND
    CORE --> LOG --> AUD
    LOG --> CFG
```

Data flows left to right in one request: question → parse → plan → execute → render → pane. All control data (lexicon, intents, catalog, templates) flows from the Config Store into the agent at load or hot-reload time; all evidence (traces, misses) flows back to feed config growth.

---

## 2. Client Layer

### 2.1 Working pane

One pane hosts three zones:

1. **Conversation strip** — user questions, agent text answers, clarification prompts as selectable chips ("Did you mean region 'North' or warehouse zone 'North'?").
2. **Result canvas** — the rendered artifact for the current answer: table, summary card, time-series chart, or **map** (Leaflet/MapLibre tiles, cell-site markers, ordered movement polylines). Text and visuals appear in the same pane, as one response unit.
3. **Context rail** — active filters (time window, subject), data freshness stamps, and an "explain this answer" disclosure that replays the parse trace for the question.

### 2.2 Client contract

```
POST /ask            { question, session_id }        -> { answer | clarify | reject, artifact, trace_id }
GET  /artifact/:id   -> rendered payload (table rows, series, geojson, tiles config)
POST /clarify        { trace_id, choice }            -> resumes the paused plan
GET  /trace/:id      -> full parse audit (dev/audit mode)
WS   /stream         -> long query progress, partial renders
```

The client never parses anything; it only renders typed responses. `clarify` renders as chips; `reject` renders with nearest-capability suggestions.

---

## 3. Access Layer

- **AuthN**: user login (SSO or local); per-user API tokens.
- **AuthZ**: role-based, enforced at plan time, not at render time. The catalog tags every column with a clearance class; the **planner filters the IR before SQL emission**, so an unauthorized column is never queried, and the agent answers "no access to X" deterministically.
- **Sessions**: in-memory/ETS or Redis map: `session_id → { preferences, recent_subjects, pending_clarifications }`. Clarification choices persist here and are promoted into the config store when they repeat.
- **Rate/size limits**: per-session concurrent queries, max result rows (rendered page size), max query wall time.

---

## 4. Agent Core (the deterministic NLU subsystem)

Full pseudocode for this subsystem lives in the companion document "Deterministic NLU Agent: Full Pseudocode Architecture". Summary of its placement here:

### 4.1 Pipeline (per question)

```
question → NORMALIZE → TAG → SCORE INTENTS → FILL SLOTS → IR → PLAN → EMIT+EXEC → RENDER
                ↘ REJECT (below threshold)      ↘ CLARIFY (tie / missing slot / ambiguity)
```

### 4.2 Engine components (written once)

| Component | Responsibility | Key invariant |
|---|---|---|
| Normalizer | lowercase, fillers, typo-fix (edit ≤ 2, domain vocab only) | numbers/IDs never altered |
| Tagger | tokenize, lemmatize, concept-tag via trie + gazetteer | same input → same tags |
| Intent Scorer | weighted lexicon sums, argmax + fixed threshold/margin | no probabilities |
| Slot Filler | gazetteer resolution + grammar rules + time grammar | ties → typed clarify |
| Planner | catalog resolution, join strategy, authz filtering | never emits SQL for unauthorized columns |
| Executors | per-DB SQL emission, parallel run, merge by declared spec | merge spec per intent, not improvised |
| Renderers | table / summary / chart / map from one result | rendering never changes semantics |

### 4.3 Result contract

Every stage returns exactly one of:

```
OK(payload) | CLARIFY(candidates) | REJECT(reason + nearest capabilities)
```

Silent wrong answers are structurally impossible; ambiguity is resolved by asking, deterministically, and the answer persists in session preferences.

---

## 5. Data Layer

### 5.1 Sources and connectors

One executor module per DB kind, uniform interface:

```
run(source, sql, params, timeout) -> { rows | error, exec_ms }
```

- Postgres/MySQL: connection pools, read-replica routing for heavy queries.
- BigQuery: job API, parameterized queries, slot-aware queueing.
- Everything read-only: the agent's DB credentials are **SELECT-only**, schema-locked. No write path exists from question to database.

### 5.2 Catalog (metadata)

The single source of truth the planner trusts:

- **Location**: concept → (source, table, column), size class (fact/dim), row estimates.
- **Joins**: annotated relationships with cardinality and strategy (`pushdown` / `stage` / `prematerialized`), key caps for staged joins.
- **Semantics**: column aliases ("tl" → tower location), valid group-bys per metric, clearance classes.
- **Sync**: a scheduled introspection job diffs live schemas against the catalog; drift raises an alert and quarantines affected intents rather than failing at query time.

### 5.3 Gazetteer builder

Periodic job that extracts distinct values of gazetteer-marked columns (numbers, cell IDs, region names, product codes), builds per-column tries with edit-distance search, and publishes a versioned snapshot. Startup loads the current snapshot; refresh is atomic swap, no restart.

### 5.4 Pre-materialization

Hot join paths (declared in the catalog) are maintained by scheduled jobs that refresh joined/aggregated tables in the cheaper DB. The planner prefers them when fresh and annotates answers with "as of HH:MM". Staleness beyond a threshold demotes the query to a live staged join.

### 5.5 Cross-DB execution rules

| Situation | Strategy |
|---|---|
| Fits one DB | direct SQL |
| Fact sharded across DBs | fan-out aggregates, merge by declared spec |
| Large fact ↔ small dim (n:1) | aggregate at fact side, resolve names in memory |
| Large ↔ large (n:n) | stage filtered key set; over key cap → ask user to narrow |
| Hot join | pre-materialized table, freshness-stamped |

---

## 6. Config Store (the platform's product)

Four hot-reloadable, git-versioned artifacts — ~60% of total build effort:

1. **Lexicon**: surface forms → concepts with weights; synonym/alias tables.
2. **Intent registry**: 30–150 intents, each with triggers, required/optional slots, a SQL template, a merge spec, and default render.
3. **Catalog** (§5.2).
4. **Templates**: per-intent SQL (dialect-emitted) and per-render answer templates.

Hot reload: config changes swap in atomically; in-flight questions finish on the old version. Adding "work #100" of the agent = adding entries to these four files, never engine code.

---

## 7. Observability & the Growth Loop

- **Trace log**: every question stores tokens → tags → intent scores → slots → IR → SQL → rows → render, keyed by `trace_id`. Any answer is replayable byte-for-byte (determinism audit).
- **Miss capture**: every REJECT and CLARIFY lands in a review queue. Weekly triage: new lexicon entries, new intents, catalog fixes. This loop is how resolution goes from ~70–80% at first release past 90%.
- **Metrics**: resolution rate, clarify rate, per-intent latency, per-source latency/error, result sizes, key-cap breaches.
- **Audit store** (append-only, WORM): who asked what, when, which data was touched, and the SQL executed. Essential for lawful-intercept/forensic-class workloads; retention per compliance policy.
- **Health**: executor heartbeats, catalog sync status, gazetteer snapshot age, materialization freshness.

---

## 8. Technology Choices

| Layer | Recommendation | Rationale |
|---|---|---|
| Agent core | **Rust** | fst/trie gazetteer, `strsim` edit distance, `rust-stemmers`, sqlx + BigQuery crates, single static binary |
| Alternative core | Erlang/OTP | if the always-on concurrent serving layer is the priority; NLU written as pure rules (no mature lemmatizer, acceptable since domain tables cover it) |
| Gateway/API | Rust (axum) or Elixir/Phoenix | matches core choice |
| Session store | Redis or ETS | clarify state, preferences |
| Map | Leaflet/MapLibre + tile server in client | planner emits GeoJSON; client draws |
| Config | git repo + loader with atomic swap | versioning, review, rollback |
| Materialization jobs | cron/scheduler in Rust or dbt-style SQL jobs | freshness stamps into catalog |

---

## 9. Deployment Topology

```
[ LB ] → [ Gateway xN ] → [ Agent core xN ]  (stateless; sessions in Redis)
                              ↓
        [ Postgres pool ][ MySQL pool ][ BigQuery jobs ]
                              ↓
        [ Catalog sync job ][ Gazetteer builder ][ Materializer ]  (sidecars/cron)
                              ↓
        [ Trace/Audit store ][ Metrics stack (Prometheus/Grafana) ]
```

- Agent cores are stateless and horizontally scalable; all shared state is in Redis + stores.
- Executors sit next to their DBs (network proximity); planner coordinates fan-out.
- One binary/image serves gateway + core for small deployments; split when load demands.

## 10. Security Posture

1. Read-only, schema-locked DB credentials; no write path anywhere.
2. AuthZ filtered at plan time per user role (§3).
3. Question text, parsed IR, and SQL all retained for audit; PII columns flagged in catalog with masking applied at render time when the role lacks clearance.
4. Bounded everything: edit distance ≤ 2, result row caps, staged-join key caps, per-source timeouts. A bad question can be slow, never unbounded.

## 11. Build Plan (whole platform)

| Phase | Deliverable | Exit criterion |
|---|---|---|
| 1. Agent skeleton | NLU engine on toy lexicon, REPL in | "top 5 X by Y" → correct IR |
| 2. One source end-to-end | Catalog v0, planner, Postgres executor, table renderer | 20 intents answer against one DB |
| 3. Multi-DB | Join annotations, staging, fan-out + merge | cross-DB question answers correctly |
| 4. Clarification + authz | Typed clarify/reject, roles, session prefs | no silent wrong answer on 100-question test set |
| 5. Rendering | chart + map + summary from same IR | one IR renders in all modes |
| 6. Platform ops | trace/miss logs, gazetteer builder, materializer, metrics | 24h soak, replay determinism verified |
| 7. Domain buildout | full lexicon + 30–80 intents from real schema | ≥ 80% resolution, misses flowing into config |

## 12. Honest Cost Map

1. **Config is the product** (§6): ~60% of effort, grown via the miss loop (§7).
2. **Ambiguity discipline is integrity**: clarify-instead-of-guess is the design, not a failure.
3. **The agent is ~25% of the platform.** Connectors, catalog sync, gazetteer lifecycle, audit, and the client pane are the other 75% — budget accordingly.