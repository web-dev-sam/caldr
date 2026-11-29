import { Option, Result } from 'effect'
import { Command, given, message, model, story } from 'foldkit/story'
import { modifyFields } from 'foldkit/struct'
import { describe, expect, test } from 'vitest'

import { LayOutDraft, LoadHiddenTypes, SetTypeHidden } from './command'
import * as Editor from './editor'
import { AddEvent, FocusOpener, FocusTitle } from './editor/command'
import { Panel } from './editor/model'
import {
  answer,
  dentist,
  home,
  laidOutDraft,
  refetchCommands,
  refetchedWeek,
  thursday,
  week,
  weekOf,
  weekShown,
  work,
} from './fixture'
import { Message } from './message'
import { type Model } from './model'
import { update } from './update'

const openDentist = [
  message(
    Message.ClickedEvent({ occurrence: dentist, elementId: 'event-dentist' }),
  ),
  Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
] as const

const hiding = (...ids: ReadonlyArray<string>): Model =>
  modifyFields(weekShown, { hiddenTypes: () => ids })

const draftTypeId = (model: Model) =>
  Panel.match(model.editor.panel, {
    Closed: () => Option.none<string>(),
    Open: open => open.fields.maybeTypeId,
  })

describe('hiding the type of the event in the panel', () => {
  test('puts away a panel without changes', () => {
    story(
      update,
      given(weekShown),
      ...openDentist,
      message(Message.ClickedTypeVisibility({ id: work.id })),
      Command.resolve(FocusOpener, Editor.Message.CompletedFocusOpener()),
      model(model => {
        expect(Panel.guards.Closed(model.editor.panel)).toBe(true)
      }),
      Command.resolve(
        SetTypeHidden,
        Message.SucceededSetTypeHidden({ request: 1, hidden: [work.id] }),
      ),
      Command.resolveAll(...refetchedWeek),
    )
  })

  test('keeps a panel holding changes, and one on another type', () => {
    story(
      update,
      given(weekShown),
      ...openDentist,
      message(
        Message.GotEditorMessage({
          message: Editor.Message.UpdatedTitle({ value: 'Dentist, moved' }),
        }),
      ),
      message(Message.ClickedTypeVisibility({ id: work.id })),
      model(model => {
        expect(Panel.guards.Open(model.editor.panel)).toBe(true)
      }),
      Command.resolve(
        SetTypeHidden,
        Message.SucceededSetTypeHidden({ request: 1, hidden: [work.id] }),
      ),
      Command.resolveAll(...refetchedWeek),
    )
    story(
      update,
      given(weekShown),
      ...openDentist,
      message(Message.ClickedTypeVisibility({ id: home.id })),
      Command.expectExact(
        SetTypeHidden({ id: home.id, isHidden: true, request: 1 }),
      ),
      model(model => {
        expect(Panel.guards.Open(model.editor.panel)).toBe(true)
      }),
      Command.resolve(
        SetTypeHidden,
        Message.SucceededSetTypeHidden({ request: 1, hidden: [home.id] }),
      ),
      Command.resolveAll(...refetchedWeek),
    )
  })
})

describe('hiding a type', () => {
  test('the eye hides the type at once, then the grids are asked for again once Rust kept it', () => {
    story(
      update,
      given(weekShown),
      message(Message.ClickedTypeVisibility({ id: work.id })),
      Command.expectExact(
        SetTypeHidden({ id: work.id, isHidden: true, request: 1 }),
      ),
      model(model => {
        expect(model.hiddenTypes).toEqual([work.id])
      }),
      Command.resolve(
        SetTypeHidden,
        Message.SucceededSetTypeHidden({ request: 1, hidden: [work.id] }),
      ),
      Command.expectExact(...refetchCommands),
      Command.resolveAll(...refetchedWeek),
      message(Message.ClickedTypeVisibility({ id: work.id })),
      Command.expectExact(
        SetTypeHidden({ id: work.id, isHidden: false, request: 2 }),
      ),
      model(model => {
        expect(model.hiddenTypes).toEqual([])
      }),
      Command.resolve(
        SetTypeHidden,
        Message.SucceededSetTypeHidden({ request: 2, hidden: [] }),
      ),
      Command.resolveAll(
        answer(thursday, week, 2),
        answer({ view: 'week', date: '2026-12-03' }, weekOf('2026-11-30'), 2),
        answer({ view: 'week', date: '2026-11-19' }, weekOf('2026-11-16'), 2),
      ),
    )
  })

  test("an answer overtaken by a later press doesn't undo it, though the grids are read again", () => {
    story(
      update,
      given(modifyFields(weekShown, { hiddenRequest: () => 2 })),
      message(
        Message.SucceededSetTypeHidden({ request: 1, hidden: [work.id] }),
      ),
      model(model => {
        expect(model.hiddenTypes).toEqual([])
      }),
      Command.expectExact(...refetchCommands),
      Command.resolveAll(...refetchedWeek),
    )
  })

  test('a refused change says why under the type, and the eyes show what Rust keeps', () => {
    story(
      update,
      given(weekShown),
      message(Message.ClickedTypeVisibility({ id: work.id })),
      Command.resolve(
        SetTypeHidden,
        Message.FailedSetTypeHidden({
          id: work.id,
          request: 1,
          reason: "Couldn't save the setting: disk full",
        }),
      ),
      Command.expectExact(LoadHiddenTypes({ request: 2 })),
      model(model => {
        expect(model.maybeHideRefusal).toEqual(
          Option.some({
            id: work.id,
            reason: "Couldn't save the setting: disk full",
          }),
        )
      }),
      Command.resolve(
        LoadHiddenTypes,
        Message.SettledLoadHiddenTypes({
          request: 2,
          result: Result.succeed([]),
        }),
      ),
      model(model => {
        expect(model.hiddenTypes).toEqual([])
      }),
      message(Message.ClickedTypeVisibility({ id: work.id })),
      model(model => {
        expect(model.maybeHideRefusal).toEqual(Option.none())
      }),
      Command.resolve(
        SetTypeHidden,
        Message.SucceededSetTypeHidden({ request: 3, hidden: [work.id] }),
      ),
      Command.resolveAll(...refetchedWeek),
    )
  })

  test('the hidden types read at start land', () => {
    story(
      update,
      given(weekShown),
      message(
        Message.SettledLoadHiddenTypes({
          request: 0,
          result: Result.succeed([home.id]),
        }),
      ),
      model(model => {
        expect(model.hiddenTypes).toEqual([home.id])
      }),
    )
  })

  test('a read overtaken by a press, or one that failed, leaves the eyes as they are', () => {
    const pressed = modifyFields(hiding(home.id, work.id), {
      hiddenRequest: () => 1,
    })
    story(
      update,
      given(pressed),
      message(
        Message.SettledLoadHiddenTypes({
          request: 0,
          result: Result.succeed([]),
        }),
      ),
      message(
        Message.SettledLoadHiddenTypes({
          request: 1,
          result: Result.fail("Couldn't read the calendar."),
        }),
      ),
      model(model => {
        expect(model.hiddenTypes).toEqual([home.id, work.id])
      }),
    )
  })

  test('a refusal overtaken by a later press says nothing and reads nothing again', () => {
    story(
      update,
      given(modifyFields(hiding(work.id), { hiddenRequest: () => 2 })),
      message(
        Message.FailedSetTypeHidden({
          id: work.id,
          request: 1,
          reason: "Couldn't save the setting: disk full",
        }),
      ),
      Command.expectNone(),
      model(model => {
        expect(model.maybeHideRefusal).toEqual(Option.none())
        expect(model.hiddenTypes).toEqual([work.id])
      }),
    )
  })
})

describe('a new event and hidden types', () => {
  test('a draft takes the first type shown', () => {
    story(
      update,
      given(hiding(home.id)),
      message(Message.ClickedNewEvent()),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      Command.resolve(LayOutDraft, laidOutDraft(1)),
      model(model => {
        expect(draftTypeId(model)).toEqual(Option.some(work.id))
      }),
    )
  })

  test('with every type hidden, a draft takes the first, and once saved the hidden types are read again', () => {
    story(
      update,
      given(hiding(home.id, work.id)),
      message(Message.ClickedNewEvent()),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      Command.resolve(LayOutDraft, laidOutDraft(1)),
      model(model => {
        expect(draftTypeId(model)).toEqual(Option.some(home.id))
      }),
      message(
        Message.GotEditorMessage({
          message: Editor.Message.UpdatedTitle({ value: 'Lunch' }),
        }),
      ),
      message(
        Message.GotEditorMessage({
          message: Editor.Message.SubmittedEvent(),
        }),
      ),
      Command.resolve(
        AddEvent,
        Editor.Message.SucceededSaveEvent({ request: 1 }),
      ),
      Command.expectHas(LoadHiddenTypes({ request: 1 }), ...refetchCommands),
      Command.resolve(
        LoadHiddenTypes,
        Message.SettledLoadHiddenTypes({
          request: 1,
          result: Result.succeed([work.id]),
        }),
      ),
      model(model => {
        expect(model.hiddenTypes).toEqual([work.id])
      }),
      Command.resolve(FocusOpener, Editor.Message.CompletedFocusOpener()),
      Command.resolveAll(...refetchedWeek),
    )
  })
})
