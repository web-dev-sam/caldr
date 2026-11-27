import { Array, Option } from 'effect'
import { Update } from 'foldkit'
import { makeModifyFieldsFor, modifyFields } from 'foldkit/struct'

import {
  type EventInput,
  type EventPatch,
  type Occurrence,
  type Scope,
  type WhenInput,
} from '../../../backend'
import { type Undo, isDeletedBy, isSameOccurrence, scopesOf } from '../series'
import { scopeButtonId } from '../view/scopeChoice'
import {
  AddEvent,
  DeleteEvent,
  EditOccurrence,
  FocusOpener,
  FocusPanelControl,
  FocusTitle,
  UpdateEvent,
  deleteButtonId,
  saveButtonId,
  scopeChoiceId,
} from './command'
import { Message, OutMessage } from './message'
import {
  type Action,
  type Fields,
  type Kind,
  type Model,
  type Open,
  Panel,
  Saving,
  Target,
} from './model'

type UpdateReturn = Update.ReturnWithOutMessage<Model, Message, OutMessage>

/** New events last 20 minutes. */
export const newEventMinutes = 20

const defaultTime = '09:00'

// INIT

export const closed: Model = { panel: Panel.Closed(), lastSaveRequest: 0 }

/** A draft on `date` in the home zone, of the first type, with the title field focused: timed from
 *  `time` for `minutes`, or all-day (`time` and `minutes` are where the all-day switch then puts it).
 *  `opener` is the id of the control that asked for it. */
export const openNew = (
  model: Model,
  draft: {
    kind: Kind
    date: string
    time: string
    minutes: number
    maybeTypeId: Option.Option<string>
    zone: string
    opener: string
  },
): Update.Return<Model, Message> =>
  open(model, {
    target: Target.New(),
    fields: {
      title: '',
      maybeTypeId: draft.maybeTypeId,
      kind: draft.kind,
      date: draft.date,
      time: draft.time,
      duration: String(draft.minutes),
      days: '1',
      zone: draft.zone,
      location: '',
      description: '',
      completable: false,
    },
    saving: Saving.Idle(),
    opener: draft.opener,
  })

/** A saved event's occurrence, as it is set: on its own zone's clock. */
export const openExisting = (
  model: Model,
  occurrence: Occurrence,
  homeZone: string,
  opener: string,
): Update.Return<Model, Message> => {
  const fields = fieldsOf(occurrence, homeZone)
  return open(model, {
    target: Target.Existing({ occurrence, original: fields }),
    fields,
    saving: Saving.Idle(),
    opener,
  })
}

const open = (
  model: Model,
  panel: Omit<Open, '_tag'>,
): Update.Return<Model, Message> => ({
  model: modifyFields(model, { panel: () => Panel.Open(panel) }),
  commands: [FocusTitle()],
})

const fieldsOf = (occurrence: Occurrence, homeZone: string): Fields => {
  const common = {
    title: occurrence.title,
    maybeTypeId: Option.some(occurrence.typeId),
    location: Option.match(Option.fromNullishOr(occurrence.location), {
      onNone: () => '',
      onSome: place => place.label,
    }),
    description: occurrence.description,
    completable: occurrence.completable,
  }
  const { when } = occurrence
  return when.kind === 'timed'
    ? {
        ...common,
        kind: 'timed',
        date: when.start.slice(0, 10),
        time: when.start.slice(11, 16),
        duration: String(when.duration),
        days: '1',
        zone: when.zone,
      }
    : {
        ...common,
        kind: 'allDay',
        date: when.start,
        time: defaultTime,
        duration: String(newEventMinutes),
        days: String(when.days),
        zone: homeZone,
      }
}

/** The occurrence open in the panel was dragged to `when` and Rust saved it. The panel takes the new
 *  start and length as what it opened with, and its date, start and minutes follow unless they were
 *  edited since, so a later save does not undo the drag. */
export const followDrop = (
  model: Model,
  occurrence: Occurrence,
  when: WhenInput,
): Model => {
  const { panel } = model
  if (
    when.kind !== 'timed' ||
    !Panel.guards.Open(panel) ||
    !Target.guards.Existing(panel.target) ||
    !isSameOccurrence(panel.target.occurrence, occurrence)
  ) {
    return model
  }
  const { original, occurrence: shown } = panel.target
  const moved = {
    date: when.date,
    time: when.time,
    duration: String(when.duration),
  }
  const follow =
    (key: 'date' | 'time' | 'duration') =>
    (value: string): string =>
      value === original[key] ? moved[key] : value
  return modifyFields(model, {
    panel: () =>
      modifyFields(panel, {
        target: () =>
          Target.Existing({
            occurrence: shown,
            original: modifyDraft(original, {
              date: () => moved.date,
              time: () => moved.time,
              duration: () => moved.duration,
            }),
          }),
        fields: fields =>
          modifyDraft(fields, {
            date: follow('date'),
            time: follow('time'),
            duration: follow('duration'),
          }),
      }),
  })
}

/** A delete from the grid (`undo` takes it back) took the occurrence the panel shows: the panel goes,
 *  without a word or a focus move, since there is nothing left to edit. */
export const closeDeleted = (model: Model, undo: Undo): Model =>
  Panel.guards.Open(model.panel) &&
  Target.guards.Existing(model.panel.target) &&
  isDeletedBy(undo, model.panel.target.occurrence)
    ? modifyFields(model, { panel: () => Panel.Closed() })
    : model

// UPDATE

export const update = (model: Model, message: Message) =>
  Message.match<UpdateReturn>(message, {
    UpdatedTitle: ({ value }) => edit(model, { title: () => value }),
    SelectedType: ({ typeId }) =>
      edit(model, { maybeTypeId: () => Option.some(typeId) }),
    ToggledAllDay: () =>
      edit(model, {
        kind: kind => (kind === 'timed' ? 'allDay' : 'timed'),
      }),
    UpdatedDate: ({ value }) => edit(model, { date: () => value }),
    UpdatedTime: ({ value }) => edit(model, { time: () => value }),
    UpdatedDuration: ({ value }) => edit(model, { duration: () => value }),
    UpdatedDays: ({ value }) => edit(model, { days: () => value }),
    UpdatedLocation: ({ value }) => edit(model, { location: () => value }),
    UpdatedDescription: ({ value }) =>
      edit(model, { description: () => value }),
    ToggledCompletable: () =>
      edit(model, { completable: completable => !completable }),

    SubmittedEvent: () => whenOpen(model, open => save(model, open)),

    ClickedDelete: () => whenOpen(model, open => remove(model, open)),

    ChoseScope: ({ scope }) =>
      whenOpen(model, open =>
        Saving.guards.Choosing(open.saving)
          ? sendWithScope(model, open, open.saving.action, scope)
          : { model },
      ),

    ClickedCancelScope: () => cancelChoice(model),

    PressedEscape: () =>
      Panel.guards.Open(model.panel) &&
      Saving.guards.Choosing(model.panel.saving)
        ? cancelChoice(model)
        : close(model),

    ClickedDiscard: () => close(model),

    // NOTE: a save that lands after its panel was closed still changed the grid.
    SucceededSaveEvent: ({ request }) =>
      Update.withOutMessage(
        isAwaiting(model, request) ? close(model) : { model },
        OutMessage.SavedEvent(),
      ),

    // NOTE: focus does not go back to the event's block, which the fresh grid no longer has; the page
    // moves it.
    SucceededDeleteEvent: ({ request, deleted }) =>
      Update.withOutMessage(
        {
          model: isAwaiting(model, request)
            ? modifyFields(model, { panel: () => Panel.Closed() })
            : model,
        },
        OutMessage.DeletedEvent({ deleted }),
      ),

    FailedSaveEvent: ({ request, reason }) =>
      isAwaiting(model, request)
        ? {
            model: modifyFields(model, {
              panel: panel =>
                Panel.guards.Open(panel)
                  ? modifyFields(panel, {
                      saving: () => Saving.Failed({ reason }),
                    })
                  : panel,
            }),
          }
        : { model },

    CompletedFocusTitle: () => ({ model }),
    CompletedFocusOpener: () => ({ model }),
    CompletedFocusPanelControl: () => ({ model }),
  })

const whenOpen = (
  model: Model,
  onOpen: (open: Open) => UpdateReturn,
): UpdateReturn =>
  Panel.match(model.panel, {
    Closed: () => ({ model }),
    Open: onOpen,
  })

/** Whether the open panel waits for the answer to save `request`. */
const isAwaiting = (model: Model, request: number): boolean =>
  Panel.guards.Open(model.panel) &&
  Saving.guards.Saving(model.panel.saving) &&
  model.panel.saving.request === request

/** Puts the panel away and gives focus back to the control that opened it. */
const close = (model: Model): Update.Return<Model, Message> =>
  Panel.match(model.panel, {
    Closed: () => ({ model }),
    Open: ({ opener }) => ({
      model: modifyFields(model, { panel: () => Panel.Closed() }),
      commands: [FocusOpener({ elementId: opener })],
    }),
  })

const modifyDraft = makeModifyFieldsFor<Fields>()

/** Changes fields; a refusal shown for the old values goes, since Rust has not seen the new ones, and
 *  so does a "which occurrences?" asked about them. */
const edit = (
  model: Model,
  changes: Parameters<typeof modifyDraft>[1],
): UpdateReturn => ({
  model: modifyFields(model, {
    panel: panel =>
      Panel.guards.Open(panel)
        ? modifyFields(panel, {
            fields: fields => modifyDraft(fields, changes),
            saving: saving =>
              Saving.guards.Failed(saving) || Saving.guards.Choosing(saving)
                ? Saving.Idle()
                : saving,
          })
        : panel,
  }),
})

/** Whether a save or a delete is on its way or asking which occurrences it is for. */
const isBusy = (open: Open): boolean =>
  Saving.guards.Saving(open.saving) || Saving.guards.Choosing(open.saving)

/** Sends `command(request)` with the panel waiting for its answer. */
const send = (
  model: Model,
  open: Open,
  command: (
    request: number,
  ) => NonNullable<Update.Return<Model, Message>['commands']>,
): UpdateReturn => {
  const request = model.lastSaveRequest + 1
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
const choose = (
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
const cancelChoice = (model: Model): UpdateReturn =>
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
 *  occurrences the change is for. */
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
      return isEmptyPatch(patch)
        ? close(model)
        : occurrence.series
          ? choose(
              model,
              open,
              'save',
              scopesOf(occurrence, Option.some(patch)),
            )
          : send(model, open, request => [
              UpdateEvent({ id: occurrence.eventId, patch, request }),
            ])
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
            ? choose(model, open, 'delete', scopesOf(occurrence, Option.none()))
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

/** A count typed into a field; what is not a whole number goes as 0, which Rust refuses. */
const countOf = (text: string): number => {
  const count = Number.parseInt(text, 10)
  return Number.isNaN(count) || count < 0 ? 0 : count
}

/** The date and time go as typed: Rust reads them, and refuses what it cannot. */
const whenOf = (fields: Fields): WhenInput =>
  fields.kind === 'timed'
    ? {
        kind: 'timed',
        date: fields.date,
        time: fields.time,
        zone: fields.zone,
        duration: countOf(fields.duration),
      }
    : { kind: 'allDay', date: fields.date, days: countOf(fields.days) }

const isSameWhen = (left: WhenInput, right: WhenInput): boolean =>
  left.kind === 'timed' && right.kind === 'timed'
    ? left.date === right.date &&
      left.time === right.time &&
      left.zone === right.zone &&
      left.duration === right.duration
    : left.kind === 'allDay' && right.kind === 'allDay'
      ? left.date === right.date && left.days === right.days
      : false

const inputOf = (fields: Fields): EventInput => ({
  typeId: Option.getOrNull(fields.maybeTypeId),
  title: fields.title,
  when: whenOf(fields),
  completable: fields.completable,
  location: fields.location,
  description: fields.description,
})

const changedOrNull = <A>(original: A, value: A): A | null =>
  original === value ? null : value

const patchOf = (original: Fields, fields: Fields): EventPatch => {
  const when = whenOf(fields)
  return {
    typeId: Option.isSome(fields.maybeTypeId)
      ? changedOrNull(
          Option.getOrNull(original.maybeTypeId),
          fields.maybeTypeId.value,
        )
      : null,
    title: changedOrNull(original.title, fields.title),
    when: isSameWhen(whenOf(original), when) ? null : when,
    completable: changedOrNull(original.completable, fields.completable),
    location: changedOrNull(original.location, fields.location),
    description: changedOrNull(original.description, fields.description),
  }
}

const isEmptyPatch = (patch: EventPatch): boolean =>
  patch.typeId === null &&
  patch.title === null &&
  patch.when === null &&
  patch.completable === null &&
  patch.location === null &&
  patch.description === null
