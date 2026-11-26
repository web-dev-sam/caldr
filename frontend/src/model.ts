import { Schema } from 'effect'

import { Calendars } from './page'
import { AppRoute } from './route'

// MODEL

export const Model = Schema.Struct({
  route: AppRoute,
  calendars: Calendars.Model,
})
export type Model = typeof Model.Type
