import { Option } from 'effect'
import {
  expect,
  given,
  label,
  role,
  scene,
  text,
  type,
  within,
} from 'foldkit/scene'
import { describe, test } from 'vitest'

import { type Model } from './model'
import { Calendar, Settings } from './page'
import { AppRoute } from './route'
import { update } from './update'
import { view } from './view'

const at = (route: AppRoute): Model => ({
  route,
  calendar: Calendar.init(Option.none()).model,
  settings: Settings.init().model,
})

describe('app', () => {
  test('the root address shows the calendar with its types and its controls', () => {
    scene(
      { update, view },
      given(at(AppRoute.Home())),
      expect(role('heading', { name: 'Types' })).toExist(),
      expect(role('button', { name: 'Today' })).toExist(),
      expect(role('button', { name: 'New event' })).toExist(),
      type(label('New type name'), 'Work'),
      expect(label('New type name')).toHaveValue('Work'),
    )
  })

  test('the calendar links to the settings page from the foot of its sidebar', () => {
    scene(
      { update, view },
      given(at(AppRoute.Home())),
      expect(
        within(
          role('complementary', { name: 'Types' }),
          role('link', { name: 'Settings' }),
        ),
      ).toHaveAttr('href', '/settings'),
    )
  })

  test('an unknown address offers the way back', () => {
    scene(
      { update, view },
      given(at(AppRoute.NotFound({ path: '/nowhere' }))),
      expect(text('caldr has no page at /nowhere.')).toExist(),
      expect(role('link', { name: 'Back to the calendar' })).toHaveAttr(
        'href',
        '/',
      ),
    )
  })

  test('the settings address shows the settings page, not the calendar', () => {
    scene(
      { update, view },
      given(at(AppRoute.Settings())),
      expect(role('heading', { name: 'Settings' })).toExist(),
      expect(role('link', { name: 'Calendar' })).toHaveAttr('href', '/'),
      expect(role('button', { name: 'New event' })).not.toExist(),
    )
  })
})
