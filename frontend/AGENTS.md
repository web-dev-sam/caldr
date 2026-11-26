# Agent Development Notes

This is a Foldkit app. Read [`FOLDKIT.md`](./FOLDKIT.md) before writing any code in this project. It covers the architecture, the APIs, and the conventions the project is built on.

Foldkit owns `FOLDKIT.md` and replaces it whole on upgrade. This file is yours. Anything you want an agent to know about this project goes below, where an upgrade won't touch it.

`FOLDKIT.md` reads the line below to decide whether it has already offered to vendor the Foldkit source. Leave it in place.

subtree_prompted: true

## Project Notes

The frontend of caldr, a Tauri app; the repository's `AGENTS.md` has the whole-project rules.

### References, pinned to the installed versions

- Foldkit: `repos/foldkit/` here, a gitignored clone of the tag matching `node_modules/foldkit`, made by
  `just foldkit-source` from the repository root (instead of the git subtree FOLDKIT.md offers: same
  content, no 100 MB in our history). It also links Foldkit's own skills (`foldkit`, `generate-program`,
  `audit-program`) into `.omp/skills/`. Run it after every Foldkit upgrade.
- Effect: `node_modules/effect/AGENTS.md` and `node_modules/effect/ai-docs/` ship with the installed
  Effect. Read them before writing Effect code; Effect 3 material online (`Context.Tag`, `Effect.Service`,
  `catchAll`, `Schema.decodeUnknownEither`) does not apply to 4.1, and `tsc` rejects most of it.

### Layout (decision `frontend-pages-are-foldkit-submodels`)

```
src/
  entry.ts  main.ts (init)  model.ts  message.ts  update.ts  view.ts  route.ts   the root
  scene.test.ts                      flows that cross pages
  backend.ts (+ backend.test.ts)     the only module that talks to Rust
  domain/                            frontend-only concepts shared by pages, one module each
  page/index.ts                      export * as <Page> from './<page>'
  components/ui/  lib/               foldcn registry items (`@/` = `src/`), the only shared view code
  page/<page>/                       index.ts barrel, model, message, command, update (init + update),
                                     view (Submodel.defineView), story.test.ts, scene.test.ts
```

- A screen is a page folder plus one route in `route.ts`, so Android's back button returns to it.
- The root composes pages: `Update.foldChild` in `update.ts`, `Update.foldChildInit` in `main.ts`,
  `h.submodel` in `view.ts`, one `Got<Page>Message`.
- Lint-enforced: the root imports a page only through `./page`; a page never imports the root or another
  page (share through `domain/`, report upward with an OutMessage); only `backend.ts` imports
  `./generated`.
- Files appear when the page has that concern; a page that outgrows its files splits into `update/` and
  `view/` folders, never into a shared `components/` dump.

### UI components (foldcn)

- Styled widgets come from foldcn, a shadcn registry for Foldkit: `npx shadcn@latest add @foldcn/<name>`
  from `frontend/`. Docs per item: `https://foldcn.elianiva.com/docs/<name>.md`. The theme lives in
  `src/styles.css`; use its tokens (`bg-primary`, `text-muted-foreground`), not raw colours.
- The copied files are ours. After adding one, run `pnpm typecheck`: registry code passes possibly-undefined
  options to Foldkit helpers, which `exactOptionalPropertyTypes` refuses. Destructure the styling options and
  spread the rest, as `button.ts` does. Never `add --overwrite` an item already edited this way.
- The registry pins `effect` and `@effect/platform-browser` to an older patch. When an `add` downgrades them,
  restore the versions Foldkit allows (`~4.1`), and keep every `foldkit`/`@foldkit/*` package on one version.

### Boundary

- `src/backend.ts` calls the generated `src/generated/bindings.ts` and decodes every answer with the
  generated Effect Schemas in `src/generated/schemas.ts`. Never edit the generated files: change the Rust
  type, then run `just bindings` from the repository root.
- No fake backend: `story` and `scene` tests resolve Commands with Messages. The Tauri boundary itself is
  tested in `src/backend.test.ts` with `mockIPC` from `@tauri-apps/api/mocks`.
- Rules such as name limits live in Rust. Show Rust's refusal; do not validate again here.
- The dev server must stay on port 1420 (`src-tauri/tauri.conf.json`); `TAURI_DEV_HOST` is set for Android.

### Before finishing a page

Run Foldkit's `audit-program` skill on the page folder and put its report in your final message. The owner
approves fixing every BLOCKER it finds in advance; fix those, list the rest.
