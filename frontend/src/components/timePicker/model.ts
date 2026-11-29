import { Array, Schema } from 'effect'
import { defineTaggedUnion } from 'foldkit/schema'

// MODEL

/** How a field reads and writes its value: a time of day (`HH:MM`) or a length in minutes, its minutes
 *  column `grain` minutes apart. */
export const Dial = Schema.Struct({
  kind: Schema.Literals(['clock', 'length']),
  grain: Schema.Number,
})
export type Dial = typeof Dial.Type

export const Column = Schema.Literals(['hour', 'minute'])
export type Column = typeof Column.Type

/** A page's time and minutes fields on a touch screen, each named by its input's id: none open, one
 *  showing its flick columns at the hour and minute they stand at, or one typed into with the keyboard
 *  ("Type" asks for it). */
export const Model = defineTaggedUnion({
  Idle: {},
  Picking: {
    fieldId: Schema.String,
    dial: Dial,
    hour: Schema.Number,
    minute: Schema.Number,
  },
  Typing: { fieldId: Schema.String },
})
export type Model = typeof Model.Type
export type Picking = typeof Model.Picking.Type

export const idle: Model = Model.Idle()

/** The hours column: a length shorter than a day is all the columns set. */
export const hours: ReadonlyArray<number> = Array.range(0, 23)

export const minutesOf = (dial: Dial): ReadonlyArray<number> =>
  Array.makeBy(Math.floor(60 / dial.grain), index => index * dial.grain)

export const columnId = (fieldId: string, column: Column): string =>
  `${fieldId}-${column}s`
