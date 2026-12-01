# Deterministic NLU Agent: Full Pseudocode Architecture

A complete blueprint for a no-LLM, 100% deterministic natural-language agent over multiple database systems. The agent is a **compiler**: English question in, IR in the middle, SQL + rendered answers out. Adding capability #100 means adding config data, not code.

---

## 0. System Overview

```mermaid
flowchart LR
    U[User question] --> N[NORMALIZE]
    N --> T[TAG]
    T --> I[SCORE INTENTS]
    I --> S[FILL SLOTS]
    S --> P[BUILD IR]
    P --> PL[PLAN]
    PL --> E[EMIT + EXEC]
    E --> R[RENDER]
    R --> A[Answer: table / map / text]
    I -- low score --> X[REJECT]
    S -- tie --> C[CLARIFY]
    PL -- missing slot --> C
```

Layers (one process each, or modules in one binary):

1. **Front** — session management, question intake.
2. **NLU core** — normalize, tag, intent score, slot fill.
3. **Planner** — IR validation, source selection, join strategy.
4. **Executors** — per-DB connectors, fan-out, merge.
5. **Renderers** — table, map, summary templates.
6. **Config store** — lexicon, intent registry, catalog, templates (hot-reloadable data).
7. **Observability loop** — full parse-trace logging, miss capture, feedback back into config.

---

## 1. Config Store (the real product)

Four artifacts, all plain data, hot-reloadable, versioned in git.

### 1.1 Lexicon

Maps surface forms to concepts with weights. Includes domain words, synonyms, abbreviations, and the live data gazetteer.

```
LEXICON = {
  entries: [
    { forms: ["tl","tower","site","cell location"],
      concept: "TOWER_LOCATION", weight: 1.0 },
    { forms: ["called","called up","dialled","spoke"],
      concept: "CALL", weight: 1.0 },
    { forms: ["top","best","highest","most"],
      concept: "RANK_DESC", weight: 0.8 },
    { forms: ["on a map","map","plot","show map"],
      concept: "RENDER_MAP", weight: 1.2, layer: "render_cue" },
    ...
  ],
  gazetteer: [
    { value: "98XXXXXXXX", candidates: [
        { column: "cdr.msisdn",        kind: "phone", compat: ["*"] },
        { column: "subs.imei",         kind: "id",    compat: ["TRACE_NUMBER"] }
    ]},
    { value: "NORTH", candidates: [
        { column: "cells.region",  kind: "region", compat: ["*"] },
        { column: "cells.zone",    kind: "zone",   compat: ["*"] }
    ]},
    ...
  ]
}
```

Storage: trie keyed on normalized surface form; lookup returns entries within edit distance ≤ 2 (fuzzy tier discounted by distance).

### 1.2 Intent Registry

```
INTENTS = {
  TRACE_NUMBER: {
    triggers:  { "trace":1.0, "activity":0.9, "calls":0.5,
                 "use":0.6, "know about":0.7 },
    requires:  [ subject:IDENT ],
    optional:  [ window:TIME, filter:CONCEPT, render:RENDER_MODE, limit:N ],
    plan:      "trace_number.sql.tmpl",
    default_render: "table"
  },
  TOP_N: {
    triggers:  { "top":1.0, "most":0.9, "highest":0.9, "rank":0.8 },
    requires:  [ metric:METRIC, n:N ],
    optional:  [ window:TIME, dim:GROUPBY, filter:CONCEPT ],
    plan:      "top_n.sql.tmpl",
    default_render: "table"
  },
  TREND: {
    triggers:  { "trend":1.2, "over time":1.2, "growth":1.0,
                 "monthly":0.8, "weekly":0.8, "last":0.3 },
    requires:  [ metric:METRIC ],
    optional:  [ window:TIME, dim:GROUPBY, filter:CONCEPT, render:RENDER_MODE ],
    plan:      "trend.sql.tmpl",
    default_render: "chart"
  },
  PLOT_TL: {
    triggers:  { "map":1.0, "plot":1.0, "tl":0.8 },
    requires:  [ subject:IDENT ],
    optional:  [ window:TIME, trace_mode:TRACE_SET|TRACE_PATH ],
    plan:      "tower_history.sql.tmpl",
    default_render: "map"
  },
  ...  # 30-150 of these cover the whole domain
}
```

### 1.3 Catalog

Where every concept physically lives, and how sources join.

```
CATALOG = {
  sources: {
    cdr_db:  { kind: "postgres", dsn: "...", dialect: "postgres" },
    subs_db: { kind: "mysql",    dsn: "...", dialect: "mysql" },
    cells_db:{ kind: "bigquery", dsn: "...", dialect: "bigquery" }
  },
  columns: {
    "cdr.msisdn":      { concept: "IDENT",  source: "cdr_db", table: "cdr",
                         col: "msisdn", size_class: "fact" },
    "cdr.cell_id":     { concept: "CELL",   source: "cdr_db", table: "cdr",
                         col: "cell_id", size_class: "fact" },
    "cells.lat":       { concept: "LAT",    source: "cells_db", table: "cells",
                         col: "lat", size_class: "dim" },
    ...
  },
  joins: [
    { a: "cdr.cell_id", b: "cells.cell_id", card: "n:1",
      strategy: "pushdown" },
    { a: "cdr.msisdn",  b: "subs.sub_id",   card: "n:1",
      strategy: "pushdown", small_side: "subs_db" },
    { a: "cdr.msisdn",  b: "billing.acct",  card: "n:n",
      strategy: "stage", key_cap: 1000000 }
  ],
  prematerialized: [
    { name: "cdr_cells_daily", covers: ["cdr","cells"],
      freshness: "1h", location: "cdr_db" }
  ]
}
```

### 1.4 Templates

One SQL template per intent, per dialect variant handled by a dialect emitter; one answer template per render mode.

```
# trace_number.sql.tmpl
SELECT cell_id, ts, direction, duration
FROM {{ fact_table }}
WHERE msisdn = {{ subject }}
  {% if window %} AND ts BETWEEN {{ window.from }} AND {{ window.to }} {% endif %}
  {% for f in filter %} AND {{ f.col }} {{ f.op }} {{ f.value }} {% endif %}
ORDER BY ts
```

---

## 2. The Engine (written once)

### 2.1 Normalizer

```
function normalize(text, lexicon):
    t = lowercase(strip_punctuation(text))
    t = expand_abbreviations(t, lexicon)          # "tl" -> "tower location" awareness kept as alias, not rewrite
    t = remove_fillers(t, FILLERS)                 # "please","can you","show me the","i want to know"
    tokens = split(t)
    tokens = [ fix_typo(tok) for tok in tokens ]   # see 2.2
    return tokens

function fix_typo(tok):
    if tok in lexicon: return tok
    best = lexicon.fuzzy_lookup(tok, max_dist=2)
    if best exists and length(tok) >= 4: return best.form
    return tok    # numbers, unknown proper nouns pass through untouched
```

### 2.2 Tagger (concept annotation)

```
function tag(tokens, lexicon, gazetteer):
    tags = []
    for i, tok in enumerate(tokens):
        hits = lexicon.lookup(tok)                  # exact tier
        if not hits:
            hits = lexicon.fuzzy_lookup(tok, 2)     # fuzzy tier, weight * (1 - dist/3)
        g_hits = gazetteer.fuzzy_lookup(tok, 2)     # data values, see 4.2
        tags.append({ pos: i, token: tok,
                      lex_hits: hits, gaz_hits: g_hits,
                      shape: classify(tok) })       # NUMBER, ALNUM_ID, DATE_CANDIDATE, WORD
    return tags
```

Lemmatization sits here: suffix rules (`-s,-es,-ed,-ing`) + an irregular-forms table, applied before lookup. ~200 table entries + 6 rules cover domain English.

### 2.3 Intent Scorer (deterministic argmax)

```
function score_intents(tags, intents):
    scores = {}
    for intent in intents:
        s = 0
        for concept, w in collect_concepts(tags):
            if concept in intent.triggers:
                s += intent.triggers[concept] * w
        # hard rejections, not soft penalties
        if intent.requires and missing_all_requirements(tags, intent):
            s = 0
        scores[intent.name] = s
    ranked = sort_desc(scores)
    if ranked[0].score < THRESHOLD:            return REJECT(ranked[:3])
    if ranked[0].score - ranked[1].score < MARGIN: return CLARIFY_INTENT(ranked[:2])
    return OK(ranked[0].intent)
```

Constants: `THRESHOLD ≈ 1.0`, `MARGIN ≈ 0.3`. Both are fixed config, not learned probabilities.

### 2.4 Slot Filler (semantic grammar)

```
function fill_slots(intent, tags, gazetteer, catalog):
    slots = { required: {}, optional: {} }

    # 1. identity slots from gazetteer hits
    for tag in tags where tag.gaz_hits:
        cands = resolve_gazetteer(tag.gaz_hits, intent, catalog)   # see 4.2
        if cands.status == TIE:  return CLARIFY(cands)
        slots.attach(cands)

    # 2. pattern rules (position-based)
    for rule in intent.grammar_rules:
        if match(rule, tags): slots.attach(rule.slot, extract(rule, tags))

    # 3. shape rules
    slots.n      = first(tags where shape == NUMBER)   if intent needs N
    slots.window = parse_time(tags)                    # deterministic time grammar, see 2.5

    # 4. render mode
    slots.render = "map"    if RENDER_MAP in tags
              else "table"  if RENDER_TABLE in tags
              else intent.default_render

    # 5. validation
    for req in intent.requires:
        if req not in slots: return CLARIFY_MISSING(req)  # "Which number do you mean?"
    return OK(slots)
```

### 2.5 Deterministic Time Grammar

```
function parse_time(tags):
    if "between X and Y"      -> { from: parse_date(X), to: parse_date(Y) }
    if "last N <unit>s"       -> { from: now - N units, to: now }
    if "since|after DATE"     -> { from: DATE, to: now }
    if "yesterday|today"      -> fixed windows
    if "in <month> <year>"    -> calendar month
    if "this|last quarter"    -> quarter bounds (fixed fiscal rule)
    else                      -> {}   # absent, not guessed
```

### 2.6 Planner

```
function plan(intent, slots, catalog):
    # 1. resolve columns for every slot concept
    cols = { slot: catalog.resolve(concept) for slot in slots }

    # 2. source selection
    sources = distinct(sources of all cols)
    required_joins = catalog.joins_needed(cols)

    # 3. join strategy (deterministic, priority order)
    for j in required_joins:
        if j.prematerialized and fresh(j):   use j.materialization
        elif j.card == "n:1":                strategy = PUSHDOWN
        elif j.card == "n:n":                strategy = STAGE
        if strategy == STAGE and est_keys(slots) > j.key_cap:
             return CLARIFY_NARROW(j, est_keys)

    # 4. validate
    for col in cols: assert col exists and dialect supported
    if any col ambiguous: return CLARIFY(cols)

    return IR { intent, slots, cols, sources, joins, render }
```

### 2.7 Executors

```
function execute(ir):
    plans = [ emit_sql(ir, src, dialect(src)) for src in ir.sources ]
    results = parallel_run(plans)             # one worker per source, timeouts per source
    return merge(results, ir.intent.merge_spec)   # e.g. sum across shards, sort, dedupe
```

Merge specs are declared per intent (`sum`, `union`, `concat`, `none`), never improvised.

### 2.8 Renderers

```
function render(result, ir):
    switch ir.render:
      "table":   render_table(result, ir.cols)
      "summary": render_summary(result, TEMPLATES[ir.intent])   # pure template, numbers from result
      "map":     render_map(result)          # markers; if TRACE_PATH: ordered polyline by ts
      "chart":   render_series(result)
    attach_metadata(catalog.freshness, row_count, execution_ms)
```

### 2.9 Top-level session loop

```
function handle(question, session):
    trace = TraceLog.start(question)
    tokens = normalize(question)                      ; trace.step("normalize", tokens)
    tags   = tag(tokens)                              ; trace.step("tag", tags)
    step1  = score_intents(tags)
    match step1:
      REJECT(r)        -> answer("I can't do that. Nearest capabilities: ", r); log_miss()
      CLARIFY_INTENT(c)-> return ask(c)
      OK(intent):
        step2 = fill_slots(intent, tags)
        match step2:
          CLARIFY(c)  -> return ask(c)              # resolution persisted to session prefs
          OK(slots):
            ir    = plan(intent, slots)
            match ir:
              CLARIFY(c) -> return ask(c)
              OK(ir):
                res = execute(ir)
                return render(res, ir)
    trace.finish()
```

Every clarify answer updates `session.preferences` (per value→column decisions) so repeated ambiguities stop asking.

---

## 3. Cross-DB Execution Details

| Situation | Strategy |
|---|---|
| Query fits one DB | Direct SQL, no fan-out |
| Same fact sharded across DBs | Fan-out aggregates, merge by declared spec |
| Large fact ↔ small dim (n:1) | Aggregate in fact DB, resolve names in memory |
| Large ↔ large (n:n) | Stage: extract filtered key set → ship keys → filter remote. Key cap; exceed → ask user to narrow |
| Hot join path | Prefer pre-materialized table; annotate answer with freshness |

---

## 4. Determinism Guarantees (and how they hold)

1. **No probabilities anywhere.** Weights are hand-assigned salience, scores are sums, thresholds are fixed. Same question → same plan, byte-identical.
2. **Ambiguity → typed clarification, never a guess.** The planner returns `resolved | clarify | reject`. Silent wrong answers are structurally impossible.
3. **Fuzzy matching is bounded.** Edit distance ≤ 2, only against the domain vocabulary. Numbers and IDs are never typo-corrected.
4. **Every parse is traced.** Each question logs tokens → tags → scores → slots → plan → SQL. Any answer can be replayed and audited — essential for a CDR/forensic-class workload.

### 4.1 Gazetteer disambiguation

```
function resolve_gazetteer(hits, intent, catalog):
    scored = []
    for h in hits:
        s  = h.base_score
        s += catalog.compatibility(h.column, intent)   # is this column usable by this intent?
        s += cue_boost(hits, h.column)                 # adjacent noun cue: "zone" -> zone column
        scored.append((h, s))
    top = sort_desc(scored)
    if top[0].score - top[1].score >= MARGIN: return RESOLVED(top[0])
    if top[0].score == top[1].score:          return TIE(top[:2])   # -> clarification
    return RESOLVED(top[0])
```

### 4.2 Gazetteer lifecycle

Load from DBs at startup into an fst/trie; scheduled refresh (rows changed, new cells added); values above a frequency threshold indexed per column, not globally.

---

## 5. Build Plan

| Phase | Deliverable | Exit criterion |
|---|---|---|
| 1. Skeleton | Engine: normalize → tag → score on toy lexicon, REPL | "top 5 X by Y" parses to correct IR |
| 2. Catalog + planner | 2 DBs, join annotations, SQL emit, executor | A cross-DB join question answers correctly |
| 3. Clarification loop | Typed clarify/reject, session prefs, trace log | No silent wrong answer on a 100-question test set |
| 4. Renderers | Table, summary, chart, map | Same IR renders in all modes |
| 5. Domain buildout | Full lexicon + 20-30 intents for the real schema | ≥ 80% of sample question set resolved, misses logged |
| 6. Hardening | Timeouts, key caps, gazetteer refresh, audit replay | 24h soak, replay determinism verified |

## 6. The Two Honest Cost Centers

1. **Config is the product.** Lexicon, registry, catalog, and templates take ~60% of total effort. Build the miss-logging loop from day one; config grows from real questions.
2. **Ambiguity discipline is the product's integrity.** Whenever two readings tie, asking the user is the design, not a failure. Clarification rates drop as preferences and lexicon accumulate — expect the first release around 70-80% resolution, past 90% after real-world misses are folded in.