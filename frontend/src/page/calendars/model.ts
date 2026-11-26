import { Schema } from 'effect'
import { AsyncData } from 'foldkit'
import { defineTaggedUnion } from 'foldkit/schema'

import { Calendars } from '../../backend'

// MODEL

export const CalendarsData = AsyncData.Schema(Calendars, Schema.String)

export const Adding = defineTaggedUnion({
  Idle: {},
  Saving: {},
  Failed: { reason: Schema.String },
})

export const Model = Schema.Struct({
  calendars: CalendarsData.schema,
  nameInput: Schema.String,
  adding: Adding,
})
export type Model = typeof Model.Type
