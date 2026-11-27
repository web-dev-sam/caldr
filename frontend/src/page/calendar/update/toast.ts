import { Option } from 'effect'
import { Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import * as LatestRequest from '../../../domain/latestRequest'
import {
  FocusGridControl,
  FocusGridFromUndo,
  UndoDelete,
  WaitForToastTimeout,
} from '../command'
import * as Editor from '../editor'
import { type Message } from '../message'
import { type Model, Toast } from '../model'
import { type Deleted, Undo } from '../series'
import { type Cases, type UpdateReturn } from './cases'
import { gridElementId, refetch } from './grid'
import { reloadTypes } from './sidebar'

/** A delete went through, from the grid or the panel: the grids are read again, focus goes to the
 *  grid, and a toast offers to undo it for a while. */
export const showDeleted =
  (deleted: Deleted): Update.Step<Model, Message> =>
  model => {
    const toast = LatestRequest.next(model.lastToastRequest)
    return Update.combine(
      modifyFields(model, {
        lastToastRequest: () => toast,
        toast: () => Toast.Deleted({ id: toast, deleted }),
        maybeFailure: () => Option.none(),
        editor: editor => Editor.closeDeleted(editor, deleted.undo),
      }),
      [
        refetch,
        stepModel => ({
          model: stepModel,
          commands: [
            WaitForToastTimeout({ toast }),
            FocusGridControl({ elementId: gridElementId(stepModel) }),
          ],
        }),
      ],
    )
  }

/** Says why something failed, until the next press; a delete's Undo beside it stays its time. */
export const showFailure =
  (text: string): Update.Step<Model, Message> =>
  model => ({
    model: modifyFields(model, { maybeFailure: () => Option.some(text) }),
  })

/** Takes back the delete the toast offers to undo; `focus` moves focus off the Undo going away. */
const undo = (
  model: Model,
  focus: NonNullable<UpdateReturn['commands']>[number],
): UpdateReturn =>
  Toast.guards.Deleted(model.toast)
    ? {
        model: modifyFields(model, {
          toast: () => Toast.None(),
          maybeFailure: () => Option.none(),
        }),
        commands: [UndoDelete({ undo: model.toast.deleted.undo }), focus],
      }
    : { model }

/** The Undo toast: its timer, Undo, and Undo's answer. */
export const toastCases = (model: Model) =>
  ({
    CompletedWaitForToastTimeout: ({ toast }) =>
      Toast.guards.Deleted(model.toast) && model.toast.id === toast
        ? {
            model: modifyFields(model, { toast: () => Toast.None() }),
            commands: [FocusGridFromUndo({ elementId: gridElementId(model) })],
          }
        : { model },

    ClickedUndo: () =>
      undo(model, FocusGridControl({ elementId: gridElementId(model) })),

    PressedUndoShortcut: () =>
      undo(model, FocusGridFromUndo({ elementId: gridElementId(model) })),

    SucceededUndoDelete: ({ undo: undone }) => {
      const refetched = refetch(model)
      if (!Undo.guards.RestoreType(undone)) {
        return refetched
      }
      const reloaded = reloadTypes(refetched.model)
      return {
        model: reloaded.model,
        commands: [...(refetched.commands ?? []), ...(reloaded.commands ?? [])],
      }
    },

    FailedUndoDelete: ({ reason }) =>
      showFailure(`Couldn't undo: ${reason}`)(model),

    CompletedFocusGridControl: () => ({ model }),
  }) satisfies Partial<Cases>
