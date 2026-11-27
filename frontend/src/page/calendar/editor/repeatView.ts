import { Array, Equal, Option } from 'effect'
import { AsyncData } from 'foldkit'
import { type Attribute, Html, HtmlBuilder } from 'foldkit/html'
import { ChevronDown, Minus, Plus } from 'lucide'

import { button } from '@/components/ui/button'
import { inputClass, inputLabelClass } from '@/components/ui/input'
import { icon } from '@/lib/icons'
import { cn } from '@/lib/utils'

import { dateOf, shortDate } from '../time'
import { Message } from './message'
import { type Fields, type PreviewData } from './model'
import {
  type EndMode,
  type Freq,
  type MonthlyOn,
  type RepeatMode,
  type Weekday,
  countOf,
  effectiveMonthlyOn,
  monthlyChoicesOf,
  repeatDateOf,
  shownWeekdays,
  weekdays,
} from './repeat'

// VIEW

type Choice<V extends string> = Readonly<{ value: V; label: string }>

const modeChoices: ReadonlyArray<Choice<RepeatMode>> = [
  { value: 'none', label: 'None' },
  { value: 'every', label: 'Every' },
  { value: 'pattern', label: 'Pattern' },
  { value: 'afterCompleted', label: 'After completed' },
]

const endChoices: ReadonlyArray<Choice<EndMode>> = [
  { value: 'never', label: 'Never' },
  { value: 'until', label: 'On date' },
  { value: 'count', label: 'After' },
]

const freqs: ReadonlyArray<Freq> = ['day', 'week', 'month', 'year']

const weekdayLabels: Readonly<Record<Weekday, string>> = {
  monday: 'Monday',
  tuesday: 'Tuesday',
  wednesday: 'Wednesday',
  thursday: 'Thursday',
  friday: 'Friday',
  saturday: 'Saturday',
  sunday: 'Sunday',
}

const ordinals = ['1st', '2nd', '3rd', '4th']

/** The repeat, inline: a segmented choice of how it repeats with that way's fields right below, and
 *  the next dates Rust gives for them. */
export const repeatView = (
  fields: Fields,
  preview: PreviewData,
  h: HtmlBuilder<Message>,
): Html =>
  h.fieldset(
    [h.Class('flex flex-col gap-2.5')],
    [
      h.legend([h.Class(cn(inputLabelClass, 'mb-1.5'))], ['Repeat']),
      segmentedView(
        {
          name: 'repeat-mode',
          choices: modeChoices,
          chosen: fields.repeat.mode,
          onChoose: mode => Message.SelectedRepeatMode({ mode }),
        },
        h,
      ),
      modeFieldsView(fields, h),
      fields.repeat.hasUnshownParts && fields.repeat.mode === 'every'
        ? h.p(
            [h.Class('text-xs text-muted-foreground')],
            [
              'This repeat has more rules than shown here; a change replaces them.',
            ],
          )
        : h.empty,
      previewView(fields, preview, h),
    ],
  )

const modeFieldsView = (fields: Fields, h: HtmlBuilder<Message>): Html => {
  const views: Record<RepeatMode, () => Html> = {
    none: () => h.empty,
    every: () => everyView(fields, h),
    pattern: () => patternView(fields, h),
    afterCompleted: () => afterCompletedView(fields, h),
  }
  return views[fields.repeat.mode]()
}

/** A row of choices that reads as one control. `label` names it unless a legend already does.
 *  NOTE: native radios rather than Foldkit's RadioGroup Submodel, as the type picker does: the browser
 *  gives arrow keys between them for free, and the choice lives in the panel's fields, so a Submodel
 *  would only hold a second copy of it. */
const segmentedView = <V extends string>(
  config: Readonly<{
    name: string
    label?: string
    choices: ReadonlyArray<Choice<V>>
    chosen: V
    onChoose: (value: V) => Message
  }>,
  h: HtmlBuilder<Message>,
): Html =>
  h.div(
    [
      h.Role('radiogroup'),
      ...(config.label === undefined ? [] : [h.AriaLabel(config.label)]),
      h.Class('flex w-full rounded-md bg-muted p-0.5 sm:w-fit'),
    ],
    Array.map(config.choices, choice =>
      h.label(
        [
          h.For(`${config.name}-${choice.value}`),
          h.Class(
            'flex h-9 flex-1 cursor-pointer items-center justify-center rounded-[5px] px-2.5 text-xs whitespace-nowrap text-muted-foreground hover:text-foreground has-checked:bg-background has-checked:text-foreground has-checked:shadow-sm has-focus-visible:ring-2 has-focus-visible:ring-ring sm:h-7 sm:flex-none',
          ),
        ],
        [
          h.input([
            h.Id(`${config.name}-${choice.value}`),
            h.Type('radio'),
            h.Name(config.name),
            h.Value(choice.value),
            h.Checked(choice.value === config.chosen),
            h.Class('sr-only'),
            h.OnChange(() => config.onChoose(choice.value)),
          ]),
          choice.label,
        ],
      ),
    ),
  )

/** A small number field read by Rust as typed.
 *  NOTE: a bare input, not the foldcn `input`: it sits inside a sentence ("Every [2] weeks"), which
 *  names it, so it has no visible label of its own and an aria-label instead. */
const numberView = (
  config: Readonly<{
    id: string
    label: string
    value: string
    onInput: (value: string) => Message
  }>,
  h: HtmlBuilder<Message>,
): Html =>
  h.input([
    h.Id(config.id),
    h.Type('text'),
    h.InputMode('numeric'),
    h.Autocomplete('off'),
    h.AriaLabel(config.label),
    h.Value(config.value),
    h.Class(cn(inputClass, 'h-9 w-14 text-center sm:h-7')),
    h.OnInput(config.onInput),
  ])

const rowClass = 'flex flex-wrap items-center gap-1.5 text-sm'

const everyView = (fields: Fields, h: HtmlBuilder<Message>): Html => {
  const { repeat } = fields
  const isOne = countOf(repeat.interval) === 1
  return h.div(
    [h.Class('flex flex-col gap-2.5')],
    [
      h.div(
        [h.Class(rowClass)],
        [
          'Every',
          numberView(
            {
              id: 'repeat-interval',
              label: 'Every how many',
              value: repeat.interval,
              onInput: value => Message.UpdatedRepeatInterval({ value }),
            },
            h,
          ),
          // NOTE: a native select with its own chevron: it sits inside the "Every [N] [unit]" sentence,
          // and WebKitGTK cuts the text of a natively drawn one at this height.
          h.span(
            [h.Class('relative flex items-center')],
            [
              h.select(
                [
                  h.Id('repeat-freq'),
                  h.AriaLabel('Unit'),
                  h.Class(
                    cn(
                      inputClass,
                      'h-9 w-auto appearance-none py-0 pr-7 sm:h-7',
                    ),
                  ),
                  h.OnChange(value =>
                    Message.SelectedRepeatFreq({
                      freq: Option.getOrElse(
                        Array.findFirst(freqs, Equal.equals(value)),
                        () => repeat.freq,
                      ),
                    }),
                  ),
                ],
                Array.map(freqs, freq =>
                  h.option(
                    [h.Value(freq), h.Selected(freq === repeat.freq)],
                    [isOne ? freq : `${freq}s`],
                  ),
                ),
              ),
              h.span(
                [
                  h.AriaHidden(true),
                  h.Class(
                    'pointer-events-none absolute right-2 text-muted-foreground',
                  ),
                ],
                [icon(h, ChevronDown, 'size-3.5')],
              ),
            ],
          ),
        ],
      ),
      repeat.freq === 'week'
        ? weekdaysView(fields, h)
        : repeat.freq === 'month'
          ? monthlyView(fields, h)
          : h.empty,
      endView(fields, h),
    ],
  )
}

/** Mon to Sun, each a toggle; the start's weekday is on until others are picked. */
const weekdaysView = (fields: Fields, h: HtmlBuilder<Message>): Html => {
  const shown = shownWeekdays(fields.repeat, repeatDateOf(fields))
  return h.div(
    [h.Role('group'), h.AriaLabel('Repeat on'), h.Class('flex gap-1')],
    Array.map(weekdays, weekday =>
      toggleView(
        {
          id: `repeat-weekday-${weekday}`,
          label: weekdayLabels[weekday],
          text: weekdayLabels[weekday].slice(0, 2),
          isOn: shown.includes(weekday),
          onToggle: Message.ToggledRepeatWeekday({ weekday }),
        },
        h,
      ),
    ),
  )
}

/** The common monthly choices, read from the start date. */
const monthlyView = (fields: Fields, h: HtmlBuilder<Message>): Html =>
  Option.match(monthlyChoicesOf(repeatDateOf(fields)), {
    onNone: () => h.empty,
    onSome: ({ day, weekday, maybeNth, isLast }) => {
      const name = weekdayLabels[weekday]
      const choices: ReadonlyArray<Choice<MonthlyOn>> = [
        { value: 'day', label: `On day ${day}` },
        ...Option.match(maybeNth, {
          onNone: () => [],
          onSome: nth => [
            {
              value: 'nthWeekday' as const,
              label: `On the ${ordinals[nth - 1] ?? nth} ${name}`,
            },
          ],
        }),
        ...(isLast
          ? [{ value: 'lastWeekday' as const, label: `On the last ${name}` }]
          : []),
      ]
      return segmentedView(
        {
          name: 'repeat-monthly',
          label: 'Monthly on',
          choices,
          chosen: effectiveMonthlyOn(
            fields.repeat.monthlyOn,
            repeatDateOf(fields),
          ),
          onChoose: monthlyOn => Message.SelectedRepeatMonthlyOn({ monthlyOn }),
        },
        h,
      )
    },
  })

/** One day of the cycle per toggle, the first on the start date, with − and + for its length. */
const patternView = (fields: Fields, h: HtmlBuilder<Message>): Html => {
  const { pattern } = fields.repeat
  return h.div(
    [h.Class('flex flex-col gap-2.5')],
    [
      h.div(
        [h.Class('flex flex-wrap items-center gap-1')],
        [
          h.div(
            [
              h.Role('group'),
              h.AriaLabel('Days of the cycle'),
              h.Class('contents'),
            ],
            Array.map(pattern, (isOn, index) =>
              toggleView(
                {
                  id: `repeat-pattern-${index}`,
                  label: `Day ${index + 1}`,
                  text: String(index + 1),
                  isOn,
                  onToggle: Message.ToggledRepeatPatternDay({ index }),
                },
                h,
              ),
            ),
          ),
          stepButtonView(
            Minus,
            'Shorter cycle',
            Message.ClickedShorterRepeatPattern(),
            h,
          ),
          stepButtonView(
            Plus,
            'Longer cycle',
            Message.ClickedLongerRepeatPattern(),
            h,
          ),
        ],
      ),
      h.p(
        [h.Class('text-xs text-muted-foreground')],
        [
          `A ${pattern.length}-day cycle, day 1 on the day the series starts; it repeats on the days that are on.`,
        ],
      ),
      endView(fields, h),
    ],
  )
}

const stepButtonView = (
  glyph: typeof Plus,
  label: string,
  onClick: Message,
  h: HtmlBuilder<Message>,
): Html =>
  button(
    {
      onClick,
      variant: 'ghost',
      size: 'icon-sm',
      className: 'size-9 text-muted-foreground sm:size-7',
      attributes: [h.AriaLabel(label)],
    },
    icon(h, glyph, 'size-3.5'),
    h,
  )

/** A day that is on or off: a checkbox, so Space toggles it.
 *  NOTE: a native checkbox drawn as a small square chip rather than Foldkit's Checkbox: a row of seven
 *  (or up to sixty) has to stay one line of 28px squares, with the box itself hidden. */
const toggleView = (
  config: Readonly<{
    id: string
    label: string
    text: string
    isOn: boolean
    onToggle: Message
  }>,
  h: HtmlBuilder<Message>,
): Html =>
  h.label(
    [
      h.For(config.id),
      h.Class(
        'grid size-9 cursor-pointer place-items-center rounded-md bg-muted text-xs text-muted-foreground select-none hover:text-foreground has-checked:bg-primary has-checked:text-primary-foreground has-focus-visible:ring-2 has-focus-visible:ring-ring sm:size-7',
      ),
    ],
    [
      h.input([
        h.Id(config.id),
        h.Type('checkbox'),
        h.AriaLabel(config.label),
        h.Checked(config.isOn),
        h.Class('sr-only'),
        h.OnClick(config.onToggle),
      ]),
      h.span([h.AriaHidden(true)], [config.text]),
    ],
  )

const afterCompletedView = (fields: Fields, h: HtmlBuilder<Message>): Html =>
  h.div(
    [h.Class(rowClass)],
    [
      numberView(
        {
          id: 'repeat-after-days',
          label: 'Days after checking off',
          value: fields.repeat.afterDays,
          onInput: value => Message.UpdatedRepeatAfterDays({ value }),
        },
        h,
      ),
      countOf(fields.repeat.afterDays) === 1
        ? 'day after I check it off'
        : 'days after I check it off',
    ],
  )

const endView = (fields: Fields, h: HtmlBuilder<Message>): Html => {
  const { repeat } = fields
  return h.div(
    [h.Class(rowClass)],
    [
      h.span([h.Class('text-xs text-muted-foreground')], ['Ends']),
      segmentedView(
        {
          name: 'repeat-end',
          label: 'Ends',
          choices: endChoices,
          chosen: repeat.endMode,
          onChoose: endMode => Message.SelectedRepeatEnd({ endMode }),
        },
        h,
      ),
      repeat.endMode === 'until'
        ? h.input([
            h.Id('repeat-until'),
            h.Type('text'),
            h.Autocomplete('off'),
            h.AriaLabel('Last date'),
            h.Placeholder('YYYY-MM-DD'),
            h.Value(repeat.until),
            h.Class(cn(inputClass, 'h-9 w-28 sm:h-7')),
            h.OnInput(value => Message.UpdatedRepeatUntil({ value })),
          ])
        : repeat.endMode === 'count'
          ? h.span(
              [h.Class('flex items-center gap-1.5')],
              [
                numberView(
                  {
                    id: 'repeat-count',
                    label: 'How many times',
                    value: repeat.count,
                    onInput: value => Message.UpdatedRepeatCount({ value }),
                  },
                  h,
                ),
                'times',
              ],
            )
          : h.empty,
    ],
  )
}

/** The next dates as Rust counts them, or its refusal of the repeat. Polite, since it follows each
 *  keystroke; busy while a change is asked about, the dates so far still shown. */
const previewView = (
  fields: Fields,
  preview: PreviewData,
  h: HtmlBuilder<Message>,
): Html =>
  AsyncData.match(preview, {
    onIdle: () => h.empty,
    onLoading: () => previewFrameView([h.AriaBusy(true)], [], h),
    onRefreshing: starts =>
      previewFrameView([h.AriaBusy(true)], datesView(fields, starts, h), h),
    onFailure: reason => refusalView(reason, h),
    onStale: ({ error }) => refusalView(error, h),
    onSuccess: starts => previewFrameView([], datesView(fields, starts, h), h),
  })

const refusalView = (reason: string, h: HtmlBuilder<Message>): Html =>
  previewFrameView(
    [],
    [h.p([h.Class('text-xs text-destructive')], [reason])],
    h,
  )

const datesView = (
  fields: Fields,
  starts: ReadonlyArray<string>,
  h: HtmlBuilder<Message>,
): ReadonlyArray<Html> => [
  Array.match(starts, {
    onEmpty: () =>
      h.p([h.Class('text-xs text-muted-foreground')], ['No dates ahead.']),
    onNonEmpty: nonEmpty =>
      h.ol(
        [h.Class('flex flex-col gap-0.5 text-xs tabular-nums')],
        Array.map(nonEmpty, start =>
          h.li([], [startLabel(start, fields.kind === 'allDay')]),
        ),
      ),
  }),
  fields.repeat.mode === 'afterCompleted'
    ? h.p(
        [h.Class('text-xs text-muted-foreground')],
        [
          `Then ${fields.repeat.afterDays.trim()} ${countOf(fields.repeat.afterDays) === 1 ? 'day' : 'days'} after each check-off.`,
        ],
      )
    : h.empty,
]

const previewFrameView = (
  attributes: ReadonlyArray<Attribute<Message>>,
  children: ReadonlyArray<Html>,
  h: HtmlBuilder<Message>,
): Html =>
  h.section(
    [
      h.AriaLabel('Next dates'),
      h.AriaLive('polite'),
      h.Class('flex min-h-6 flex-col gap-1 rounded-md bg-muted/50 px-2.5 py-2'),
      ...attributes,
    ],
    [
      h.h3(
        [h.Class('text-[0.6875rem] font-medium text-muted-foreground')],
        ['Next'],
      ),
      ...children,
    ],
  )

/** `Thu 26 Nov, 09:00`, or `Thu 26 Nov` all day. */
const startLabel = (start: string, isAllDay: boolean): string =>
  isAllDay
    ? shortDate(dateOf(start))
    : `${shortDate(dateOf(start))}, ${start.slice(11, 16)}`
