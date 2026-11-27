import { Array, Option } from 'effect'
import { Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import { type Occurrence, type Scope } from '../../../backend'
import { DeleteOnGrid, FocusGridControl, scopeChoiceId } from '../command'
import { Gesture, type Grabbed, type Model, ScopePrompt } from '../model'
import { scopesOf } from '../series'
import { scopeButtonId } from '../view/scopeChoice'
import { type Cases, type UpdateReturn } from './cases'
import { dropEvent } from './drop'
import { gridElementId } from './grid'
import { showDeleted, showFailure } from './toast'

/** Asks `prompt`'s question, with focus on its first choice. */
const askScope = (
  model: Model,
  prompt: typeof ScopePrompt.Moving.Type | typeof ScopePrompt.Deleting.Type,
): UpdateReturn => ({
  model: modifyFields(model, { scopePrompt: () => prompt }),
  commands: Array.match(prompt.scopes, {
    onEmpty: () => [],
    onNonEmpty: ([first]) => [
      FocusGridControl({ elementId: scopeButtonId(scopeChoiceId, first) }),
    ],
  }),
})

/** A one-off is saved where it was dropped; an occurrence of a series waits there, asking which
 *  occurrences the move is for. */
export const dropOrAsk = (
  model: Model,
  grabbed: Grabbed,
  start: number,
  end: number,
): UpdateReturn =>
  grabbed.occurrence.series
    ? askScope(
        modifyFields(model, { gesture: () => Gesture.Idle() }),
        ScopePrompt.Moving({
          grabbed,
          start,
          end,
          scopes: scopesOf(grabbed.occurrence, Option.none()),
        }),
      )
    : dropEvent(model, grabbed, start, end, Option.none())

/** The "which occurrences?" question is put away unanswered: a move goes back, and focus returns to
 *  the event a delete asked about. */
export const cancelScope = (model: Model): UpdateReturn =>
  ScopePrompt.match(model.scopePrompt, {
    None: () => ({ model }),
    Moving: () => ({
      model: modifyFields(model, { scopePrompt: () => ScopePrompt.None() }),
      commands: [FocusGridControl({ elementId: gridElementId(model) })],
    }),
    Deleting: ({ elementId }) => ({
      model: modifyFields(model, { scopePrompt: () => ScopePrompt.None() }),
      commands: [FocusGridControl({ elementId })],
    }),
  })

const chooseScope = (model: Model, scope: Scope): UpdateReturn => {
  const answered: Model = modifyFields(model, {
    scopePrompt: () => ScopePrompt.None(),
  })
  return ScopePrompt.match(model.scopePrompt, {
    None: () => ({ model }),
    Moving: ({ grabbed, start, end }) =>
      Update.combine(answered, [
        stepModel =>
          dropEvent(stepModel, grabbed, start, end, Option.some(scope)),
        stepModel => ({
          model: stepModel,
          commands: [FocusGridControl({ elementId: gridElementId(stepModel) })],
        }),
      ]),
    Deleting: ({ occurrence }) => ({
      model: answered,
      commands: [DeleteOnGrid({ occurrence, maybeScope: Option.some(scope) })],
    }),
  })
}

/** Backspace or Delete on an event: a one-off goes at once; an occurrence of a series first asks
 *  which occurrences. */
const deleteOnGrid = (
  model: Model,
  occurrence: Occurrence,
  elementId: string,
): UpdateReturn =>
  occurrence.series
    ? askScope(
        model,
        ScopePrompt.Deleting({
          occurrence,
          elementId,
          scopes: scopesOf(occurrence, Option.none()),
        }),
      )
    : {
        model,
        commands: [DeleteOnGrid({ occurrence, maybeScope: Option.none() })],
      }

/** A delete on the grid and the "which occurrences?" question a move or a delete of a series asks. */
export const scopeCases = (model: Model) =>
  ({
    PressedEventDelete: ({ occurrence, elementId }) =>
      deleteOnGrid(model, occurrence, elementId),

    SelectedScope: ({ scope }) => chooseScope(model, scope),

    ClickedCancelScope: () => cancelScope(model),

    PressedScopeEscape: () => cancelScope(model),

    SucceededDeleteOnGrid: ({ deleted }) => showDeleted(deleted)(model),

    FailedDeleteOnGrid: ({ reason }) =>
      Update.combine(model, [
        showFailure(`Couldn't delete the event: ${reason}`),
        stepModel => ({
          model: stepModel,
          commands: [FocusGridControl({ elementId: gridElementId(stepModel) })],
        }),
      ]),
  }) satisfies Partial<Cases>
