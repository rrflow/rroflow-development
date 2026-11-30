# Instance settings v1

Status: implemented in development source for the sign-in group, not deployed. Built on the
settings registry, version 2 in [the crates plan](../plan/clean-crates-and-editions.md#4-settings-registry-v2-needed-before-the-gateway).

Owner direction, 2026-11-11: every setting and configuration is driven by the UI, with nothing
hardcoded. Sign-in stays simple, because people building with AI will not adopt anything else.

## How it works

The `rroflow-registry` crate describes settings: their kind, label, help, range, default, presets
and recommendations, when a change takes effect, and anything the setting needs first. It has no
I/O and depends on no other workspace crate.

Each feature declares its own group in its `settings.rs` (sign-in lives in
`crates/rroflow-ingest/src/accounts/settings.rs`), and `REGISTRY` in
`crates/rroflow-ingest/src/settings.rs` lists the groups. `GET /v1/instance/settings` returns
every setting with its current value and state, and the screen at `/app/settings` is built
entirely from the response. A setting declared in a group appears in the console with no console
change.

### Kinds

| Kind | Stored as | The console shows |
|---|---|---|
| `integer` | a whole number in its range | presets, a number input and its unit |
| `duration` | whole seconds in its range | presets, and an amount in minutes, hours or days |
| `boolean` | on or off | a switch |

### States

Every setting in the response says why it has its value. Nothing falls back silently.

| State | Meaning |
|---|---|
| `default` | Nothing is saved, so the default applies. |
| `saved` | An admin saved this value. |
| `rejected` | A saved value this release no longer accepts, for example after a range narrowed. The default applies, and the console shows the stored value and the reason until an admin saves a new one. |
| `unavailable` | Something the setting needs is not set up, so it is off whatever was saved. The console says what to set up. |

A setting whose change needs a restart is marked `after_restart`, and the console labels it.

### Requests read one revision

A request resolves the settings once and reads every value from that snapshot, so a change saved
while it runs never mixes two revisions. Sign-in, for example, sets the session's lifetime and its
cookie's lifetime from the same snapshot.

### Saving

Changes need the `instance.settings` permission, which instance admins hold. The console sends only
what the admin changed, so a default stays a default until someone picks it. Every change is checked
before anything is written; one refused value refuses the whole save. Saving uses a revision check,
so two admins cannot overwrite each other, and each change is written to the audit log with its old
and new values. Secrets do not belong in this store yet; encrypted secret fields are the next kind.

The settings screen is loaded on demand, so it stays out of the bundle every member downloads.

## Sign-in

| Setting | Kind | Range | Default | Recommended |
|---|---|---|---|---|
| Minimum password length | integer | 8 to 18 characters | 8 | 15 to 18 |
| Anyone can create an account | boolean | | off | |
| Stay signed in for | duration | 5 minutes to 30 days | 1 day | 1 day |
| Signed-in devices per person | integer | 1 to 100 | 10 | 10 |
| Email links work for | duration | 5 minutes to 1 day | 30 minutes | 30 minutes |
| Attempts across the instance | integer | 1 to 100,000 per 10 minutes | 300 | 300 |
| Attempts per email address | integer | 1 to 100 per 10 minutes | 5 | 5 |

The minimum applies when someone sets a new password. Signing in never applies it, so raising it
cannot lock anyone out. Passwords stop at 128 characters and 512 bytes in every case, which bounds
the hashing work and is not a preference.

Open signup needs email delivery, so a new account can confirm its address. While no SMTP server
is configured it is `unavailable` and off, whatever was saved.

The session lifetime applies to new sign-ins. Signing in on one more device than the limit ends that
person's oldest sign-in. Attempt limits count separately for email requests, password sign-in and
link completion.

These were `[accounts]` keys in the file. A file that still sets `signup_enabled`,
`session_ttl_seconds`, `sessions_per_user`, `action_ttl_seconds`, `global_attempts` or
`email_attempts` is refused at startup with the setting each became.

The first-run flow:

1. The install prints a one-time setup password. An AI may paste it, because it is exposed by design
   and stops working once used.
2. The person chooses their own password on the same screen, or asks for one to be generated.
3. A chosen password goes straight to the workspace. A generated one is shown once, to be saved.

## What moves here next

| Group | Settings still in the file today |
|---|---|
| Email | SMTP server and sender, with the password held encrypted |
| Federation | Nomen, Google sign-in |
| Collectors | Device approval lifetimes and limits |
| Limits | Organizations per person, projects per organization, batch and body size, allowance policy |
| Datasets | Collection limits and retention |
| SDK activity | Activity limits |
| Branding | Name, mark, colors, links |

These stay in the file because the service needs them before it can read this store: listen
address, database address and connection count, data directory, public origin, encryption key file,
and operator keys.
