import { Result } from 'effect'
import {
  Command,
  click,
  expect,
  given,
  role,
  scene,
  text,
  withViewInputs,
} from 'foldkit/scene'
import { describe, test } from 'vitest'

import { Switch } from '@foldkit/ui'

import { LoadSettings, SetCloseToTray, SetStartAtLogin } from './command'
import { Message } from './message'
import { Change, type Model, SettingsData } from './model'
import { update } from './update'
import { view } from './view'

const sceneView = withViewInputs(view, { calendarHref: '/' })()

const desktop = { closeToTray: true, startAtLogin: false, desktop: true }

const showing = (settings: typeof SettingsData.schema.Type): Model => ({
  settings,
  closeToTray: Change.Idle(),
  startAtLogin: Change.Idle(),
})

const trayName = 'Keep caldr in the tray when the window is closed'
const loginName = 'Start caldr at login'

describe('view', () => {
  test('a desktop shows the tray and login switches as Rust keeps them', () => {
    scene(
      { update, view: sceneView },
      given(showing(SettingsData.Success({ data: desktop }))),
      expect(role('heading', { name: 'Settings' })).toExist(),
      expect(role('link', { name: 'Calendar' })).toHaveAttr('href', '/'),
      expect(role('switch', { name: trayName })).toHaveAttr(
        'aria-checked',
        'true',
      ),
      expect(role('switch', { name: loginName })).toHaveAttr(
        'aria-checked',
        'false',
      ),
    )
  })

  test('turning a switch off keeps caldr from staying in the tray', () => {
    scene(
      { update, view: sceneView },
      given(showing(SettingsData.Success({ data: desktop }))),
      click(role('switch', { name: trayName })),
      Command.expectExact(SetCloseToTray({ isOn: false })),
      expect(role('switch', { name: trayName })).toHaveAttr(
        'aria-checked',
        'false',
      ),
      expect(role('switch', { name: trayName })).toHaveAttr(
        'aria-readonly',
        'true',
      ),
      Command.resolve(
        SetCloseToTray,
        Message.SucceededSetCloseToTray({
          settings: { ...desktop, closeToTray: false },
        }),
      ),
      expect(role('switch', { name: trayName })).toHaveAttr(
        'aria-checked',
        'false',
      ),
    )
  })

  test('a refused change explains why, with the switch back as it was', () => {
    scene(
      { update, view: sceneView },
      given(showing(SettingsData.Success({ data: desktop }))),
      click(role('switch', { name: loginName })),
      Command.resolve(
        SetStartAtLogin,
        Message.FailedSetStartAtLogin({
          reason: "Couldn't change start at login.",
        }),
      ),
      expect(role('alert')).toHaveText("Couldn't change start at login."),
      expect(role('switch', { name: loginName })).toHaveAttr(
        'aria-describedby',
        Switch.descriptionId('start-at-login'),
      ),
      expect(role('switch', { name: loginName })).toHaveAttr(
        'aria-checked',
        'false',
      ),
    )
  })

  test('a phone shows neither switch and says there is nothing to set', () => {
    scene(
      { update, view: sceneView },
      given(
        showing(
          SettingsData.Success({
            data: { closeToTray: true, startAtLogin: false, desktop: false },
          }),
        ),
      ),
      expect(role('heading', { name: 'Settings' })).toExist(),
      expect(role('link', { name: 'Calendar' })).toExist(),
      expect(role('switch')).not.toExist(),
      expect(text('Nothing to set on this device yet.')).toExist(),
    )
  })

  test('settings that failed to load explain why and can be asked for again', () => {
    scene(
      { update, view: sceneView },
      given(showing(SettingsData.Failure({ error: 'unreachable' }))),
      expect(role('alert')).toHaveText('unreachable'),
      click(role('button', { name: 'Try again' })),
      Command.expectExact(LoadSettings()),
      Command.resolve(
        LoadSettings,
        Message.SettledLoadSettings({ result: Result.succeed(desktop) }),
      ),
      expect(role('switch', { name: trayName })).toExist(),
    )
  })
})
