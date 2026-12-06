# Claude Code plugin

Status: planned · Priority: P1

A plugin that teaches a coding agent to use kitx9-sweep safely, so a user can add it with
`/plugin marketplace add <owner>/kitx9-sweep` and then install it.

## Layout

```text
.claude-plugin/
  marketplace.json                 # lists one plugin, source ./plugins/kitx9-sweep
plugins/kitx9-sweep/
  .claude-plugin/plugin.json       # name, version, description
  skills/kitx9-sweep/SKILL.md      # the skill
```

## The skill

Front matter: `name: kitx9-sweep` and a `description` that triggers on freeing disk space, cleaning caches,
"disk full", or "ENOSPC".

Body, in this order:

1. Check `kitx9-sweep --version`; if missing, say how to build it and stop.
2. Run `kitx9-sweep agent scan`, then `kitx9-sweep agent plan`. Summarize the plan for the user: total
   reclaimable, the largest items, and anything not undoable (native commands).
3. Ask the user to run `kitx9-sweep approve <plan hash>` in their own terminal and type the code. Never try
   to approve, never type the code, never edit the plan file.
4. Run `kitx9-sweep agent apply --plan <file>`. On exit 75, wait for the user, check with
   `kitx9-sweep agent status`, then retry. On 77, point to `kitx9-sweep doctor`. On 3, report what was
   skipped.
5. Report freed and pending bytes, the run id, and `kitx9-sweep undo <run id>`.

The skill lists the exit codes and tells the agent to read JSON fields, not to parse text.

## Permissions

Suggest this allow rule in the skill: `Bash(kitx9-sweep agent *)`. It is safe because the agent surface cannot
approve ([ADR 0003](../adr/0003-approval-model.md)).

## Done when

The marketplace installs in Claude Code from a local path, and a fresh session asked to "free some disk
space" follows the steps above and stops at the approval step.
