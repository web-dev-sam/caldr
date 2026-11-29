import { Array } from 'effect'

import * as TimePicker from '@/components/timePicker'

import { type ExpectNone, type HandledTwice } from '../handledOnce'
import { type Cases, type PanelReturn, type UpdateReturn } from './cases'
import { fieldCases } from './fields'
import { Message } from './message'
import { type Model, Panel, PlaceList, Saving } from './model'
import { openOutsideCases } from './openOutside'
import { close, withoutPicker } from './panel'
import { pickerCases } from './picker'
import { hidePlaces, placeCases } from './places'
import { previewCases } from './preview'
import { repeatCases } from './repeatUpdate'
import { cancelChoice, saveCases } from './save'

// UPDATE

/** Escape, or Android's Back: puts away flick columns, else a list of suggestions (a note shown alone
 *  does not hold it back), else the "which occurrences?" choice, else the panel. */
export const stepBack = (model: Model): PanelReturn =>
  Panel.guards.Open(model.panel) &&
  TimePicker.Model.guards.Picking(model.panel.timePicker)
    ? { model: withoutPicker(model) }
    : Panel.guards.Open(model.panel) &&
        PlaceList.guards.Shown(model.panel.places) &&
        Array.isReadonlyArrayNonEmpty(model.panel.places.suggestions)
      ? hidePlaces(model)
      : Panel.guards.Open(model.panel) &&
          Saving.guards.Choosing(model.panel.saving)
        ? cancelChoice(model)
        : close(model)

/** What belongs to the whole panel: Escape, Discard, the focus moves. */
const panelCases = (model: Model) =>
  ({
    PressedEscape: () => stepBack(model),

    ClickedDiscard: () => close(model),

    CompletedFocusTitle: () => ({ model }),
    CompletedFocusOpener: () => ({ model }),
  }) satisfies Partial<Cases>

/** Each concern of the panel handles its own Messages, in the module named after it. */
export const update = (model: Model, message: Message) =>
  Message.match<UpdateReturn>(message, {
    ...fieldCases(model),
    ...placeCases(model),
    ...openOutsideCases(model),
    ...repeatCases(model),
    ...previewCases(model),
    ...saveCases(model),
    ...panelCases(model),
    ...pickerCases(model),
  })

type _HandledOnce = ExpectNone<
  HandledTwice<
    [
      ReturnType<typeof fieldCases>,
      ReturnType<typeof placeCases>,
      ReturnType<typeof openOutsideCases>,
      ReturnType<typeof repeatCases>,
      ReturnType<typeof previewCases>,
      ReturnType<typeof saveCases>,
      ReturnType<typeof panelCases>,
      ReturnType<typeof pickerCases>,
    ]
  >
>
