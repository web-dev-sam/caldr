# Foldkit audit fixes

Written 2026-11-27 from a read-only run of Foldkit's `audit-program` skill (foldkit 0.171.0, references in
`frontend/repos/foldkit/`, made by `just foldkit-source`) over `frontend/src/`. Every finding was re-read at
its line and backed by a checklist or blind-spot rule, an exemplar, or the installed `.d.ts`. Line numbers
are as of `03938fa` plus the uncommitted sync work; find the code by the quoted symbol, not the number.

Tier 6 (routing, page Submodels with OutMessages, the editor Submodel). Exemplars at the same tier:
`frontend/repos/foldkit/examples/auth/src/`, `examples/job-application/src/`. A fix may add structure only
where those have it: no new Submodels, no `@foldkit/ui` Toast/RadioGroup/Dialog/Disclosure migrations.

## This run

Starting this task approves every item below. Keep the behaviour the tests pin unless an item says it
changes.

- Do not start while the sync work (`src-tauri/src/sync*`, `frontend/src/backend.ts`, the generated
  bindings) is uncommitted in the tree: it is another agent's.
- Format only the files a slice changes (`pnpm exec oxfmt <files>` from `frontend/`), never the whole
  frontend.
- Not in scope: anything in `frontend/repos/`, `src/generated/`, `src/backend.ts`.

## Status

Finished 2026-11-27. All seven slices done, each reviewed, `just check` and `just check-head` green:

|Slice|Commit|
|---|---|
|1. Root and transfer page|`f165384`|
|2. Calendar update threading|`c5c97e2`|
|3. Gestures and the calendar subscription|`401193a`|
|4. Calendar views (drawer: three window widths, inert page)|`76d79bf`|
|5. Editor|`69b54c6`|
|6. Tests that are not story or scene|`668fe58`|
|7. Names across the page|`b0eb1f9`|

Where the run differed from the items:

- Slice 2: the minute clock never ends, so its stories end on the one pending `WaitForNextMinute` by expecting
  `story`'s unresolved-Command error (Foldkit's own `story.test.ts` does the same).
- Slice 3: the shortcut table stays hand-rolled (record `2026-11-27-calendar-shortcuts-keep-a-hand-rolled-key-table`):
  `Dom.streamFromKeyBindings` matches Shift exactly and drops repeats per binding.
- Slice 4: the drawer fix grew into three window widths from two media queries; an open drawer overlays at
  any width and closes whenever the sidebar fits beside the grid (record
  `2026-11-27-the-window-has-three-widths-and-the-drawer-is-open`). Type deletion keeps focus on the grid.
- Slice 6: Foldkit's `message` refuses to run while a plain Command is pending, so a stale reply arrives after
  the newer request lands; the stories check the whole editor model is unchanged by it.
- Slice 7: `timeGridOf` became `pageTimeGridView` (`timeGridView` was taken); `isCivilDate` now lives in
  `domain/civilDate.ts`, so routes accept years 0000–0099 as the editor already did.

## Slices

Slices sharing a file run one after another, in the order given. Paths are relative to `frontend/src/`;
`calendar/` means `page/calendar/`.

### 1. Root and transfer page

Owns `update.ts`, `subscription.ts`, `page/transfer/*`.

- `update.ts:91-93,125`: `Calendar.changedDocument` is folded with `Update.foldChild` and an invented
  `_: void` input. Use `Update.foldChildStep({ update: Calendar.changedDocument, read, write,
  toParentMessage, foldOutMessage })`; the call site becomes `Imported: () => foldCalendarChanged`.
- `subscription.ts:15-20`: the calendar lift returns `None` from `read` for a child that always exists.
  Use `read: model => Option.some(model.calendar)` with `when:` for the route condition.
- `transfer/update.ts:14,56`: the `UpdateReturn` alias serves one `Message.match` and repeats as the
  signature's return type. Inline `Message.match<Update.ReturnWithOutMessage<Model, Message, OutMessage>>`
  and drop the annotation.
- `transfer/update.ts:95-100`: `SucceededImportFile` spreads `...opened(...)` to add the OutMessage. Use
  `Update.withOutMessage(opened(...), OutMessage.Imported())`.
- `transfer/model.ts:30`: the type alias `Export` is never used as a type; delete it.
- `transfer/view.ts:137`: a calendar that was not imported shows red text outside any live region; only
  "Imported <file>." (`:119`, `Role('status')`) is announced. Put the skipped count in the status line, or
  wrap the report in the live region.
- Tests: `FailedChooseImportFile`, `FailedExportTo`, and `ListExportTypes` failing then
  `ClickedRetryListExportTypes` appear in no test. Add story steps resolving each failure and one scene per
  failure view (as `page/settings/story.test.ts:47-67`, `scene.test.ts:164-176` do).
- Tests: `transfer/story.test.ts` asserts no OutMessage. Add `expectOutMessage(OutMessage.ReceivedDrop())`
  after the drop, `expectOutMessage(OutMessage.Imported())` after the import, `expectNoOutMessage()` for the
  drop while importing.
- Tests: the root `scene.test.ts` has no flow crossing pages. Add one at `AppRoute.Import()` that imports a
  file and asserts the calendar's reload Commands.

Done when `just check` passes and the new tests fail if their fix is reverted.

### 2. Calendar update threading

Owns `calendar/update/{update,sidebar,navigation,grid,drop,toast}.ts`, `calendar/command.ts`,
`calendar/navigation.story.test.ts`.

- `update/sidebar.ts:136`: `reloadTypes` is typed with the OutMessage-carrying `UpdateReturn` but emits
  none. Type it `Update.Return<Model, Message>`; then `changedDocument` (`update/update.ts:145-157`) becomes
  `withDraftLayout(Update.combine(model, [reloadTypes, refetch]))` and its NOTE goes.
- `update/navigation.ts:141`: `...pressed` is spread to carry an optional OutMessage. Use
  `Update.withOutMessage({ model: timed.model, commands: [...] }, pressed.outMessage)`.
- `update/navigation.ts:216` (`SettledLoadClock`): after one failed read the minute clock never runs
  again, since `WaitForNextMinute` is armed only on success. Arm it on failure too. The stories at
  `navigation.story.test.ts:598,619` end the loop with `Result.fail`; give them another way to stop.
- `update/update.ts:112`: `withDraftLayout` checks the Commands for emptiness before returning them.
  Return the computed collection directly; `navigation.story.test.ts:383-388` then asserts with dot access.
- `update/update.ts:78`: the inline Step parameter `opened` becomes `stepModel`.
- `update/update.ts:82-85`: `Option.match` returning `[]`/`[step]` becomes
  `Array.fromOption(Option.map(maybePlace, place => fetchGrids(around(place))))`.
- `update/grid.ts:84`: `fetch` shadows the global; rename it (`fetchGrids`) at every import.
- `update/grid.ts:55`: `.slice(1 - cacheSize)` on an Effect `Array.filter`; use `Array.takeRight`.
- `update/drop.ts:150`: the inline `SucceededSaveDrop` handler is 34 lines; extract it to a named function
  in the module. `dropEvent` (`:49`, 54 lines): extract its per-case bodies.
- `update/toast.ts:55`: `NonNullable<UpdateReturn['commands']>[number]` becomes `Command.Command<Message>`
  (or `Update.Commands<Message>[number]`).
- `command.ts:52` `MeasureScreen` reads the breakpoint once at init, so `screen` goes stale after a resize.
  Replace it with a `Subscription.persistentEntry(Dom.streamFromMediaQuery({ query: '(max-width: 639px)',
  mapMatches }))` entry in the calendar's subscriptions; it emits the current value on start. This touches
  `calendar/subscription.ts`, so this item runs in slice 3 if slice 3 runs first.

Done when `just check` passes and a story shows the clock re-armed after a failed read.

### 3. Gestures and the calendar subscription

Owns `calendar/gesture.ts`, `calendar/subscription.ts`, `calendar/message.ts` (for the rename below),
`calendar/update/gestures.ts`. After slice 2.

- `subscription.ts:290`: a window `blur` emits `PressedGestureEscape`. The Message now has two causes, so
  name it for the fact (`CancelledGesture`) everywhere.
- `subscription.ts:220-313`: the `gesture` entry's `dependenciesToStream` is 94 lines; extract named stream
  builders in the same file (pointer moves, releases, escapes).
- `gesture.ts:292`: `follow` (the function), `Follow` (`:26`) and `following` (`:50`) name unrelated things,
  and `following`'s parameter shadows the function. Rename the function (`trackPointer`).
- `gesture.ts`: `release` (`:450`, 62 lines), `startDrag` (`:342`, 53), `follow` (48) exceed ~40 lines;
  extract per-variant bodies.
- `subscription.ts:28-172`: the shortcut table re-implements `Dom.streamFromKeyBindings`. Only if the
  behaviour holds: the helper requires an exact Shift match and drops key repeats unless `whenRepeated:
  'Allow'`. If a shortcut test changes, keep the hand-rolled table and say why in a NOTE.

Done when `just check` passes.

### 4. Calendar views

Owns `calendar/view/*`, `calendar/time.ts`, `components/segmented.ts`.

- `view/index.ts`: 479 lines of code in an `index.ts`. Move them to `view/view.ts`; `index.ts` becomes
  `export * from './view'` (as `typing-game/client/src/page/room/view/index.ts`).
- `view/index.ts:266` `floatingOf` (58 lines): extract the held and dropped cases.
- `view/topBar.ts:39`: the `Option` named `title` becomes `maybeTitle`.
- `view/sidebar.ts:54`: on a narrow window the types drawer overlays the page but focus is not contained:
  Tab leaves it for controls under it, and Escape works only inside the `aside`. While the drawer
  overlays, make the rest of the page inert (`h.Inert`); also handle a drawer left open after the window
  widens. Look at it with `just shot` at a narrow size.
- `view/timeGrid.ts:262` `dayColumnView` merges Rust's draft layout into the blocks and renders; extract
  the merge to a pure helper.
- `view/index.ts:421`: the Undo toast is hand-rolled with no NOTE; add one (one entry, replaced by the next,
  tied to Undo and Ctrl+Z).
- `view/checkOff.ts:89` has its own `shortDate` (`Thu 26`) beside `time.ts:130`'s (`Thu 26 Nov`), and
  `view/index.ts:350`, `view/timeGrid.ts:342` rebuild it inline. One `weekdayAndDay` in `time.ts`.
- `components/segmented.ts:23`: the NOTE's second clause is false (RadioGroup's Model holds no selection,
  `repos/foldkit/packages/ui/src/radioGroup/index.ts:28-36`); keep the native radios, fix the comment.
- `components/segmented.ts:26`, `view/nativeSelect.ts:12,27`, `view/scopeChoice.ts:20,31`: type parameters
  `M`, `V` become `Message`, `Value`.

Done when `just check` passes and `just shot` shows the views unchanged (the drawer aside).

### 5. Editor

Owns `calendar/editor/*`.

- `editor/repeatView.ts:345`: the "Last date" field is a raw `h.input` in the form with no NOTE
  (audit blocker). Render it with the foldcn `input` and `labelClass: 'sr-only'` (as `editor/view.ts:103`),
  or give it the NOTE `controls.ts:19` gives `numberView`.
- `editor/view.ts:353`: the Type choice is a native radio group with no NOTE (audit blocker). Add one
  pointing at `segmentedView`'s reason.
- `editor/view.ts:328`: key the mapped type options by `type.id` (`h.keyed('label')`), as
  `view/sidebar.ts:197` keys the same list.
- `editor/repeatView.ts:277`: the NOTE's reason does not hold: `Checkbox.view` is stateless and its
  `toView` spreads its attributes onto any element. Draw the day chips with `Checkbox.view`, keeping the
  28px squares, Space to toggle and the tests' locators.
- `editor/command.ts:115`: `DeleteEvent` reports failure as `FailedSaveEvent`, so `SucceededDeleteEvent`
  has no `Failed*` pair. Add `FailedDeleteEvent: { request, reason }`, handled by the same helper as
  `FailedSaveEvent` (`save.ts:221`).
- `editor/save.ts:211-219`: `SucceededDeleteEvent` wraps a new literal in `Update.withOutMessage` although
  the OutMessage is known; put `outMessage` in the literal.
- `editor/save.ts:48`, `editor/openOutside.ts:24`: `NonNullable<Update.Return<Model, Message>['commands']>`
  becomes `Update.Commands<Message>`.
- `editor/repeat.ts:287`: `rule.byWeekday.some(...)` beside `Array.contains`; use `Array.some`.

Done when `just check` passes.

### 6. Tests that are not story or scene

Owns `calendar/*.scene.test.ts`, a new `calendar/editor.story.test.ts`. After slice 5.

- `places.scene.test.ts:198-222`, `:239-277`, `repeat.scene.test.ts:477-512` call `Editor.update` step by
  step and thread `.model` by hand. Rewrite them as `story(...)` pipelines in a `*.story.test.ts`;
  `message` leaves Commands pending and `Command.expectExact` checks the stale request.
- In that story file, assert the editor's `SavedEvent` and `DeletedEvent` OutMessages with
  `expectOutMessage`, and resolve `OpenPlace` with `SucceededOpenPlace` (never resolved today).
- `gestures.scene.test.ts:162,184`: `selector('.opacity-0')` passes if any element has the class. Use
  `within(role('list', …), role('listitem'))` with `toHaveClass('opacity-0')`, as
  `timeGrid.scene.test.ts:135` does.
- `month.scene.test.ts:55`: the `[aria-current="date"]` selector repeats line 56; drop it or use
  `role('button', { current: 'date' })`.
- `repeat.scene.test.ts:202,268,323,369`: name the tests for the behaviour, not the input.

Done when `just check` passes and no test in a `*.scene.test.ts` calls `update` directly.

### 7. Names across the page

Runs alone, last: it touches messages, updates, views and tests.

- Choices use one prefix: `ChoseScope` (calendar and editor), `ChosePlace` become `Selected*`;
  `ClickedView`, sent by a `<select>`, becomes `SelectedView`.
- `PressedDay` and `ClickedDay` carry the same payload from two `OnClick`s; name the target
  (`ClickedEmptyDay`, `ClickedDayNumber`).
- `askScope` (`update/scope.ts:16`) and `choose` (`editor/save.ts:62`) do the same thing; one name.
  `clearRefusal` beside `clearReminderRefusal` (`update/sidebar.ts:34,37`) becomes `clearRenameRefusal`.
  `timeGridOf` (`view/index.ts:185`) returns `Html` among `*View`s. `changedPlace` is exported twice and
  bridged with `as showPlace` (`update/update.ts:35`); name the navigation one `showPlace` where defined.
- `morningTime` (`update/editor.ts:16`) and `defaultTime` (`editor/open.ts:28`) are both `09:00`; export
  one.
- Unnamed numbers and slices: `.slice(0, 10)` / `.slice(17, 19)` outside `time.ts` (`editor/open.ts:120,
  123,132,133`, `editor/preview.ts:65-66`, `editor/repeatView.ts:451`, `update/navigation.ts:229`) use
  `dateOf` or new `timeOf`/`secondOf` in `time.ts`; name `navigator.vibrate(5)` (`command.ts:206`) and
  `isOneLine ? 30 : 50` (`view/eventBlock.ts:182`).
- `route.ts:12` `isCalendarDate` duplicates `calendar/time.ts:116` `isCivilDate`; one copy in `domain/`,
  imported by both.

Done when `just check` passes.

## Considered and left as they are

- The NOTE at `calendar/update/update.ts:108`: `Update.combine` steps return `Return` with
  `outMessage?: never` (`update.d.ts:77,107`), so `withDraftLayout` threads by hand rightly.
- NOTE-justified: the location combobox (`editor/locationView.ts:26`), the native selects
  (`view/nativeSelect.ts:25`), "Can be checked off" and "All day" (`editor/view.ts:264,387`),
  `numberView` (`editor/controls.ts:19`), the floating-layer CSS selectors (`gestures.scene.test.ts:155`).
- Non-form controls the checklist allows with their accessibility checked: the event and month buttons
  (`view/eventBlock.ts:224`, `view/monthGrid.ts:220,435,481`), the check-off box (`view/checkOff.ts:73`).
- Overengineering for this tier: `Machine` for `Gesture`; Toast, RadioGroup, Dialog, Disclosure Submodels;
  splitting long views (job-application has a 170-line view); extracting the 27-29-line handlers in
  `update/navigation.ts`; narrowing every helper typed `UpdateReturn` that emits no OutMessage.
- Project rules and decisions: the `<concern>Cases` records; no `required`/`min`/`AriaRequired` (Rust
  validates); civil-date arithmetic on ISO strings in `time.ts` rather than Foldkit's `Calendar`; lowercase
  literals and `completed`/`completable` mirroring Rust.
- `calendar/update/gestures.ts:75` destructures `GestureStep`, a domain record, not an update result.
