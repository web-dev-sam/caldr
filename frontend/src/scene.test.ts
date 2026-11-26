import { expect, given, label, role, scene, text, type } from 'foldkit/scene'
import { describe, test } from 'vitest'

import { type Model } from './model'
import { Calendars } from './page'
import { AppRoute } from './route'
import { update } from './update'
import { view } from './view'

const calendars: Calendars.Model = Calendars.init().model

const at = (route: AppRoute): Model => ({ route, calendars })

describe('app', () => {
  test('the root address shows the calendars page', () => {
    scene(
      { update, view },
      given(at(AppRoute.Calendars())),
      expect(role('heading', { name: 'Calendars' })).toExist(),
      type(label('Calendar name'), 'Work'),
      expect(label('Calendar name')).toHaveValue('Work'),
    )
  })

  test('an unknown address offers the way back', () => {
    scene(
      { update, view },
      given(at(AppRoute.NotFound({ path: '/nowhere' }))),
      expect(text('caldr has no page at /nowhere.')).toExist(),
      expect(role('link', { name: 'Back to calendars' })).toHaveAttr(
        'href',
        '/',
      ),
    )
  })
})
