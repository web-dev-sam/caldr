import { Array, Option, Result } from 'effect'
import { Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import * as LatestRequest from '../../../domain/latestRequest'
import { SetTypeHidden } from '../command'
import * as Editor from '../editor'
import { type Message } from '../message'
import { type Model, isTypeHidden } from '../model'
import { type Cases } from './cases'
import { closeUnchangedEditor } from './editor'
import { refetch } from './grid'
import { reloadHiddenTypes } from './hiddenTypes'

/** Whether the panel shows a saved event of type `id`. */
const isPanelOnType = (model: Model, id: string): boolean => {
  const { panel } = model.editor
  return (
    Editor.Panel.guards.Open(panel) &&
    Editor.Target.guards.Existing(panel.target) &&
    panel.target.occurrence.typeId === id
  )
}

/** Hiding a type from this device's views, and showing it again: the eye beside each type. */
export const visibilityCases = (model: Model) =>
  ({
    // NOTE: the eye and the dimmed row change at once; the grids follow once Rust has kept it. A
    // panel on a saved event of the type hidden goes with the event, unless it holds changes.
    ClickedTypeVisibility: ({ id }) => {
      const isHiding = !isTypeHidden(model, id)
      const request = LatestRequest.next(model.hiddenRequest)
      return Update.combine<Model, Message>(
        modifyFields(model, {
          hiddenTypes: isHiding
            ? Array.append(id)
            : Array.filter(hiddenId => hiddenId !== id),
          hiddenRequest: () => request,
          maybeHideRefusal: () => Option.none(),
        }),
        [
          toggled => ({
            model: toggled,
            commands: [SetTypeHidden({ id, isHidden: isHiding, request })],
          }),
          ...(isHiding && isPanelOnType(model, id)
            ? [closeUnchangedEditor]
            : []),
        ],
      )
    },

    // NOTE: every change Rust kept changes the grids, so each asks for them again; only the latest
    // answer says which types are hidden.
    SucceededSetTypeHidden: ({ request, hidden }) =>
      refetch(
        LatestRequest.isLatest(model.hiddenRequest, request)
          ? modifyFields(model, { hiddenTypes: () => hidden })
          : model,
      ),

    // NOTE: nothing changed in Rust, so the grids stay; the list is read again so the eyes show
    // what Rust keeps.
    FailedSetTypeHidden: ({ id, request, reason }) =>
      LatestRequest.isLatest(model.hiddenRequest, request)
        ? reloadHiddenTypes(
            modifyFields(model, {
              maybeHideRefusal: () => Option.some({ id, reason }),
            }),
          )
        : { model },

    // NOTE: a read that fails leaves the eyes as they are: the grids are Rust's either way.
    SettledLoadHiddenTypes: ({ request, result }) =>
      LatestRequest.isLatest(model.hiddenRequest, request)
        ? Result.match(result, {
            onFailure: () => ({ model }),
            onSuccess: hidden => ({
              model: modifyFields(model, { hiddenTypes: () => hidden }),
            }),
          })
        : { model },
  }) satisfies Partial<Cases>
