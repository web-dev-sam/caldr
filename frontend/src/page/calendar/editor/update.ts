import { Option } from 'effect'
import { Update } from 'foldkit'
import { makeModifyFieldsFor, modifyFields } from 'foldkit/struct'

import {
  type EventInput,
  type EventPatch,
  type Occurrence,
  type WhenInput,
} from '../../../backend'
import { AddEvent, FocusOpener, FocusTitle, UpdateEvent } from './command'
import { Message, OutMessage } from './message'
import {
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
    },
    saving: Saving.Idle(),
    opener: draft.opener,
  })

/** A saved event, as it is set: on its own zone's clock. */
export const openExisting = (
  model: Model,
  occurrence: Occurrence,
  homeZone: string,
  opener: string,
): Update.Return<Model, Message> => {
  const fields = fieldsOf(occurrence, homeZone)
  return open(model, {
    target: Target.Existing({ eventId: occurrence.eventId, original: fields }),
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

/** The event open in the panel was dragged to `when` and Rust saved it. The panel takes the new start
 *  and length as what it opened with, and its date, start and minutes follow unless they were edited
 *  since, so a later save does not undo the drag. */
export const followDrop = (
  model: Model,
  eventId: string,
  when: WhenInput,
): Model => {
  const { panel } = model
  if (
    when.kind !== 'timed' ||
    !Panel.guards.Open(panel) ||
    !Target.guards.Existing(panel.target) ||
    panel.target.eventId !== eventId
  ) {
    return model
  }
  const { original } = panel.target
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
            eventId,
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

    SubmittedEvent: () =>
      Panel.match(model.panel, {
        Closed: () => ({ model }),
        Open: open => save(model, open),
      }),

    PressedEscape: () => close(model),
    ClickedDiscard: () => close(model),

    // NOTE: a save that lands after its panel was closed still changed the grid.
    SucceededSaveEvent: ({ request }) =>
      Update.withOutMessage(
        isAwaiting(model, request) ? close(model) : { model },
        OutMessage.SavedEvent(),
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

/** Changes fields; a refusal shown for the old values goes, since Rust has not seen the new ones. */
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
              Saving.guards.Failed(saving) ? Saving.Idle() : saving,
          })
        : panel,
  }),
})

/** A draft is added; an edit sends only the fields that differ from what the panel opened with, and an
 *  edit that changed nothing just closes the panel. */
const save = (model: Model, open: Open): UpdateReturn => {
  if (Saving.guards.Saving(open.saving)) {
    return { model }
  }
  const request = model.lastSaveRequest + 1
  const saving = modifyFields(model, {
    lastSaveRequest: () => request,
    panel: () =>
      modifyFields(open, { saving: () => Saving.Saving({ request }) }),
  })
  return Target.match(open.target, {
    New: () => ({
      model: saving,
      commands: [AddEvent({ event: inputOf(open.fields), request })],
    }),
    Existing: ({ eventId, original }) => {
      const patch = patchOf(original, open.fields)
      return isEmptyPatch(patch)
        ? close(model)
        : {
            model: saving,
            commands: [UpdateEvent({ id: eventId, patch, request })],
          }
    },
  })
}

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
    location: changedOrNull(original.location, fields.location),
    description: changedOrNull(original.description, fields.description),
  }
}

const isEmptyPatch = (patch: EventPatch): boolean =>
  patch.typeId === null &&
  patch.title === null &&
  patch.when === null &&
  patch.location === null &&
  patch.description === null
