import { Array, Option } from 'effect'
import { Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import { type Occurrence } from '../../../backend'
import * as LatestRequest from '../../../domain/latestRequest'
import { SaveCheckOff } from '../command'
import { type Message } from '../message'
import {
  CheckOff,
  type Model,
  type Place,
  isCheckOffOf,
  isShownCompleted,
} from '../model'
import { type Cases, type UpdateReturn } from './cases'
import { isSamePlace, refetch } from './grid'
import { showFailure } from './toast'

/** Checks the occurrence off, or unchecks it, drawn so at once. */
const toggleCheckOff = (model: Model, occurrence: Occurrence): UpdateReturn => {
  const request = LatestRequest.next(model.lastCheckOffRequest)
  const completed = !isShownCompleted(model.checkOffs, occurrence)
  return {
    model: modifyFields(model, {
      lastCheckOffRequest: () => request,
      checkOffs: checkOffs => [
        ...Array.filter(
          checkOffs,
          checkOff => !isCheckOffOf(occurrence)(checkOff),
        ),
        CheckOff.Saving({ request, occurrence, completed }),
      ],
    }),
    commands: [
      SaveCheckOff({
        id: occurrence.eventId,
        key: occurrence.key,
        completed,
        request,
      }),
    ],
  }
}

const isCheckOffSaving =
  (request: number) =>
  (checkOff: CheckOff): checkOff is typeof CheckOff.Saving.Type =>
    CheckOff.guards.Saving(checkOff) && checkOff.request === request

/** Check-offs saved are drawn from the grid again once a grid read after their save is on screen. */
export const settleCheckOffs =
  (place: Place, generation: number): Update.Step<Model, Message> =>
  model =>
    Option.exists(model.maybePlace, current => isSamePlace(current, place))
      ? {
          model: modifyFields(model, {
            checkOffs: Array.filter(
              checkOff =>
                !(
                  CheckOff.guards.Saved(checkOff) &&
                  checkOff.generation <= generation
                ),
            ),
          }),
        }
      : { model }

/** An occurrence's checkbox and the answers to its save. */
export const checkOffCases = (model: Model) =>
  ({
    ToggledCheckOff: ({ occurrence }) => toggleCheckOff(model, occurrence),

    // NOTE: the check-off stays drawn until a grid read after the save shows it.
    SucceededSaveCheckOff: ({ request }) =>
      Update.combine(model, [
        refetch,
        stepModel => ({
          model: modifyFields(stepModel, {
            checkOffs: Array.map(checkOff =>
              isCheckOffSaving(request)(checkOff)
                ? CheckOff.Saved({
                    generation: stepModel.generation,
                    occurrence: checkOff.occurrence,
                    completed: checkOff.completed,
                  })
                : checkOff,
            ),
          }),
        }),
      ]),

    FailedSaveCheckOff: ({ request, reason }) =>
      showFailure(
        Option.match(
          Array.findFirst(model.checkOffs, isCheckOffSaving(request)),
          {
            onNone: () => `Couldn't check it off: ${reason}`,
            onSome: ({ occurrence, completed }) =>
              `Couldn't ${completed ? 'check off' : 'uncheck'} ${occurrence.title}: ${reason}`,
          },
        ),
      )(
        modifyFields(model, {
          checkOffs: Array.filter(
            checkOff => !isCheckOffSaving(request)(checkOff),
          ),
        }),
      ),
  }) satisfies Partial<Cases>
