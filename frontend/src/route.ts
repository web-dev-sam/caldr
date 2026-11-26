import { Option, Schema, pipe } from 'effect'
import { Route } from 'foldkit'
import { defineRouteUnion, schemaSegment, slash } from 'foldkit/route'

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

export const AppRoute = defineRouteUnion({
  /** `/`: the calendar chooses today's week, or today's day on a narrow window. */
  Home: {},
  Calendar: { view: GridView, date: DateSegment },
  NotFound: { path: Schema.String },
})
export type AppRoute = typeof AppRoute.Type

export const homeRouter = pipe(Route.root, Route.mapTo(AppRoute.Home))

export const calendarRouter = pipe(
  schemaSegment('view', GridView),
  slash(schemaSegment('date', DateSegment)),
  Route.mapTo(AppRoute.Calendar),
)

/** A view with a date that is no day (`/week/2026-02-30`, `/day/soon`) opens like `/`, on today. */
const unreadableDateRouter = pipe(
  schemaSegment('view', GridView),
  slash(Route.string('date')),
  Route.mapTo({
    make: (_place: Readonly<{ view: GridView; date: string }>) =>
      AppRoute.Home(),
  }),
)

export const urlToAppRoute = Route.parseUrlWithFallback(
  Route.oneOf(calendarRouter, unreadableDateRouter, homeRouter),
  AppRoute.NotFound,
)

/** The calendar place an address names: `None` at `/` and elsewhere. */
export const placeOf = (route: AppRoute): Option.Option<Calendar.Place> =>
  AppRoute.guards.Calendar(route)
    ? Option.some({ view: route.view, date: route.date })
    : Option.none()
