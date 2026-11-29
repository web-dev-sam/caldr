import { Option } from 'effect'
import { AsyncData, type Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import * as TimePicker from '@/components/timePicker'

import { type Occurrence, type WhenInput } from '../../../backend'
import * as LatestRequest from '../../../domain/latestRequest'
import { type Undo, isDeletedBy, isSameOccurrence } from '../series'
import { dateOf, defaultStartTime, timeOf } from '../time'
import { FocusPanelControl, FocusTitle, eventPanelId } from './command'
import { modifyDraft } from './fields'
import { type Message } from './message'
import {
  type Fields,
  type Kind,
  type Model,
  type Open,
  Panel,
  PlaceList,
  Saving,
  Target,
} from './model'
import { askPreview, previewInputOf } from './preview'
import { followType, reminderFieldsOf } from './reminder'
import { noRepeat, repeatFieldsOf } from './repeat'

/** New events last 20 minutes. */
export const newEventMinutes = 20

export const closed: Model = {
  panel: Panel.Closed(),
  lastSaveRequest: LatestRequest.none,
  lastPreviewRequest: LatestRequest.none,
  lastPlaceRequest: LatestRequest.none,
}

/** Opens the panel with focus on the title (unless `focus` moves it elsewhere) and, for a series, its
 *  preview asked for at once. A new panel takes a new preview number, so an answer meant for one
 *  closed since is dropped. */
const open = (
  model: Model,
  panel: Omit<
    Open,
    | '_tag'
    | 'preview'
    | 'places'
    | 'maybeOpenRefusal'
    | 'elsewhere'
    | 'timePicker'
  >,
  focus: Update.Commands<Message> = [FocusTitle()],
): Update.Return<Model, Message> => {
  const request = LatestRequest.next(model.lastPreviewRequest)
  const maybeInput = previewInputOf(panel.fields, panel.target)
  return {
    model: modifyFields(model, {
      lastPreviewRequest: () => request,
      lastPlaceRequest: LatestRequest.next,
      panel: () =>
        Panel.Open({
          ...panel,
          preview: Option.match(maybeInput, {
            onNone: () => AsyncData.Idle(),
            onSome: () => AsyncData.Loading(),
          }),
          places: PlaceList.Hidden(),
          maybeOpenRefusal: Option.none(),
          elsewhere: 'unchanged',
          timePicker: TimePicker.idle,
        }),
    }),
    commands: [...focus, ...askPreview(panel.fields, panel.target, request)],
  }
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
): Update.Return<Model, Message> => {
  const fields: Fields = {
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
    reminder: followType,
    maybeSeriesStart: Option.none(),
  }
  return open(model, {
    target: Target.New({ original: fields }),
    fields,
    saving: Saving.Idle(),
    opener: draft.opener,
  })
}

/** The panel's fields for a saved occurrence, as it is set: on its own zone's clock. */
export const fieldsOf = (occurrence: Occurrence, homeZone: string): Fields => {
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
    reminder: reminderFieldsOf(occurrence.reminder),
    repeat: repeatFieldsOf(
      occurrence.repeat,
      occurrence.repeatEnd,
      dateOf(occurrence.seriesStart),
    ),
    maybeSeriesStart: Option.liftPredicate(
      dateOf(occurrence.seriesStart),
      () => occurrence.series,
    ),
  }
  const { when } = occurrence
  return when.kind === 'timed'
    ? {
        ...common,
        kind: 'timed',
        date: dateOf(when.start),
        time: timeOf(when.start),
        duration: String(when.duration),
        days: '1',
        zone: when.zone,
      }
    : {
        ...common,
        kind: 'allDay',
        date: when.start,
        time: defaultStartTime,
        duration: String(newEventMinutes),
        days: String(when.days),
        zone: homeZone,
      }
}

/** A saved event's occurrence, as it is set: on its own zone's clock. In the bottom sheet of a
 *  phone-narrow window (`isSheet`) focus goes to the panel rather than the title, so no on-screen
 *  keyboard comes up over an event opened to be read. */
export const openExisting = (
  model: Model,
  occurrence: Occurrence,
  homeZone: string,
  opener: string,
  isSheet: boolean,
): Update.Return<Model, Message> => {
  const fields = fieldsOf(occurrence, homeZone)
  return open(
    model,
    {
      target: Target.Existing({ occurrence, original: fields }),
      fields,
      saving: Saving.Idle(),
      opener,
    },
    isSheet ? [FocusPanelControl({ elementId: eventPanelId })] : [FocusTitle()],
  )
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
