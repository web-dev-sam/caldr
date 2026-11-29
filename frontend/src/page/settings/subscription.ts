import { Effect, Option, Schema, Stream } from 'effect'
import { Subscription } from 'foldkit'

import * as TimePicker from '@/components/timePicker'

import { stepClockTime, wheelSteps } from '../../domain/wheelStep'
import { activeEndId, activeStartId } from './command'
import { Message } from './message'
import { type Model, activeHoursDial } from './model'

// SUBSCRIPTION

/** On a desktop, the wheel over an active hours field moves it a quarter hour a notch (an hour with
 *  Shift), later downwards; each notch is a change, saved as one typed is. On a touch screen, their
 *  flick columns as they come to rest. */
export const subscriptions = Subscription.make<Model, Message>()(entry => ({
  activeHoursWheel: Subscription.persistentEntry(
    wheelSteps<Message>({
      [activeStartId]: (text, step) =>
        Option.map(stepClockTime(text, step, activeHoursDial.grain), value =>
          Message.ChangedActiveStart({ value }),
        ),
      [activeEndId]: (text, step) =>
        Option.map(stepClockTime(text, step, activeHoursDial.grain), value =>
          Message.ChangedActiveEnd({ value }),
        ),
    }),
  ),

  activeHoursPicker: entry(
    { isPicking: Schema.Boolean },
    {
      modelToDependencies: model => ({
        isPicking: TimePicker.Model.guards.Picking(model.timePicker),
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
