import { Array, Option } from 'effect'
import { AsyncData } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import {
  CountTypeEvents,
  DeleteType,
  FocusTypeControl,
  cancelDeleteTypeId,
  deleteTypeButtonId,
} from '../command'
import { Drawer, Editing, type Model, TypeDeleting } from '../model'
import { Undo } from '../series'
import { type Cases, type UpdateReturn } from './cases'
import { reloadTypes } from './sidebar'
import { showDeleted } from './toast'

/** A type deleted with its events: the list is read again, the drawer goes so the toast shows, and
 *  the toast offers to undo it. */
// NOTE: threaded by hand: `reloadTypes` has the page's OutMessage-carrying return type, which
// `Update.combine`'s steps refuse, though it never sends one.
const deleted = (model: Model, id: string, name: string): UpdateReturn => {
  const reloaded = reloadTypes(
    modifyFields(model, {
      typeDeleting: () => TypeDeleting.Idle(),
      editing: () => Editing.Nothing(),
      drawer: () => Drawer.Closed(),
    }),
  )
  const shown = showDeleted({
    title: name,
    undo: Undo.RestoreType({ typeId: id }),
  })(reloaded.model)
  return {
    model: shown.model,
    commands: [...(reloaded.commands ?? []), ...(shown.commands ?? [])],
  }
}

/** Deleting a type, asked first: Rust counts its events, the question names them, then the delete
 *  goes out and its toast offers Undo. Only the answer for the type still in question lands. */
export const typeDeleteCases = (model: Model) =>
  ({
    ClickedDeleteType: ({ id }) => ({
      model: modifyFields(model, {
        typeDeleting: () => TypeDeleting.Counting({ id }),
      }),
      commands: [CountTypeEvents({ id })],
    }),

    SucceededCountTypeEvents: ({ id, events }) =>
      TypeDeleting.guards.Counting(model.typeDeleting) &&
      model.typeDeleting.id === id
        ? {
            model: modifyFields(model, {
              typeDeleting: () => TypeDeleting.Asking({ id, events }),
            }),
            commands: [FocusTypeControl({ elementId: cancelDeleteTypeId(id) })],
          }
        : { model },

    FailedCountTypeEvents: ({ id, reason }) =>
      TypeDeleting.guards.Counting(model.typeDeleting) &&
      model.typeDeleting.id === id
        ? {
            model: modifyFields(model, {
              typeDeleting: () => TypeDeleting.Failed({ id, reason }),
            }),
          }
        : { model },

    ClickedCancelDeleteType: () =>
      TypeDeleting.guards.Asking(model.typeDeleting)
        ? {
            model: modifyFields(model, {
              typeDeleting: () => TypeDeleting.Idle(),
            }),
            commands: [
              FocusTypeControl({
                elementId: deleteTypeButtonId(model.typeDeleting.id),
              }),
            ],
          }
        : { model },

    ClickedConfirmDeleteType: () => {
      if (!TypeDeleting.guards.Asking(model.typeDeleting)) {
        return { model }
      }
      const { id } = model.typeDeleting
      return Option.match(
        Array.findFirst(
          AsyncData.getOrElse(model.types, () => []),
          type => type.id === id,
        ),
        {
          onNone: () => ({
            model: modifyFields(model, {
              typeDeleting: () => TypeDeleting.Idle(),
            }),
          }),
          onSome: type => ({
            model: modifyFields(model, {
              typeDeleting: () => TypeDeleting.Deleting({ id }),
            }),
            commands: [DeleteType({ id, name: type.name })],
          }),
        },
      )
    },

    SucceededDeleteType: ({ id, name }) => deleted(model, id, name),

    FailedDeleteType: ({ id, reason }) =>
      TypeDeleting.guards.Deleting(model.typeDeleting) &&
      model.typeDeleting.id === id
        ? {
            model: modifyFields(model, {
              typeDeleting: () => TypeDeleting.Failed({ id, reason }),
            }),
          }
        : { model },
  }) satisfies Partial<Cases>
