# Clean crates, editions and the gateway: planning notes

Status: planning notes, not accepted decisions. Recorded 2026-11-29 against `main` at `bcbab9a`.
Owner direction, the same day: confirm the self-hosted build works for one person before anything
new is built. Keep the commercial hosted version in a separate repository. Keep everything
modular. Every setting is driven by the UI.

The research behind the gateway sections is the
[AISIX and Bifrost ledger](../research/gateways/aisix-bifrost-ledger.md).

## 1. Where things stand (verified 2026-11-29)

| Question | Answer | How it was checked |
|---|---|---|
| Is the open-source edition licensed? | No. There is no `LICENSE` and no `license` field in any `Cargo.toml`. A license is withheld until the owner has seen an alpha running (Shippin ADR 0017). Releases through v0.4.0 were published under Apache-2.0, and those grants stand. | File listing; [deployment configuration](deployment-configuration.md#licensing-status) |
| Is multi-tenant hosting outside the public repository? | No. Organizations, invitations, roles, pooled allowances and their audit live in `crates/rroflow-ingest/src/tenancy*` (3,396 lines, 2,273 of them tests) and `allowances*` (683 lines). Migration `0013_organizations_and_projects.sql` creates their tables. | Line counts on `main` |
| Is there a commercial repository? | No. The `rrflow` organization has five public repositories and no private RROFLOW repository. | `gh repo list` |
| Is setup driven by the UI? | No. A self-hosted install is configured through TOML sections (`[accounts]`, `[[devspace]]`, `[tenancy]`, `[datasets]`, `[brand]` and others). The settings screen has one setting, the minimum password length. | [Instance settings v1](../spec/instance-settings-v1.md), `settings.rs` |
| Does a fresh install run for one person? | Partly, and not yet seen by the owner. See below. | A local run of today's `main` |

### The local run, 2026-11-29
- **Setup:** release build of `main` (`bcbab9a`), a disposable PostgreSQL 18 on localhost, and a config with `[accounts]` and a generated encryption key file.
- **Server:** `/healthz` answered `ok` and `/app` returned 200. `first-run` printed a one-time setup password for the built-in `admin` account.
- **Capture:** the real `rroflow` collector delivered a fixture Claude Code transcript with an operator key, and the server stored one turn with its content kept local (`content: null`). The signal catalogue was served: 10 built-in signals in four categories.
- **Not yet seen:**
  - the owner signing in;
  - a project key created in the console and used to capture real sessions;
  - a signal firing on real activity.
- **Friction a solo user would hit:**
  - The documented port, 8787, was already taken on the test machine, and the only fix is editing the config.
  - Turns sent with an operator key belong to no account until someone runs `rroflow-ingest claim`, so the signed-in person sees an empty project.
  - The README has no single path to run it yourself, and still names old `codex/*` branches.

### Crates today

| Crate | Rust lines | Holds |
|---|---|---|
| `rroflow-core` | 2,459 | Turn record schema, built-in signals, custom signal conditions |
| `rroflow-cli` | 10,662 | The `rroflow` collector |
| `rroflow-ingest` | 20,779 | The whole server: accounts, sessions, devices, tenancy, allowances, turns, signals, reviews, datasets, SDK activity, source health, settings, site, console assets, Postgres access |

The largest modules in `rroflow-ingest` are `accounts` (4,310 lines), `tenancy` (3,396),
`web_auth` (1,622), `datasets` (1,531) and `nomen` (1,101).
[Code structure v1](../spec/code-structure-v1.md) organizes features *inside* a crate. This plan
adds boundaries *between* crates, and does not change that convention.

### How tangled multi-tenancy is
Nine files outside `tenancy` and `allowances` reference them, through about fifteen symbols:
- `accounts.rs`, `accounts/first_run.rs`, `lib.rs`, `main.rs`, `pg.rs`, `provenance.rs`,
  `server/caller.rs`, `server/error.rs`, `settings.rs`.
- The symbols fall into three groups:
  - **Choosing the caller's project:** `PROJECT_HEADER`, `KEY_PREFIX`, `signed_in`.
  - **The first project at first run:** `create_account_project`, `attach_claimed`.
  - **Quota on delivery:** `allowances::reserve`, `Policy`, `QuotaExceeded`, `Grant`, `Allowance`.

That is a small seam, with one wrinkle. **Project keys (`rrop_…`) live in `tenancy`, and a solo user
needs them too**: "Manage connections" mints them. So `tenancy` is split, not moved whole.

## 2. Editions

| | Self-hosted (public repository) | Cloud (separate private repository) |
|---|---|---|
| For | One person or a small team on their own machine or server | Hosting for many customers |
| License | AGPL, once the owner sets it (ADR 0017) | Proprietary |
| Organizations | One per install | Many, isolated from each other |
| People | The admin, plus members with roles | Self-service signup and cross-organization invitations |
| Projects and project keys | Yes | Yes |
| Capture, signals, reviews, datasets for its own data | Yes | Yes |
| Console and settings | Complete. Every setting is in the panel. | The same console, plus cloud-only screens |
| Allowances, billing, pooled quotas | No | Yes |
| Growing datasets, supervised and unsupervised training, the training plugin | No | Yes |

**Rules for the split:**
1. The self-hosted edition is complete for its user. No screen is a locked "contact sales" page;
   Bifrost's 63 enterprise placeholders are the counter-example
   ([ledger §8](../research/gateways/aisix-bifrost-ledger.md#8-console-quality-of-life)).
2. The cloud depends on public crates by released version or tag, never by filesystem path. Shippin
   `AGENTS.md` sets the same rule across repositories.
3. Each edition seam is a trait in the public code with a single-organization implementation. The
   cloud provides the multi-organization implementation. The public build never contains
   multi-tenant code paths it cannot use.

**The seam, from the coupling above:**

```text
trait Tenancy {
    resolve(caller credentials, requested project) -> Project   // PROJECT_HEADER, KEY_PREFIX, signed_in
    first_project(account) -> Project                         // create_account_project, attach_claimed
    reserve(project, delivery) -> Reservation | QuotaExceeded  // allowances::reserve
}
public:  SingleOrganization  (one organization, members, projects, project keys; reserve always succeeds)
cloud:   MultiOrganization   (organizations, invitations, pooled allowances, isolation)
```

**Open questions the owner decides:**
- **License text:** AGPL-3.0-only or AGPL-3.0-or-later.
- **Outside contributions:** whether they need a contributor agreement. Keeping the public code's
  copyright with the owner keeps the right to license the same code commercially. Outside
  contributions stay closed until this is set.
- **What "small team" includes:** members and roles inside the one organization (proposed above),
  or members only.
- **Migration `0013`:** what happens to it and to the organization rows it already created on any
  install with data. Note that `activate-release.sh` refuses migration changes without the
  reviewed procedure.

**To verify before relying on it:** whether two `sqlx::migrate!` sets, public and cloud, can run
against one database with separate bookkeeping tables. The alternative is cloud migrations in
their own schema.

## 3. Target crates

These are proposed boundaries. A crate is split out only when that unblocks capability work, per
the owner's rule of capability before refactor.

```text
public: rrflow/rroflow-development
  rroflow-core        record schema, signals, conditions. Pure, no I/O.            (exists)
  rroflow-cli         the collector.                                               (exists)
  rroflow-registry    settings registry v2: types, validation, generated schema
                      for the console. No I/O.                                     (new, first)
  rroflow-secrets     encryption at rest, write-only secret fields, key rotation.  (from secret_box.rs)
  rroflow-store       Postgres pool, migrations, store traits.                     (from pg.rs, store.rs)
  rroflow-gateway     the AI gateway data plane, built on core, registry, secrets
                      and store.                                                   (new, later)
  rroflow-server      axum composition, feature modules per code-structure-v1,
                      console assets, the SingleOrganization edition.              (rroflow-ingest, renamed)

private: cloud repository (to be created)
  rroflow-cloud-tenancy     organizations, invitations, isolation: the MultiOrganization edition
  rroflow-cloud-allowances  pooled quotas, grants, billing
  rroflow-cloud-learning    growing datasets, training, the training plugin
  rroflow-cloud             the binary: public crates plus the cloud implementations
```

**Dependency rules, checked in CI as the structure check is today:**
- `core` and `registry` depend on nothing else in the workspace.
- `secrets` and `store` depend on `core` and `registry` only.
- `gateway` and `server` may depend on everything above them. `gateway` never depends on `server`.
- Nothing in the public repository names a cloud crate.

## 4. Settings registry v2 (needed before the gateway)

Today a setting is an integer with a minimum, maximum, default and presets
(`settings.rs:27-35`). Version 2 needs:

| Need | Why |
|---|---|
| Choices, text, URLs, durations, booleans | Most of the settings still in the file are not integers |
| Secret fields: write-only, masked on read, encrypted by `rroflow-secrets` | SMTP passwords and provider keys. AISIX returns provider keys in plaintext, and Bifrost's encryption is optional ([ledger §3](../research/gateways/aisix-bifrost-ledger.md#3-keys-budgets-and-limits)). |
| Resource collections with generated forms | Providers, keys, routes, guardrails and budgets are lists of things, not single values |
| Actions | "Test this key" and "preview this route", so the admin sees whether it works before saving |
| A fail mode on every setting that depends on something | The console shows the default the engine actually applies; AISIX's cooldown bug is the cautionary tale ([ledger §4](../research/gateways/aisix-bifrost-ledger.md#4-routing-and-failure)) |
| A restart-needed marker | Shown automatically when a change needs a restart (Bifrost) |
| Rejected-value reporting | **Fix:** `effective()` (`settings.rs:81-87`) silently uses the default when a stored value is out of range. Version 2 keeps the last good value serving and shows the rejection. |
| Atomic snapshots with a revision | Each request runs on one configuration revision, and evidence records it (AISIX) |
| "Applied", not just "saved" | The console shows which revision each running worker has loaded |

**Then move every file section into the panel.** Use the list in
[instance settings v1](../spec/instance-settings-v1.md#what-moves-here-next). Only the values
needed before the database is reachable stay in the file. The listen port belongs among those, but
first run should pick a free one and say so.

## 5. The gateway

**Ownership.** RROFLOW, because capture and signals are where the gateway earns its value. That
means changing Shippin's registry, which currently gives model routing, the tool gateway and
provider adapters to the planned `shippin-ai`. The owner decides.

**Shape:**
1. **Endpoints:**
   - OpenAI- and Anthropic-compatible, so a project points its base URL at the gateway.
   - Anthropic upstreams pass through byte for byte. Other upstreams are translated.
   - Streams pass through as they arrive; opening events are held until the first real token, so a
     retry is still possible.
2. **Keys:**
   - Provider keys are always encrypted, with rotation from day one.
   - Caller keys are project keys, stored as hashes, with explicit model grants.
3. **Routing:**
   - Fallbacks, retries and load balancing are driven by failure classes; a caller fault never
     falls back.
   - Every step is recorded on the request.
4. **Fail modes:** every dependency has a named fail mode, open or closed, set by the admin in the
   panel. The default is closed.
5. **Evidence:**
   - Each request is written durably before it is acknowledged, with the configuration revision
     it ran under.
   - Usage keeps the provider's own token shape, with estimates flagged.
   - Content capture is opt-in and happens after redaction.
   - Neither AISIX nor Bifrost does durable evidence: both drop on overflow
     ([ledger §6](../research/gateways/aisix-bifrost-ledger.md#6-evidence-and-observability)).
6. **Signals in the path** (block, redact, reroute, stop a runaway loop) come after the signal
   definition contract v1.
7. **Budgets reserve before the request,** as RROFLOW's allowance reservation already does, never
   check-then-charge.
8. **MCP gateway:** later, with tool scoping per project key.

**Unverified, check before promising:** whether Claude Code and Codex signed in with a subscription,
rather than an API key, can be routed through a third-party gateway. API-key traffic only needs a
base URL change.

## 6. Order of work (proposed; the owner confirms)

1. **The owner sees the self-hosted build working:** sign in, create a project key, capture their
   own sessions, see a signal. This meets the ADR 0017 condition for setting the license.
2. **License:** add `LICENSE` and the `license` fields, once the questions in §2 are settled.
3. **Edition seam:** add the `Tenancy` trait and the single-organization implementation in place.
   Tests prove the solo flow without organization code.
4. **Cloud repository:** create the private repository, then move organizations, invitations,
   pooled allowances and their tests, under a reviewed migration plan.
5. **Registry v2** (`rroflow-registry`, `rroflow-secrets`), then move the file sections into the
   panel. This is also what the signal builder screen and the gateway build on.
   **Started 2026-11-29**, on the owner's go-ahead to build the gateway ourselves, because the
   gateway needs it and it needs no owner decision: `rroflow-registry` ships integer, duration and
   on/off kinds, reported states and one-revision snapshots, and the sign-in group has moved into
   the panel ([instance settings v1](../spec/instance-settings-v1.md)). Next: secret fields
   (`rroflow-secrets`), choices, text and URLs, and the email group.
6. **Signal definition contract v1,** then the signal builder: the product core's order.
7. **Gateway:** `rroflow-gateway`.
8. **The cloud on top.**

Every step is its own pull request that merges on green, with the evidence in the description.
