import { Option } from 'effect'
import { AsyncData } from 'foldkit'
import { makeModifyFieldsFor, modifyFields } from 'foldkit/struct'

import * as LatestRequest from '../../../domain/latestRequest'
import { type Cases, type PanelReturn } from './cases'
import { WaitForPreviewPause } from './command'
import { type Fields, type Model, type PreviewData, Saving } from './model'
import { whenOpen, withoutPicker } from './panel'
import { isSamePreviewInput, previewInputOf } from './preview'
import { type ReminderFields } from './reminder'

export const modifyDraft = makeModifyFieldsFor<Fields>()

/** Changes fields; a refusal shown for the old values goes, since Rust has not seen the new ones, and
 *  so does a "which occurrences?" asked about them. A change to what the preview shows asks for it
 *  again once the fields rest. */
export const edit = (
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
      : LatestRequest.next(model.lastPreviewRequest)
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

const modifyReminder = makeModifyFieldsFor<ReminderFields>()

/** Changes the reminder fields. */
export const editReminder = (
  model: Model,
  changes: Parameters<typeof modifyReminder>[1],
): PanelReturn =>
  edit(model, { reminder: reminder => modifyReminder(reminder, changes) })

/** The panel's plain fields: title, type, timing, reminder, description, checking off. */
export const fieldCases = (model: Model) =>
  ({
    UpdatedTitle: ({ value }) => edit(model, { title: () => value }),
    SelectedType: ({ typeId }) =>
      edit(model, { maybeTypeId: () => Option.some(typeId) }),
    // NOTE: the flick columns go with the fields they belong to: the all-day switch, the reminder's
    // mode and its unit can each take theirs away.
    ToggledAllDay: () =>
      edit(withoutPicker(model), {
        kind: kind => (kind === 'timed' ? 'allDay' : 'timed'),
      }),
    UpdatedDate: ({ value }) => edit(model, { date: () => value }),
    UpdatedTime: ({ value }) => edit(model, { time: () => value }),
    UpdatedDuration: ({ value }) => edit(model, { duration: () => value }),
    UpdatedDays: ({ value }) => edit(model, { days: () => value }),
    SelectedReminderMode: ({ mode }) =>
      editReminder(withoutPicker(model), { mode: () => mode }),
    UpdatedReminderAmount: ({ value }) =>
      editReminder(model, { amount: () => value }),
    SelectedReminderUnit: ({ unit }) =>
      editReminder(withoutPicker(model), { unit: () => unit }),
    UpdatedDescription: ({ value }) =>
      edit(model, { description: () => value }),
    ToggledCompletable: () =>
      edit(model, { completable: completable => !completable }),
  }) satisfies Partial<Cases>
