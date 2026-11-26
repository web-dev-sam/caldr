import { Schema, pipe } from 'effect'
import { Route } from 'foldkit'
import { defineRouteUnion } from 'foldkit/route'

// ROUTE

export const AppRoute = defineRouteUnion({
  Calendar: {},
  NotFound: { path: Schema.String },
})
export type AppRoute = typeof AppRoute.Type

export const calendarRouter = pipe(Route.root, Route.mapTo(AppRoute.Calendar))

export const urlToAppRoute = Route.parseUrlWithFallback(
  Route.oneOf(calendarRouter),
  AppRoute.NotFound,
)
