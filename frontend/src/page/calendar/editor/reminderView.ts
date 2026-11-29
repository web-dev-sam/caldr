import { Array, Option } from 'effect'
import { Html, HtmlBuilder } from 'foldkit/html'

import { type Choice, segmentedView } from '@/components/segmented'
import * as TimePicker from '@/components/timePicker'
import { inputLabelClass } from '@/components/ui/input'
import { cn } from '@/lib/utils'

import { type LeadUnit } from '../../../backend'
import { describeDefault } from '../reminder'
import { nativeSelectView } from '../view/nativeSelect'
import { reminderAmountId } from './command'
import {
  lengthDial,
  numberView,
  rowClass,
  toPanelMessage,
  unitSelectClass,
} from './controls'
import { Message } from './message'
import { type ReminderFields, type ReminderMode } from './reminder'
import { countOf } from './repeat'

// VIEW

const modeChoices: ReadonlyArray<Choice<ReminderMode>> = [
  { value: 'typeDefault', label: 'Calendar default' },
  { value: 'none', label: 'None' },
  { value: 'before', label: 'Before' },
]

const unitLabels: Readonly<Record<LeadUnit, readonly [string, string]>> = {
  minutes: ['minute', 'minutes'],
  hours: ['hour', 'hours'],
  days: ['day', 'days'],
}

const units: ReadonlyArray<LeadUnit> = ['minutes', 'hours', 'days']

/** The event's one reminder: its type's default (said in words), none, or some minutes, hours or days
 *  before the start. How long before is read by Rust on save. */
export const reminderView = (
  reminder: ReminderFields,
  timePicker: TimePicker.Model,
  maybeTypeDefault: Option.Option<number>,
  h: HtmlBuilder<Message>,
): Html => {
  const modeViews: Record<ReminderMode, () => Html> = {
    typeDefault: () => typeDefaultView(maybeTypeDefault, h),
    none: () => h.empty,
    before: () => beforeView(reminder, timePicker, h),
  }
  return h.fieldset(
    [h.Class('flex flex-col gap-2.5')],
    [
      h.legend([h.Class(cn(inputLabelClass, 'mb-1.5'))], ['Reminder']),
      segmentedView(
        {
          name: 'reminder-mode',
          choices: modeChoices,
          chosen: reminder.mode,
          onChoose: mode => Message.SelectedReminderMode({ mode }),
        },
        h,
      ),
      modeViews[reminder.mode](),
    ],
  )
}

/** What following the type gives now: it changes with the type's default. */
const typeDefaultView = (
  maybeTypeDefault: Option.Option<number>,
  h: HtmlBuilder<Message>,
): Html =>
  h.p(
    [h.AriaLive('polite'), h.Class('text-xs text-muted-foreground')],
    [`Calendar default: ${describeDefault(maybeTypeDefault).toLowerCase()}`],
  )

/** "[10] [minutes] before the start", the amount as typed; counted in minutes, the flick columns under
 *  it on a touch screen. */
const beforeView = (
  reminder: ReminderFields,
  timePicker: TimePicker.Model,
  h: HtmlBuilder<Message>,
): Html => {
  const isOne = countOf(reminder.amount) === 1
  const isInMinutes = reminder.unit === 'minutes'
  return h.div(
    [h.Class('flex flex-col gap-2')],
    [
      h.div(
        [h.Class(rowClass)],
        [
          numberView(
            {
              id: reminderAmountId,
              label: 'How long before',
              value: reminder.amount,
              onInput: value => Message.UpdatedReminderAmount({ value }),
              ...(isInMinutes
                ? {
                    attributes: TimePicker.fieldAttributes(
                      timePicker,
                      {
                        fieldId: reminderAmountId,
                        dial: lengthDial,
                        text: reminder.amount,
                        inputMode: 'numeric',
                        toParentMessage: toPanelMessage,
                      },
                      h,
                    ),
                  }
                : {}),
            },
            h,
          ),
          nativeSelectView(
            {
              id: 'reminder-unit',
              choices: Array.map(units, unit => ({
                value: unit,
                label: unitLabels[unit][isOne ? 0 : 1],
              })),
              chosen: reminder.unit,
              onChoose: unit => Message.SelectedReminderUnit({ unit }),
              className: unitSelectClass,
              attributes: [h.AriaLabel('Reminder unit')],
            },
            h,
          ),
          'before the start',
        ],
      ),
      isInMinutes
        ? TimePicker.pickerView(
            timePicker,
            {
              fieldId: reminderAmountId,
              label: 'How long before',
              toParentMessage: toPanelMessage,
            },
            h,
          )
        : h.empty,
    ],
  )
}
