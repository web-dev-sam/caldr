import { Array, Option, Schema } from 'effect'
import { AsyncData, Update } from 'foldkit'
import { makeModifyFieldsFor, modifyFields } from 'foldkit/struct'

import {
  End,
  EndInput,
  type EventInput,
  type EventPatch,
  LatLon,
  type Occurrence,
  Repeat,
  type Scope,
  type WhenInput,
} from '../../../backend'
import { type Undo, isDeletedBy, isSameOccurrence, scopesOf } from '../series'
import { scopeButtonId } from '../view/scopeChoice'
import {
  AddEvent,
  DeleteEvent,
  EditOccurrence,
  FocusLocation,
  FocusOpener,
  FocusPanelControl,
  FocusTitle,
  OpenLink,
  OpenPlace,
  PreviewRepeat,
  SearchPlaces,
  UpdateEvent,
  WaitForPlacePause,
  WaitForPreviewPause,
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
  type OpenRefusal,
  Panel,
  PlaceList,
  PreviewData,
  Saving,
  Target,
} from './model'
import {
  RepeatFields,
  countOf,
  endOf,
  noRepeat,
  repeatDateOf,
  repeatFieldsOf,
  repeatOf,
  toggleWeekday,
  untilFor,
} from './repeat'

type UpdateReturn = Update.ReturnWithOutMessage<Model, Message, OutMessage>
/** A change to the panel alone: it tells the page nothing. */
type PanelReturn = Update.Return<Model, Message>

/** New events last 20 minutes. */
export const newEventMinutes = 20

const defaultTime = '09:00'

// INIT

export const closed: Model = {
  panel: Panel.Closed(),
  lastSaveRequest: 0,
  lastPreviewRequest: 0,
  lastPlaceRequest: 0,
}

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
      maybeLatLon: Option.none(),
      description: '',
      completable: false,
      repeat: noRepeat,
      maybeSeriesStart: Option.none(),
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

/** Opens the panel with focus on the title and, for a series, its preview asked for at once. A new
 *  panel takes a new preview number, so an answer meant for one closed since is dropped. */
const open = (
  model: Model,
  panel: Omit<Open, '_tag' | 'preview' | 'places' | 'maybeOpenRefusal'>,
): Update.Return<Model, Message> => {
  const request = model.lastPreviewRequest + 1
  const maybeInput = previewInputOf(panel.fields, panel.target)
  return {
    model: modifyFields(model, {
      lastPreviewRequest: () => request,
      lastPlaceRequest: lastPlaceRequest => lastPlaceRequest + 1,
      panel: () =>
        Panel.Open({
          ...panel,
          preview: Option.match(maybeInput, {
            onNone: () => AsyncData.Idle(),
            onSome: () => AsyncData.Loading(),
          }),
          places: PlaceList.Hidden(),
          maybeOpenRefusal: Option.none(),
        }),
    }),
    commands: [
      FocusTitle(),
      ...askPreview(panel.fields, panel.target, request),
    ],
  }
}

const fieldsOf = (occurrence: Occurrence, homeZone: string): Fields => {
  const common = {
    title: occurrence.title,
    maybeTypeId: Option.some(occurrence.typeId),
    location: Option.match(Option.fromNullishOr(occurrence.location), {
      onNone: () => '',
      onSome: place => place.label,
    }),
    maybeLatLon: Option.fromNullishOr(occurrence.location?.latLon),
    description: occurrence.description,
    completable: occurrence.completable,
    repeat: repeatFieldsOf(
      occurrence.repeat,
      occurrence.repeatEnd,
      occurrence.seriesStart.slice(0, 10),
    ),
    maybeSeriesStart: Option.liftPredicate(
      occurrence.seriesStart.slice(0, 10),
      () => occurrence.series,
    ),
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
    UpdatedLocation: ({ value }) => typeLocation(model, value),
    PressedPlaceArrow: ({ direction }) => moveHighlight(model, direction),
    ChosePlace: ({ index }) => choosePlace(model, index),
    LeftLocation: () => hidePlaces(model),
    CompletedWaitForPlacePause: ({ request }) =>
      whenOpen(model, open =>
        request === model.lastPlaceRequest
          ? {
              model,
              commands: [
                SearchPlaces({ query: open.fields.location, request }),
              ],
            }
          : { model },
      ),
    SucceededSearchPlaces: ({ request, suggestions }) =>
      showPlaces(
        model,
        request,
        Array.isReadonlyArrayEmpty(suggestions.suggestions) &&
          !suggestions.offline
          ? PlaceList.Hidden()
          : PlaceList.Shown({
              suggestions: suggestions.suggestions,
              maybeHighlighted: Option.none(),
              maybeNote: Option.liftPredicate(
                'Search is offline.',
                () => suggestions.offline,
              ),
            }),
      ),
    FailedSearchPlaces: ({ request, reason }) =>
      showPlaces(
        model,
        request,
        PlaceList.Shown({
          suggestions: [],
          maybeHighlighted: Option.none(),
          maybeNote: Option.some(reason),
        }),
      ),
    ClickedOpenPlace: () =>
      openOutside(model, open => [
        OpenPlace({
          place: Option.match(open.fields.maybeLatLon, {
            onNone: () => ({ label: open.fields.location }),
            onSome: latLon => ({ label: open.fields.location, latLon }),
          }),
        }),
      ]),
    SucceededOpenPlace: () => ({ model }),
    FailedOpenPlace: ({ reason }) => refuseOpen(model, { of: 'place', reason }),
    UpdatedDescription: ({ value }) =>
      edit(model, { description: () => value }),
    ClickedLink: ({ url }) => openOutside(model, () => [OpenLink({ url })]),
    SucceededOpenLink: () => ({ model }),
    FailedOpenLink: ({ reason }) => refuseOpen(model, { of: 'link', reason }),
    ToggledCompletable: () =>
      edit(model, { completable: completable => !completable }),

    SelectedRepeatMode: ({ mode }) => editRepeat(model, { mode: () => mode }),
    UpdatedRepeatInterval: ({ value }) =>
      editRepeat(model, { interval: () => value }),
    SelectedRepeatFreq: ({ freq }) => editRepeat(model, { freq: () => freq }),
    ToggledRepeatWeekday: ({ weekday }) =>
      whenOpen(model, ({ fields }) =>
        editRepeat(model, {
          maybeWeekdays: () =>
            toggleWeekday(fields.repeat, repeatDateOf(fields), weekday),
        }),
      ),
    SelectedRepeatMonthlyOn: ({ monthlyOn }) =>
      editRepeat(model, { monthlyOn: () => monthlyOn }),
    ToggledRepeatPatternDay: ({ index }) =>
      editRepeat(model, {
        pattern: Array.map((isOn, day) => (day === index ? !isOn : isOn)),
      }),
    ClickedLongerRepeatPattern: () =>
      editRepeat(model, { pattern: Array.append(false) }),
    // NOTE: the last day goes down to one; Rust says how short a pattern may be.
    ClickedShorterRepeatPattern: () =>
      editRepeat(model, {
        pattern: pattern =>
          Array.match(Array.dropRight(pattern, 1), {
            onEmpty: () => pattern,
            onNonEmpty: shorter => shorter,
          }),
      }),
    UpdatedRepeatAfterDays: ({ value }) =>
      editRepeat(model, { afterDays: () => value }),
    SelectedRepeatEnd: ({ endMode }) =>
      whenOpen(model, ({ fields }) =>
        editRepeat(model, {
          endMode: () => endMode,
          until: until => untilFor(until, repeatDateOf(fields), endMode),
        }),
      ),
    UpdatedRepeatUntil: ({ value }) =>
      editRepeat(model, { until: () => value }),
    UpdatedRepeatCount: ({ value }) =>
      editRepeat(model, { count: () => value }),

    CompletedWaitForPreviewPause: ({ request }) =>
      whenOpen(model, open =>
        request === model.lastPreviewRequest
          ? {
              model,
              commands: askPreview(open.fields, open.target, request),
            }
          : { model },
      ),
    SucceededPreviewRepeat: ({ request, starts }) =>
      settlePreview(model, request, AsyncData.Success({ data: starts })),
    FailedPreviewRepeat: ({ request, reason }) =>
      settlePreview(model, request, AsyncData.Failure({ error: reason })),

    SubmittedEvent: () => whenOpen(model, open => save(model, open)),

    ClickedDelete: () => whenOpen(model, open => remove(model, open)),

    ChoseScope: ({ scope }) =>
      whenOpen(model, open =>
        Saving.guards.Choosing(open.saving)
          ? sendWithScope(model, open, open.saving.action, scope)
          : { model },
      ),

    ClickedCancelScope: () => cancelChoice(model),

    // NOTE: Escape puts away a list of suggestions; a note shown alone does not hold it back.
    PressedEscape: () =>
      Panel.guards.Open(model.panel) &&
      PlaceList.guards.Shown(model.panel.places) &&
      Array.isReadonlyArrayNonEmpty(model.panel.places.suggestions)
        ? hidePlaces(model)
        : Panel.guards.Open(model.panel) &&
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
    CompletedFocusLocation: () => ({ model }),
  })

const whenOpen = <Return extends UpdateReturn>(
  model: Model,
  onOpen: (open: Open) => Return,
): Return | PanelReturn =>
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

/** Puts the suggestions away; an answer still on its way is dropped. */
const hidePlaces = (model: Model): PanelReturn =>
  whenOpen(model, open => ({
    model: modifyFields(model, {
      lastPlaceRequest: request => request + 1,
      panel: () => modifyFields(open, { places: () => PlaceList.Hidden() }),
    }),
  }))

/** The location as typed: no longer a picked place, so where it was goes. The suggestions shown stay
 *  until the new ones arrive, none highlighted, and Rust is asked once typing rests. */
const typeLocation = (model: Model, value: string): PanelReturn =>
  whenOpen(model, () =>
    Update.combine(model, [
      stepModel =>
        edit(stepModel, {
          location: () => value,
          maybeLatLon: () => Option.none(),
        }),
      waitForPlaces,
    ]),
  )

/** Takes the highlight off the suggestions shown and asks for new ones once typing rests. */
const waitForPlaces = (model: Model): PanelReturn =>
  whenOpen(model, open => {
    const request = model.lastPlaceRequest + 1
    return {
      model: modifyFields(model, {
        lastPlaceRequest: () => request,
        panel: () =>
          modifyFields(open, {
            places: places =>
              PlaceList.guards.Shown(places)
                ? modifyFields(places, {
                    maybeHighlighted: () => Option.none(),
                  })
                : places,
          }),
      }),
      commands: [WaitForPlacePause({ request })],
    }
  })

/** Asks Rust at once for the suggestions to what is typed. */
const askPlaces = (model: Model, open: Open): PanelReturn => {
  const request = model.lastPlaceRequest + 1
  return {
    model: modifyFields(model, { lastPlaceRequest: () => request }),
    commands: [SearchPlaces({ query: open.fields.location, request })],
  }
}

/** Shows the suggestions Rust gave, if they answer the latest request. */
const showPlaces = (
  model: Model,
  request: number,
  places: PlaceList,
): PanelReturn =>
  request === model.lastPlaceRequest
    ? whenOpen(model, open => ({
        model: modifyFields(model, {
          panel: () => modifyFields(open, { places: () => places }),
        }),
      }))
    : { model }

/** Moves the highlight: down from the field onto the first suggestion and on to the last, up back to
 *  the field. Down with no suggestions shown asks for them. */
const moveHighlight = (model: Model, direction: 'down' | 'up'): PanelReturn =>
  whenOpen(model, open =>
    PlaceList.match(open.places, {
      Hidden: () => (direction === 'down' ? askPlaces(model, open) : { model }),
      Shown: shown =>
        Array.match(shown.suggestions, {
          onEmpty: () => ({ model }),
          onNonEmpty: suggestions => {
            const maybeHighlighted: Option.Option<number> =
              direction === 'down'
                ? Option.some(
                    Option.match(shown.maybeHighlighted, {
                      onNone: () => 0,
                      onSome: index =>
                        Math.min(index + 1, suggestions.length - 1),
                    }),
                  )
                : Option.flatMap(shown.maybeHighlighted, index =>
                    Option.liftPredicate(index - 1, previous => previous >= 0),
                  )
            return {
              model: modifyFields(model, {
                panel: () =>
                  modifyFields(open, {
                    places: () =>
                      modifyFields(shown, {
                        maybeHighlighted: () => maybeHighlighted,
                      }),
                  }),
              }),
            }
          },
        }),
    }),
  )

/** Takes suggestion `index` as the location, where it is with it, and puts the list away with focus
 *  back in the field. */
const choosePlace = (model: Model, index: number): PanelReturn =>
  whenOpen(model, open =>
    PlaceList.guards.Shown(open.places)
      ? Option.match(Array.get(open.places.suggestions, index), {
          onNone: () => ({ model }),
          onSome: ({ place }) =>
            Update.combine(model, [
              stepModel =>
                edit(stepModel, {
                  location: () => place.label,
                  maybeLatLon: () => Option.fromNullishOr(place.latLon),
                }),
              hidePlaces,
              stepModel => ({ model: stepModel, commands: [FocusLocation()] }),
            ]),
        })
      : { model },
  )

const refuseOpen = (model: Model, refusal: OpenRefusal): PanelReturn =>
  whenOpen(model, open => ({
    model: modifyFields(model, {
      panel: () =>
        modifyFields(open, { maybeOpenRefusal: () => Option.some(refusal) }),
    }),
  }))

/** Asks the system to open something, a refusal shown for an earlier one gone. */
const openOutside = (
  model: Model,
  command: (
    open: Open,
  ) => NonNullable<Update.Return<Model, Message>['commands']>,
): UpdateReturn =>
  whenOpen(model, open => ({
    model: modifyFields(model, {
      panel: () =>
        modifyFields(open, { maybeOpenRefusal: () => Option.none() }),
    }),
    commands: command(open),
  }))
const modifyDraft = makeModifyFieldsFor<Fields>()

/** Changes fields; a refusal shown for the old values goes, since Rust has not seen the new ones, and
 *  so does a "which occurrences?" asked about them. A change to what the preview shows asks for it
 *  again once the fields rest. */
const edit = (
  model: Model,
  changes: Parameters<typeof modifyDraft>[1],
): PanelReturn =>
  whenOpen(model, open => {
    const fields = modifyDraft(open.fields, changes)
    const maybeInput = previewInputOf(fields, open.target)
    const isSameInput = isSamePreviewInput(
      previewInputOf(open.fields, open.target),
      maybeInput,
    )
    const request = isSameInput
      ? model.lastPreviewRequest
      : model.lastPreviewRequest + 1
    // NOTE: a change keeps the dates shown so far while it is asked about (`Refreshing`).
    const preview: PreviewData = Option.match(maybeInput, {
      onNone: () => AsyncData.Idle(),
      onSome: () =>
        isSameInput
          ? open.preview
          : Option.getOrElse(
              AsyncData.revalidateOrLoad(open.preview),
              () => open.preview,
            ),
    })
    return {
      model: modifyFields(model, {
        lastPreviewRequest: () => request,
        panel: () =>
          modifyFields(open, {
            fields: () => fields,
            preview: () => preview,
            maybeOpenRefusal: () => Option.none(),
            saving: saving =>
              Saving.guards.Failed(saving) || Saving.guards.Choosing(saving)
                ? Saving.Idle()
                : saving,
          }),
      }),
      commands:
        isSameInput || Option.isNone(maybeInput)
          ? []
          : [WaitForPreviewPause({ request })],
    }
  })

const modifyRepeat = makeModifyFieldsFor<RepeatFields>()

/** Changes the repeat fields. */
const editRepeat = (
  model: Model,
  changes: Parameters<typeof modifyRepeat>[1],
): UpdateReturn =>
  edit(model, { repeat: repeat => modifyRepeat(repeat, changes) })

/** Asks Rust for the preview of `fields` as request `request`, if they make one. */
const askPreview = (fields: Fields, target: Open['target'], request: number) =>
  Array.fromOption(
    Option.map(previewInputOf(fields, target), input =>
      PreviewRepeat({ ...input, request }),
    ),
  )

/** What the preview asks Rust: the repeat and end with the start as typed. An occurrence of a saved
 *  series counts from the series' own start, from that occurrence on, so its end and its cycle line
 *  up; a repeat after checking off has its one pending start where the panel shows it. */
const PreviewInput = Schema.Struct({
  repeat: Repeat,
  end: EndInput,
  firstDate: Schema.String,
  firstTime: Schema.String,
  from: Schema.NullOr(Schema.String),
})
type PreviewInput = typeof PreviewInput.Type

const isSamePreviewInput = Schema.toEquivalence(Schema.Option(PreviewInput))

/** An untouched repeat previews as saved; a changed one as the fields make it. */
const previewInputOf = (
  fields: Fields,
  target: Open['target'],
): Option.Option<PreviewInput> =>
  fields.repeat.mode === 'none'
    ? Option.none()
    : Option.some({
        ...Option.match(untouchedRepeatOf(fields, target), {
          onNone: () => ({
            repeat: repeatOf(fields.repeat, repeatDateOf(fields)),
            end: endOf(fields.repeat),
          }),
          onSome: ({ repeat, repeatEnd }) => ({ repeat, end: repeatEnd }),
        }),
        ...(Target.guards.Existing(target) &&
        target.occurrence.series &&
        fields.repeat.mode !== 'afterCompleted'
          ? {
              firstDate: target.occurrence.seriesStart.slice(0, 10),
              firstTime: target.occurrence.seriesStart.slice(11, 16),
              from: target.occurrence.key,
            }
          : {
              firstDate: fields.date,
              firstTime: fields.kind === 'timed' ? fields.time : '00:00',
              from: null,
            }),
      })

/** The saved occurrence whose repeat fields are as it opened with: its own repeat and end stand, even
 *  ones the fields cannot show. */
const untouchedRepeatOf = (
  fields: Fields,
  target: Open['target'],
): Option.Option<Occurrence> =>
  Target.guards.Existing(target) &&
  isSameRepeatFields(target.original.repeat, fields.repeat)
    ? Option.some(target.occurrence)
    : Option.none()

/** Shows the preview's answer, if it answers the latest request. */
const settlePreview = (
  model: Model,
  request: number,
  preview: PreviewData,
): UpdateReturn =>
  request === model.lastPreviewRequest
    ? whenOpen(model, open => ({
        model: modifyFields(model, {
          panel: () => modifyFields(open, { preview: () => preview }),
        }),
      }))
    : { model }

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

/** A draft that repeats sends its repeat and end; one that does not leaves them out. */
const inputOf = (fields: Fields): EventInput => ({
  typeId: Option.getOrNull(fields.maybeTypeId),
  title: fields.title,
  when: whenOf(fields),
  completable: fields.completable,
  location: fields.location,
  ...latLonOf(fields),
  description: fields.description,
  ...(fields.repeat.mode === 'none'
    ? {}
    : {
        repeat: repeatOf(fields.repeat, repeatDateOf(fields)),
        end: endOf(fields.repeat),
      }),
})

const changedOrNull = <A>(original: A, value: A): A | null =>
  original === value ? null : value

const isSameRepeat = Schema.toEquivalence(Repeat)
const isSameRepeatFields = Schema.toEquivalence(RepeatFields)
const isSameEnd = Schema.toEquivalence(End)
const isSameLatLon = Schema.toEquivalence(Schema.Option(LatLon))

/** Where the place is, sent only for one picked from the suggestions. */
const latLonOf = (fields: Fields): { locationLatLon?: LatLon } =>
  Option.match(fields.maybeLatLon, {
    onNone: () => ({}),
    onSome: locationLatLon => ({ locationLatLon }),
  })

/** The place goes when its text or where it is changed: picking a suggestion named as the place
 *  typed before adds where it is. */
const placePatchOf = (
  original: Fields,
  fields: Fields,
): Pick<EventPatch, 'location' | 'locationLatLon'> =>
  original.location === fields.location &&
  isSameLatLon(original.maybeLatLon, fields.maybeLatLon)
    ? { location: null }
    : { location: fields.location, ...latLonOf(fields) }

/** The repeat and its end go only when they changed, each on its own. Untouched repeat fields keep
 *  the repeat as saved even when the start moved, so moving one occurrence of "the 2nd Tuesday" does
 *  not rewrite its rule. */
const patchOf = (original: Fields, fields: Fields): EventPatch => {
  const when = whenOf(fields)
  const repeat = repeatOf(fields.repeat, repeatDateOf(fields))
  const end = endOf(fields.repeat)
  const isRepeatKept =
    isSameRepeatFields(original.repeat, fields.repeat) ||
    isSameRepeat(repeatOf(original.repeat, repeatDateOf(original)), repeat)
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
    ...placePatchOf(original, fields),
    description: changedOrNull(original.description, fields.description),
    ...(isRepeatKept ? {} : { repeat }),
    ...(isSameEnd(endOf(original.repeat), end) ? {} : { end }),
  }
}

const isEmptyPatch = (patch: EventPatch): boolean =>
  patch.typeId === null &&
  patch.title === null &&
  patch.when === null &&
  patch.completable === null &&
  patch.location === null &&
  patch.description === null &&
  patch.repeat === undefined &&
  patch.end === undefined
