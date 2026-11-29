import { Option, Result } from 'effect'
import {
  Command,
  click,
  expect,
  given,
  role,
  scene,
  withViewInputs,
} from 'foldkit/scene'
import { modifyFields } from 'foldkit/struct'
import { describe, test } from 'vitest'

import { FocusDrawerControl, LoadHiddenTypes, SetTypeHidden } from './command'
import {
  answer,
  holiday,
  refetchedWeek,
  thursday,
  week,
  weekOf,
  weekShown,
  work,
} from './fixture'
import { Message } from './message'
import { Screen } from './model'
import { update } from './update'
import { view as pageView } from './view'

const view = withViewInputs(pageView, {
  settingsHref: '/settings',
  transferHref: '/import',
  devicesHref: '/devices',
  maybeSync: Option.none(),
})()

const dentistButton = role('button', { name: 'Dentist, 09:00–09:30' })
const holidayButton = role('button', { name: 'Holiday, all day' })

/** The week as Rust lays it out with Work hidden: the dentist (Work) gone, the holiday (Home) kept. */
const weekWithoutWork = {
  ...weekOf('2026-11-23'),
  allDayRows: 1,
  allDay: [{ occurrence: holiday, firstDay: 4, days: 2, row: 0 }],
}

describe('hiding a type', () => {
  test("the eye hides the type's events, dims its row, and shows them again", () => {
    scene(
      { update, view },
      given(weekShown),
      expect(dentistButton).toExist(),
      expect(role('button', { name: 'Rename Work' })).not.toHaveClass(
        'text-muted-foreground',
      ),
      expect(role('button', { name: 'Hide Work' })).toHaveAttr(
        'data-press',
        'down',
      ),
      click(role('button', { name: 'Hide Work' })),
      Command.expectExact(
        SetTypeHidden({ id: work.id, isHidden: true, request: 1 }),
      ),
      expect(role('button', { name: 'Show Work' })).toExist(),
      expect(role('button', { name: 'Hide Work' })).toBeAbsent(),
      expect(role('button', { name: 'Hide Home' })).toExist(),
      expect(role('button', { name: 'Rename Work' })).toHaveClass(
        'text-muted-foreground',
      ),
      expect(role('button', { name: 'Rename Home' })).not.toHaveClass(
        'text-muted-foreground',
      ),
      Command.resolve(
        SetTypeHidden,
        Message.SucceededSetTypeHidden({ request: 1, hidden: [work.id] }),
      ),
      Command.resolveAll(
        answer(thursday, weekWithoutWork, 1),
        ...refetchedWeek.slice(1),
      ),
      expect(dentistButton).toBeAbsent(),
      expect(holidayButton).toExist(),
      click(role('button', { name: 'Show Work' })),
      Command.resolve(
        SetTypeHidden({ id: work.id, isHidden: false, request: 2 }),
        Message.SucceededSetTypeHidden({ request: 2, hidden: [] }),
      ),
      Command.resolveAll(
        answer(thursday, week, 2),
        answer({ view: 'week', date: '2026-12-03' }, weekOf('2026-11-30'), 2),
        answer({ view: 'week', date: '2026-11-19' }, weekOf('2026-11-16'), 2),
      ),
      expect(dentistButton).toExist(),
      expect(role('button', { name: 'Hide Work' })).toExist(),
    )
  })

  test('on a phone the eye is in the drawer', () => {
    scene(
      { update, view },
      given(
        modifyFields(weekShown, {
          screen: () => Screen.Narrow(),
          hiddenTypes: () => [work.id],
        }),
      ),
      click(role('button', { name: 'Calendars' })),
      Command.resolve(
        FocusDrawerControl,
        Message.CompletedFocusDrawerControl(),
      ),
      expect(role('button', { name: 'Show Work' })).toExist(),
    )
  })

  test('a refused change says why under the type', () => {
    scene(
      { update, view },
      given(weekShown),
      click(role('button', { name: 'Hide Work' })),
      Command.resolve(
        SetTypeHidden,
        Message.FailedSetTypeHidden({
          id: work.id,
          request: 1,
          reason: "Couldn't save the setting: disk full",
        }),
      ),
      expect(role('alert')).toHaveText("Couldn't save the setting: disk full"),
      Command.resolve(
        LoadHiddenTypes,
        Message.SettledLoadHiddenTypes({
          request: 2,
          result: Result.succeed([]),
        }),
      ),
      expect(role('button', { name: 'Hide Work' })).toHaveAccessibleDescription(
        "Couldn't save the setting: disk full",
      ),
    )
  })
})
