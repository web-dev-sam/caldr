import { expect, given, label, role, scene, text, type } from 'foldkit/scene'
import { describe, test } from 'vitest'

import { type Model } from './model'
import { Calendar } from './page'
import { AppRoute } from './route'
import { update } from './update'
import { view } from './view'

const calendar: Calendar.Model = Calendar.init().model

const at = (route: AppRoute): Model => ({ route, calendar })

describe('app', () => {
  test('the root address shows the calendar with its types', () => {
    scene(
      { update, view },
      given(at(AppRoute.Calendar())),
      expect(role('heading', { name: 'Types' })).toExist(),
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
