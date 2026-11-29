import { Effect, Option, Schema, Stream } from 'effect'
import { Subscription } from 'foldkit'

import * as TimePicker from '@/components/timePicker'

import {
  type WheelStep,
  notchMinutes,
  stepClockTime,
  stepMinuteCount,
  wheelSteps,
} from '../../../domain/wheelStep'
import { durationFieldId, reminderAmountId, timeFieldId } from './command'
import { Message } from './message'
import { type Model, Panel } from './model'

// SUBSCRIPTION

/** On a desktop, the wheel over the start, the length, or a reminder counted in minutes moves it 10
 *  minutes a notch (an hour with Shift), later or longer downwards; as if it had been typed. On a
 *  touch screen, their flick columns as they come to rest. */
export const subscriptions = Subscription.make<Model, Message>()(entry => ({
  panelWheel: entry(
    { isOpen: Schema.Boolean, isReminderInMinutes: Schema.Boolean },
    {
      modelToDependencies: ({ panel }) => ({
        isOpen: Panel.guards.Open(panel),
        isReminderInMinutes:
          Panel.guards.Open(panel) && panel.fields.reminder.unit === 'minutes',
      }),
      dependenciesToStream: ({ isOpen, isReminderInMinutes }) =>
        Stream.when(
          wheelSteps<Message>({
            [timeFieldId]: (text, step) =>
              Option.map(stepClockTime(text, step, notchMinutes), value =>
                Message.UpdatedTime({ value }),
              ),
            [durationFieldId]: (text, step) =>
              Option.map(stepMinuteCount(text, step, notchMinutes), value =>
                Message.UpdatedDuration({ value }),
              ),
            ...(isReminderInMinutes
              ? {
                  [reminderAmountId]: (text: string, step: WheelStep) =>
                    Option.map(stepMinuteCount(text, step, 0), value =>
                      Message.UpdatedReminderAmount({ value }),
                    ),
                }
              : {}),
          }),
          Effect.sync(() => isOpen),
        ),
    },
  ),

  pickerSettles: entry(
    { isPicking: Schema.Boolean },
    {
      modelToDependencies: ({ panel }) => ({
        isPicking:
          Panel.guards.Open(panel) &&
          TimePicker.Model.guards.Picking(panel.timePicker),
      }),
      dependenciesToStream: ({ isPicking }) =>
        Stream.when(
          Stream.map(TimePicker.columnSettles, message =>
            Message.GotTimePickerMessage({ message }),
          ),
          Effect.sync(() => isPicking),
        ),
    },
  ),
}))
