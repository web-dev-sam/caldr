import { type Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import * as TimePicker from '@/components/timePicker'

import { type PanelReturn, type UpdateReturn } from './cases'
import { FocusOpener } from './command'
import { type Message } from './message'
import { type Model, type Open, Panel } from './model'
import { isEmptyPatch, patchOf } from './patch'

export const whenOpen = <Return extends UpdateReturn>(
  model: Model,
  onOpen: (open: Open) => Return,
): Return | PanelReturn =>
  Panel.match(model.panel, {
    Closed: () => ({ model }),
    Open: onOpen,
  })

/** The panel with its flick columns put away: by Back, or as the field they belong to goes. */
export const withoutPicker = (model: Model): Model =>
  modifyFields(model, {
    panel: panel =>
      Panel.guards.Open(panel)
        ? modifyFields(panel, { timePicker: () => TimePicker.idle })
        : panel,
  })

/** Puts the panel away and gives focus back to the control that opened it. */
export const close = (model: Model): Update.Return<Model, Message> =>
  Panel.match(model.panel, {
    Closed: () => ({ model }),
    Open: ({ opener }) => ({
      model: modifyFields(model, { panel: () => Panel.Closed() }),
      commands: [FocusOpener({ elementId: opener })],
    }),
  })

/** Whether the panel holds changes: a draft changed since it opened, or an event whose save would
 *  change something. */
export const holdsChanges = (model: Model): boolean =>
  Panel.match(model.panel, {
    Closed: () => false,
    Open: open => !isEmptyPatch(patchOf(open.target.original, open.fields)),
  })

/** Puts the panel away if it holds no changes. With changes it stays; Discard or Back put it away. */
export const closeUnchanged = (model: Model): Update.Return<Model, Message> =>
  holdsChanges(model) ? { model } : close(model)
