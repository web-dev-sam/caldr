import { Schema } from 'effect'

import { Calendar, Settings } from './page'
import { AppRoute } from './route'

// MODEL

export const Model = Schema.Struct({
  route: AppRoute,
  calendar: Calendar.Model,
  /** Opened afresh each time the address turns to `/settings`. */
  settings: Settings.Model,
})
export type Model = typeof Model.Type
