import { type Clock } from '../../backend'

/** Civil dates and times arrive from Rust as ISO strings (`2026-11-26T09:05:00`); the page reads their
 *  parts and formats them. The only arithmetic here is stepping a date by whole days. */

export const minutesPerDay = 24 * 60

/** `YYYY-MM-DD` of a civil date-time. */
export const dateOf = (dateTime: string): string => dateTime.slice(0, 10)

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
const rangeFormat = new Intl.DateTimeFormat('en-GB', {
  day: 'numeric',
  month: 'short',
  year: 'numeric',
  timeZone: 'UTC',
})

export const weekdayName = (date: string): string =>
  weekdayFormat.format(asUtcNoon(date))

export const dayOfMonth = (date: string): number => Number(date.slice(8, 10))

/** The days shown as a title: `Thursday 26 November 2026`, or `23–29 Nov 2026`. */
export const rangeTitle = (days: ReadonlyArray<string>): string => {
  const [first] = days
  const last = days.at(-1)
  if (first === undefined || last === undefined) {
    return ''
  }
  return first === last
    ? longDayFormat.format(asUtcNoon(first))
    : rangeFormat.formatRange(asUtcNoon(first), asUtcNoon(last))
}
