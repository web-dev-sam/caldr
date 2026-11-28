import { Array, Option } from 'effect'
import { Html, HtmlBuilder } from 'foldkit/html'

import { type Choice, segmentedView } from '@/components/segmented'
import { inputLabelClass } from '@/components/ui/input'
import { cn } from '@/lib/utils'

import { type LeadUnit } from '../../../backend'
import { describeDefault } from '../reminder'
import { nativeSelectView } from '../view/nativeSelect'
import { numberView, rowClass, unitSelectClass } from './controls'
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
  maybeTypeDefault: Option.Option<number>,
  h: HtmlBuilder<Message>,
): Html => {
  const modeViews: Record<ReminderMode, () => Html> = {
    typeDefault: () => typeDefaultView(maybeTypeDefault, h),
    none: () => h.empty,
    before: () => beforeView(reminder, h),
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

/** "[10] [minutes] before the start", the amount as typed. */
const beforeView = (
  reminder: ReminderFields,
  h: HtmlBuilder<Message>,
): Html => {
  const isOne = countOf(reminder.amount) === 1
  return h.div(
    [h.Class(rowClass)],
    [
      numberView(
        {
          id: 'reminder-amount',
          label: 'How long before',
          value: reminder.amount,
          onInput: value => Message.UpdatedReminderAmount({ value }),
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
  )
}
