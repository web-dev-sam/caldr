import { Option, Result } from 'effect'
import { Command, given, message, model, story } from 'foldkit/story'
import { modifyFields } from 'foldkit/struct'
import { describe, expect, test } from 'vitest'

import { FindOccurrence, ListTypes } from './command'
import * as Editor from './editor'
import { FocusPanelControl, FocusTitle, saveButtonId } from './editor/command'
import { Panel, Saving } from './editor/model'
import {
  answer,
  dentist,
  home,
  refetchCommands,
  thursday,
  week,
  weekOf,
  weekShown,
  work,
} from './fixture'
import { Message } from './message'
import { GridData, type Model } from './model'
import { update } from './update'

const dentistBlockId = `event-${dentist.eventId}-3`

const editorMessage = (message: Editor.Message) =>
  Message.GotEditorMessage({ message })

const openPanel = (model: Model) =>
  Panel.match(model.editor.panel, {
    Closed: () => {
      throw new Error('the panel is closed')
    },
    Open: open => open,
  })

/** The week after another device's `generation`th change: Thursday's week as `thursdayWeek`, its
 *  neighbours empty. */
const refetched = (thursdayWeek: typeof week, generation = 1) =>
  Command.resolveAll(
    answer(thursday, thursdayWeek, generation),
    answer(
      { view: 'week', date: '2026-12-03' },
      weekOf('2026-11-30'),
      generation,
    ),
    answer(
      { view: 'week', date: '2026-11-19' },
      weekOf('2026-11-16'),
      generation,
    ),
  )

const typesListed = Command.resolve(
  ListTypes,
  Message.SettledListTypes({ result: Result.succeed([home, work]) }),
)

/** The dentist open in the panel, its length edited here to 45 minutes. */
const editingDentist = [
  message(
    Message.ClickedEvent({ occurrence: dentist, elementId: dentistBlockId }),
  ),
  Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
  message(editorMessage(Editor.Message.UpdatedDuration({ value: '45' }))),
] as const

describe('changes from another device', () => {
  test('the types and the days around are asked for again, and the open panel stays as it was', () => {
    story(
      update,
      given(weekShown),
      ...editingDentist,
      message(Message.ChangedCalendarElsewhere()),
      Command.expectExact(ListTypes(), ...refetchCommands),
      model(model => {
        const open = openPanel(model)
        expect(open.fields.duration).toBe('45')
        expect(open.elsewhere).toBe('unchanged')
        expect(model.cache).toEqual([])
      }),
      typesListed,
      refetched(week),
      model(model => {
        const open = openPanel(model)
        expect(open.fields.duration).toBe('45')
        expect(open.elsewhere).toBe('unchanged')
        expect(model.maybeElsewhereCheck).toEqual(Option.none())
      }),
    )
  })

  test('an event the other device changed keeps the edits made here; the other fields follow', () => {
    const changed = {
      ...dentist,
      title: 'Dentist, Dr Smit',
      description: 'Bring the card and the letter',
    }
    story(
      update,
      given(weekShown),
      ...editingDentist,
      message(Message.ChangedCalendarElsewhere()),
      typesListed,
      refetched({
        ...week,
        timed: week.timed.map(block => ({ ...block, occurrence: changed })),
      }),
      model(model => {
        const open = openPanel(model)
        expect(open.fields).toMatchObject({
          title: 'Dentist, Dr Smit',
          description: 'Bring the card and the letter',
          duration: '45',
        })
        expect(open.elsewhere).toBe('changed')
        expect(open.target).toMatchObject({ occurrence: changed })
      }),
    )
  })
  test('an event the other device deleted stays open with the edits made here, and says so', () => {
    story(
      update,
      given(weekShown),
      ...editingDentist,
      message(Message.ChangedCalendarElsewhere()),
      typesListed,
      refetched({ ...week, timed: [] }),
      Command.expectExact(FindOccurrence({ occurrence: dentist })),
      Command.resolve(
        FindOccurrence,
        Message.SettledFindOccurrence({
          occurrence: dentist,
          result: Result.succeed({ kind: 'deleted' }),
        }),
      ),
      model(model => {
        const open = openPanel(model)
        expect(open.fields.duration).toBe('45')
        expect(open.fields.title).toBe('Dentist')
        expect(open.elsewhere).toBe('deleted')
      }),
    )
  })

  test('an event the other device moved to another week follows there; a time edited here stays', () => {
    const moved = {
      ...dentist,
      when: { ...dentist.when, start: '2026-12-08T09:00:00' },
      start: '2026-12-08T09:00:00',
      seriesStart: '2026-12-08T09:00:00',
      end: '2026-12-08T09:30:00',
    }
    story(
      update,
      given(weekShown),
      ...editingDentist,
      message(Message.ChangedCalendarElsewhere()),
      typesListed,
      refetched({ ...week, timed: [] }),
      Command.resolve(
        FindOccurrence,
        Message.SettledFindOccurrence({
          occurrence: dentist,
          result: Result.succeed({ kind: 'shown', occurrence: moved }),
        }),
      ),
      model(model => {
        const open = openPanel(model)
        expect(open.fields).toMatchObject({
          date: '2026-12-08',
          duration: '45',
        })
        expect(open.elsewhere).toBe('changed')
        expect(open.target).toMatchObject({ occurrence: moved })
      }),
    )
  })

  test('a delete undone on the other device takes the note away again', () => {
    story(
      update,
      given(weekShown),
      ...editingDentist,
      message(Message.ChangedCalendarElsewhere()),
      typesListed,
      refetched({ ...week, timed: [] }),
      Command.resolve(
        FindOccurrence,
        Message.SettledFindOccurrence({
          occurrence: dentist,
          result: Result.succeed({ kind: 'deleted' }),
        }),
      ),
      message(Message.ChangedCalendarElsewhere()),
      typesListed,
      refetched(week, 2),
      model(model => {
        const open = openPanel(model)
        expect(open.elsewhere).toBe('unchanged')
        expect(open.fields.duration).toBe('45')
      }),
    )
  })

  test('a change arriving while "which occurrences?" is asked puts the question away and focus on Save', () => {
    const changed = { ...dentist, title: 'Dentist, Dr Smit' }
    const opened = Editor.openExisting(
      weekShown.editor,
      dentist,
      'Europe/Amsterdam',
      dentistBlockId,
      false,
    ).model
    const asking: Model = modifyFields(weekShown, {
      editor: () =>
        modifyFields(opened, {
          panel: panel =>
            Panel.guards.Open(panel)
              ? modifyFields(panel, {
                  saving: () =>
                    Saving.Choosing({
                      action: 'save',
                      scopes: ['this', 'all'],
                    }),
                })
              : panel,
        }),
    })
    story(
      update,
      given(asking),
      message(Message.ChangedCalendarElsewhere()),
      typesListed,
      refetched({
        ...week,
        timed: week.timed.map(block => ({ ...block, occurrence: changed })),
      }),
      Command.expectExact(FocusPanelControl({ elementId: saveButtonId })),
      Command.resolve(
        FocusPanelControl,
        Editor.Message.CompletedFocusPanelControl(),
      ),
      model(model => {
        const open = openPanel(model)
        expect(open.elsewhere).toBe('changed')
        expect(open.fields.title).toBe('Dentist, Dr Smit')
        expect(open.saving).toEqual(Saving.Idle())
      }),
    )
  })

  test('with the panel closed, the days are asked for again and nothing waits for them', () => {
    story(
      update,
      given(weekShown),
      message(Message.ChangedCalendarElsewhere()),
      Command.expectExact(ListTypes(), ...refetchCommands),
      model(model => {
        expect(model.maybeElsewhereCheck).toEqual(Option.none())
      }),
      typesListed,
      refetched(week),
    )
  })

  test('active hours changed on another device move the band; the scroll stays where the person left it', () => {
    const earlier = { startMinute: 390, endMinute: 1320 }
    story(
      update,
      given(weekShown),
      message(Message.ChangedCalendarElsewhere()),
      typesListed,
      refetched({ ...week, activeHours: earlier }),
      Command.expectNone(),
      model(model => {
        expect(model.grid).toEqual(
          GridData.Success({ data: { ...week, activeHours: earlier } }),
        )
      }),
    )
  })
})
