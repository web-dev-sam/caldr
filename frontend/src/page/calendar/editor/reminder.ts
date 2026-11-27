import { Schema } from 'effect'

import {
  LeadUnit,
  type ReminderSetting,
  ReminderSettingInput,
} from '../../../backend'
import { splitLead } from '../reminder'

/** Follow the type's default, no reminder, or one some time before the start. */
export const ReminderMode = Schema.Literals(['typeDefault', 'none', 'before'])
export type ReminderMode = typeof ReminderMode.Type

/** The panel's reminder as typed: how long before is read by Rust on save. */
export const ReminderFields = Schema.Struct({
  mode: ReminderMode,
  /** How many `unit`s before the start, as typed. */
  amount: Schema.String,
  unit: LeadUnit,
})
export type ReminderFields = typeof ReminderFields.Type

/** A new event follows its type; "Before" starts at 10 minutes. */
export const followType: ReminderFields = {
  mode: 'typeDefault',
  amount: '10',
  unit: 'minutes',
}

/** A saved event's reminder in the panel's terms, a lead in the largest unit it fills whole. */
export const reminderFieldsOf = (setting: ReminderSetting): ReminderFields => {
  if (setting.kind !== 'at') {
    return { ...followType, mode: setting.kind }
  }
  const { amount, unit } = splitLead(setting.minutesBefore)
  return { mode: 'before', amount: String(amount), unit }
}

/** What goes to Rust: how long before as typed, which Rust reads and refuses when it cannot. */
export const reminderOf = (fields: ReminderFields): ReminderSettingInput =>
  fields.mode === 'before'
    ? { kind: 'before', amount: fields.amount, unit: fields.unit }
    : { kind: fields.mode }

export const isSameReminder = Schema.toEquivalence(ReminderSettingInput)
