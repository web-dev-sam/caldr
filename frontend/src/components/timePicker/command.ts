import { Effect, Schema } from 'effect'
import { Command } from 'foldkit'
import * as Dom from 'foldkit/dom'
import { afterPaint } from 'foldkit/render'

import { Message } from './message'
import { Column, columnId } from './model'

// COMMAND

/** The height of a column's rows, read from its first. */
export const rowHeightOf = (column: Element): number =>
  column.querySelector<HTMLElement>('[role="option"]')?.offsetHeight ?? 0

/** Brings row `index` of a field's column to the middle, at once as the columns open (`isSmooth`
 *  false) or gliding there after a tap on it. */
export const ScrollColumn = Command.define('ScrollColumn', {
  args: {
    fieldId: Schema.String,
    column: Column,
    index: Schema.Number,
    isSmooth: Schema.Boolean,
  },
  messages: [Message.CompletedScrollColumn],
  execute: ({ fieldId, column, index, isSmooth }) =>
    afterPaint.pipe(
      Effect.andThen(
        Effect.sync(() => {
          const element = document.getElementById(columnId(fieldId, column))
          element?.scrollTo({
            top: index * rowHeightOf(element),
            behavior: isSmooth ? 'smooth' : 'instant',
          })
        }),
      ),
      Effect.as(Message.CompletedScrollColumn()),
    ),
})

/** Focuses the field "Type" was pressed for, now that it asks for the keyboard. */
export const FocusField = Command.define('FocusField', {
  args: { fieldId: Schema.String },
  messages: [Message.CompletedFocusField],
  execute: ({ fieldId }) =>
    Dom.focus(`#${fieldId}`).pipe(
      Effect.ignore,
      Effect.as(Message.CompletedFocusField()),
    ),
})
