# Security policy

kitx9-sweep deletes files, so bugs that could make it delete the wrong thing
are security issues. Examples: following a symlink or junction, bypassing the
protected list, applying an unapproved or modified plan, purging items it did
not trash.

## Reporting

Please report privately through GitHub's "Report a vulnerability" (security
advisories) on this repository. Do not open a public issue. Include the OS,
version (`kitx9-sweep --version`), steps to reproduce and the impact.

We aim to acknowledge reports within 7 days.

## Scope

See [docs/threat-model.md](docs/threat-model.md). A hostile agent with a full
user shell is out of scope by design.
