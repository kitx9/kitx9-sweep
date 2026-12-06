# SDKs

Status: planned · Priority: P3

Thin client libraries for Python and TypeScript in `sdk/python` and `sdk/typescript`, for agent frameworks that
do not use MCP.

* Each runs the `kitx9-sweep agent …` binary and parses its JSON; no reimplementation of engine logic.
* Types are generated from `docs/reference/schemas/`.
* Exit code 75 maps to a typed "pending approval" result, not an exception.
* No approve function.

Wait until the JSON schemas reach a stable version before starting.
