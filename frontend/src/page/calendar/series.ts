import { Array, Effect, Option, Schema } from 'effect'
import { defineTaggedUnion } from 'foldkit/schema'

import {
  End,
  type EventPatch,
  type Occurrence,
  type Scope,
  deleteEvent,
  deleteOccurrence,
  restoreEvent,
  restoreOccurrence,
  restoreType,
  updateEvent,
} from '../../backend'

/** How a delete is taken back: the whole event comes back, the one occurrence skipped comes back, a
 *  series ended before an occurrence (`from`, its key) gets its old end again, or a deleted type
 *  comes back with its events. */
export const Undo = defineTaggedUnion({
  RestoreEvent: { eventId: Schema.String },
  RestoreOccurrence: { eventId: Schema.String, key: Schema.String },
  RestoreEnd: { eventId: Schema.String, from: Schema.String, end: End },
  RestoreType: { typeId: Schema.String },
})
export type Undo = typeof Undo.Type

/** A delete that went through: what the toast names, and how to take it back. */
export const Deleted = Schema.Struct({ title: Schema.String, undo: Undo })
export type Deleted = typeof Deleted.Type

/** Whether the delete `undo` takes back took `occurrence` with it. Keys are ISO date-times, so the
 *  ones from `from` on sort after it. */
export const isDeletedBy = (undo: Undo, occurrence: Occurrence): boolean =>
  Undo.match(undo, {
    RestoreEvent: ({ eventId }) => occurrence.eventId === eventId,
    RestoreOccurrence: ({ eventId, key }) =>
      occurrence.eventId === eventId && occurrence.key === key,
    RestoreEnd: ({ eventId, from }) =>
      occurrence.eventId === eventId && occurrence.key >= from,
    RestoreType: ({ typeId }) => occurrence.typeId === typeId,
  })

/** The scopes Rust takes for a change to `occurrence` (`maybePatch`), or for its delete (`None`). A
 *  change to the repeat, its end or checking off is never for one occurrence alone, and a series
 *  repeating after completion has no "this and following": its one pending occurrence is all that
 *  follows. */
export const scopesOf = (
  occurrence: Occurrence,
  maybePatch: Option.Option<EventPatch>,
): ReadonlyArray<Scope> => {
  const isRuleChange = Option.exists(
    maybePatch,
    patch =>
      (patch.repeat ?? null) !== null ||
      (patch.end ?? null) !== null ||
      (patch.completable ?? null) !== null,
  )
  const isAfterCompleted = occurrence.repeat.kind === 'afterCompleted'
  return Array.filter(
    ['this', 'following', 'all'] as const,
    scope =>
      !(scope === 'this' && isRuleChange) &&
      !(scope === 'following' && isAfterCompleted),
  )
}

/** The same occurrence: of a series, the same one by its key; of a one-off, the event, whose key
 *  follows its start as it moves. */
export const isSameOccurrence = (left: Occurrence, right: Occurrence) =>
  left.eventId === right.eventId && (!left.series || left.key === right.key)

/** Names an occurrence in element ids and keys: its event and, for a series, its original start. */
export const occurrenceName = (occurrence: Occurrence): string =>
  occurrence.series
    ? `${occurrence.eventId}-${occurrence.key.replace(/\D/g, '')}`
    : occurrence.eventId

/** Deletes a one-off (`None`), or the occurrences of a series `scope` names. */
export const deleteFor = (
  occurrence: Occurrence,
  maybeScope: Option.Option<Scope>,
): Effect.Effect<Deleted, string> =>
  Option.match(maybeScope, {
    onNone: () => deleteEvent(occurrence.eventId),
    onSome: scope =>
      deleteOccurrence(occurrence.eventId, occurrence.key, scope),
  }).pipe(
    Effect.as({
      title: occurrence.title,
      undo: undoOf(occurrence, maybeScope),
    }),
  )

// NOTE: "this and following" from a series' first occurrence deletes the whole event, so its undo
// also restores the event; restoring one that is not deleted changes nothing.
const undoOf = (
  occurrence: Occurrence,
  maybeScope: Option.Option<Scope>,
): Undo =>
  Option.match(maybeScope, {
    onNone: () => Undo.RestoreEvent({ eventId: occurrence.eventId }),
    onSome: scope =>
      scope === 'this'
        ? Undo.RestoreOccurrence({
            eventId: occurrence.eventId,
            key: occurrence.key,
          })
        : scope === 'following'
          ? Undo.RestoreEnd({
              eventId: occurrence.eventId,
              from: occurrence.key,
              end: occurrence.repeatEnd,
            })
          : Undo.RestoreEvent({ eventId: occurrence.eventId }),
  })

/** Takes a delete back. */
export const undoDelete = (undo: Undo): Effect.Effect<void, string> =>
  Undo.match(undo, {
    RestoreEvent: ({ eventId }) => restoreEvent(eventId),
    RestoreOccurrence: ({ eventId, key }) => restoreOccurrence(eventId, key),
    RestoreEnd: ({ eventId, end }) =>
      restoreEvent(eventId).pipe(
        Effect.andThen(
          updateEvent(eventId, {
            typeId: null,
            title: null,
            when: null,
            end,
            location: null,
            description: null,
          }),
        ),
      ),
    RestoreType: ({ typeId }) => restoreType(typeId),
  }).pipe(Effect.asVoid)
