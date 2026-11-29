import { Option, Schema } from 'effect'

import {
  End,
  type EventInput,
  type EventPatch,
  LatLon,
  Repeat,
  type WhenInput,
} from '../../../backend'
import { type Fields } from './model'
import { isSameReminder, reminderOf } from './reminder'
import {
  countOf,
  endOf,
  isSameRepeatFields,
  repeatDateOf,
  repeatOf,
} from './repeat'

/** The date and time go as typed: Rust reads them, and refuses what it cannot. */
export const whenOf = (fields: Fields): WhenInput =>
  fields.kind === 'timed'
    ? {
        kind: 'timed',
        date: fields.date,
        time: fields.time,
        zone: fields.zone,
        duration: countOf(fields.duration),
      }
    : { kind: 'allDay', date: fields.date, days: countOf(fields.days) }

const isSameWhen = (left: WhenInput, right: WhenInput): boolean =>
  left.kind === 'timed' && right.kind === 'timed'
    ? left.date === right.date &&
      left.time === right.time &&
      left.zone === right.zone &&
      left.duration === right.duration
    : left.kind === 'allDay' && right.kind === 'allDay'
      ? left.date === right.date && left.days === right.days
      : false

/** The saved repeat stands while the fields are as it opened or make the same rule (Weekly and Every
 *  1 week write one), so a rule with parts the fields cannot show survives a switch between them. */
export const isRepeatKept = (original: Fields, fields: Fields): boolean =>
  isSameRepeatFields(original.repeat, fields.repeat) ||
  isSameRepeat(
    repeatOf(original.repeat, repeatDateOf(original)),
    repeatOf(fields.repeat, repeatDateOf(fields)),
  )

export const isEndKept = (original: Fields, fields: Fields): boolean =>
  isSameEnd(endOf(original.repeat), endOf(fields.repeat))

/** Where the place is, sent only for one picked from the suggestions. */
const latLonOf = (fields: Fields): { locationLatLon?: LatLon } =>
  Option.match(fields.maybeLatLon, {
    onNone: () => ({}),
    onSome: locationLatLon => ({ locationLatLon }),
  })

/** A draft that repeats sends its repeat and end; one that does not leaves them out. */
export const inputOf = (fields: Fields): EventInput => ({
  typeId: Option.getOrNull(fields.maybeTypeId),
  title: fields.title,
  when: whenOf(fields),
  completable: fields.completable,
  location: fields.location,
  ...latLonOf(fields),
  description: fields.description,
  ...(fields.reminder.mode === 'typeDefault'
    ? {}
    : { reminder: reminderOf(fields.reminder) }),
  ...(fields.repeat.mode === 'none'
    ? {}
    : {
        repeat: repeatOf(fields.repeat, repeatDateOf(fields)),
        end: endOf(fields.repeat),
      }),
})

const changedOrNull = <A>(original: A, value: A): A | null =>
  original === value ? null : value

const isSameRepeat = Schema.toEquivalence(Repeat)
const isSameEnd = Schema.toEquivalence(End)
const isSameLatLon = Schema.toEquivalence(Schema.Option(LatLon))

/** The place goes when its text or where it is changed: picking a suggestion named as the place
 *  typed before adds where it is. */
const placePatchOf = (
  original: Fields,
  fields: Fields,
): Pick<EventPatch, 'location' | 'locationLatLon'> =>
  original.location === fields.location &&
  isSameLatLon(original.maybeLatLon, fields.maybeLatLon)
    ? { location: null }
    : { location: fields.location, ...latLonOf(fields) }

/** The repeat and its end go only when they changed, each on its own. Untouched repeat fields keep
 *  the repeat as saved even when the start moved, so moving one occurrence of "the 2nd Tuesday" does
 *  not rewrite its rule. */
export const patchOf = (original: Fields, fields: Fields): EventPatch => {
  const when = whenOf(fields)
  return {
    typeId: Option.isSome(fields.maybeTypeId)
      ? changedOrNull(
          Option.getOrNull(original.maybeTypeId),
          fields.maybeTypeId.value,
        )
      : null,
    title: changedOrNull(original.title, fields.title),
    when: isSameWhen(whenOf(original), when) ? null : when,
    completable: changedOrNull(original.completable, fields.completable),
    ...placePatchOf(original, fields),
    description: changedOrNull(original.description, fields.description),
    ...(isRepeatKept(original, fields)
      ? {}
      : { repeat: repeatOf(fields.repeat, repeatDateOf(fields)) }),
    ...reminderPatchOf(original, fields),
    ...(isEndKept(original, fields) ? {} : { end: endOf(fields.repeat) }),
  }
}

/** The reminder goes only when it changed: it is the whole event's, whichever occurrences a series
 *  edit is for. */
const reminderPatchOf = (
  original: Fields,
  fields: Fields,
): Pick<EventPatch, 'reminder'> => {
  const reminder = reminderOf(fields.reminder)
  return isSameReminder(reminderOf(original.reminder), reminder)
    ? {}
    : { reminder }
}

export const isEmptyPatch = (patch: EventPatch): boolean =>
  patch.typeId === null &&
  patch.title === null &&
  patch.when === null &&
  patch.completable === null &&
  patch.location === null &&
  patch.description === null &&
  patch.repeat === undefined &&
  patch.end === undefined &&
  patch.reminder === undefined
