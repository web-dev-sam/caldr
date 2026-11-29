import { Array, Option } from 'effect'
import { type Update } from 'foldkit'

import { clockTime } from '../../domain/clockTime'
import { clockMinuteOf, minuteCountOf } from '../../domain/timeText'
import { FocusField, ScrollColumn } from './command'
import { Message, OutMessage } from './message'
import {
  type Column,
  type Dial,
  Model,
  type Picking,
  hours,
  idle,
  minutesOf,
} from './model'

type UpdateReturn = Update.ReturnWithOutMessage<Model, Message, OutMessage>

/** The text the field gets for the columns. */
const textOf = ({ dial, hour, minute }: Picking): string =>
  dial.kind === 'clock'
    ? clockTime(hour * 60 + minute)
    : `${hour * 60 + minute}`

/** The columns on what `text` holds, its minutes rounded down to the minutes column; at nought for text
 *  they cannot read, a length past a day at its last hour. */
const columnsOn = (fieldId: string, dial: Dial, text: string): Picking => {
  const total = Option.getOrElse(
    dial.kind === 'clock' ? clockMinuteOf(text) : minuteCountOf(text),
    () => 0,
  )
  return Model.Picking({
    fieldId,
    dial,
    hour: Math.min(Math.floor(total / 60), hours.length - 1),
    minute: Math.floor((total % 60) / dial.grain) * dial.grain,
  })
}

/** Both columns brought to what the field holds as they open. */
const scrollToColumns = (picking: Picking) => [
  ScrollColumn({
    fieldId: picking.fieldId,
    column: 'hour',
    index: picking.hour,
    isSmooth: false,
  }),
  ScrollColumn({
    fieldId: picking.fieldId,
    column: 'minute',
    index: picking.minute / picking.dial.grain,
    isSmooth: false,
  }),
]

/** The columns with `column` at row `index`. */
const columnsAt = (picking: Picking, column: Column, index: number): Picking =>
  Model.Picking({
    ...picking,
    hour:
      column === 'hour'
        ? Option.getOrElse(Array.get(hours, index), () => picking.hour)
        : picking.hour,
    minute:
      column === 'minute'
        ? Option.getOrElse(
            Array.get(minutesOf(picking.dial), index),
            () => picking.minute,
          )
        : picking.minute,
  })

const picked = (picking: Picking): OutMessage =>
  OutMessage.PickedTime({ fieldId: picking.fieldId, text: textOf(picking) })

// UPDATE

export const update = (model: Model, message: Message) =>
  Message.match<UpdateReturn>(message, {
    // NOTE: a field typed into keeps the keyboard; a field already showing its columns keeps them
    // where they are.
    TappedField: ({ fieldId, dial, text }) => {
      if (
        (Model.guards.Typing(model) || Model.guards.Picking(model)) &&
        model.fieldId === fieldId
      ) {
        return { model }
      }
      const picking = columnsOn(fieldId, dial, text)
      return { model: picking, commands: scrollToColumns(picking) }
    },

    // NOTE: a column at rest where it stood sets nothing, so the scroll that opens the columns on the
    // field's own time leaves minutes off the grain ("09:05") as they are.
    SettledColumn: ({ column, index }) => {
      if (!Model.guards.Picking(model)) {
        return { model }
      }
      const next = columnsAt(model, column, index)
      return next.hour === model.hour && next.minute === model.minute
        ? { model }
        : { model: next, outMessage: picked(next) }
    },

    // NOTE: a tapped row sets the field even where the column stands: that is how "09:05" becomes
    // "09:00", or an empty field "00:00".
    ClickedOption: ({ column, index }) => {
      if (!Model.guards.Picking(model)) {
        return { model }
      }
      const next = columnsAt(model, column, index)
      return {
        model: next,
        commands: [
          ScrollColumn({
            fieldId: next.fieldId,
            column,
            index,
            isSmooth: true,
          }),
        ],
        outMessage: picked(next),
      }
    },

    ClickedDone: () => ({ model: idle }),

    ClickedType: () =>
      Model.guards.Picking(model)
        ? {
            model: Model.Typing({ fieldId: model.fieldId }),
            commands: [FocusField({ fieldId: model.fieldId })],
          }
        : { model },

    BlurredTypedField: () =>
      Model.guards.Typing(model) ? { model: idle } : { model },

    CompletedScrollColumn: () => ({ model }),
    CompletedFocusField: () => ({ model }),
  })
