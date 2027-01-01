# Outward evidence v1

Status: accepted as ADR R9a on 2026-12-31, saved through the ADR component. Not built.

ADR R9a: Pull an evidence-only slice of R9 forward, with an on-machine SQLite evidence store.

Scope: the rroflow collector's evidence file only. RRFlow, rrflowDB and
`rrflow/rrflow-development` are not used or changed (decision 8).

## Context

December 2026: researchers reported three checks in Claude Desktop: a hidden device check
(Umber Finch), a browser check (Glistening Summit) and a third-party fraud script (Sift). A hand
audit of build 20.12914.0 on Dabo on 2026-12-31 looked for them by pinning the build, listing its
files and extracting hostnames and flag names. It found no Umber Finch or Glistening Summit
markers, and it found the Sift host and kill-switch flag. That is R9, the outward loop, done by
hand.

The [mechanism spec](mechanism-spec-v0.md) parks R9 (D8, build-order row 8) until R1 to R7 exist.
[Raw capture v1](raw-capture-v1.md) keeps session lines for two agents in sealed JSONL segments
and is unreleased. [rroflow-ai-plan](../plan/rroflow-ai-plan.md) leaves the on-machine store
open.

Owner direction 2026-12-31: do it, SQLite.

## Decision

1. Pull one slice of R9 forward, ahead of build-order row 8: evidence capture only. No
   interpretation, naming, minting, rebuild or guidance. Working term: outward (settles D8 for
   now).
2. New collector command `rroflow outward observe`, Windows first. Source 1 is a bundle inventory
   of installed AI desktop apps, starting with Claude Desktop: per file its path, size and
   SHA-256; per archive the hostnames, endpoint paths and flag names found in it.
3. Every observation is one immutable, content-addressed row: `ev_<sha256>`, target (app,
   version, bundle digest), kind, subject, limitations, `untrusted_content` true, collector
   version, `observed_at`.
4. Store: one SQLite file on the machine, `<store>/outward/evidence.db`, WAL, append-only by
   trigger. It holds outward evidence only. Raw session capture stays in its JSONL segments,
   unchanged.
5. Facts only: names, hashes, sizes, counts. Never values, titles, identifiers or file contents.
6. Local only in this slice: no account, no upload, no signal, no dataset.
7. `rroflow outward diff A B` lists hosts, paths, flags and files added or removed between two
   pinned targets.
8. R2's "no SQLite sidecar" stays in force for RRFlow's flight store. This record covers the
   collector's on-machine evidence store only.

## Consequences

- Adds SQLite to the collector (rusqlite with the bundled C library): the first storage
  dependency in the CLI that is not pure Rust.
- Evidence gets its own SQLite file beside the raw segments in the source store, until the
  on-machine store is decided for turns and signals.
- Static evidence shows what ships, not what runs or what a server does with it. Egress and
  cache-beacon sources are later slices.
- R9's own limit carries over: this is evidence discipline, not a speed or accuracy claim.

## Acceptance

On Claude Desktop 20.12914.0 the observer reproduces the 2026-12-31 hand audit (zero Umber Finch
and Glistening Summit markers, Sift host and kill-switch flag present); a rerun adds no rows; a
diff against the next build lists what changed.
