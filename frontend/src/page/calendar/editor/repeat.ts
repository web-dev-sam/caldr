import { Array, Match, Option, Schema } from 'effect'

import { End, Repeat, Rule } from '../../../backend'
import { isCivilDate } from '../../../domain/civilDate'
import { addMonths, dayOfMonth, daysInMonth, weekdayIndex } from '../time'

/** The repeat editor's fields, as the panel shows them, and how they become the `Repeat` and `End`
 *  Rust takes. Rust checks what they make; the numbers go as typed. */

export const Freq = Rule.fields.freq
export type Freq = typeof Freq.Type

export const Weekday = Rule.fields.weekStart
export type Weekday = typeof Weekday.Type

/** Monday first. */
export const weekdays: ReadonlyArray<Weekday> = [
  'monday',
  'tuesday',
  'wednesday',
  'thursday',
  'friday',
  'saturday',
  'sunday',
]

export const RepeatMode = Schema.Literals([
  'none',
  'weekly',
  'every',
  'pattern',
  'afterCompleted',
])
export type RepeatMode = typeof RepeatMode.Type

/** Which day a monthly repeat falls on, read from its start: the same day of the month, the same
 *  weekday counted from the start of the month (`On the 2nd Tuesday`), or the month's last of that
 *  weekday. */
export const MonthlyOn = Schema.Literals(['day', 'nthWeekday', 'lastWeekday'])
export type MonthlyOn = typeof MonthlyOn.Type

export const EndMode = Schema.Literals(['never', 'until', 'count'])
export type EndMode = typeof EndMode.Type

/** Each mode keeps its values while another is chosen, so switching back loses nothing. */
export const RepeatFields = Schema.Struct({
  mode: RepeatMode,
  /** Every N, as typed. */
  interval: Schema.String,
  freq: Freq,
  /** The weekdays of a weekly repeat; `None` is the start's own weekday, which follows the start. */
  maybeWeekdays: Schema.Option(Schema.Array(Weekday)),
  monthlyOn: MonthlyOn,
  /** A cycle from the start date: day k is on when `pattern[k]`. */
  pattern: Schema.Array(Schema.Boolean),
  /** Days after a check-off, as typed. */
  afterDays: Schema.String,
  endMode: EndMode,
  /** The last date, `YYYY-MM-DD`, as typed. */
  until: Schema.String,
  /** How many times, as typed. */
  count: Schema.String,
  /** Opened from a rule with more to it than these fields show (an imported one). It stays as it is
   *  unless the repeat is changed here. */
  hasUnshownParts: Schema.Boolean,
})
export type RepeatFields = typeof RepeatFields.Type

export const isSameRepeatFields = Schema.toEquivalence(RepeatFields)

export const noRepeat: RepeatFields = {
  mode: 'none',
  interval: '1',
  freq: 'day',
  maybeWeekdays: Option.none(),
  monthlyOn: 'day',
  pattern: [true, false],
  afterDays: '1',
  endMode: 'never',
  until: '',
  count: '10',
  hasUnshownParts: false,
}

/** The date a repeat counts from: a saved series' own start, or else the date as typed. */
export const repeatDateOf = (
  fields: Readonly<{ date: string; maybeSeriesStart: Option.Option<string> }>,
): string => Option.getOrElse(fields.maybeSeriesStart, () => fields.date)

/** A count typed into a field; what is not a whole number goes as 0, which Rust refuses. */
export const countOf = (text: string): number => {
  const count = Number.parseInt(text, 10)
  return Number.isNaN(count) || count < 0 ? 0 : count
}

/** The weekday of a date that reads as one. */
const weekdayOf = (date: string): Option.Option<Weekday> =>
  isCivilDate(date)
    ? Option.fromNullishOr(weekdays[weekdayIndex(date)])
    : Option.none()

/** The highest nth weekday offered; a 5th is always the month's last, offered as that. */
const lastNth = 4
const daysPerWeek = 7

/** The monthly choices a start date offers: its day of the month, its weekday counted from the
 *  month's start, and the last of its weekday when it is one. */
type MonthlyChoices = Readonly<{
  day: number
  weekday: Weekday
  maybeNth: Option.Option<number>
  isLast: boolean
}>

export const monthlyChoicesOf = (date: string): Option.Option<MonthlyChoices> =>
  Option.map(weekdayOf(date), weekday => {
    const day = dayOfMonth(date)
    return {
      day,
      weekday,
      maybeNth: Option.liftPredicate(
        Math.ceil(day / daysPerWeek),
        nth => nth <= lastNth,
      ),
      isLast: day + daysPerWeek > daysInMonth(date),
    }
  })

/** The monthly choice in effect: one the start no longer offers falls back to its day. */
export const effectiveMonthlyOn = (
  monthlyOn: MonthlyOn,
  date: string,
): MonthlyOn =>
  Option.match(monthlyChoicesOf(date), {
    onNone: () => 'day',
    onSome: choices =>
      (monthlyOn === 'nthWeekday' && Option.isNone(choices.maybeNth)) ||
      (monthlyOn === 'lastWeekday' && !choices.isLast)
        ? 'day'
        : monthlyOn,
  })

/** The weekdays a weekly repeat shows: the chosen ones, or else the start's. */
export const shownWeekdays = (
  fields: RepeatFields,
  date: string,
): ReadonlyArray<Weekday> =>
  Option.getOrElse(fields.maybeWeekdays, () => Option.toArray(weekdayOf(date)))

/** Turns `weekday` on or off; turning the last one off leaves the start's own weekday. */
export const toggleWeekday = (
  fields: RepeatFields,
  date: string,
  weekday: Weekday,
): Option.Option<ReadonlyArray<Weekday>> => {
  const shown = shownWeekdays(fields, date)
  const next = Array.contains(shown, weekday)
    ? Array.filter(shown, day => day !== weekday)
    : Array.filter(
        weekdays,
        day => day === weekday || Array.contains(shown, day),
      )
  return Option.liftPredicate(next, Array.isReadonlyArrayNonEmpty)
}

/** The repeat the fields make, for a series starting on `date`. */
export const repeatOf = (fields: RepeatFields, date: string): Repeat =>
  Match.value(fields.mode).pipe(
    Match.withReturnType<Repeat>(),
    Match.when('none', () => ({ kind: 'none' })),
    Match.when('pattern', () => ({ kind: 'cycle', pattern: fields.pattern })),
    Match.when('afterCompleted', () => ({
      kind: 'afterCompleted',
      days: countOf(fields.afterDays),
    })),
    Match.when('weekly', () => ruleOf(fields, 'week', 1, date)),
    Match.when('every', () =>
      ruleOf(fields, fields.freq, countOf(fields.interval), date),
    ),
    Match.exhaustive,
  )

/** Weekly is Every 1 week under its own name: both write this rule. */
const ruleOf = (
  fields: RepeatFields,
  freq: Freq,
  interval: number,
  date: string,
): RuleRepeat => ({
  kind: 'rule',
  freq,
  interval,
  byWeekday: byWeekdayOf(fields, freq, date),
  byMonthDay: [],
  byMonth: [],
  bySetPos: [],
  weekStart: 'monday',
})

const byWeekdayOf = (
  fields: RepeatFields,
  freq: Freq,
  date: string,
): RuleRepeat['byWeekday'] => {
  if (freq === 'week') {
    return Option.match(fields.maybeWeekdays, {
      onNone: () => [],
      onSome: Array.map(weekday => ({ ordinal: null, weekday })),
    })
  }
  if (freq !== 'month') {
    return []
  }
  const monthlyOn = effectiveMonthlyOn(fields.monthlyOn, date)
  return Option.match(monthlyChoicesOf(date), {
    onNone: () => [],
    onSome: ({ weekday, maybeNth }) =>
      monthlyOn === 'lastWeekday'
        ? [{ ordinal: -1, weekday }]
        : monthlyOn === 'nthWeekday'
          ? Option.match(maybeNth, {
              onNone: () => [],
              onSome: ordinal => [{ ordinal, weekday }],
            })
          : [],
  })
}

/** The end the fields make: only a rule or a cycle ends. */
export const endOf = (fields: RepeatFields): End =>
  fields.mode === 'none' || fields.mode === 'afterCompleted'
    ? { kind: 'never' }
    : fields.endMode === 'until'
      ? { kind: 'until', date: fields.until }
      : fields.endMode === 'count'
        ? { kind: 'count', count: countOf(fields.count) }
        : { kind: 'never' }

/** How many months on an end date starts when "On date" is first picked. */
const untilMonthsAhead = 3

/** The end date as the end becomes `endMode`: picking "On date" the first time fills in the 1st
 *  three months after the start. */
export const untilFor = (
  until: string,
  date: string,
  endMode: EndMode,
): string =>
  endMode === 'until' && until === '' && isCivilDate(date)
    ? addMonths(date, untilMonthsAhead)
    : until

/** The fields showing a saved series' repeat and end, which starts on `date`. */
export const repeatFieldsOf = (
  repeat: Repeat,
  end: End,
  date: string,
): RepeatFields =>
  Match.value(repeat).pipe(
    Match.withReturnType<RepeatFields>(),
    Match.discriminatorsExhaustive('kind')({
      none: () => noRepeat,
      cycle: ({ pattern }) => ({
        ...noRepeat,
        ...endFieldsOf(end),
        mode: 'pattern',
        pattern,
      }),
      afterCompleted: ({ days }) => ({
        ...noRepeat,
        mode: 'afterCompleted',
        afterDays: String(days),
      }),
      rule: rule => ruleFieldsOf(rule, end, date),
    }),
  )

type RuleRepeat = Extract<Repeat, { kind: 'rule' }>

const ruleFieldsOf = (
  rule: RuleRepeat,
  end: End,
  date: string,
): RepeatFields => {
  const fields: RepeatFields = {
    ...noRepeat,
    ...endFieldsOf(end),
    mode: rule.freq === 'week' && rule.interval === 1 ? 'weekly' : 'every',
    interval: String(rule.interval),
    freq: rule.freq,
    maybeWeekdays:
      rule.freq === 'week' && Array.isReadonlyArrayNonEmpty(rule.byWeekday)
        ? Option.some(
            Array.filter(weekdays, weekday =>
              Array.some(rule.byWeekday, picked => picked.weekday === weekday),
            ),
          )
        : Option.none(),
    monthlyOn: monthlyOnOf(rule),
  }
  return {
    ...fields,
    hasUnshownParts: !Schema.toEquivalence(Repeat)(
      repeatOf(fields, date),
      normalised(rule, date),
    ),
  }
}

/** What a rule says, written the way the fields write it: a monthly rule naming its start's own day
 *  of the month (as Google writes one) says no more than one naming none, and the week start matters
 *  only to a weekly rule repeating every 2 or more weeks. */
const normalised = (rule: RuleRepeat, date: string): RuleRepeat => ({
  ...rule,
  byMonthDay:
    rule.freq === 'month' &&
    isCivilDate(date) &&
    rule.byMonthDay.length === 1 &&
    rule.byMonthDay[0] === dayOfMonth(date)
      ? []
      : rule.byMonthDay,
  weekStart:
    rule.freq === 'week' && rule.interval > 1 ? rule.weekStart : 'monday',
})

const monthlyOnOf = (rule: RuleRepeat): MonthlyOn =>
  Option.match(Array.head(rule.byWeekday), {
    onNone: () => 'day',
    onSome: ({ ordinal }) =>
      ordinal === null ? 'day' : ordinal < 0 ? 'lastWeekday' : 'nthWeekday',
  })

const endFieldsOf = (
  end: End,
): Pick<RepeatFields, 'endMode' | 'until' | 'count'> =>
  Match.value(end).pipe(
    Match.withReturnType<Pick<RepeatFields, 'endMode' | 'until' | 'count'>>(),
    Match.discriminatorsExhaustive('kind')({
      never: () => ({ endMode: 'never', until: '', count: noRepeat.count }),
      until: ({ date }) => ({
        endMode: 'until',
        until: date,
        count: noRepeat.count,
      }),
      count: ({ count }) => ({
        endMode: 'count',
        until: '',
        count: String(count),
      }),
    }),
  )
