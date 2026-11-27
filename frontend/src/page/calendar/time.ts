import { type Clock, type GridView, type TimeGrid } from '../../backend'

/** Civil dates and times arrive from Rust as ISO strings (`2026-11-26T09:05:00`); the page reads their
 *  parts and formats them. Its arithmetic is civil too: stepping a date by whole days or months, and a
 *  date-time by minutes as a clock face shows them, for a drag on the grid. */

export const minutesPerDay = 24 * 60

/** Time-grid blocks are drawn at least this tall, the length Rust's overlap rule gives a shorter
 *  event. */
export const shortestBlockMinutes = 20

/** `YYYY-MM-DD` of a civil date-time. */
export const dateOf = (dateTime: string): string => dateTime.slice(0, 10)

/** `HH:MM` of a civil date-time. */
export const timeOf = (dateTime: string): string => dateTime.slice(11, 16)

/** The seconds of a civil date-time. */
export const secondOf = (dateTime: string): number =>
  Number(dateTime.slice(17, 19))

/** The time a new event starts at when none was picked: a draft on a day, or an all-day event made
 *  timed. */
export const defaultStartTime = '09:00'

/** Minutes since midnight of a civil date-time. */
export const minuteOf = (dateTime: string): number =>
  Number(dateTime.slice(11, 13)) * 60 + Number(dateTime.slice(14, 16))

/** `HH:MM`, 24-hour. */
export const clockTime = (minute: number): string =>
  `${String(Math.floor(minute / 60)).padStart(2, '0')}:${String(minute % 60).padStart(2, '0')}`

export const today = (clock: Clock): string => dateOf(clock.now)

/** A civil date at noon UTC, for `Intl` to name its weekday and month without a zone shifting it. */
const asUtcNoon = (date: string): Date => new Date(`${date}T12:00:00Z`)

/** The `YYYY-MM-DD` date `days` days after (or before, when negative) `date`. */
export const addDays = (date: string, days: number): string => {
  const noon = asUtcNoon(date)
  noon.setUTCDate(noon.getUTCDate() + days)
  return noon.toISOString().slice(0, 10)
}

/** `YYYY-MM` of a date. */
export const monthOf = (date: string): string => date.slice(0, 7)

/** The first day of the month `months` months after (or before, when negative) `date`'s. */
export const addMonths = (date: string, months: number): string => {
  const noon = asUtcNoon(`${monthOf(date)}-01`)
  noon.setUTCMonth(noon.getUTCMonth() + months)
  return noon.toISOString().slice(0, 10)
}

const millisPerMinute = 60_000

/** A civil date-time's minutes on a clock running without zone changes, for civil arithmetic. */
const civilMinutes = (dateTime: string): number =>
  Date.parse(`${dateTime.slice(0, 16)}:00Z`) / millisPerMinute

/** The civil date-time `minutes` minutes after (or before, when negative) `dateTime`. */
export const addMinutes = (dateTime: string, minutes: number): string =>
  new Date((civilMinutes(dateTime) + minutes) * millisPerMinute)
    .toISOString()
    .slice(0, 19)

/** Minutes from midnight at the start of `firstDay` to the civil date-time `dateTime`. */
export const minutesFrom = (firstDay: string, dateTime: string): number =>
  civilMinutes(dateTime) - civilMinutes(`${firstDay}T00:00`)

/** The civil date-time `minutes` minutes after midnight at the start of `firstDay`. */
export const dateTimeAt = (firstDay: string, minutes: number): string =>
  addMinutes(`${firstDay}T00:00`, minutes)

/** The month a month grid shows. Rust lays it out from the week holding the 1st, at most six days
 *  before it, over at least four weeks, so its sixteenth day always falls in the month. */
export const shownMonth = (grid: TimeGrid): string =>
  monthOf(grid.days[15] ?? grid.days[0] ?? '')

const weekdayFormat = new Intl.DateTimeFormat('en-GB', {
  weekday: 'short',
  timeZone: 'UTC',
})
const longDayFormat = new Intl.DateTimeFormat('en-GB', {
  weekday: 'long',
  day: 'numeric',
  month: 'long',
  year: 'numeric',
  timeZone: 'UTC',
})
const shortDayFormat = new Intl.DateTimeFormat('en-GB', {
  weekday: 'short',
  day: 'numeric',
  month: 'short',
  timeZone: 'UTC',
})
const rangeFormat = new Intl.DateTimeFormat('en-GB', {
  day: 'numeric',
  month: 'short',
  year: 'numeric',
  timeZone: 'UTC',
})
const shortRangeFormat = new Intl.DateTimeFormat('en-GB', {
  day: 'numeric',
  month: 'short',
  timeZone: 'UTC',
})
const longMonthFormat = new Intl.DateTimeFormat('en-GB', {
  month: 'long',
  year: 'numeric',
  timeZone: 'UTC',
})
const shortMonthFormat = new Intl.DateTimeFormat('en-GB', {
  month: 'short',
  year: 'numeric',
  timeZone: 'UTC',
})

export const weekdayName = (date: string): string =>
  weekdayFormat.format(asUtcNoon(date))

export const dayOfMonth = (date: string): number => Number(date.slice(8, 10))

/** The weekday of a date, counted from Monday (0) to Sunday (6). */
export const weekdayIndex = (date: string): number =>
  (asUtcNoon(date).getUTCDay() + 6) % 7

/** How many days the month of `date` has. */
export const daysInMonth = (date: string): number =>
  dayOfMonth(addDays(addMonths(date, 1), -1))

/** `Thu 26`: a day of the shown days, as an event list, a check-off and a landed drop name it. */
export const weekdayAndDay = (date: string): string =>
  `${weekdayName(date)} ${dayOfMonth(date)}`

/** `Thu 26 Nov`. */
export const shortDate = (date: string): string =>
  shortDayFormat.format(asUtcNoon(date))

/** `Thursday 26 November 2026`. */
export const longDate = (date: string): string =>
  longDayFormat.format(asUtcNoon(date))

/** What a grid shows, as a title: in full, and compact for a narrow window. */
export type Title = Readonly<{ full: string; compact: string }>

/** `Thursday 26 November 2026` (`Thu 26 Nov`), `23–29 Nov 2026` (`23–29 Nov`), or `November 2026`
 *  (`Nov 2026`). */
export const gridTitle = (grid: TimeGrid): Title => {
  const [first] = grid.days
  const last = grid.days.at(-1)
  if (first === undefined || last === undefined) {
    return { full: '', compact: '' }
  }
  const titles: Record<GridView, () => Title> = {
    day: () => ({
      full: longDate(first),
      compact: shortDate(first),
    }),
    week: () => ({
      full: rangeFormat.formatRange(asUtcNoon(first), asUtcNoon(last)),
      compact: shortRangeFormat.formatRange(asUtcNoon(first), asUtcNoon(last)),
    }),
    month: () => {
      const month = asUtcNoon(`${shownMonth(grid)}-01`)
      return {
        full: longMonthFormat.format(month),
        compact: shortMonthFormat.format(month),
      }
    },
  }
  return titles[grid.view]()
}
