# AI gateway research ledger: AISIX and Bifrost

Harvested 2026-11-29 to plan the RROFLOW gateway: one endpoint every AI request passes through,
captured as evidence for signals and datasets. These are design lessons, not adopted code. Every
claim ends with `[sourced: <repo>:<path>:<lines>]`. `[inferred]` marks a conclusion drawn from
code without running it. `[checked]` marks a claim re-read in the source after the first pass.

| Alias | Repository | Commit | License | Language | Size |
|---|---|---|---|---|---|
| `AX` | [api7/aisix](https://github.com/api7/aisix) | `a31ba1e` (2026-11-27) | Apache-2.0 | Rust | 1,006 files |
| `BF` | [maximhq/bifrost](https://github.com/maximhq/bifrost) | `5ca2ca3` (2026-11-28) | Apache-2.0 | Go core, React UI | 7,100 files |

Both were shallow clones read as untrusted data. Nothing was built or run. Apache-2.0 is compatible
with AGPL, but nothing here is copied; the lessons are taken as design.

---

## 1. Where configuration lives

### AISIX
- The open-source gateway is only the data plane. The control plane and dashboard are a separate
  commercial product (AISIX-Cloud), and live traffic never passes through it.
  [sourced: AX:README.md:47-52]
- Configuration comes from etcd written by the control plane, or a declarative `resources.yaml`
  reloaded on SIGHUP (the two are exclusive), plus a startup `config.yaml` and `AISIX_*` variables.
  [sourced: AX:CLAUDE.md:167; AX:config.example.yaml:66-73]
- The admin API is read-only; its write endpoints were removed. [sourced: AX:crates/aisix-admin/src/lib.rs:27-33]
- Requests read an `ArcSwap` snapshot without locking. Updates build a new snapshot and swap it in.
  [sourced: AX:crates/aisix-core/src/snapshot.rs:1-6] [checked]
- A request loads one snapshot and keeps it for its whole life.
  [sourced: AX:crates/aisix-proxy/src/chat.rs:228-232]
- A rejected document keeps the last good value serving. That value survives a restart in an
  on-disk cache written with fsync and rename.
  [sourced: AX:crates/aisix-etcd/src/supervisor.rs:210-217; AX:crates/aisix-etcd/src/snapshot_cache.rs:1-24]
- `/status/config` reports `rejected[]`, `source_hash` and `config_hash`; heartbeats carry
  `applied_revision`, so the control plane sees whether a write took effect.
  [sourced: AX:crates/aisix-core/src/config_status.rs:1-45; AX:crates/aisix-server/src/heartbeat.rs:52-73]
- Schemas are generated from the Rust types, strict for writes and lenient for reads; forms should
  be generated from the strict set. [sourced: AX:schemas/README.md:38-46,86-101,243-247]
- Upstream retries, timeouts, the SSRF allow-list and the body limit can be set only in the startup
  file. [sourced: AX:config.reference.json:80-137]
- A gateway setting "ships" only once the control plane has its schema, model, form, translations
  and tests: four layers of work for every setting. [sourced: AX:CLAUDE.md:163-172]

### Bifrost
- Configuration merges an optional `config.json`, a config database (SQLite by default, or
  Postgres) and defaults. [sourced: BF:transports/bifrost-http/lib/config.go:1209-1442]
- Each section compares a hash of the file's version with the stored row: UI edits survive only
  while the file is unchanged, and a changed file overwrites the database.
  [sourced: BF:transports/bifrost-http/lib/config.go:1957-1984,2326-2349]
- The UI warns: "Synced from config.json… future updates will overwrite UI changes."
  [sourced: BF:ui/locales/en/common.json:504]
- The encryption key, setup token, store connections, vector store and server settings are
  file-only. [sourced: BF:transports/bifrost-http/lib/config.go:1297-1426]
- A provider update builds the new provider, swaps it with an atomic compare-and-swap, then drains
  the old workers. If the new configuration fails, the old one keeps serving.
  [sourced: BF:core/bifrost.go:4364-4473]
- Some fields still need a restart; the handler collects `restartReasons` and the UI shows a banner.
  [sourced: BF:transports/bifrost-http/handlers/config.go:785-933,1421-1424]

## 2. Providers and streaming

- AISIX translates every provider through a common internal chat format, streaming and not.
  [sourced: AX:crates/aisix-gateway/src/bridge.rs:1-17,1164-1176]
- AISIX passes Anthropic `/v1/messages` bytes through unchanged when the upstream is Anthropic,
  restamping only `model`. [sourced: AX:crates/aisix-proxy/src/messages.rs:1-24]
- AISIX's SSE framer forwards the upstream's own bytes. [sourced: AX:crates/aisix-gateway/src/sse.rs:1-22]
- AISIX forces `include_usage: true` on OpenAI streams. [sourced: AX:crates/aisix-provider-openai/src/wire.rs:85-93]
- Bifrost holds back stream startup events until the first real token, so a retry or fallback is
  still possible before anything reaches the client. [sourced: BF:core/bifrost.go:7290-7301]
- Bifrost rebuilds the full response from chunks with a per-request accumulator.
  [sourced: BF:framework/streaming/accumulator.go:132-367]
- AISIX keeps the upstream's own usage shape and converts only what the client sees. Missing
  counts are estimated and flagged `usage_estimated`, while a reported `0` is kept.
  [sourced: AX:CLAUDE.md:150-161; AX:crates/aisix-proxy/src/token_estimate.rs:1-38]

## 3. Keys, budgets and limits

- AISIX stores provider keys as a plaintext `api_key: String`.
  [sourced: AX:crates/aisix-core/src/models/provider_key.rs:38-42] [checked]
- AISIX's admin GET serializes the entry with no masking found
  [sourced: AX:crates/aisix-admin/src/provider_keys_handlers.rs:21-31] [inferred]. Encryption at
  rest exists only in the commercial control plane. [sourced: AX:README.md:274]
- AISIX stores caller keys as SHA-256 hashes. Model access is an explicit grant, and an empty list
  grants nothing. [sourced: AX:crates/aisix-core/src/models/apikey.rs:23-70]
- Bifrost encryption is optional: AES-256-GCM, off when no key is set, and the key "cannot be
  changed later unless you clean up the database".
  [sourced: BF:framework/encrypt/encrypt.go:109-128] [checked]
- Bifrost virtual keys are deny-by-default, with weighted provider configs, allowed models and
  keys, a rate limit, budgets, and a three-state content-logging override.
  [sourced: BF:framework/configstore/tables/virtualkey.go:27-46,255-300]
- Bifrost checks a budget before the request (`usage >= limit`) and charges it after. With no
  reservation, concurrent requests can overspend.
  [sourced: BF:plugins/governance/store.go:2318; BF:plugins/governance/resolver.go:207-253] [inferred]
- AISIX budgets have a named `fail_mode` of `sticky` or `closed`. Under `closed`, the gateway
  answers 503 once usage delivery has failed for a grace period.
  [sourced: AX:crates/aisix-core/src/models/budget.rs:231-243]

## 4. Routing and failure

- AISIX strategies include round robin, consistent hash, failover, least cost, least latency and
  least busy. It also has priorities, `retry_on_429`, `fallback_on_statuses`, and
  `when_all_unavailable`, which defaults to fail (503).
  [sourced: AX:crates/aisix-core/src/models/routing.rs:48-76,165-207,292-333]
- Upstream cooldown used to be on by default while the console showed it off; it is now opt-in.
  [sourced: AX:crates/aisix-proxy/src/cooldown.rs:51-58; AX:crates/aisix-core/src/models/model.rs:110-138]
- Bifrost classifies failures (credential, quota, rate limit, transient, caller fault) before
  choosing retry, key switching or fallback. [sourced: BF:core/schemas/failureclass.go:20-52]
- Bifrost appends every routing step to the request and stores the step list with its log row.
  [sourced: BF:core/bifrost.go:6201-6214; BF:framework/logstore/tables.go:479]
- Bifrost's adaptive routing and circuit breaker are enterprise-only.
  [sourced: BF:ui/app/_fallbacks/enterprise/components/adaptive-routing/adaptiveRoutingView.tsx]

## 5. Guardrails and plugins

- AISIX guardrails run on input, output or both, in block or monitor mode; the first block ends the
  chain. [sourced: AX:crates/aisix-core/src/models/guardrail.rs:62-70,1520-1524; AX:crates/aisix-guardrails/src/chain.rs:1-8]
- An AISIX guardrail failure now defaults to closed. [sourced: AX:crates/aisix-core/src/models/guardrail.rs:1489-1514]
- AISIX streamed output is held back in full by default, or checked in a sliding window.
  [sourced: AX:crates/aisix-guardrails/src/lib.rs:617-652,883-889]
- AISIX redaction reports only detector names, never matched values.
  [sourced: AX:crates/aisix-guardrails/src/pii.rs:1-30; AX:crates/aisix-proxy/src/redact.rs:1-19]
- A Bifrost plugin error is "non-blocking — it is logged as a warning", so the request continues.
  [sourced: BF:core/schemas/plugin.go:425-429] [checked]
- Custom Bifrost plugin settings are a raw JSON editor checked only with `JSON.parse`.
  [sourced: BF:ui/app/workspace/plugins/sheets/addNewPluginSheet.tsx:60-67]
- Bifrost guardrails are enterprise-only.
  [sourced: BF:ui/app/_fallbacks/enterprise/components/guardrails/guardrailsConfigurationView.tsx]

## 6. Evidence and observability

- AISIX usage events (about 90 fields) carry token families, estimated flags, TTFT, TPOT, gateway
  overhead, attempts, guardrail hits and cache status, but no cost: pricing is a separate resource.
  [sourced: AX:crates/aisix-obs/src/usage.rs:67-73,81-1022; AX:crates/aisix-core/src/models/pricing.rs:1-14]
- AISIX content capture defaults to `metadata_only` with a 128 KiB cap, and is skipped entirely
  when no exporter wants content. [sourced: AX:crates/aisix-core/src/models/observability_exporter.rs:66-79,118-129; AX:crates/aisix-obs/src/otlp_http_sink.rs:616-623]
- AISIX's usage queue holds 16,384 events in memory, has no disk queue, and drops events when full.
  [sourced: AX:crates/aisix-server/src/telemetry.rs:19-25,72-89] [checked]
- Bifrost's log writer drops entries when its queue is full and during migrations.
  [sourced: BF:plugins/logging/writer.go:173,201,284,301]
- Bifrost's log row has about 110 columns, including the attempt trail, routing log, plugin log
  and cost breakdown. [sourced: BF:framework/logstore/tables.go:366-483]
- Bifrost's websocket pushes `store_update` cache-tag invalidations, so every open screen refetches.
  [sourced: BF:transports/bifrost-http/handlers/websocket.go:285-329; BF:ui/hooks/useStoreSync.tsx:16]

## 7. MCP

- Bifrost registers MCP servers over HTTP, SSE, STDIO, OpenAPI or in-process, with per-server
  allow-lists and auto-execute lists. [sourced: BF:core/schemas/mcp.go:940-1000]
- Bifrost scopes tools per virtual key. [sourced: BF:framework/configstore/tables/virtualkey.go:206-216]
- Bifrost's "code mode" replaces a server's tools with four meta-tools run in a Starlark sandbox.
  [sourced: BF:core/mcp/codemode.go]

## 8. Console quality of life

- The AISIX open-source gateway has no UI. It offers `aisix validate` for offline checks,
  `aisix export` with secrets masked, and a playground that runs the full middleware stack.
  [sourced: AX:crates/aisix-server/src/main.rs:125-157; AX:crates/aisix-admin/src/playground_handler.rs:1-13]
- The AISIX control plane refuses a save with `422 DP_INCOMPATIBLE` when registered gateways could
  not load it. [sourced: AX:CLAUDE.md:216]
- Bifrost's onboarding checklist ticks itself from live configuration.
  [sourced: BF:ui/hooks/useOnboardingChecklist.ts:108-170]
- Bifrost creates the first admin with a one-time setup token. [sourced: BF:transports/bifrost-http/lib/config.go:7856-7871]
- Bifrost has no "test connection" button. Each key shows the status of a list-models probe, with
  a refresh action. [sourced: BF:ui/app/workspace/providers/views/modelProviderKeysTableView.tsx:292-343]
- Bifrost forms are hand-written. Only feature flags come from a registry of name, description and
  default. [sourced: BF:transports/bifrost-http/lib/config.go:1161-1183]
- Bifrost ships 63 enterprise placeholder screens: RBAC, SCIM, audit, alerting, guardrails and
  adaptive routing. [sourced: BF:ui/app/_fallbacks/enterprise]

---

## Lessons for RROFLOW

**Adopt (as design):**
1. Each request runs on one configuration version, swapped atomically, and every evidence record
   stores that version (AX §1).
2. A rejected change keeps the last good value serving, and the console says so (AX §1). RROFLOW's
   registry today silently falls back to the default when a stored value is out of range (see the
   plan).
3. The console shows "applied", not just "saved" (AX §1).
4. Every routing, retry and fallback step is recorded on the request (BF §4). That is evidence for
   signals.
5. Failures are classified before deciding retries; a caller fault never falls back (BF §4).
6. Usage keeps the provider's own shape; estimates are flagged and a reported zero stays zero
   (AX §2).
7. Content capture is opt-in, happens after redaction, and is skipped when nothing consumes it
   (AX §6).
8. Every dependency has a named fail mode, and the console shows the default the engine actually
   applies (AX §3–5, cooldown history).
9. Onboarding ticks itself from live state, and changes push to every open console (BF §6, §8).
10. A restart-needed marker per setting, shown automatically (BF §1).

**Avoid:**
1. Two sources of truth, file and database (BF §1).
2. Settings that need several layers of work before an admin can set them (AX §1).
3. Lossy evidence queues (AX §6, BF §6).
4. Plugins that fail open by default (BF §5).
5. Plaintext or optional-encryption provider keys, and keys that can't be rotated (AX §3, BF §3).
6. Hand-written or raw-JSON settings forms (BF §5, §8).
7. Budgets checked before the request and charged after, with no reservation (BF §3).
8. Core safety features held back behind an enterprise tier (BF §4, §5, §8).
