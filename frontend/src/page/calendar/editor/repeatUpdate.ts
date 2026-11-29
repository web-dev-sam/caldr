import { Array } from 'effect'
import { makeModifyFieldsFor } from 'foldkit/struct'

import { type Cases, type UpdateReturn } from './cases'
import { edit } from './fields'
import { type Model } from './model'
import { whenOpen } from './panel'
import {
  type RepeatFields,
  repeatDateOf,
  toggleWeekday,
  untilFor,
} from './repeat'

const modifyRepeat = makeModifyFieldsFor<RepeatFields>()

/** Changes the repeat fields. */
const editRepeat = (
  model: Model,
  changes: Parameters<typeof modifyRepeat>[1],
): UpdateReturn =>
  edit(model, { repeat: repeat => modifyRepeat(repeat, changes) })

/** The repeat editor's fields (see `repeatView`). */
export const repeatCases = (model: Model) =>
  ({
    // NOTE: Every after Weekly counts in weeks, so the days picked stay in sight.
    SelectedRepeatMode: ({ mode }) =>
      whenOpen(model, ({ fields }) =>
        editRepeat(model, {
          mode: () => mode,
          freq: freq =>
            fields.repeat.mode === 'weekly' && mode === 'every' ? 'week' : freq,
        }),
      ),
    UpdatedRepeatInterval: ({ value }) =>
      editRepeat(model, { interval: () => value }),
    SelectedRepeatFreq: ({ freq }) => editRepeat(model, { freq: () => freq }),
    ToggledRepeatWeekday: ({ weekday }) =>
      whenOpen(model, ({ fields }) =>
        editRepeat(model, {
          maybeWeekdays: () =>
            toggleWeekday(fields.repeat, repeatDateOf(fields), weekday),
        }),
      ),
    SelectedRepeatMonthlyOn: ({ monthlyOn }) =>
      editRepeat(model, { monthlyOn: () => monthlyOn }),
    ToggledRepeatPatternDay: ({ index }) =>
      editRepeat(model, {
        pattern: Array.map((isOn, day) => (day === index ? !isOn : isOn)),
      }),
    ClickedLongerRepeatPattern: () =>
      editRepeat(model, { pattern: Array.append(false) }),
    // NOTE: the last day goes down to one; Rust says how short a pattern may be.
    ClickedShorterRepeatPattern: () =>
      editRepeat(model, {
        pattern: pattern =>
          Array.match(Array.dropRight(pattern, 1), {
            onEmpty: () => pattern,
            onNonEmpty: shorter => shorter,
          }),
      }),
    UpdatedRepeatAfterDays: ({ value }) =>
      editRepeat(model, { afterDays: () => value }),
    SelectedRepeatEnd: ({ endMode }) =>
      whenOpen(model, ({ fields }) =>
        editRepeat(model, {
          endMode: () => endMode,
          until: until => untilFor(until, repeatDateOf(fields), endMode),
        }),
      ),
    UpdatedRepeatUntil: ({ value }) =>
      editRepeat(model, { until: () => value }),
    UpdatedRepeatCount: ({ value }) =>
      editRepeat(model, { count: () => value }),
  }) satisfies Partial<Cases>
