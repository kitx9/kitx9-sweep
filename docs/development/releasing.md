# Releasing

Not set up yet; the plan is in the [releases spec](../specs/releases.md). In short:

1. Bump `version` in the workspace `Cargo.toml`.
2. Write `docs/releases/<version>.md` ([format](../releases/README.md)).
3. Run `just ci`.
4. Start the release workflow by hand with the version. It builds, packages and creates a draft release.
5. Check the draft and publish it.
