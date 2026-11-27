import { Array, Option, Result } from 'effect'
import { AsyncData } from 'foldkit'

import {
  type Clock,
  type GridView,
  type Occurrence,
  type TimeGrid,
  type Type,
} from '../../backend'
import { LoadGrid } from './command'
import * as Editor from './editor'
import { Message } from './message'
import {
  Adding,
  ClockData,
  Drawer,
  DropNote,
  Editing,
  Gesture,
  GridData,
  type Model,
  type Place,
  Recoloring,
  Renaming,
  Screen,
  TypesData,
} from './model'
import { addDays } from './time'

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
  screen: Screen.Wide(),
  grid: GridData.Idle(),
  cache: [],
  pendingGrids: [],
  generation: 0,
  maybeNavTiming: Option.none(),
  drawer: Drawer.Closed(),
  editor: Editor.closed,
  gesture: Gesture.Idle(),
  drops: [],
  dropNote: DropNote.None(),
  lastDropRequest: 0,
}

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
  start: '2026-11-26T09:00:00',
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
  start: '2026-11-27T00:00:00',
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
    start,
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
  ...gridAtRest,
  maybePlace: Option.some(thursday),
  clock: AsyncData.Success({ data: clock }),
  grid: GridData.Success({ data: week }),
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

/** The grids asked for again after a save on `weekShown`: Thursday's week and the weeks around it. */
export const refetchedWeek = [
  answer(thursday, week, 1),
  answer({ view: 'week', date: '2026-12-03' }, weekOf('2026-11-30'), 1),
  answer({ view: 'week', date: '2026-11-19' }, weekOf('2026-11-16'), 1),
] as const
