# Frontend pages are Foldkit submodels

- Status: accepted
- Date: 2026-11-26
- Trace: omp session 01a2190e-473e-754b-aed4-5cc4eff504a3

## Context

In the agent trial `main.ts` reached 681 lines with two pages in one module (events) and 474 with one
(rename): the next feature would have joined them, the way yamt's flat `ui/` folder grew to 369 entries.
On Android the back button walks the WebView history, so a screen without its own address closes the
app instead of going back. Foldkit's own guidance (`projectOrganization` page, the `auth` example and
the typing-game client at `foldkit@0.170.0`) splits features into submodel folders.

## Options

- **One `main.ts`, split on demand**: Foldkit's advice for small apps; the trial showed agents never
  split, they append.
- **A folder per page from the start** (`src/page/<name>/` with `index.ts` barrel; root `model`,
  `message`, `update`, `view`, `route`): Foldkit's recommended layout for apps with several features.
- **Feature folders by layer** (`components/`, `stores/`): yamt's shape; one feature spread over many
  folders.

## Decision

A folder per page, composed by the root with `Update.foldChild` / `Update.foldChildInit` and
`h.submodel`; one route per screen through `defineRouteUnion`. The boundaries are lint rules
(`no-restricted-imports` in `frontend/.oxlintrc.json`): the root imports a page only through
`./page`; a page never imports the root (cycle) or another page (it shares through `src/domain/` or
an OutMessage); only `src/backend.ts` imports the generated IPC files.

## Consequences

Adding a page is adding a folder, one route, one `Got*Message` and one fold, each checked by the
compiler. The calendars page pays a few extra files today. Pages that grow split again inside their
folder (`update/`, `view/`), as the typing-game room does.
