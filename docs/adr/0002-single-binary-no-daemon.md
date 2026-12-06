# ADR 0002: One binary, no daemon

* Status: accepted
* Date: 2026-12-06

## Context

A background service would allow a real privilege boundary between an agent
and the human (the service could hold approval rights the agent lacks). It
would also need installation, signing, IPC, upgrades and root or service
accounts on three operating systems.

## Decision

Ship one binary, `kitx9-sweep`, that runs as the invoking user and exits when
done:

* human commands, the `agent …` subset, `mcp`, `tui` and `policy run` are all
  subcommands of the same binary;
* unattended runs use the OS scheduler (LaunchAgent, Task Scheduler, systemd
  user timer) to start the binary, not a resident process;
* no XPC, no services, never root or admin.

## Consequences

* Installation is copying one file; uninstalling is deleting it.
* There is no privilege boundary between an agent and its user. The approval
  model targets mistakes, not a hostile agent with a shell
  (see [threat model](../threat-model.md)).
* Surfaces coordinate only through the shared state directory.
