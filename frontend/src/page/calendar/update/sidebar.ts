import { Array, Option, Record, Result } from 'effect'
import { AsyncData, type Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import * as LatestRequest from '../../../domain/latestRequest'
import {
  AddType,
  CheckWindowFocus,
  FocusDrawerControl,
  FocusRenameInput,
  FocusTypeControl,
  ListTypes,
  MoveType,
  RecolorType,
  RenameType,
  SetTypeReminder,
  colorButtonId,
  drawerButtonId,
  drawerCloseId,
  moveTypeButtonId,
  nameButtonId,
} from '../command'
import { Message } from '../message'
import {
  Adding,
  Drawer,
  Editing,
  type Model,
  Recoloring,
  Reminding,
  RenameTrigger,
  Renaming,
  TypeDeleting,
  TypeMoving,
} from '../model'
import { type Cases, type UpdateReturn } from './cases'

const clearRenameRefusal = (
  renaming: typeof Renaming.Type,
): typeof Renaming.Type =>
  Renaming.guards.Failed(renaming) ? Renaming.Idle() : renaming

const clearReminderRefusal = (
  reminding: typeof Reminding.Type,
): typeof Reminding.Type =>
  Reminding.guards.Failed(reminding) ? Reminding.Idle() : reminding

/** The number of the latest default reminder sent for type `id`. */
const latestReminderRequest = (model: Model, id: string): number =>
  Option.getOrElse(
    Record.get(model.reminderRequests, id),
    () => LatestRequest.none,
  )

/** Puts the field away unsaved (Escape or the Cancel button) and gives focus back to the type's name. */
const cancelRename = (model: Model): UpdateReturn =>
  Editing.guards.Name(model.editing)
    ? {
        model: modifyFields(model, {
          editing: () => Editing.Nothing(),
          renaming: clearRenameRefusal,
        }),
        commands: [
          FocusTypeControl({ elementId: nameButtonId(model.editing.id) }),
        ],
      }
    : { model }

/** Closes the field and sends the typed name to Rust. An untouched name, or one Rust has just refused
 *  and that was not changed since, is not sent. Enter gives focus back to the type's name. */
const commitRename = (
  model: Model,
  trigger: typeof RenameTrigger.Type,
): UpdateReturn => {
  const { editing, renaming } = model
  if (!Editing.guards.Name(editing)) {
    return { model }
  }
  const isSubmitted = RenameTrigger.guards.Submitted(trigger)
  const isRefusedUnchanged =
    Renaming.guards.Failed(renaming) && renaming.id === editing.id
  if (isRefusedUnchanged && isSubmitted) {
    return { model }
  }
  const focusName = isSubmitted
    ? [FocusTypeControl({ elementId: nameButtonId(editing.id) })]
    : []
  if (isRefusedUnchanged || editing.value === editing.original) {
    return {
      model: modifyFields(model, { editing: () => Editing.Nothing() }),
      commands: focusName,
    }
  }
  return {
    model: modifyFields(model, {
      editing: () => Editing.Nothing(),
      renaming: () =>
        Renaming.Saving({
          id: editing.id,
          original: editing.original,
          name: editing.value,
          trigger,
        }),
    }),
    commands: [
      RenameType({ id: editing.id, name: editing.value }),
      ...focusName,
    ],
  }
}

/** Shows Rust's refusal under the type. A rename sent with Enter reopens its field with what was typed,
 *  unless another edit has started since. */
const reopenRefusedRename = (
  model: Model,
  id: string,
  reason: string,
): UpdateReturn => {
  const { renaming, editing } = model
  const refused = modifyFields(model, {
    renaming: () => Renaming.Failed({ id, reason }),
  })
  if (
    !Renaming.guards.Saving(renaming) ||
    renaming.id !== id ||
    !RenameTrigger.guards.Submitted(renaming.trigger) ||
    !Editing.guards.Nothing(editing)
  ) {
    return { model: refused }
  }
  return {
    model: modifyFields(refused, {
      editing: () =>
        Editing.Name({ id, original: renaming.original, value: renaming.name }),
    }),
    commands: [FocusRenameInput({ id })],
  }
}

/** Asks Rust for the list again. A request already out may have read the document before the change
 *  that prompts this one, so it is cancelled and asked again (see `CompletedCancelListTypes`). */
export const reloadTypes = (model: Model): Update.Return<Model, Message> =>
  Option.match(AsyncData.revalidateOrLoad(model.types), {
    onNone: () => ({
      model,
      commands: [
        ListTypes.Interrupt(outcome =>
          Message.CompletedCancelListTypes({ outcome }),
        ),
      ],
    }),
    onSome: types => ({
      model: modifyFields(model, { types: () => types }),
      commands: [ListTypes()],
    }),
  })

const closeDrawer = (model: Model): UpdateReturn =>
  Drawer.guards.Open(model.drawer)
    ? {
        model: modifyFields(model, { drawer: () => Drawer.Closed() }),
        commands: [FocusDrawerControl({ elementId: drawerButtonId })],
      }
    : { model }

/** Focus back on the move button pressed, once the list carrying the move arrives, while that type's
 *  settings are still open: moving its row may have taken focus away. */
const maybeRefocusMoveButton = (model: Model) =>
  TypeMoving.guards.Moved(model.typeMoving) &&
  Editing.guards.Color(model.editing) &&
  model.editing.id === model.typeMoving.id
    ? Option.some(
        FocusTypeControl({
          elementId: moveTypeButtonId(
            model.typeMoving.id,
            model.typeMoving.step,
          ),
        }),
      )
    : Option.none()

/** Escape in the sidebar, or Android's Back over the drawer: puts away the rename field or the
 *  palette, else the drawer. */
export const stepBackInSidebar = (model: Model): UpdateReturn =>
  Editing.match(model.editing, {
    Name: () => cancelRename(model),
    Color: ({ id }) => ({
      model: modifyFields(model, {
        editing: () => Editing.Nothing(),
        typeDeleting: () => TypeDeleting.Idle(),
      }),
      commands: [FocusTypeControl({ elementId: colorButtonId(id) })],
    }),
    Nothing: () => closeDrawer(model),
  })

/** The types sidebar (the list, a new type, rename, recolour, moving up and down) and, on a narrow
 *  window, its drawer. */
export const sidebarCases = (model: Model) =>
  ({
    ClickedRetryListTypes: () => reloadTypes(model),

    // NOTE: a saved rename shows its typed name until a list that carries it arrives.
    SettledListTypes: ({ result }) => ({
      model: modifyFields(model, {
        types: AsyncData.settle(result),
        renaming: renaming =>
          Result.isSuccess(result) && Renaming.guards.Saved(renaming)
            ? Renaming.Idle()
            : renaming,
        reminding: reminding =>
          Result.isSuccess(result) && Reminding.guards.Saved(reminding)
            ? Reminding.Idle()
            : reminding,
        typeMoving: typeMoving =>
          TypeMoving.guards.Moved(typeMoving) ? TypeMoving.Idle() : typeMoving,
      }),
      commands: Array.fromOption(maybeRefocusMoveButton(model)),
    }),

    // NOTE: the list stays Loading or Refreshing through the cancel; only its request is replaced.
    CompletedCancelListTypes: () => ({
      model: modifyFields(model, {
        types: types =>
          Option.getOrElse(AsyncData.revalidateOrLoad(types), () => types),
      }),
      commands: [ListTypes()],
    }),

    UpdatedNewName: ({ value }) => ({
      model: modifyFields(model, {
        newName: () => value,
        adding: adding =>
          Adding.guards.Failed(adding) ? Adding.Idle() : adding,
      }),
    }),

    SubmittedNewType: () =>
      Adding.guards.Saving(model.adding)
        ? { model }
        : {
            model: modifyFields(model, { adding: () => Adding.Saving() }),
            commands: [AddType({ name: model.newName })],
          },

    // NOTE: list order and the new type's colour are Rust rules, so the new type arrives in a fresh list.
    SucceededAddType: () =>
      reloadTypes(
        modifyFields(model, {
          newName: () => '',
          adding: () => Adding.Idle(),
        }),
      ),

    FailedAddType: ({ reason }) => ({
      model: modifyFields(model, { adding: () => Adding.Failed({ reason }) }),
    }),

    ClickedTypeName: ({ id, name }) => ({
      model: modifyFields(model, {
        editing: () => Editing.Name({ id, original: name, value: name }),
        renaming: clearRenameRefusal,
      }),
      commands: [FocusRenameInput({ id })],
    }),

    CompletedFocusRenameInput: () => ({ model }),

    UpdatedRename: ({ value }) => ({
      model: modifyFields(model, {
        editing: editing =>
          Editing.guards.Name(editing)
            ? modifyFields(editing, { value: () => value })
            : editing,
        renaming: clearRenameRefusal,
      }),
    }),

    SubmittedRename: () => commitRename(model, RenameTrigger.Submitted()),

    // NOTE: leaving the field keeps what was typed, as Enter would, unless the whole window lost focus.
    LeftRenameField: () =>
      Editing.guards.Name(model.editing)
        ? { model, commands: [CheckWindowFocus()] }
        : { model },

    CompletedCheckWindowFocus: ({ hasFocus }) =>
      hasFocus ? commitRename(model, RenameTrigger.Blurred()) : { model },

    ClickedCancelRename: () => cancelRename(model),

    // NOTE: the new name may move the type in Rust's order, so the list is asked for again.
    SucceededRenameType: ({ id }) =>
      reloadTypes(
        modifyFields(model, {
          renaming: renaming =>
            Renaming.guards.Saving(renaming) && renaming.id === id
              ? Renaming.Saved({ id, name: renaming.name })
              : renaming,
        }),
      ),

    FailedRenameType: ({ id, reason }) =>
      reopenRefusedRename(model, id, reason),

    ClickedTypeColor: ({ id }) => ({
      model: modifyFields(model, {
        editing: editing =>
          Editing.guards.Color(editing) && editing.id === id
            ? Editing.Nothing()
            : Editing.Color({ id }),
        recoloring: () => Recoloring.Idle(),
        reminding: clearReminderRefusal,
        typeDeleting: () => TypeDeleting.Idle(),
        typeMoving: () => TypeMoving.Idle(),
      }),
    }),

    ClickedSwatch: ({ id, color }) => ({
      model: modifyFields(model, {
        editing: () => Editing.Nothing(),
        recoloring: () => Recoloring.Idle(),
        reminding: clearReminderRefusal,
      }),
      commands: [
        RecolorType({ id, color }),
        FocusTypeControl({ elementId: colorButtonId(id) }),
      ],
    }),

    CompletedFocusTypeControl: () => ({ model }),

    SucceededRecolorType: () => reloadTypes(model),

    FailedRecolorType: ({ id, reason }) => ({
      model: modifyFields(model, {
        recoloring: () => Recoloring.Failed({ id, reason }),
      }),
    }),

    // NOTE: the picker shows the pick until a fresh list carries it, so it never jumps back.
    SelectedTypeReminder: ({ id, maybeMinutesBefore }) => {
      const request = LatestRequest.next(latestReminderRequest(model, id))
      return {
        model: modifyFields(model, {
          reminderRequests: Record.set(id, request),
          reminding: () => Reminding.Saving({ id, maybeMinutesBefore }),
        }),
        commands: [
          SetTypeReminder({
            id,
            defaultReminder: Option.match(maybeMinutesBefore, {
              onNone: () => ({ kind: 'none' }) as const,
              onSome: minutesBefore => ({ kind: 'at', minutesBefore }) as const,
            }),
            request,
          }),
        ],
      }
    },

    // NOTE: an answer overtaken by a later pick still changed the type, so the list is asked for again.
    SucceededSetTypeReminder: ({ id, request }) =>
      reloadTypes(
        modifyFields(model, {
          reminding: reminding =>
            Reminding.guards.Saving(reminding) &&
            reminding.id === id &&
            LatestRequest.isLatest(latestReminderRequest(model, id), request)
              ? Reminding.Saved({
                  id: reminding.id,
                  maybeMinutesBefore: reminding.maybeMinutesBefore,
                })
              : reminding,
        }),
      ),

    // NOTE: a refusal lands unless that same type was picked again since; a pick on another type
    // does not hide it.
    FailedSetTypeReminder: ({ id, request, reason }) =>
      LatestRequest.isLatest(latestReminderRequest(model, id), request)
        ? {
            model: modifyFields(model, {
              reminding: () => Reminding.Failed({ id, reason }),
            }),
          }
        : { model },

    ClickedMoveType: ({ id, step }) => ({
      model: modifyFields(model, { typeMoving: () => TypeMoving.Idle() }),
      commands: [MoveType({ id, step })],
    }),

    // NOTE: the order is Rust's, so the moved type arrives in a fresh list.
    SucceededMoveType: ({ id, step }) =>
      reloadTypes(
        modifyFields(model, {
          typeMoving: () => TypeMoving.Moved({ id, step }),
        }),
      ),

    FailedMoveType: ({ id, reason }) => ({
      model: modifyFields(model, {
        typeMoving: () => TypeMoving.Failed({ id, reason }),
      }),
    }),

    PressedSidebarEscape: () => stepBackInSidebar(model),

    ClickedOpenDrawer: () => ({
      model: modifyFields(model, { drawer: () => Drawer.Open() }),
      commands: [FocusDrawerControl({ elementId: drawerCloseId })],
    }),

    ClickedCloseDrawer: () => closeDrawer(model),

    ClickedDrawerBackdrop: () => closeDrawer(model),

    CompletedFocusDrawerControl: () => ({ model }),
  }) satisfies Partial<Cases>
