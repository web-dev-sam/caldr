import { Result } from 'effect'
import {
  Command,
  click,
  expect,
  given,
  label,
  role,
  scene,
  submit,
  text,
  type,
} from 'foldkit/scene'
import { describe, test } from 'vitest'

import { AddCalendar, ListCalendars } from './command'
import { home, work } from './fixture'
import { Message } from './message'
import { Adding, CalendarsData, type Model } from './model'
import { update } from './update'
import { view } from './view'

const withCalendars = (calendars: typeof CalendarsData.schema.Type): Model => ({
  calendars,
  nameInput: '',
  adding: Adding.Idle(),
})

const empty = withCalendars(CalendarsData.Success({ data: [] }))

describe('view', () => {
  test('a list on its way says so', () => {
    scene(
      { update, view },
      given(withCalendars(CalendarsData.Loading())),
      expect(text('Loading…')).toExist(),
    )
  })

  test('an empty list says so', () => {
    scene(
      { update, view },
      given(empty),
      expect(text('No calendars yet.')).toExist(),
    )
  })

  test('a list that failed to load explains why and can be tried again', () => {
    scene(
      { update, view },
      given(withCalendars(CalendarsData.Failure({ error: 'unreachable' }))),
      expect(role('alert')).toContainText('unreachable'),
      click(role('button', { name: 'Try again' })),
      Command.expectExact(ListCalendars()),
      Command.resolve(
        ListCalendars,
        Message.SettledListCalendars({ result: Result.succeed([work]) }),
      ),
      expect(role('listitem')).toHaveText('Work'),
    )
  })

  test('a stale list stays readable beside its error', () => {
    scene(
      { update, view },
      given(
        withCalendars(
          CalendarsData.Stale({ error: 'unreachable', data: [home] }),
        ),
      ),
      expect(role('listitem')).toHaveText('Home'),
      expect(role('alert')).toContainText('unreachable'),
    )
  })

  test('a calendar added through the form appears in the list', () => {
    scene(
      { update, view },
      given(empty),
      type(label('Calendar name'), 'Work'),
      submit(role('form', { name: 'Add a calendar' })),
      expect(role('button', { name: 'Adding…' })).toExist(),
      Command.expectExact(AddCalendar({ name: 'Work' })),
      Command.resolve(AddCalendar, Message.SucceededAddCalendar()),
      Command.resolve(
        ListCalendars,
        Message.SettledListCalendars({ result: Result.succeed([work]) }),
      ),
      expect(role('listitem')).toHaveText('Work'),
      expect(label('Calendar name')).toHaveValue(''),
    )
  })

  test('a refused name shows the reason', () => {
    scene(
      { update, view },
      given(empty),
      submit(role('form', { name: 'Add a calendar' })),
      Command.resolve(
        AddCalendar,
        Message.FailedAddCalendar({ reason: 'Give the calendar a name.' }),
      ),
      expect(role('alert')).toHaveText('Give the calendar a name.'),
    )
  })
})
