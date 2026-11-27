import { Array, Option, Result } from 'effect'
import { AsyncData, Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import { type Occurrence, type TimeGrid } from '../../../backend'
import { FindOccurrence } from '../command'
import * as Editor from '../editor'
import { Message } from '../message'
import { type Model, type Place } from '../model'
import { isSameOccurrence } from '../series'
import { type Cases, type UpdateReturn } from './cases'
import { isSamePlace, refetch } from './grid'
import { reloadTypes } from './sidebar'

const occurrencesOn = (grid: TimeGrid): ReadonlyArray<Occurrence> => [
  ...Array.map(grid.timed, block => block.occurrence),
  ...Array.map(grid.allDay, bar => bar.occurrence),
]

/** The saved occurrence open in the panel. */
const panelOccurrence = (model: Model): Option.Option<Occurrence> => {
  const { panel } = model.editor
  return Editor.Panel.guards.Open(panel) &&
    Editor.Target.guards.Existing(panel.target)
    ? Option.some(panel.target.occurrence)
    : Option.none()
}

/** Whether the panel still shows `occurrence`. */
const isShownInPanel = (model: Model, occurrence: Occurrence): boolean =>
  Option.exists(panelOccurrence(model), open =>
    isSameOccurrence(open, occurrence),
  )

/** The panel follows `occurrence` as another device left it. */
const follow = (
  model: Model,
  occurrence: Occurrence,
): Update.Return<Model, Message> =>
  Option.match(AsyncData.getData(model.clock), {
    onNone: () => ({ model }),
    onSome: clock =>
      Update.foldChildInit(
        Editor.followElsewhere(model.editor, occurrence, clock.zone),
        {
          toParentModel: editor =>
            modifyFields(model, { editor: () => editor }),
          toParentMessage: message => Message.GotEditorMessage({ message }),
        },
      ),
  })

/** A grid read for `place`. When it is the one a change from another device waits for and the panel
 *  still shows that event, the panel learns what became of it: changed there (it follows), or gone
 *  from those days, when Rust is asked where it went. */
export const settleElsewhere =
  (place: Place, grid: TimeGrid): Update.Step<Model, Message> =>
  model =>
    Option.match(
      Option.filter(model.maybeElsewhereCheck, check =>
        isSamePlace(check.place, place),
      ),
      {
        onNone: () => ({ model }),
        onSome: ({ occurrence }) => {
          const checked = modifyFields(model, {
            maybeElsewhereCheck: () => Option.none(),
          })
          if (!isShownInPanel(checked, occurrence)) {
            return { model: checked }
          }
          return Option.match(
            Array.findFirst(occurrencesOn(grid), shown =>
              isSameOccurrence(shown, occurrence),
            ),
            {
              onNone: () => ({
                model: checked,
                commands: [FindOccurrence({ occurrence })],
              }),
              onSome: shown => follow(checked, shown),
            },
          )
        },
      },
    )

/** A grid that did not load for `place`: a check waiting for it waits no more. */
export const dropElsewhereCheck = (model: Model, place: Place): Model =>
  Option.exists(model.maybeElsewhereCheck, check =>
    isSamePlace(check.place, place),
  )
    ? modifyFields(model, { maybeElsewhereCheck: () => Option.none() })
    : model

/** Another device changed the calendar: the types and the days around the place on screen are asked
 *  for again, keeping an open panel, a draft and the Undo toast. A saved event open in the panel is
 *  looked for in that place's fresh grid, and asked for by itself when it is not there. */
// NOTE: threaded by hand: `reloadTypes` has the page's OutMessage-carrying return type, which
// `Update.combine`'s steps refuse, though it never sends one.
export const elsewhereCases = (model: Model) =>
  ({
    ChangedCalendarElsewhere: (): UpdateReturn => {
      const maybeCheck = Option.flatMap(model.maybePlace, place =>
        Option.map(panelOccurrence(model), occurrence => ({
          place,
          occurrence,
        })),
      )
      const typesReloaded = reloadTypes(model)
      const refetched = refetch(
        modifyFields(typesReloaded.model, {
          maybeElsewhereCheck: pending =>
            Option.orElse(maybeCheck, () => pending),
        }),
      )
      return {
        model: refetched.model,
        commands: [
          ...(typesReloaded.commands ?? []),
          ...(refetched.commands ?? []),
        ],
      }
    },

    // NOTE: a failure to ask leaves the panel as it is: Save then still sends only the edits.
    SettledFindOccurrence: ({ occurrence, result }) =>
      Result.isSuccess(result) && isShownInPanel(model, occurrence)
        ? result.success.kind === 'shown'
          ? follow(model, result.success.occurrence)
          : {
              model: modifyFields(model, {
                editor: Editor.deletedElsewhere,
              }),
            }
        : { model },
  }) satisfies Partial<Cases>
