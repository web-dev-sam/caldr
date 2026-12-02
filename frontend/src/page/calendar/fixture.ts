import { Array, Option, Result } from 'effect'
import { AsyncData } from 'foldkit'
import { Command, message } from 'foldkit/story'
import { modifyFields } from 'foldkit/struct'

import {
  type ActiveHours,
  type Clock,
  type GridView,
  type Occurrence,
  type TimeGrid,
  type Type,
} from '../../backend'
import {
  FocusGridControl,
  FocusGridFromUndo,
  LoadGrid,
  LocatePress,
  SaveDrop,
  gridScrollerId,
} from './command'
import { draftAskOf } from './draft'
import * as Editor from './editor'
import { Message, type Press } from './message'
import {
  Adding,
  ClockData,
  Drawer,
  DropNote,
  Editing,
  Gesture,
  GridData,
  GridScroll,
  type Model,
  type Place,
  Recoloring,
  Reminding,
  Renaming,
  ScopePrompt,
  Screen,
  Toast,
  TypeDeleting,
  TypeMoving,
  TypesData,
  noDraftLayout,
} from './model'
import { Undo } from './series'
import { addDays, addMinutes, minuteOf } from './time'

export const work: Type = {
  id: '00000000-0000-4000-8000-000000000001',
  name: 'Work',
  color: 'blue',
}

export const home: Type = {
  id: '00000000-0000-4000-8000-000000000002',
  name: 'Home',
  color: 'green',
}

/** The page's fields beside the types sidebar, at rest: no place, nothing loaded, the panel closed. */
export const gridAtRest = {
  maybePlace: Option.none(),
  clock: ClockData.Loading(),
  clockRequest: 0,
  screen: Screen.Wide(),
  grid: GridData.Idle(),
  gridScroll: GridScroll.Due(),
  cache: [],
  pendingGrids: [],
  generation: 0,
  maybeNavTiming: Option.none(),
  drawer: Drawer.Closed(),
  editor: Editor.closed,
  gesture: Gesture.Idle(),
  draftLayout: noDraftLayout,
  drops: [],
  dropNote: DropNote.None(),
  lastDropRequest: 0,
  scopePrompt: ScopePrompt.None(),
  toast: Toast.None(),
  lastToastRequest: 0,
  maybeFailure: Option.none(),
  checkOffs: [],
  lastCheckOffRequest: 0,
  maybeElsewhereCheck: Option.none(),
  keyboardInset: 0,
  maybeMonthLines: Option.none(),
  weather: [],
  hiddenTypes: [],
  hiddenRequest: 0,
  maybeHideRefusal: Option.none(),
}

/** Rust's default active hours, 08:00 to 21:00. */
export const activeHours: ActiveHours = { startMinute: 480, endMinute: 1260 }

/** A grid of `view` with no events, its `count` days from `first`, as Rust lays it out. */
export const emptyGrid = (
  view: GridView,
  first: string,
  count: number,
): TimeGrid => ({
  view,
  days: Array.makeBy(count, day => addDays(first, day)),
  previous: first,
  next: first,
  allDayRows: 0,
  allDay: [],
  timed: [],
  draft: [],
  activeHours,
})

/** Thursday 26 November 2026, 10:04:30 in Amsterdam. */
export const clock: Clock = {
  now: '2026-11-26T10:04:30.5',
  zone: 'Europe/Amsterdam',
}

/** The fields of an event that neither repeats nor can be completed. */
const unrepeated = {
  series: false,
  repeat: { kind: 'none' },
  repeatEnd: { kind: 'never' },
  completable: false,
  completed: false,
  missed: false,
} as const

export const dentist: Occurrence = {
  eventId: '00000000-0000-4000-8000-0000000000e1',
  key: '2026-11-26T09:00:00',
  typeId: work.id,
  title: 'Dentist',
  when: {
    kind: 'timed',
    start: '2026-11-26T09:00:00',
    zone: 'Europe/Amsterdam',
    duration: 30,
  },
  location: { label: 'Main street 1' },
  description: 'Bring the card',
  reminder: { kind: 'typeDefault' },
  start: '2026-11-26T09:00:00',
  seriesStart: '2026-11-26T09:00:00',
  end: '2026-11-26T09:30:00',
  ...unrepeated,
}

export const holiday: Occurrence = {
  eventId: '00000000-0000-4000-8000-0000000000e2',
  key: '2026-11-27T00:00:00',
  typeId: home.id,
  title: 'Holiday',
  when: { kind: 'allDay', start: '2026-11-27', days: 2 },
  location: null,
  description: '',
  reminder: { kind: 'typeDefault' },
  start: '2026-11-27T00:00:00',
  seriesStart: '2026-11-27T00:00:00',
  end: '2026-11-29T00:00:00',
  ...unrepeated,
}

const weekDays = [
  '2026-11-23',
  '2026-11-24',
  '2026-11-25',
  '2026-11-26',
  '2026-11-27',
  '2026-11-28',
  '2026-11-29',
]

/** The week of Thursday 26 November 2026 as Rust lays it out, with the dentist and a holiday. */
export const week: TimeGrid = {
  view: 'week',
  days: weekDays,
  previous: '2026-11-19',
  next: '2026-12-03',
  allDayRows: 1,
  allDay: [{ occurrence: holiday, firstDay: 4, days: 2, row: 0 }],
  timed: [
    {
      occurrence: dentist,
      day: 3,
      startMinute: 540,
      endMinute: 570,
      column: 0,
      columns: 1,
    },
  ],
  draft: [],
  activeHours,
}

export const day: TimeGrid = {
  view: 'day',
  days: ['2026-11-26'],
  previous: '2026-11-25',
  next: '2026-11-27',
  allDayRows: 0,
  allDay: [],
  timed: [
    {
      occurrence: dentist,
      day: 0,
      startMinute: 540,
      endMinute: 570,
      column: 0,
      columns: 1,
    },
  ],
  draft: [],
  activeHours,
}

/** A short meeting on Tuesday 10 November, the `n`th of a busy day. */
const meeting = (n: number): Occurrence => {
  const start = `2026-11-10T${String(8 + n).padStart(2, '0')}:00:00`
  return {
    eventId: `00000000-0000-4000-8000-0000000001${String(n).padStart(2, '0')}`,
    key: start,
    typeId: work.id,
    title: `Meeting ${n}`,
    when: { kind: 'timed', start, zone: 'Europe/Amsterdam', duration: 30 },
    location: null,
    description: '',
    reminder: { kind: 'typeDefault' },
    start,
    seriesStart: start,
    end: start.replace(':00:00', ':30:00'),
    ...unrepeated,
  }
}

/** Five meetings on Tuesday 10 November: more than a day in the month has lines for. */
export const meetings = Array.makeBy(5, n => meeting(n + 1))

/** November 2026 as Rust lays it out: six weeks from Monday 26 October to Sunday 6 December, with
 *  the dentist, the holiday and a busy Tuesday. */
export const month: TimeGrid = {
  ...emptyGrid('month', '2026-10-26', 42),
  previous: '2026-10-01',
  next: '2026-12-01',
  allDayRows: 1,
  allDay: [{ occurrence: holiday, firstDay: 32, days: 2, row: 0 }],
  timed: [
    ...Array.map(meetings, (occurrence, n) => ({
      occurrence,
      day: 15,
      startMinute: (9 + n) * 60,
      endMinute: (9 + n) * 60 + 30,
      column: 0,
      columns: 1,
    })),
    {
      occurrence: dentist,
      day: 31,
      startMinute: 540,
      endMinute: 570,
      column: 0,
      columns: 1,
    },
  ],
}

/** The week of `monday`, with no events. */
export const weekOf = (monday: string): TimeGrid => emptyGrid('week', monday, 7)

export const thursday: Place = { view: 'week', date: '2026-11-26' }

/** The week of 26 November on screen and in the cache, the clock read, the panel closed. */
export const weekShown: Model = {
  types: TypesData.Success({ data: [home, work] }),
  newName: '',
  adding: Adding.Idle(),
  editing: Editing.Nothing(),
  renaming: Renaming.Idle(),
  recoloring: Recoloring.Idle(),
  reminding: Reminding.Idle(),
  reminderRequests: {},
  typeDeleting: TypeDeleting.Idle(),
  typeMoving: TypeMoving.Idle(),
  ...gridAtRest,
  maybePlace: Option.some(thursday),
  clock: AsyncData.Success({ data: clock }),
  grid: GridData.Success({ data: week }),
  gridScroll: GridScroll.Kept(),
  cache: [week],
}

/** Rust's answer to `LoadGrid` for `place`, as a resolver: the Command and the Message it settles with. */
export const answer = (place: Place, grid: TimeGrid, generation = 0) =>
  [
    LoadGrid({ place, generation }),
    Message.SettledLoadGrid({
      place,
      generation,
      result: Result.succeed(grid),
    }),
  ] as const

/** Rust's answer to `LayOutDraft` request `request`: `grid`, with the open draft among its events. */
export const laidOutDraft = (request: number, grid: TimeGrid = week) =>
  Message.SettledLayOutDraft({ request, result: Result.succeed(grid) })

/** The grids asked for again after a save on `weekShown`: Thursday's week and the weeks around it. */
export const refetchedWeek = [
  answer(thursday, week, 1),
  answer({ view: 'week', date: '2026-12-03' }, weekOf('2026-11-30'), 1),
  answer({ view: 'week', date: '2026-11-19' }, weekOf('2026-11-16'), 1),
] as const

/** Every day, Monday weeks: the series in these tests. */
const daily = {
  kind: 'rule',
  freq: 'day',
  interval: 1,
  byWeekday: [],
  byMonthDay: [],
  byMonth: [],
  bySetPos: [],
  weekStart: 'monday',
} as const

/** An occurrence of a daily series in Amsterdam, `minutes` long from `start`. */
const dailyAt = (
  eventId: string,
  title: string,
  start: string,
  minutes: number,
  state: Readonly<{
    completable: boolean
    completed: boolean
    missed: boolean
  }>,
): Occurrence => ({
  eventId,
  key: start,
  typeId: home.id,
  title,
  when: { kind: 'timed', start, zone: 'Europe/Amsterdam', duration: minutes },
  location: null,
  description: '',
  reminder: { kind: 'typeDefault' },
  start,
  seriesStart: `2026-11-01T${start.slice(11)}`,
  end: addMinutes(start, minutes),
  series: true,
  repeat: daily,
  repeatEnd: { kind: 'until', date: '2027-03-01' },
  ...state,
})

const pillsId = '00000000-0000-4000-8000-0000000000f1'
const standupId = '00000000-0000-4000-8000-0000000000f2'

/** Pills every morning, to be checked off: Wednesday's checked off, Thursday's missed (it is 10:04),
 *  Friday's still to come. */
export const pillsWednesday = dailyAt(
  pillsId,
  'Pills',
  '2026-11-25T08:00:00',
  20,
  { completable: true, completed: true, missed: false },
)
export const pillsThursday = dailyAt(
  pillsId,
  'Pills',
  '2026-11-26T08:00:00',
  20,
  { completable: true, completed: false, missed: true },
)
export const pillsFriday = dailyAt(
  pillsId,
  'Pills',
  '2026-11-27T08:00:00',
  20,
  { completable: true, completed: false, missed: false },
)

/** A standup every day at 11:00, Thursday's shown. */
export const standup = dailyAt(
  standupId,
  'Standup',
  '2026-11-26T11:00:00',
  20,
  {
    completable: false,
    completed: false,
    missed: false,
  },
)

/** Watering the plants 3 days after it was last checked off: its one pending occurrence, Friday. */
export const watering: Occurrence = {
  ...dailyAt(
    '00000000-0000-4000-8000-0000000000f3',
    'Water plants',
    '2026-11-27T18:00:00',
    15,
    { completable: true, completed: false, missed: false },
  ),
  repeat: { kind: 'afterCompleted', days: 3 },
  repeatEnd: { kind: 'never' },
}

const blockOf = (occurrence: Occurrence, day: number) => ({
  occurrence,
  day,
  startMinute: minuteOf(occurrence.start),
  endMinute: minuteOf(occurrence.end),
  column: 0,
  columns: 1,
})

/** Thursday's week with the dentist, the pills on three mornings and Thursday's standup. */
export const seriesWeek: TimeGrid = {
  ...week,
  timed: [
    ...week.timed,
    blockOf(pillsWednesday, 2),
    blockOf(pillsThursday, 3),
    blockOf(pillsFriday, 4),
    blockOf(standup, 3),
  ],
}

/** `weekShown` with the series week on screen. */
export const seriesShown: Model = {
  ...weekShown,
  grid: GridData.Success({ data: seriesWeek }),
  cache: [seriesWeek],
}

/** `weekShown` with the plants to water on Friday. */
export const wateringShown: Model = {
  ...weekShown,
  grid: GridData.Success({
    data: { ...week, timed: [...week.timed, blockOf(watering, 4)] },
  }),
}

/** The press made at `pressedAt` landed `minute` minutes into day column `day`. */
export const located = (pressedAt: number, day: number, minute: number) =>
  Command.resolve(
    LocatePress,
    Message.CompletedLocatePress({
      pressedAt,
      maybePoint: Option.some({ day, minute }),
    }),
  )

export const moveTo = (
  pointerId: number,
  clientX: number,
  clientY: number,
  day: number,
  minute: number,
) =>
  message(
    Message.MovedPointer({
      pointerId,
      clientX,
      clientY,
      maybePoint: Option.some({ day, minute }),
    }),
  )

export const releaseAt = (
  pointerId: number,
  clientX: number,
  clientY: number,
) => message(Message.ReleasedPointer({ pointerId, clientX, clientY }))

/** `model`, its open draft's layout already asked for (request 1), as after the press that opened
 *  it. */
export const withDraftAsked = (model: Model): Model =>
  modifyFields(model, {
    draftLayout: layout =>
      modifyFields(layout, {
        maybeAsked: () => draftAskOf(model),
        request: () => 1,
      }),
  })

export const openFields = (model: Model) =>
  Editor.Panel.match(model.editor.panel, {
    Closed: () => {
      throw new Error('the panel is closed')
    },
    Open: open => open.fields,
  })

export const pressDentist = (pressed: Press, part: 'body' | 'edge' = 'body') =>
  message(Message.PressedEvent({ press: pressed, occurrence: dentist, part }))

/** The dentist (Thursday 09:00 for 30 minutes) saved at `date` `time`, `duration` minutes long. */
export const saveDentist = (
  date: string,
  time: string,
  duration: number,
  request = 1,
) =>
  SaveDrop({
    id: dentist.eventId,
    key: dentist.key,
    maybeScope: Option.none(),
    patch: {
      typeId: null,
      title: null,
      when: { kind: 'timed', date, time, zone: 'Europe/Amsterdam', duration },
      location: null,
      description: null,
    },
    request,
  })

export const refetchCommands = refetchedWeek.map(([command]) => command)

export const focusGrid = FocusGridControl({ elementId: gridScrollerId })
export const focusFirstScope = FocusGridControl({
  elementId: 'grid-scope-this',
})
export const resolveFocusGrid = Command.resolve(
  FocusGridControl,
  Message.CompletedFocusGridControl(),
)
export const resolveFocusFromUndo = Command.resolve(
  FocusGridFromUndo,
  Message.CompletedFocusGridControl(),
)

export const standupBlockId = `event-${standup.eventId}-20261126110000-3`
export const dentistBlockId = `event-${dentist.eventId}-3`

export const deletedDentist = {
  title: 'Dentist',
  undo: Undo.RestoreEvent({ eventId: dentist.eventId }),
}
