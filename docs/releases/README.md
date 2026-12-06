# Release notes

One file per version, named `<version>.md` (for example `0.1.0.md`). The release workflow uses it as the
GitHub release body, so it must exist before a release starts. See the [releases spec](../specs/releases.md).

## Format

```markdown
# kitx9-sweep 0.1.0

One or two sentences on what this release is about.

## New
- ...

## Changed
- ... (say when a JSON schema version or an exit code changes)

## Fixed
- ...

## Known issues
- ...
```

Write for the person who runs the tool: say what they can now do, not which files changed.
