import { Option } from 'effect'
import { expect, given, label, role, scene, text, type } from 'foldkit/scene'
import { describe, test } from 'vitest'

import { type Model } from './model'
import { Calendar } from './page'
import { AppRoute } from './route'
import { update } from './update'
import { view } from './view'

const at = (route: AppRoute): Model => ({
  route,
  calendar: Calendar.init(Option.none()).model,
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
})
