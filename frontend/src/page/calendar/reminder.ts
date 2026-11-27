import { Array, Option, Order } from 'effect'

import { type LeadUnit, type Type } from '../../backend'

// REMINDER

const unitMinutes: Readonly<Record<LeadUnit, number>> = {
  minutes: 1,
  hours: 60,
  days: 24 * 60,
}

/** A lead in minutes in the largest unit it fills whole: 120 is 2 hours, 90 stays 90 minutes. */
export const splitLead = (
  minutesBefore: number,
): Readonly<{ amount: number; unit: LeadUnit }> =>
  minutesBefore > 0 && minutesBefore % unitMinutes.days === 0
    ? { amount: minutesBefore / unitMinutes.days, unit: 'days' }
    : minutesBefore > 0 && minutesBefore % unitMinutes.hours === 0
      ? { amount: minutesBefore / unitMinutes.hours, unit: 'hours' }
      : { amount: minutesBefore, unit: 'minutes' }

const unitWords: Readonly<Record<LeadUnit, readonly [string, string]>> = {
  minutes: ['min', 'min'],
  hours: ['hour', 'hours'],
  days: ['day', 'days'],
}

/** A reminder's lead in words: "At the start", "10 min before", "1 hour before", "2 days before". */
export const describeLead = (minutesBefore: number): string => {
  if (minutesBefore === 0) {
    return 'At the start'
  }
  const { amount, unit } = splitLead(minutesBefore)
  const [one, many] = unitWords[unit]
  return `${amount} ${amount === 1 ? one : many} before`
}

/** A type's default reminder, in minutes before the start, as Rust last listed it. */
export const defaultLeadOf = (type: Type): Option.Option<number> =>
  Option.fromNullishOr(type.defaultReminder?.minutesBefore)

/** A type's default as the panel and the type editor say it. */
export const describeDefault = (
  maybeMinutesBefore: Option.Option<number>,
): string =>
  Option.match(maybeMinutesBefore, {
    onNone: () => 'No reminder',
    onSome: describeLead,
  })

const presetLeads: ReadonlyArray<number> = [0, 5, 10, 15, 30, 60, 120, 1440]

/** The leads the type editor offers, in order, with the type's own among them when it is another one
 *  (set on another device, or imported). */
export const typeLeadChoices = (
  maybeCurrent: Option.Option<number>,
): ReadonlyArray<number> =>
  Option.match(maybeCurrent, {
    onNone: () => presetLeads,
    onSome: current =>
      Array.contains(presetLeads, current)
        ? presetLeads
        : Array.sort(Array.append(presetLeads, current), Order.Number),
  })
