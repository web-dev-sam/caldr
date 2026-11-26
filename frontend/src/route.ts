import { Schema, pipe } from 'effect'
import { Route } from 'foldkit'
import { defineRouteUnion } from 'foldkit/route'

// ROUTE

export const AppRoute = defineRouteUnion({
  Calendars: {},
  NotFound: { path: Schema.String },
})
export type AppRoute = typeof AppRoute.Type

export const calendarsRouter = pipe(Route.root, Route.mapTo(AppRoute.Calendars))

export const urlToAppRoute = Route.parseUrlWithFallback(
  Route.oneOf(calendarsRouter),
  AppRoute.NotFound,
)
