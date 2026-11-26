import { Schema } from 'effect'

import { Calendar } from './page'
import { AppRoute } from './route'

// MODEL

export const Model = Schema.Struct({
  route: AppRoute,
  calendar: Calendar.Model,
})
export type Model = typeof Model.Type
