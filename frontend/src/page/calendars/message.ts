import { Schema } from 'effect'
import { defineMessageUnion } from 'foldkit/message'

import { Calendars } from '../../backend'

// MESSAGE

export const Message = defineMessageUnion({
  UpdatedNameInput: { value: Schema.String },
  SubmittedNewCalendar: {},
  ClickedRetryListCalendars: {},
  SettledListCalendars: { result: Schema.Result(Calendars, Schema.String) },
  SucceededAddCalendar: {},
  FailedAddCalendar: { reason: Schema.String },
})
export type Message = typeof Message.Type
