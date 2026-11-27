import { Option, Schema, pipe } from 'effect'
import { Route } from 'foldkit'
import { defineRouteUnion, literal, schemaSegment, slash } from 'foldkit/route'

import { GridView } from './backend'
import { Calendar } from './page'

// ROUTE

/** Whether `text` is a day on the calendar, `YYYY-MM-DD`: it reads back unchanged from the date it
 *  names, so `2026-02-30` (which would read back as 2 March) is not one. */
const isCalendarDate = (text: string): boolean => {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(text)) {
    return false
  }
  const [year = 0, month = 0, day = 0] = text.split('-').map(Number)
  return (
    new Date(Date.UTC(year, month - 1, day)).toISOString().slice(0, 10) === text
  )
}

/** A day in the address, `YYYY-MM-DD`. */
const DateSegment = Schema.String.pipe(
  Schema.check(Schema.makeFilter(isCalendarDate)),
)

/** A month in the address, `YYYY-MM`. */
const MonthSegment = Schema.String.pipe(
  Schema.check(
    Schema.makeFilter((text: string) => isCalendarDate(`${text}-01`)),
  ),
)

/** The views whose address names a day. */
const DayView = Schema.Literals(['day', 'week'])

export const AppRoute = defineRouteUnion({
  /** `/`: the calendar chooses today's week, or today's day on a narrow window. */
  Home: {},
  Calendar: { view: DayView, date: DateSegment },
  Month: { month: MonthSegment },
  Settings: {},
  /** `/import`: import and export. */
  Import: {},
  /** `/devices`: this device's name, its paired devices, pairing. */
  Devices: {},
  NotFound: { path: Schema.String },
})
export type AppRoute = typeof AppRoute.Type

export const homeRouter = pipe(Route.root, Route.mapTo(AppRoute.Home))

export const calendarRouter = pipe(
  schemaSegment('view', DayView),
  slash(schemaSegment('date', DateSegment)),
  Route.mapTo(AppRoute.Calendar),
)

export const monthRouter = pipe(
  literal('month'),
  slash(schemaSegment('month', MonthSegment)),
  Route.mapTo(AppRoute.Month),
)

export const settingsRouter = pipe(
  literal('settings'),
  Route.mapTo(AppRoute.Settings),
)

export const transferRouter = pipe(
  literal('import'),
  Route.mapTo(AppRoute.Import),
)

export const devicesRouter = pipe(
  literal('devices'),
  Route.mapTo(AppRoute.Devices),
)

/** A view with a date that is no day or month (`/week/2026-02-30`, `/month/2026-11-26`) opens like
 *  `/`, on today. */
const unreadableDateRouter = pipe(
  schemaSegment('view', GridView),
  slash(Route.string('date')),
  Route.mapTo({
    make: (_place: Readonly<{ view: GridView; date: string }>) =>
      AppRoute.Home(),
  }),
)

export const urlToAppRoute = Route.parseUrlWithFallback(
  Route.oneOf(
    settingsRouter,
    transferRouter,
    devicesRouter,
    monthRouter,
    calendarRouter,
    unreadableDateRouter,
    homeRouter,
  ),
  AppRoute.NotFound,
)

/** The address of a calendar place: `/week/2026-11-26`, or `/month/2026-11` for any day in November. */
export const placeRouter = (place: Calendar.Place): string =>
  place.view === 'month'
    ? monthRouter({ month: place.date.slice(0, 7) })
    : calendarRouter({ view: place.view, date: place.date })

/** The calendar place an address names: `None` at `/` and elsewhere. A month opens on its 1st. */
export const placeOf = (route: AppRoute): Option.Option<Calendar.Place> =>
  AppRoute.match<Option.Option<Calendar.Place>>(route, {
    Calendar: ({ view, date }) => Option.some({ view, date }),
    Month: ({ month }) => Option.some({ view: 'month', date: `${month}-01` }),
    Home: () => Option.none(),
    Settings: () => Option.none(),
    Import: () => Option.none(),
    Devices: () => Option.none(),
    NotFound: () => Option.none(),
  })
