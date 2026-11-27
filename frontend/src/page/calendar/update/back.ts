import { Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import * as Editor from '../editor'
import { Message } from '../message'
import { Drawer, type Model, ScopePrompt } from '../model'
import { type Cases } from './cases'
import { cancelScope } from './scope'
import { stepBackInSidebar } from './sidebar'

/** Android's Back puts away what is on top, one step a press, as Escape does: the drawer (or its rename
 *  field or palette first), else the panel (its suggestions or "which occurrences?" choice first),
 *  else the grid's "which occurrences?" question. With none of them open nobody listens, and Back is
 *  the system's again. */
export const backCases = (model: Model) =>
  ({
    PressedBack: () =>
      Drawer.guards.Open(model.drawer)
        ? stepBackInSidebar(model)
        : Editor.Panel.guards.Open(model.editor.panel)
          ? Update.foldChildInit(Editor.stepBack(model.editor), {
              toParentModel: nextEditor =>
                modifyFields(model, { editor: () => nextEditor }),
              toParentMessage: message => Message.GotEditorMessage({ message }),
            })
          : ScopePrompt.guards.None(model.scopePrompt)
            ? { model }
            : cancelScope(model),
  }) satisfies Partial<Cases>
