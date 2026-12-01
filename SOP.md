# AgentNeo — Standard Operating Procedure (SOP)

**Document ID:** `SOP-AGENTNEO-01`  
**License:** AGPL-2.0  
**Repository:** [https://github.com/bkoustoov-oss/AgentNeo](https://github.com/bkoustoov-oss/AgentNeo)

---

## 1. Purpose & Core Principle

AgentNeo is a **100% deterministic, zero-copy reasoning supervisor** (*"Grab none, watch everyone"*).  
Instead of copying company data into a central warehouse or guessing with an LLM, AgentNeo:
1. Routes plain-English questions through a **Context Tree** of trusted index nodes.
2. Watches your company's existing internal debug/telemetry APIs and databases live on demand.
3. Compares **Observed Reality** against **Ideal Reference Models** (*Otto-Cycle Archetypes*) to emit auditable proof chains.

---

## 2. Prerequisites & Installation

### Option A — Windows (PowerShell)
```powershell
irm https://raw.githubusercontent.com/bkoustoov-oss/AgentNeo/main/install.ps1 | iex
```

### Option B — Linux / macOS
```sh
curl -fsSL https://raw.githubusercontent.com/bkoustoov-oss/AgentNeo/main/install.sh | sh
agentneo gui --port 8420
```

### Option C — Build from Source (Rust 1.75+)
```sh
git clone https://github.com/bkoustoov-oss/AgentNeo.git
cd AgentNeo
cargo run --release -- gui --port 8420 --open
```

---

## 3. SOP-1: Starting AgentNeo Securely (Inbound User Authentication)

Never expose an unauthenticated control plane on a shared network. Configure inbound user API tokens at startup:

### Single Admin Token
```sh
agentneo gui --port 8420 --api-token "YOUR_ADMIN_SECRET"
```
*(Or set `AGENTNEO_API_KEY="YOUR_ADMIN_SECRET"`.)*

### Multi-User Role-Based Clearance Tokens
Format: `token:user_id:clearance` where `clearance` is `public`, `internal`, or `restricted`:
```sh
agentneo gui --port 8420 \
  --role-token "tok_viewer:bob:public" \
  --role-token "tok_analyst:alice:internal" \
  --role-token "tok_admin:ops:restricted"
```
*(Or set `AGENTNEO_TOKENS="tok_viewer:bob:public,tok_analyst:alice:internal"`.)*

### Signing In via the Web GUI
1. Open **http://127.0.0.1:8420**.
2. If authentication is enabled, the **AgentNeo API Security** dialog opens automatically (or click **Security / Token** in the top-right).
3. Enter your token (`X-AgentNeo-Key`) and click **Apply / Lock**.
4. For programmatic calls, pass `-H "X-AgentNeo-Key: <token>"` or `-H "Authorization: Bearer <token>"`.

---

## 4. SOP-2: Running Checks on Built-In Domains (`1. Ask & Reason`)

AgentNeo ships with 4 prebuilt Company Binding Profiles proving the same core logic across industries:
- **NetLab Packet & OSI Debug (`network_osi`)** — L7 HTTP latency spikes → L4 TCP retransmits → L2 Ethernet frame loss.
- **SwiftDispatch (`logistics_cdr`)** — Order prep SLA lifecycle → Courier GPS Space-Time speed bounds.
- **Telecom CDR & Tower Forensics (`telecom_cdr`)** — Switch-vs-Billed CDR conservation → Cell-tower Space-Time bounds.
- **OmniCommerce / SAP ERP (`ecommerce_erp`)** — Payment-vs-Fulfillment conservation → Warehouse state lifecycle.

### Steps
1. Open **1. Ask & Reason**.
2. Select a domain chip (e.g., **Telecom CDR** or **NetLab Packet & OSI Debug**).
3. Choose the mode:
   - **Anomaly Check (Otto-Cycle):** Evaluates invariants + historical baselines and emits Proof Chains.
   - **Audit & Trace Only:** Returns observed rows, emitted SQL/watch plan, and parse trace.
4. Type a plain-English question (or click a **Try:** chip) and click **Run Check**.
5. **Handling Ambiguity (`Clarification Needed`):** If a term matches multiple columns (e.g., `NORTH` in Telecom CDR matching `region` vs `zone`), click the appropriate clarification chip. AgentNeo saves your choice for the session and never guesses silently.

---

## 5. SOP-3: Connecting a Company's Internal Debug API (`2. Connect API`)

Follow the 3-step wizard in **2. Connect API**:

### Step 1 — Endpoint & Outbound Authentication
1. Enter **Company / Service Name**, **Profile ID**, and **Endpoint URL & Port** (e.g. `https://debug.internal:9443/v1/events`).
2. Select **HTTP Method** (`GET` or `POST`).
3. Choose the **Authentication Scheme** used by your corporate API:
   - **Bearer / JWT Token:** Paste token.
   - **API Key Header:** Enter header name (e.g., `X-API-Key`) and key value.
   - **HTTP Basic Auth:** Enter username and password.
   - **OAuth2 Client Credentials:** Enter Token URL, Client ID, Client Secret, and optional Scope (AgentNeo fetches and caches short-lived access tokens automatically).
   - **Query Param API Key:** Enter query parameter name and key value.
4. *(Optional)* If your internal JSON payload wraps rows under a nested key, specify **JSON Array Path** (e.g., `data.items`).
5. *(Optional)* Check **Allow self-signed internal TLS certificates** for internal lab endpoints.

### Step 2 — Probe & Discover Fields
1. Click **Test & Probe Endpoint**.
2. Verify HTTP connectivity, latency, and discovered field names. AgentNeo automatically fills the **Entity Field** and **Metric/State Field** in Step 3.

### Step 3 — Choose Principle Archetype & Activate
1. Pick the **Principle Archetype** that represents ideal behavior:
   - `Baseline Envelope`: Flags statistical spikes beyond `median + k * MAD`.
   - `State Lifecycle`: Flags invalid states or durations exceeding `max_duration_ms`.
   - `Flow Conservation`: Flags mismatches between `flow_in` and `flow_out` exceeding `max_loss_pct`.
   - `Space-Time Continuity`: Flags impossible travel speeds exceeding `max_speed_kmh`.
2. Set **Tolerance** (e.g., `mad_k=3.0`, `max_duration_ms=500`, `max_loss_pct=2.0`, `max_speed_kmh=90`) and optional **Allowed States**.
3. Click **Save & Start Watching**. AgentNeo activates the new profile and switches straight to **1. Ask & Reason**.

---

## 6. SOP-4: Auditing & Governance (`3. Tree & Audit`)

1. Open **3. Tree & Audit** to verify:
   - **Context Tree Nodes:** Green pills show which nodes were routed for the last query; grey pills remain dormant (zero wasted queries).
   - **WORM Audit Log:** Append-only record (`worm_audit.jsonl`) containing `trace_id`, `timestamp`, `actor_id`, `profile_id`, `question`, `routed_nodes`, and `deviations_count`.
   - **Miss-Capture Queue:** Lists every `reject` or `clarify` event so operators can expand lexicon aliases or bindings over time.

---

## 7. Troubleshooting Checklist

| Symptom | Cause | Resolution |
|---|---|---|
| `401 Unauthorized` in GUI or API | Inbound token required | Click **Security / Token** and enter your valid `X-AgentNeo-Key` / `Bearer` token. |
| `403 Forbidden` on `/api/bindings` | Caller has `public` clearance | Authenticate with an `internal` or `restricted` token. |
| `Probe failed: HTTP 401/403` | Missing/invalid outbound API credentials | Verify Step 1 Auth Scheme (`Bearer`, `API Key`, `Basic`, or `OAuth2`) and re-probe. |
| `0 rows` after successful probe | Rows nested under custom JSON key | Set **JSON Array Path** (e.g., `payload.records`) in Step 1 and re-probe. |
| Self-signed cert TLS error | Internal corporate lab HTTPS cert | Enable **Allow self-signed internal TLS certificates** in Step 1. |
| `0 rows` returned for authenticated user | User clearance is `public` on `internal` fields | Expected AuthZ behavior; use an `internal` or `restricted` role token. |
