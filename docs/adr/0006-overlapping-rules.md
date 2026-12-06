# 0006: Overlapping rules

Status: accepted

## Context

Two rules can match paths where one lies inside the other (an app-cache rule matching `Library/Caches/Google`
and a browser rule matching a directory inside it). Counting both double-counts bytes, and trashing both is
wrong.

## Decision

* **Scan:** the more specific item (the descendant) wins. The ancestor shrinks by the descendant's bytes and is
  dropped when no file data is left. Paths are compared by component, case-insensitively on Windows and macOS.
* **Plan:** a plan never holds an item together with one of its descendants. The descendant is kept and the
  ancestor is left out, so a plan never deletes more than its more specific rule describes.

## Consequences

The ancestor's remaining bytes are not in a plan that also holds a descendant. Totals are never inflated.
