import { Array, Option } from 'effect'
import { Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import { type Scope } from '../../../backend'
import * as LatestRequest from '../../../domain/latestRequest'
import { scopesOf } from '../series'
import { scopeButtonId } from '../view/scopeChoice'
import { type Cases, type PanelReturn, type UpdateReturn } from './cases'
import {
  AddEvent,
  DeleteEvent,
  EditOccurrence,
  FocusPanelControl,
  UpdateEvent,
  deleteButtonId,
  saveButtonId,
  scopeChoiceId,
} from './command'
import { type Message, OutMessage } from './message'
import {
  type Action,
  type Model,
  type Open,
  Panel,
  Saving,
  Target,
} from './model'
import { close, whenOpen } from './panel'
import { inputOf, isEmptyPatch, patchOf } from './patch'

/** Whether the open panel waits for the answer to save `request`. */
const isAwaiting = (model: Model, request: number): boolean =>
  Panel.guards.Open(model.panel) &&
  Saving.guards.Saving(model.panel.saving) &&
  model.panel.saving.request === request

/** Whether a save or a delete is on its way or asking which occurrences it is for. */
const isBusy = (open: Open): boolean =>
  Saving.guards.Saving(open.saving) || Saving.guards.Choosing(open.saving)

/** Sends `command(request)` with the panel waiting for its answer. */
const send = (
  model: Model,
  open: Open,
  command: (request: number) => Update.Commands<Message>,
): UpdateReturn => {
  const request = LatestRequest.next(model.lastSaveRequest)
  return {
    model: modifyFields(model, {
      lastSaveRequest: () => request,
      panel: () =>
        modifyFields(open, { saving: () => Saving.Saving({ request }) }),
    }),
    commands: command(request),
  }
}

/** Asks which occurrences of the series `action` is for, with focus on the first choice. */
const askScope = (
  model: Model,
  open: Open,
  action: Action,
  scopes: ReadonlyArray<Scope>,
): UpdateReturn => ({
  model: modifyFields(model, {
    panel: () =>
      modifyFields(open, {
        saving: () => Saving.Choosing({ action, scopes }),
      }),
  }),
  commands: Array.match(scopes, {
    onEmpty: () => [],
    onNonEmpty: ([first]) => [
      FocusPanelControl({ elementId: scopeButtonId(scopeChoiceId, first) }),
    ],
  }),
})

/** Puts the "which occurrences?" choice away, focus back on the button that asked it. */
export const cancelChoice = (model: Model): PanelReturn =>
  Panel.guards.Open(model.panel) && Saving.guards.Choosing(model.panel.saving)
    ? {
        model: modifyFields(model, {
          panel: panel =>
            Panel.guards.Open(panel)
              ? modifyFields(panel, { saving: () => Saving.Idle() })
              : panel,
        }),
        commands: [
          FocusPanelControl({
            elementId:
              model.panel.saving.action === 'save'
                ? saveButtonId
                : deleteButtonId,
          }),
        ],
      }
    : { model }

/** A draft is added; an edit sends only the fields that differ from what the panel opened with, and an
 *  edit that changed nothing just closes the panel. An occurrence of a series first asks which
 *  occurrences the change is for, unless only the reminder changed: a series has one reminder, so that
 *  goes to the whole series at once. */
const save = (model: Model, open: Open): UpdateReturn => {
  if (isBusy(open)) {
    return { model }
  }
  return Target.match(open.target, {
    New: () =>
      send(model, open, request => [
        AddEvent({ event: inputOf(open.fields), request }),
      ]),
    Existing: ({ occurrence, original }) => {
      const patch = patchOf(original, open.fields)
      const { reminder: _reminder, ...withoutReminder } = patch
      if (isEmptyPatch(patch)) {
        return close(model)
      }
      if (!occurrence.series) {
        return send(model, open, request => [
          UpdateEvent({ id: occurrence.eventId, patch, request }),
        ])
      }
      return isEmptyPatch(withoutReminder)
        ? send(model, open, request => [
            EditOccurrence({
              id: occurrence.eventId,
              key: occurrence.key,
              scope: 'all',
              patch,
              request,
            }),
          ])
        : askScope(
            model,
            open,
            'save',
            scopesOf(occurrence, Option.some(patch)),
          )
    },
  })
}

/** Deletes the panel's event at once; of a series, after asking which occurrences. */
const remove = (model: Model, open: Open): UpdateReturn =>
  isBusy(open)
    ? { model }
    : Target.match(open.target, {
        New: () => ({ model }),
        Existing: ({ occurrence }) =>
          occurrence.series
            ? askScope(
                model,
                open,
                'delete',
                scopesOf(occurrence, Option.none()),
              )
            : send(model, open, request => [
                DeleteEvent({
                  occurrence,
                  maybeScope: Option.none(),
                  request,
                }),
              ]),
      })

const sendWithScope = (
  model: Model,
  open: Open,
  action: Action,
  scope: Scope,
): UpdateReturn =>
  Target.match(open.target, {
    New: () => ({ model }),
    Existing: ({ occurrence, original }) =>
      send(model, open, request => [
        action === 'save'
          ? EditOccurrence({
              id: occurrence.eventId,
              key: occurrence.key,
              scope,
              patch: patchOf(original, open.fields),
              request,
            })
          : DeleteEvent({
              occurrence,
              maybeScope: Option.some(scope),
              request,
            }),
      ]),
  })

/** A save or delete Rust refused: the panel it was waiting in shows why. */
const fail = (model: Model, request: number, reason: string): UpdateReturn =>
  isAwaiting(model, request)
    ? {
        model: modifyFields(model, {
          panel: panel =>
            Panel.guards.Open(panel)
              ? modifyFields(panel, { saving: () => Saving.Failed({ reason }) })
              : panel,
        }),
      }
    : { model }

/** Save and Delete, the "which occurrences?" question a series asks first, and their answers. */
export const saveCases = (model: Model) =>
  ({
    SubmittedEvent: () => whenOpen(model, open => save(model, open)),

    ClickedDelete: () => whenOpen(model, open => remove(model, open)),

    SelectedScope: ({ scope }) =>
      whenOpen(model, open =>
        Saving.guards.Choosing(open.saving)
          ? sendWithScope(model, open, open.saving.action, scope)
          : { model },
      ),

    ClickedCancelScope: () => cancelChoice(model),

    // NOTE: a save that lands after its panel was closed still changed the grid.
    SucceededSaveEvent: ({ request }) =>
      Update.withOutMessage(
        isAwaiting(model, request) ? close(model) : { model },
        OutMessage.SavedEvent(),
      ),

    // NOTE: focus does not go back to the event's block, which the fresh grid no longer has; the page
    // moves it.
    SucceededDeleteEvent: ({ request, deleted }) => ({
      model: isAwaiting(model, request)
        ? modifyFields(model, { panel: () => Panel.Closed() })
        : model,
      outMessage: OutMessage.DeletedEvent({ deleted }),
    }),

    FailedSaveEvent: ({ request, reason }) => fail(model, request, reason),

    FailedDeleteEvent: ({ request, reason }) => fail(model, request, reason),

    CompletedFocusPanelControl: () => ({ model }),
  }) satisfies Partial<Cases>
