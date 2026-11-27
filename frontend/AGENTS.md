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
  backend/                           the only module that talks to Rust: call.ts (commands, refusals
                                     as sentences, events), one module per concern with its test,
                                     index.ts re-exporting them
  domain/                            frontend-only concepts shared by pages, one module each
  page/index.ts                      export * as <Page> from './<page>'
  components/ui/  lib/               foldcn registry items (`@/` = `src/`); with components/ (our own
                                     widgets two pages share, `segmented`) the only shared view code
  page/<page>/                       index.ts barrel, model, message, command, update (init + update),
                                     view (Submodel.defineView), story.test.ts, scene.test.ts; update/
                                     and view/ folders once a page has several concerns (see below)
```

- A screen is a page folder plus one route in `route.ts`, so Android's back button returns to it.
- The root composes pages: `Update.foldChild` in `update.ts`, `Update.foldChildInit` in `main.ts`,
  `h.submodel` in `view.ts`, one `Got<Page>Message`.
- Lint-enforced: the root imports a page only through `./page`; a page never imports the root or another
  page (share through `domain/`, report upward with an OutMessage); only `backend/` imports
  `./generated`.
- Files appear when the page has that concern, never in a shared `components/` dump.
- Line limit, enforced by `just max-lines` (part of `just check`): at most 600 lines per source file and
  1000 per test file (`*.test.ts`), generated files excluded. A file nearing it splits by concern, not by
  size: one module per feature, so the next feature touches its own file.
  - `update/` (see `page/calendar/update/`): each concern's module handles its own Messages in a
    `<concern>Cases(model)` record checked with `satisfies Partial<Cases>`; `update/update.ts` holds
    `init` and spreads the records into one `Message.match`, which keeps it exhaustive, and lists them
    in a `HandledTwice` check (`handledOnce.ts`) so two concerns cannot handle one Message. `index.ts`
    is a barrel. Concern modules import downwards only (`grid` at the bottom, `gestures` at the top).
  - `view/`: one module per region of the screen (`timeGrid`, `eventBlock`, `floating`, `sidebar`).
  - A Submodel inside a page (`page/calendar/editor/`) splits into sibling files the same way
    (`places.ts`, `preview.ts`, `save.ts`, `locationView.ts`): the import lint allows no deeper folder.
  - Tests split by topic (`gestures`/`touch`, `series`/`delete`); helpers both halves need go to the
    page's `fixture.ts`. Constructing a child's Message is lint-refused outside `*.test.ts`, so steps
    that do (`openStandup`) stay in the test files.
- Requests whose answers can arrive out of order (grid loads, previews, place searches, saves, drops)
  are numbered with `domain/latestRequest.ts`: `next` for a new request, `isLatest` for its answer.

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

- `src/backend/` calls the generated `src/generated/bindings.ts` and decodes every answer with the
  generated Effect Schemas in `src/generated/schemas.ts`. Never edit the generated files: change the Rust
  type, then run `just bindings` from the repository root.
- No fake backend: `story` and `scene` tests resolve Commands with Messages. The Tauri boundary itself is
  tested in `src/backend/*.test.ts` with `mockIPC` from `@tauri-apps/api/mocks`.
- Rules such as name limits live in Rust. Show Rust's refusal; do not validate again here.
- The dev server must stay on port 1420 (`src-tauri/tauri.conf.json`); `TAURI_DEV_HOST` is set for Android.

### Before finishing a page

Run Foldkit's `audit-program` skill on the page folder and put its report in your final message. The owner
approves fixing every BLOCKER it finds in advance; fix those, list the rest.
