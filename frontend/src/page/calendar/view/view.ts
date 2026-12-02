import { Array, Option, String } from 'effect'
import { AsyncData, Submodel } from 'foldkit'
import { Html, HtmlBuilder } from 'foldkit/html'

import { button } from '@/components/ui/button'

import {
  type Color,
  type Occurrence,
  type Scope,
  type TimeGrid,
  type Type,
} from '../../../backend'
import { clockTime } from '../../../domain/clockTime'
import { type SyncIndicator } from '../../../domain/syncIndicator'
import { scopeChoiceId, undoButtonId } from '../command'
import { type Draft, draftOf } from '../draft'
import * as Editor from '../editor'
import { Message } from '../message'
import {
  Drawer,
  DropNote,
  Gesture,
  type Model,
  PressTarget,
  ScopePrompt,
  Screen,
  Toast,
  isShownCompleted,
  weatherOf,
} from '../model'
import { type Deleted, isSameOccurrence } from '../series'
import {
  dateOf,
  dateTimeAt,
  minuteOf,
  minutesFrom,
  minutesPerDay,
  today,
  weekdayAndDay,
} from '../time'
import { type HoldTarget } from './holdFill'
import { type MonthDraft, monthGridView } from './monthGrid'
import { scopeChoiceView } from './scopeChoice'
import { drawerBackdropView, sidebarView } from './sidebar'
import { timeGridView } from './timeGrid'
import { type Floating } from './timeGridInputs'
import { topBarView } from './topBar'

// VIEW

export type ViewInputs = Readonly<{
  /** The settings page's address, for the link at the foot of the sidebar. */
  settingsHref: string
  /** The import and export page's address, for the link above it. */
  transferHref: string
  /** The devices page's address, for the link between those two and for the sync indicator. */
  devicesHref: string
  /** The top bar's sync indicator; none while no device is paired. */
  maybeSync: Option.Option<SyncIndicator>
}>

/** The types on the left (a drawer on a narrow window), the top bar and the grid in the middle, the
 *  editor panel on the right (a bottom sheet on a narrow window). While the drawer is open over them,
 *  the rest of the page is inert: Tab stays in the drawer, and a press beside it lands on the
 *  backdrop. */
export const view = Submodel.defineView<Model, Message, ViewInputs>(
  (model, { settingsHref, transferHref, devicesHref, maybeSync }, h) => {
    const types = AsyncData.getOrElse(model.types, () => [])
    const maybeClock = AsyncData.getData(model.clock)
    const isUnderDrawer = Drawer.guards.Open(model.drawer)
    return h.div(
      [h.Class('flex h-safe overflow-hidden')],
      [
        h.h1([h.Class('sr-only')], ['caldr']),
        sidebarView(model, { settingsHref, transferHref, devicesHref }, h),
        drawerBackdropView(model, h),
        h.main(
          // NOTE: on a phone the top bar's view switch sits in a bar fixed to the bottom of the
          // screen, 3.5 rem tall above the safe area: the grid ends above it.
          [
            h.Class('relative flex min-w-0 flex-1 flex-col phone:pb-14'),
            h.Inert(isUnderDrawer),
          ],
          [
            topBarView(model, { devicesHref, maybeSync }, h),
            gridAreaView(model, h),
            dropStatusView(model, h),
            noticesView(model, h),
          ],
        ),
        // NOTE: `contents`, so the panel stays a flex item of the page beside the grid.
        h.div(
          [h.Id(editorSlotId), h.Class('contents'), h.Inert(isUnderDrawer)],
          [
            h.submodel({
              slotId: 'editor',
              model: model.editor,
              view: Editor.view,
              viewInputs: {
                types,
                homeZone: Option.match(maybeClock, {
                  onNone: () => '',
                  onSome: clock => clock.zone,
                }),
                keyboardInset: model.keyboardInset,
                maybeWeather: Editor.Panel.match(model.editor.panel, {
                  Closed: () => Option.none(),
                  Open: ({ target }) =>
                    Editor.Target.guards.Existing(target)
                      ? weatherOf(model.weather)(target.occurrence)
                      : Option.none(),
                }),
              },
              toParentMessage: message => Message.GotEditorMessage({ message }),
            }),
          ],
        ),
      ],
    )
  },
)

/** Holds the editor panel, so the drawer can make it inert. */
const editorSlotId = 'editor-slot'

const gridAreaView = (model: Model, h: HtmlBuilder<Message>): Html =>
  AsyncData.matchDataSplitEmpty(model.grid, {
    onIdle: () => h.empty,
    // NOTE: the grid arrives in milliseconds; a loading line would only flicker.
    onLoading: () => h.empty,
    onFailure: reason =>
      h.div(
        [h.Class('flex flex-col items-start gap-2 p-4')],
        [
          h.p([h.Role('alert'), h.Class('text-sm text-destructive')], [reason]),
          button(
            {
              onClick: Message.ClickedRetryLoadGrid(),
              variant: 'outline',
              size: 'sm',
            },
            'Try again',
            h,
          ),
        ],
      ),
    onData: grid =>
      grid.view === 'month'
        ? monthGridView(
            {
              ...gridInputsOf(
                grid,
                AsyncData.getOrElse(model.types, () => noTypes),
                model.checkOffs,
                todayOf(model),
                model.editor,
              ),
              maybeDraft: monthDraftOf(model.editor, grid),
              linesPerDay: Screen.guards.Narrow(model.screen)
                ? Option.getOrElse(model.maybeMonthLines, () => wideMonthLines)
                : wideMonthLines,
              isMeasured: Screen.guards.Narrow(model.screen),
              maybeHoldTarget: holdTargetOf(model.gesture),
            },
            h,
          )
        : pageTimeGridView(
            grid,
            AsyncData.getOrElse(model.types, () => noTypes),
            model.checkOffs,
            todayOf(model),
            Option.match(AsyncData.getData(model.clock), {
              onNone: () => 0,
              onSome: clock => minuteOf(clock.now),
            }),
            model.editor,
            model.gesture,
            model.scopePrompt,
            model.drops,
            model.draftLayout,
            model.weather,
            h,
          ),
  })

const noTypes: ReadonlyArray<Type> = []

/** Lines a day in the month has for its events on a wide window: six weeks fit 600 pixels. */
const wideMonthLines = 3

/** Today's date on the home clock, or `''` before the clock arrives. */
const todayOf = (model: Model): string =>
  Option.match(AsyncData.getData(model.clock), {
    onNone: () => '',
    onSome: today,
  })

/** What the week, day and month grids share, from the Model's own values. */
const gridInputsOf = (
  grid: TimeGrid,
  types: ReadonlyArray<Type>,
  checkOffs: Model['checkOffs'],
  todayDate: string,
  editor: Editor.Model,
) => ({
  grid,
  colorOf: (typeId: string) =>
    Option.match(
      Array.findFirst(types, type => type.id === typeId),
      {
        onNone: (): Color => 'slate',
        onSome: type => type.color,
      },
    ),
  maybeToday: Option.liftPredicate(todayDate, String.isNonEmpty),
  isCompleted: (occurrence: Occurrence) =>
    isShownCompleted(checkOffs, occurrence),
  maybeOpenOccurrence: Editor.Panel.match(editor.panel, {
    Closed: () => Option.none(),
    Open: ({ target }) =>
      Editor.Target.guards.Existing(target)
        ? Option.some(target.occurrence)
        : Option.none(),
  }),
  holdsChanges: Editor.holdsChanges(editor),
})

const pageTimeGridView = (
  grid: TimeGrid,
  types: ReadonlyArray<Type>,
  checkOffs: Model['checkOffs'],
  todayDate: string,
  nowMinute: number,
  editor: Editor.Model,
  gesture: Gesture,
  scopePrompt: ScopePrompt,
  drops: Model['drops'],
  draftLayout: Model['draftLayout'],
  weather: Model['weather'],
  h: HtmlBuilder<Message>,
): Html =>
  timeGridView(
    {
      ...gridInputsOf(grid, types, checkOffs, todayDate, editor),
      nowMinute,
      weatherOf: occurrence =>
        Option.map(weatherOf(weather)(occurrence), item => item.weather),
      ...Option.match(creatingDraftOf(gesture), {
        onSome: draft => ({
          maybeDraft: Option.some(draft),
          maybeDraftLayout: Option.none<TimeGrid>(),
        }),
        onNone: () => ({
          maybeDraft: draftOf(editor, grid),
          maybeDraftLayout: Option.filter(
            draftLayout.maybeLaid,
            laid => laid.view === grid.view && laid.days[0] === grid.days[0],
          ),
        }),
      }),
      floating: floatingOf(gesture, scopePrompt, drops, grid),
      maybeDragCursor: dragCursorOf(gesture),
      isPanelOpen: Editor.Panel.guards.Open(editor.panel),
      maybeHoldTarget: holdTargetOf(gesture),
    },
    h,
  )

/** A new event in the panel, as a chip on its day if that day is shown. */
const monthDraftOf = (
  editor: Editor.Model,
  grid: TimeGrid,
): Option.Option<MonthDraft> =>
  Editor.Panel.match(editor.panel, {
    Closed: () => Option.none(),
    Open: ({ target, fields }) =>
      Editor.Target.guards.New(target) && grid.days.includes(fields.date)
        ? Option.some({ date: fields.date, title: fields.title })
        : Option.none(),
  })

/** The new event a pointer is dragging out, or a finger's long press holds; a held one in the day's
 *  last 20 minutes is drawn to midnight, as its draft is. */
const creatingDraftOf = (gesture: Gesture): Option.Option<Draft> =>
  Gesture.guards.Creating(gesture)
    ? Option.some({
        day: gesture.day,
        startMinute: gesture.start,
        endMinute: Math.min(gesture.end, minutesPerDay),
        title: '',
      })
    : Option.none()

/** The day or week a finger's hold is opening. */
const holdTargetOf = (gesture: Gesture): Option.Option<HoldTarget> =>
  Gesture.guards.Opening(gesture)
    ? Option.some({
        date: gesture.place.date,
        pressedAt: gesture.pressedAt,
      })
    : Option.none()

/** The pointer while a mouse or pen drags: setting a time (a new event, or an event's end), or moving
 *  an event. */
const dragCursorOf = (gesture: Gesture): Option.Option<'grabbing' | 'resize'> =>
  Gesture.matchOrElse(
    gesture,
    {
      Creating: ({ kind }) =>
        kind === 'mouse'
          ? Option.some<'grabbing' | 'resize'>('resize')
          : Option.none(),
      Dragging: ({ kind, part }) =>
        kind === 'mouse'
          ? Option.some<'grabbing' | 'resize'>(
              part === 'edge' ? 'resize' : 'grabbing',
            )
          : Option.none(),
    },
    () => Option.none(),
  )

/** Events drawn away from their blocks: the one a gesture holds, and the dropped ones on their way to
 *  Rust. A held event is drawn once, held rather than dropped. */
const floatingOf = (
  gesture: Gesture,
  scopePrompt: ScopePrompt,
  drops: Model['drops'],
  grid: TimeGrid,
): ReadonlyArray<Floating> => {
  const held = heldOf(gesture, scopePrompt)
  return [
    ...Array.filter(
      droppedOf(drops, grid),
      drop =>
        !Array.some(held, floating =>
          isSameOccurrence(floating.occurrence, drop.occurrence),
        ),
    ),
    ...held,
  ]
}

/** The event a gesture holds (a lifted one stays raised while a finger presses it again), or one
 *  dropped while it asks which occurrences the move is for. */
const heldOf = (
  gesture: Gesture,
  scopePrompt: ScopePrompt,
): ReadonlyArray<Floating> =>
  Gesture.matchOrElse(
    gesture,
    {
      Dragging: ({ grabbed, start, end, kind }): ReadonlyArray<Floating> => [
        {
          occurrence: grabbed.occurrence,
          start,
          end,
          look: kind === 'touch' ? 'carried' : 'dragged',
        },
      ],
      Lifted: ({ grabbed }): ReadonlyArray<Floating> => [
        { ...grabbed, look: 'lifted' },
      ],
      Pressing: ({ kind, target }): ReadonlyArray<Floating> =>
        kind === 'touch' && PressTarget.guards.Event(target)
          ? [{ ...target.grabbed, look: 'lifted' }]
          : [],
    },
    (): ReadonlyArray<Floating> =>
      ScopePrompt.guards.Moving(scopePrompt)
        ? [
            {
              occurrence: scopePrompt.grabbed.occurrence,
              start: scopePrompt.start,
              end: scopePrompt.end,
              look: 'dropped',
            },
          ]
        : [],
  )

/** The dropped events on their way to Rust, in minutes from the grid's first day. */
const droppedOf = (
  drops: Model['drops'],
  grid: TimeGrid,
): ReadonlyArray<Floating> =>
  Option.match(Array.head(grid.days), {
    onNone: () => [],
    onSome: firstDay =>
      Array.map(drops, dropped => ({
        occurrence: dropped.occurrence,
        start: minutesFrom(firstDay, dropped.start),
        end: minutesFrom(firstDay, dropped.end),
        look: 'dropped' as const,
      })),
  })

/** `09:00–09:30`: the times from `start` to `end`, home clock date-times. */
const timesText = (start: string, end: string): string =>
  `${clockTime(minuteOf(start))}–${clockTime(minuteOf(end))}`

/** What a screen reader hears about a gesture's event: `Dentist lifted, 09:00–09:30` while a finger
 *  has it lifted, then `Dentist, Thu 26, 10:00–10:30` once a drop has landed. */
const gestureStatusText = (
  model: Model,
  grid: TimeGrid,
): ReadonlyArray<string> => {
  if (Gesture.guards.Lifted(model.gesture)) {
    const { grabbed } = model.gesture
    return Option.match(Array.head(grid.days), {
      onNone: () => [],
      onSome: firstDay => [
        `${grabbed.occurrence.title} lifted, ${timesText(dateTimeAt(firstDay, grabbed.start), dateTimeAt(firstDay, grabbed.end))}`,
      ],
    })
  }
  return DropNote.matchOrElse(
    model.dropNote,
    {
      Landed: ({ occurrence, start, end }) => [
        `${occurrence.title}, ${weekdayAndDay(dateOf(start))}, ${timesText(start, end)}`,
      ],
    },
    () => [],
  )
}

/** Where a gesture's event is, said to a screen reader; Rust's refusal of a drop, shown until the next
 *  press. */
const dropStatusView = (model: Model, h: HtmlBuilder<Message>): Html =>
  h.div(
    [],
    [
      h.div(
        [h.Role('status'), h.Class('sr-only')],
        Option.match(AsyncData.getData(model.grid), {
          onNone: () => [],
          onSome: grid => gestureStatusText(model, grid),
        }),
      ),
      DropNote.guards.Refused(model.dropNote)
        ? h.p(
            [
              h.Role('alert'),
              h.Class(
                'border-t border-border px-4 py-2 text-sm text-destructive',
              ),
            ],
            [`Couldn't save the event: ${model.dropNote.reason}`],
          )
        : h.empty,
    ],
  )

/** The foot of the grid: the question which occurrences of a series a move or a delete is for, the
 *  toast that says a delete went through, with its Undo, and why something failed. The toast's
 *  status region is always there, so what comes into it is read out. */
const noticesView = (model: Model, h: HtmlBuilder<Message>): Html =>
  h.div(
    // NOTE: on a phone, 1 rem above the bottom bar, whose height the main area keeps free (`pb-14`).
    [
      h.Class(
        'pointer-events-none absolute inset-x-0 bottom-4 z-40 flex flex-col items-center gap-2 px-4 phone:bottom-18',
      ),
    ],
    [
      ScopePrompt.match(model.scopePrompt, {
        None: () => h.empty,
        Moving: ({ grabbed, scopes }) =>
          scopePromptView(
            `${grabbed.occurrence.title} repeats. Move:`,
            scopes,
            h,
          ),
        Deleting: ({ occurrence, scopes }) =>
          scopePromptView(`${occurrence.title} repeats. Delete:`, scopes, h),
      }),
      Option.match(model.maybeFailure, {
        onNone: () => h.empty,
        onSome: text =>
          h.p(
            [
              h.Role('alert'),
              h.Class(
                'pointer-events-auto rounded-lg border border-border bg-popover px-3 py-2 text-sm text-destructive shadow-lg',
              ),
            ],
            [text],
          ),
      }),
      h.div(
        [h.Role('status'), h.Class('flex justify-center')],
        Toast.guards.Deleted(model.toast)
          ? [deletedToastView(model.toast.deleted, h)]
          : [],
      ),
    ],
  )

const scopePromptView = (
  question: string,
  scopes: ReadonlyArray<Scope>,
  h: HtmlBuilder<Message>,
): Html =>
  h.div(
    [
      h.Class(
        'pointer-events-auto rounded-lg border border-border bg-popover p-3 text-popover-foreground shadow-lg',
      ),
    ],
    [
      scopeChoiceView(
        {
          idPrefix: scopeChoiceId,
          question,
          scopes,
          onChoose: scope => Message.SelectedScope({ scope }),
          onCancel: Message.ClickedCancelScope(),
        },
        h,
      ),
    ],
  )

/** The toast after a delete, with its Undo.
 *  NOTE: drawn here rather than with Foldkit's Toast: there is only ever one, a later delete replaces
 *  it, and Ctrl+Z undoes the same delete its Undo does, listened to while the Model's `toast` holds
 *  it. A queue of toasts would have nothing to queue. */
const deletedToastView = (deleted: Deleted, h: HtmlBuilder<Message>): Html =>
  h.div(
    [
      h.Class(
        'pointer-events-auto flex items-center gap-3 rounded-lg bg-foreground py-1.5 pr-1.5 pl-3 text-sm text-background shadow-lg',
      ),
    ],
    [
      h.span([h.Class('truncate')], [`Deleted ${deleted.title}`]),
      button(
        {
          onClick: Message.ClickedUndo(),
          variant: 'ghost',
          size: 'sm',
          className: 'text-background hover:bg-background/15',
          attributes: [
            h.Id(undoButtonId),
            h.Title('Undo (Ctrl+Z)'),
            h.AriaKeyshortcuts('Control+Z Meta+Z'),
          ],
        },
        'Undo',
        h,
      ),
    ],
  )
