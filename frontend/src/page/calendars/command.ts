import { Effect, Schema } from 'effect'
import { Command } from 'foldkit'

import { addCalendar, listCalendars } from '../../backend'
import { Message } from './message'

// COMMAND

// NOTE: a newer list request interrupts an older one, so a slow answer never overwrites a fresher list.
export const ListCalendars = Command.define('ListCalendars', {
  messages: [Message.SettledListCalendars],
  interrupt: true,
  execute: listCalendars.pipe(
    Effect.result,
    Effect.map(result => Message.SettledListCalendars({ result })),
  ),
})

export const AddCalendar = Command.define('AddCalendar', {
  args: { name: Schema.String },
  messages: [Message.SucceededAddCalendar, Message.FailedAddCalendar],
  execute: ({ name }) =>
    addCalendar(name).pipe(
      Effect.as(Message.SucceededAddCalendar()),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedAddCalendar({ reason })),
      ),
    ),
})
