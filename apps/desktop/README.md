# kitx9-sweep Desktop

Desktop application for `kitx9-sweep`, built with Tauri v2, Vue 3, TypeScript, Tailwind CSS 4, and Vite.

## Prerequisites

- Node.js (see `.nvmrc`) and `pnpm` (`corepack enable`)
- Rust toolchain and Tauri v2 system prerequisites for your OS

## Development

From the repository root:

```sh
just desktop-dev
```

Or directly from `apps/desktop/`:

```sh
cd apps/desktop
pnpm --dir ui install
ui/node_modules/.bin/tauri dev
```

## Build

From the repository root:

```sh
just desktop-build
```

Or directly from `apps/desktop/`:

```sh
cd apps/desktop
pnpm --dir ui install
ui/node_modules/.bin/tauri build --debug
```

## Design

Colours, type, spacing, the shell and the shared components in `ui/src/components/ui/` follow
[docs/design/desktop.md](../../docs/design/desktop.md). Pages use the design tokens from `ui/src/style.css`, never raw
colours.

## Type generation

API types are generated from `docs/reference/schemas/*.json` into `ui/src/api/types.gen.ts`. Never hand-edit `types.gen.ts`.

```sh
cd apps/desktop/ui
pnpm gen:types
```

## Checks

From `apps/desktop/ui`:

```sh
pnpm typecheck
pnpm test
```

From `apps/desktop/src-tauri`:

```sh
cargo test
cargo clippy -- -D warnings
```

Or run everything from the repository root with `just desktop-check`.
