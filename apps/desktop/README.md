# kitx9-sweep Desktop

Desktop application for `kitx9-sweep`, built with Tauri v2, Vue 3, TypeScript, Tailwind CSS 4, and Vite.

## Prerequisites

- Node.js (see `.nvmrc`) and `pnpm` (`corepack enable`)
- Rust toolchain and Tauri v2 system prerequisites for your OS

## Development

```sh
cd apps/desktop/ui
pnpm install
pnpm tauri dev
```

## Build

```sh
cd apps/desktop/ui
pnpm tauri build --debug
```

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
