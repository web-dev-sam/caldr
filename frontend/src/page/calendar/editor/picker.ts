import { Option } from 'effect'
import { Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import * as TimePicker from '@/components/timePicker'

import { type Cases, type PanelReturn } from './cases'
import { durationFieldId, reminderAmountId, timeFieldId } from './command'
import { edit, editReminder } from './fields'
import { Message } from './message'
import { type Model, Panel } from './model'

// UPDATE

/** A picked time goes into its field as if it had been typed. */
const takePicked = (
  model: Model,
  fieldId: string,
  text: string,
): PanelReturn =>
  fieldId === timeFieldId
    ? edit(model, { time: () => text })
    : fieldId === durationFieldId
      ? edit(model, { duration: () => text })
      : fieldId === reminderAmountId
        ? editReminder(model, { amount: () => text })
        : { model }

const foldTimePicker = Update.foldChild({
  update: TimePicker.update,
  read: (model: Model) =>
    Panel.guards.Open(model.panel)
      ? Option.some(model.panel.timePicker)
      : Option.none(),
  write: (model, nextTimePicker) =>
    modifyFields(model, {
      panel: panel =>
        Panel.guards.Open(panel)
          ? modifyFields(panel, { timePicker: () => nextTimePicker })
          : panel,
    }),
  toParentMessage: message => Message.GotTimePickerMessage({ message }),
  foldOutMessage: TimePicker.OutMessage.match<Update.Step<Model, Message>>({
    PickedTime:
      ({ fieldId, text }) =>
      model =>
        takePicked(model, fieldId, text),
  }),
})

/** The flick columns of the start, the length and a reminder in minutes, on a touch screen. */
export const pickerCases = (model: Model) =>
  ({
    GotTimePickerMessage: ({ message }) => foldTimePicker(model, message),
  }) satisfies Partial<Cases>
