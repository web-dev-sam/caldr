import { Array, Option } from 'effect'
import { Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import { type Occurrence, type Scope, type WhenInput } from '../../../backend'
import { clockTime } from '../../../domain/clockTime'
import * as LatestRequest from '../../../domain/latestRequest'
import { SaveDrop } from '../command'
import * as Editor from '../editor'
import { type Message } from '../message'
import {
  DropNote,
  Dropped,
  Gesture,
  type Grabbed,
  type Model,
  type Place,
} from '../model'
import { isSameOccurrence } from '../series'
import { addMinutes, dateOf, dateTimeAt, minuteOf } from '../time'
import { type Cases } from './cases'
import { isSamePlace, refetch, shownFirstDay } from './grid'

/** A drop's refusal, or the new time of one that landed, goes as the next thing is tried. */
export const dismissDropNote = (): DropNote => DropNote.None()

// NOTE: the grid is on the home clock and the event on its own zone's: the event moves by as many
// minutes as its block did, from where it was set, and a resize changes its length by as many minutes
// as the block's, so a length that a DST change in either zone makes look longer or shorter stays.
/** Where a timed event dragged to `start`–`end` (minutes from the first shown day's midnight) goes. */
const movedWhen = (
  grabbed: Grabbed,
  when: Extract<Occurrence['when'], { kind: 'timed' }>,
  start: number,
  end: number,
): WhenInput => {
  const movedStart = addMinutes(when.start, start - grabbed.start)
  return {
    kind: 'timed',
    date: dateOf(movedStart),
    time: clockTime(minuteOf(movedStart)),
    zone: when.zone,
    duration: when.duration + (end - start) - (grabbed.end - grabbed.start),
  }
}

/** A timed occurrence dropped on the grid, where it lands: its new start and end on the grid's clock,
 *  its new time in its own zone, and the occurrences of a series it is for. */
type Landing = Omit<typeof Dropped.Saving.Type, '_tag' | 'request'>

/** Saves an occurrence dragged to `start`–`end` (minutes from the first shown day's midnight), for
 *  the occurrences `maybeScope` names of a series, and draws it there meanwhile, in place of an
 *  earlier drop of the same occurrence. */
export const dropEvent = (
  model: Model,
  grabbed: Grabbed,
  start: number,
  end: number,
  maybeScope: Option.Option<Scope>,
): Update.Return<Model, Message> => {
  const { occurrence } = grabbed
  const { when } = occurrence
  if (when.kind !== 'timed') {
    return { model }
  }
  return Option.match(shownFirstDay(model), {
    onNone: () => ({ model }),
    onSome: firstDay =>
      saveDrop(model, {
        occurrence,
        start: dateTimeAt(firstDay, start),
        end: dateTimeAt(firstDay, end),
        when: movedWhen(grabbed, when, start, end),
        maybeScope,
      }),
  })
}

/** Draws `landing` where it was dropped, in place of an earlier drop of the same occurrence, and asks
 *  Rust to save its new time. */
const saveDrop = (
  model: Model,
  landing: Landing,
): Update.Return<Model, Message> => {
  const request = LatestRequest.next(model.lastDropRequest)
  return {
    model: modifyFields(model, {
      lastDropRequest: () => request,
      drops: drops => [
        ...Array.filter(
          drops,
          dropped => !isSameOccurrence(dropped.occurrence, landing.occurrence),
        ),
        Dropped.Saving({ request, ...landing }),
      ],
    }),
    commands: [
      SaveDrop({
        id: landing.occurrence.eventId,
        key: landing.occurrence.key,
        maybeScope: landing.maybeScope,
        patch: {
          typeId: null,
          title: null,
          when: landing.when,
          location: null,
          description: null,
        },
        request,
      }),
    ],
  }
}

/** The drop whose save is numbered `request`, while it is on its way. */
const savingOf = (
  drops: ReadonlyArray<Dropped>,
  request: number,
): Option.Option<typeof Dropped.Saving.Type> =>
  Array.findFirst(
    drops,
    (dropped): dropped is typeof Dropped.Saving.Type =>
      Dropped.guards.Saving(dropped) && dropped.request === request,
  )

// NOTE: any grid read after the save will do: a later save (another drop, the panel) moves the count on
// before this one's grid arrives.
/** Saved drops are drawn from the grid again once a grid read after their save shows their place; the
 *  last one to land has its new time said. */
export const settleDrop =
  (place: Place, generation: number): Update.Step<Model, Message> =>
  model => {
    if (
      !Option.exists(model.maybePlace, current => isSamePlace(current, place))
    ) {
      return { model }
    }
    const isLanded = (dropped: Dropped): dropped is typeof Dropped.Saved.Type =>
      Dropped.guards.Saved(dropped) && dropped.generation <= generation
    return Option.match(Array.findLast(model.drops, isLanded), {
      onNone: () => ({ model }),
      onSome: landed => ({
        model: modifyFields(model, {
          drops: Array.filter(dropped => !isLanded(dropped)),
          dropNote: () =>
            DropNote.Landed({
              occurrence: landed.occurrence,
              start: landed.start,
              end: landed.end,
            }),
        }),
      }),
    })
  }

// NOTE: the dropped event stays drawn where it was dropped until a grid read after the save shows it;
// the panel, if it shows that event, takes the new time as saved.
/** The save numbered `request` went through: the grids are read again, and the drop waits for them. */
const holdSavedDrop = (
  model: Model,
  request: number,
): Update.Return<Model, Message> => {
  const maybeSaving = savingOf(model.drops, request)
  return Update.combine(model, [
    refetch,
    stepModel => ({
      model: modifyFields(stepModel, {
        drops: Array.map(dropped =>
          Dropped.guards.Saving(dropped) && dropped.request === request
            ? Dropped.Saved({
                generation: stepModel.generation,
                occurrence: dropped.occurrence,
                start: dropped.start,
                end: dropped.end,
              })
            : dropped,
        ),
        editor: editor =>
          Option.match(Option.filter(maybeSaving, isForThisOccurrence), {
            onNone: () => editor,
            onSome: saving =>
              Editor.followDrop(editor, saving.occurrence, saving.when),
          }),
      }),
    }),
  ])
}

/** A drop saved for its own occurrence only: an event, or one occurrence of a series. */
const isForThisOccurrence = (saving: typeof Dropped.Saving.Type): boolean =>
  Option.match(saving.maybeScope, {
    onNone: () => true,
    onSome: scope => scope === 'this',
  })

/** The answers to a dropped event's save. */
export const dropCases = (model: Model) =>
  ({
    SucceededSaveDrop: ({ request }) => holdSavedDrop(model, request),

    // NOTE: the event goes back where it was, and is put down if it rests lifted. A refusal shows even
    // when a later drop of the same event has replaced this one.
    FailedSaveDrop: ({ request, reason }) => {
      const maybeSaving = savingOf(model.drops, request)
      return {
        model: modifyFields(model, {
          drops: Array.filter(
            dropped =>
              !(Dropped.guards.Saving(dropped) && dropped.request === request),
          ),
          dropNote: () => DropNote.Refused({ reason }),
          gesture: gesture =>
            Gesture.guards.Lifted(gesture) &&
            Option.exists(maybeSaving, saving =>
              isSameOccurrence(saving.occurrence, gesture.grabbed.occurrence),
            )
              ? Gesture.Idle()
              : gesture,
        }),
      }
    },
  }) satisfies Partial<Cases>
