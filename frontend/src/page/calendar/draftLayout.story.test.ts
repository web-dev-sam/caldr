import { Array, Option, Result } from 'effect'
import { Command, given, message, model, story } from 'foldkit/story'
import { modifyFields } from 'foldkit/struct'
import { describe, expect, test } from 'vitest'

import { LayOutDraft, newEventButtonId } from './command'
import * as Editor from './editor'
import { FocusOpener, FocusTitle } from './editor/command'
import {
  day,
  emptyGrid,
  laidOutDraft,
  thursday,
  week,
  weekShown,
} from './fixture'
import { Message } from './message'
import { GridData } from './model'
import { changedPlace, update } from './update'

const editorMessage = (message: Editor.Message) =>
  Message.GotEditorMessage({ message })

/** Three answers told apart by their previous week. */
const first = { ...week, previous: '2026-11-01' }
const second = { ...week, previous: '2026-11-02' }
const late = { ...emptyGrid('week', '2026-11-23', 7), previous: '2026-11-03' }

describe('the layout of a draft', () => {
  test('only the answer to the latest request lands; a refusal or a late answer leaves the last one', () => {
    story(
      update,
      given(weekShown),
      message(Message.ClickedNewEvent()),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      Command.resolve(LayOutDraft, laidOutDraft(1, first)),
      model(model => {
        expect(model.draftLayout.maybeLaid).toEqual(Option.some(first))
      }),
      message(editorMessage(Editor.Message.UpdatedTime({ value: '11:00' }))),
      Command.resolve(LayOutDraft, laidOutDraft(2, second)),
      message(laidOutDraft(1, late)),
      model(model => {
        expect(model.draftLayout.maybeLaid).toEqual(Option.some(second))
      }),
      message(editorMessage(Editor.Message.UpdatedDuration({ value: '0' }))),
      Command.resolve(
        LayOutDraft,
        Message.SettledLayOutDraft({
          request: 3,
          result: Result.fail('An event lasts at least a minute.'),
        }),
      ),
      model(model => {
        expect(model.draftLayout.maybeLaid).toEqual(Option.some(second))
      }),
    )
  })

  test('closing the panel drops the layout, and an answer still on its way stays dropped', () => {
    story(
      update,
      given(weekShown),
      message(Message.ClickedNewEvent()),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      Command.resolve(LayOutDraft, laidOutDraft(1, first)),
      message(editorMessage(Editor.Message.PressedEscape())),
      Command.resolve(
        FocusOpener({ elementId: newEventButtonId }),
        Editor.Message.CompletedFocusOpener(),
      ),
      model(model => {
        expect(model.draftLayout.maybeLaid).toEqual(Option.none())
        expect(model.draftLayout.maybeAsked).toEqual(Option.none())
      }),
      message(laidOutDraft(1, late)),
      model(model => {
        expect(model.draftLayout.maybeLaid).toEqual(Option.none())
      }),
    )
  })

  test('back to a place already read, the draft is laid out for the grid now on screen', () => {
    const dayShown = modifyFields(weekShown, {
      maybePlace: () =>
        Option.some({ view: 'day' as const, date: '2026-11-26' }),
      grid: () => GridData.Success({ data: day }),
      cache: () => [week, day],
    })
    const opened = update(dayShown, Message.ClickedNewEvent())
    const back = changedPlace(opened.model, Option.some(thursday))
    expect(back.model.grid).toEqual(GridData.Success({ data: week }))
    expect(
      Array.filter(
        back.commands ?? [],
        command => command.name === LayOutDraft.name,
      ),
    ).toMatchObject([
      {
        args: {
          ask: { view: 'week', date: '2026-11-23', generation: 0 },
          request: 2,
        },
      },
    ])
  })
})
