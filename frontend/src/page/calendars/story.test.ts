import { Result } from 'effect'
import { Command, given, message, model, story } from 'foldkit/story'
import { modifyFields } from 'foldkit/struct'
import { describe, expect, test } from 'vitest'

import { AddCalendar, ListCalendars } from './command'
import { home, work } from './fixture'
import { Message } from './message'
import { Adding, CalendarsData, type Model } from './model'
import { init, update } from './update'

const loaded = (nameInput: string): Model => ({
  calendars: CalendarsData.Success({ data: [home] }),
  nameInput,
  adding: Adding.Idle(),
})

describe('update', () => {
  test('the page asks Rust for the calendars as it opens', () => {
    const opened = init()
    expect(opened.commands?.map(command => command.name)).toEqual([
      'ListCalendars',
    ])
    story(
      update,
      given(opened.model),
      message(Message.SettledListCalendars({ result: Result.succeed([work]) })),
      model(model => {
        expect(model.calendars).toEqual(CalendarsData.Success({ data: [work] }))
      }),
    )
  })

  test('a list that fails to load can be asked for again', () => {
    story(
      update,
      given(init().model),
      message(
        Message.SettledListCalendars({ result: Result.fail('unreachable') }),
      ),
      model(model => {
        expect(model.calendars).toEqual(
          CalendarsData.Failure({ error: 'unreachable' }),
        )
      }),
      message(Message.ClickedRetryListCalendars()),
      Command.expectExact(ListCalendars()),
      Command.resolve(
        ListCalendars,
        Message.SettledListCalendars({ result: Result.succeed([work]) }),
      ),
      model(model => {
        expect(model.calendars).toEqual(CalendarsData.Success({ data: [work] }))
      }),
    )
  })

  test('adding a calendar clears the field and reloads the list, keeping it on screen', () => {
    story(
      update,
      given(loaded('Work')),
      message(Message.SubmittedNewCalendar()),
      model(model => {
        expect(model.adding).toEqual(Adding.Saving())
      }),
      Command.resolve(AddCalendar, Message.SucceededAddCalendar()),
      model(model => {
        expect(model.nameInput).toBe('')
        expect(model.adding).toEqual(Adding.Idle())
        expect(model.calendars).toEqual(
          CalendarsData.Refreshing({ data: [home] }),
        )
      }),
      Command.resolve(
        ListCalendars,
        Message.SettledListCalendars({ result: Result.succeed([home, work]) }),
      ),
      model(model => {
        expect(model.calendars).toEqual(
          CalendarsData.Success({ data: [home, work] }),
        )
      }),
    )
  })

  test('a reload that fails keeps the loaded list beside the error', () => {
    story(
      update,
      given(loaded('Work')),
      message(Message.SubmittedNewCalendar()),
      Command.resolve(AddCalendar, Message.SucceededAddCalendar()),
      Command.resolve(
        ListCalendars,
        Message.SettledListCalendars({ result: Result.fail('unreachable') }),
      ),
      model(model => {
        expect(model.calendars).toEqual(
          CalendarsData.Stale({ error: 'unreachable', data: [home] }),
        )
      }),
    )
  })

  test('a second submit while one is saving sends nothing', () => {
    story(
      update,
      given(modifyFields(loaded('Work'), { adding: () => Adding.Saving() })),
      message(Message.SubmittedNewCalendar()),
      Command.expectNone(),
    )
  })

  test('a refusal stays shown until the name changes', () => {
    story(
      update,
      given(loaded('')),
      message(Message.SubmittedNewCalendar()),
      Command.resolve(
        AddCalendar,
        Message.FailedAddCalendar({ reason: 'Give the calendar a name.' }),
      ),
      model(model => {
        expect(model.adding).toEqual(
          Adding.Failed({ reason: 'Give the calendar a name.' }),
        )
      }),
      message(Message.UpdatedNameInput({ value: 'W' })),
      model(model => {
        expect(model.adding).toEqual(Adding.Idle())
      }),
    )
  })
})
