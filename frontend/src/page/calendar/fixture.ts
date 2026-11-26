import { Option } from 'effect'

import {
  type Clock,
  type Occurrence,
  type TimeGrid,
  type Type,
} from '../../backend'
import * as Editor from './editor'
import { ClockData, Drawer, GridData, MorningScroll, Screen } from './model'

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
  gridRequest: 1,
  morningScroll: MorningScroll.Done(),
  drawer: Drawer.Closed(),
  editor: Editor.closed,
}

/** Thursday 26 November 2026, 10:04:30 in Amsterdam. */
export const clock: Clock = {
  now: '2026-11-26T10:04:30.5',
  zone: 'Europe/Amsterdam',
}

export const dentist: Occurrence = {
  eventId: '00000000-0000-4000-8000-0000000000e1',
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
}

export const holiday: Occurrence = {
  eventId: '00000000-0000-4000-8000-0000000000e2',
  typeId: home.id,
  title: 'Holiday',
  when: { kind: 'allDay', start: '2026-11-27', days: 2 },
  location: null,
  description: '',
  start: '2026-11-27T00:00:00',
  end: '2026-11-29T00:00:00',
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
