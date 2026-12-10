# Threat model

## What we protect against

kitx9-sweep defends against **mistakes**, by humans, scripts and AI agents:

* deleting data the user cannot get back (credentials, cookies, keys,
  browser profiles, `.env` files);
* deleting directories a running process still uses;
* deleting something different from what was reviewed (the file system
  changed between plan and apply);
* an agent applying a plan no human looked at;
* misleading space figures that push a user into deleting more than needed.

## What we do not protect against

* **A deliberately hostile agent or user with a full shell.** kitx9-sweep has
  no daemon and runs as the user, so there is no privilege boundary between
  an agent and the human it works for. An agent with a shell can fake a TTY,
  edit the state directory or simply call `rm`. This is an accepted risk; the
  mitigations below limit the damage of *mistakes*, and the trash, `undo` and
  the protected list limit the damage of the rest.
* Malware, system hardening, root-owned files. kitx9-sweep never runs as root
  or admin.

## Assets

| Asset | Where | Protection |
|---|---|---|
| Credentials, cookies, keychains, browser logins | Protected list | Never planned, even on request; user rules can only add entries |
| Directories held by live processes | `ProcessProbe` | Skipped at scan and again at apply |
| The state directory | Protected list (added at runtime) | Never planned |
| User data (downloads, large old files) | Risk `user_data` | Listed only, never auto-selected, never auto-approved unless a human allowed it in the policy |
| Paths the user excluded | `settings.json` in the state directory | Added to the protected list at scan, plan and apply (add-only); an unreadable file stops scan, plan and apply |
| The auto-approve policy | `policy.json` in the state directory | Same file protections as approvals; widening needs a human and the policy's code (control 8) |

## AI agent and developer credentials

Coding agents and developer tools keep tokens, sessions and settings in
plain files under the home directory. The embedded protected list
(`crates/kitx9-sweep-rules/rules/protected.toml`) covers them on every OS,
so they are never scanned and never cleaned, even when a catch-all rule
such as `{cache}/*` or `{temp}/*` reaches them:

* agent folders and files: `~/.claude`, `~/.claude.json*`, `~/.codex`,
  `~/.gemini`, `~/.cursor`, `~/.copilot`, `~/.config/github-copilot`,
  `~/.omp`, `~/.continue`, `~/.aider*`, `~/.config/opencode`,
  `~/.local/share/opencode`, `~/.mcp-auth`, `~/.ollama/id_*` and similar;
* desktop agent and editor app folders (`{config}/Claude`,
  `{config}/Cursor`, `{config}/com.openai.chat` and their Windows
  equivalents). The first two are handled like browser profiles:
  everything is protected except the cache directories in `cache_dirs`;
* developer credentials: `~/.docker/config.json`, `~/.npmrc`, `~/.pypirc`,
  `~/.netrc`, `~/.git-credentials`, `~/.cargo/credentials*`,
  `~/.m2/settings*.xml`, `~/.gradle/gradle.properties`,
  `~/.config/gcloud`, `~/.azure`, `~/.oci`, `~/.vault-token`,
  `~/.password-store`, `~/.config/op`, and more;
* key and token file names anywhere (`secret_names`): `id_rsa*`,
  `id_ed25519*`, `id_ecdsa*`, `*.pem`, `*.p12`, `*.pfx`, `*.key`,
  `*.keystore`, `*.jks`, `credentials.json`, `auth.json`, `token.json`,
  `.netrc`. Such a file is never an item, and a folder holding one is
  flagged `contains_protected`, never planned and refused at apply.

The one exception is dependency stores: folders named `node_modules`,
`site-packages` or `dist-packages`, and the package caches listed in
`dependency_stores` (`~/.cargo/registry`, `~/.cargo/git`, `~/go/pkg/mod`,
`~/.m2/repository`, `~/.gradle/caches`, `~/.bun/install/cache`,
`~/.nuget/packages`, `{cache}/uv`, `{cache}/CocoaPods`). They hold
unpacked copies of published packages, and many packages ship public test
keys and CA bundles.
A `secret_names` match below such a store does not count, so these caches
stay cleanable. `names` and `paths` still apply there, and only this
embedded list can declare a store. Accepted risk: a private key that a
user copies into one of these stores by hand is not protected.

A second, narrower exception is `exempt_paths`: session transcripts inside
`~/.claude/projects/<folder>/` (`*.jsonl`, and the per-session folders
named by session id beside them). Only the rule for sessions of deleted
folders targets them, and only when the working folder recorded in the
transcripts no longer exists; that check runs again before apply. The
exemption lifts only the embedded `~/.claude` entry: credentials,
settings, history, plugins, skills and each project's `memory` folder
(listed explicitly) stay protected, as do key and token file names inside
a session folder, user additions and exclusions. Only the embedded list
can declare an exemption, and it must lie inside one of its own protected
paths.

## Controls

1. **Plan → approve → apply.** Plans are immutable files identified by
   `plan_hash` (blake3 over canonical JSON) and expire after 24 hours.
   One approval is good for one apply: a plan that already has a run
   (completed, partial, undone since, or failed after it trashed or ran
   anything) is refused by `apply` and by `approve` (`plan_already_applied`)
   on every surface. Undoing a run does not give its approval back, so an
   agent cannot re-run a plan a human approved once.
2. **Approval needs a human surface.** `approve` requires a TTY *and* typing
   a 4-character code derived from the hash, so `yes |` or a careless command
   cannot approve. The TUI and desktop app approve by direct interaction.
   `kitx9-sweep agent …` and the MCP server have no approval path, and their
   code never receives an `Approver`.
   TUI approval works like TTY approval: the Approve screen shows the code
   with the same prompt and the human types it. The code input starts empty
   and is never prefilled, three wrong codes lock the plan until the TUI
   restarts, and the approver exists only inside the Approve screen and
   records `by: tui`.
   **GUI approval.** Apart from the one-click clean below, the desktop app
   approves only through its Approve page: the user types the 4-character code shown for that plan, and the page
   blocks paste, drop and autofill. The code is not a secret; it proves a
   human read this plan, not that the caller is authenticated. The backend
   counts wrong codes per plan hash in memory and locks the plan after 3
   until the app restarts, so reloading the UI cannot reset the counter. The
   webview is trusted code; a compromised webview could still call the
   approve command, so the capability file grants one permission per
   command and nothing broader. Touch ID is not used yet.
   **In-app confirmation** ([ADR 0011](adr/0011-in-app-confirmation.md)).
   The desktop app's one-click clean (`clean_selected`) builds a plan from
   the items the user ticked and approves it without the code: pressing
   Clean after the app's confirmation is the human approval for a plan the
   user built in that window. It records `by: gui` with `method:
   gui_confirm` on the approval, the audit record and the run. The engine
   accepts that method only with `by: gui`, only for trash moves and only for
   one minute, so a clean that did not start leaves nothing to apply later.
   It never plans a native command (those are left out and reported as skipped), and
   refuses `user_data` items unless the user confirmed they checked them.
   No other plan can be approved this way: the path exists only in the GUI
   process, and agent commands and the MCP server still have none. A
   compromised webview gains nothing it did not have, since the code it
   would need for `approve` is on screen.
3. **Exit 75** tells an agent to wait for a human instead of retrying in a
   tight loop or looking for workarounds.
4. **Re-verification before every action**: identity (device, inode), size
   and mtime must still match, the path must not be a link and must not be
   held or protected. Mismatches are skipped and reported (exit 3).
5. **Links are never followed** (symlinks, junctions, reparse points), so a
   planted link cannot redirect a deletion outside the reviewed path.
6. **Audit first.** An audit record is written durably before each
   destructive step; if the write fails, nothing happens.
7. **Trash first.** Items go to the OS trash and can be restored with
   `undo`. `purge` deletes only items kitx9-sweep trashed itself, after a
   retention period (72 hours by default). Immediate purge is human-only:
   the engine treats `--purge-now` and any configured retention below 72
   hours alike, and refuses both (`purge_needs_tty`) unless stdin and stdout
   are a terminal, whatever surface or config file asks. Every surface reads
   the retention from the same `config.toml` loader.
   Trash names are reused, so each ticket records the identity (device and
   inode, or volume serial and file index, plus size and mtime) of what was
   trashed; `undo` and `purge` act only when the object at the trash path
   still has it, and fail closed when it cannot be read
   ([ADR 0004](adr/0004-trash-first-and-purge.md)).
8. **Auto-approve is turned on by a human, by hash**
   ([ADR 0010](adr/0010-auto-approve-policy.md)). The policy document
   (`policy.json`) is identified by its BLAKE3 hash; turning it on or
   widening it (user data, native commands, a larger or no size limit, a
   later or no expiry) needs a human surface and typing the first four
   characters of the new document's hash, with the same terminal rule and
   wrong-code lock as plan approval. Turning it off or narrowing it needs no
   code. `agent …` can only read it (`agent policy`), and neither the agent
   commands nor the MCP server have a way to write it. The policy covers a
   plan only when every item is `regenerable` or `redownload` (`user_data`
   only if allowed, `protected` never), no item runs a native command
   (unless allowed) and the plan is within `max_bytes`; everything else in
   this list still applies to the run (used-up plans, rules check, apply
   lock, re-verification, trash first, audit first). A run it allowed
   records `approved_by: policy` and the policy hash on the run and in the
   audit log. A policy file that cannot be read, has unknown fields or
   another version is treated as off.
   **Tampering.** `policy.json` is written through the state store exactly
   like an approval: atomically, `0600` in a `0700` directory on Unix, and a
   link in place of the file or a store directory is refused, never
   followed. That is the same protection approvals have, and no more: a
   process running as the user can write `policy.json` just as it can write
   an approval file or fake a terminal. This is the accepted risk under
   "What we do not protect against", but the stakes differ: a forged
   approval covers one plan, while a forged policy covers every later plan
   within its limits until it is turned off. Every policy change and every
   automatic run is in the audit log with the policy hash, so a policy
   nobody approved shows up there as a hash with no `policy_approved`
   record.
9. **Untrusted input** (plan files, rule files, the policy file) is parsed with
   strict schemas and is a fuzzing target. Plans (`plan@3`) reject unknown
   fields in the plan, its plan items and their items
   (`deny_unknown_fields`). Whoever writes a plan file also computes its
   hash, so the hash proves nothing about its content: before approving and
   again before applying, the engine refuses a plan with an unknown schema
   version, an item whose rule is unknown, an item whose path is not one its
   rule targets on this system (the rule's paths and wildcards for this OS,
   or a directory its project rule names, compared with the scanner's
   matcher and case rule), an item whose category, risk or reason is not
   its rule's, an item whose action differs from the one its rule gives
   (another native program or arguments, or a trash move for a rule with a
   native command), two items for one directory or one inside another, or
   totals that differ from the sum of its items. The approve prompt
   therefore shows only checked totals.
   **Forged plan file under the policy.** With auto-approve on, no human
   reads the plan an agent hands to `agent apply --plan`. Without the checks
   above, a plan file naming a cache rule (say `node.npm-cache`) with the
   path `~/Documents` and the risk `regenerable` would pass the policy's risk
   filter and be trashed. The checks above refuse it for every apply,
   whoever approves (`invalid_plan`, nothing touched). On top of them, when
   the policy is what approves the plan, the engine derives every item again
   from a fresh look at the file system through its rule, as a scan would
   (wildcards listed without following links, the item measured anew, held
   paths, the protected list, the rule's minimum age, another rule's path
   inside it), and the item must name the same object (device, inode, size,
   mtime), with sizes no larger than the plan says. If anything differs the
   policy does not cover the plan: `apply` returns `pending@1` with the gap
   `item_not_from_rule` (exit 75) and nothing is touched; a human can still
   approve it after reading it.
10. **Native-only rules (`native_only = true`)** measure paths only; the engine must run the native command and never move or delete those paths itself.

## Residual risks

* Clones and snapshots can keep blocks alive; such sizes are flagged
  `estimate: true` and `doctor` warns about local snapshots.
* Native cleanup commands are run by the tool that owns the data and cannot
  be undone; plans say so explicitly.
* An agent can fake a TTY (control 2), or write `policy.json` (control 8).
  Accepted, see above.
* A one-click clean in the desktop app has no typed code (control 2). Its
  plan holds only trash moves of items the user ticked, so `undo` restores
  everything it did until the trash is emptied or purged. A program that can
  drive the app's window can press Clean; accepted, like a faked TTY.
* With auto-approve on, a plan an agent builds runs without a human looking
  at it. Its items must be exactly what the rules find on disk at apply
  time (control 9), so it can only trash what a scan would list; the
  policy's limits, the protected list, re-verification and the trash bound
  the damage; `undo` restores trashed items.
