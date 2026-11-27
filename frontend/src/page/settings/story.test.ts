import { Result } from 'effect'
import { Command, given, message, model, story } from 'foldkit/story'
import { describe, expect, test } from 'vitest'

import { LoadSettings, SetCloseToTray, SetStartAtLogin } from './command'
import { Message } from './message'
import { Change, type Model, SettingsData } from './model'
import { init, update } from './update'

const desktop = { closeToTray: true, startAtLogin: false, desktop: true }

const loaded: Model = {
  settings: SettingsData.Success({ data: desktop }),
  closeToTray: Change.Idle(),
  startAtLogin: Change.Idle(),
}

describe('update', () => {
  test('the page asks Rust for the settings as it opens', () => {
    const opened = init()
    expect(opened.commands?.map(command => command.name)).toEqual([
      'LoadSettings',
    ])
    story(
      update,
      given(opened.model),
      message(Message.SettledLoadSettings({ result: Result.succeed(desktop) })),
      model(model => {
        expect(model.settings).toEqual(SettingsData.Success({ data: desktop }))
      }),
    )
  })

  test('settings that fail to load can be asked for again', () => {
    story(
      update,
      given(init().model),
      message(
        Message.SettledLoadSettings({ result: Result.fail('unreachable') }),
      ),
      model(model => {
        expect(model.settings).toEqual(
          SettingsData.Failure({ error: 'unreachable' }),
        )
      }),
      message(Message.ClickedRetryLoadSettings()),
      Command.expectExact(LoadSettings()),
      Command.resolve(
        LoadSettings,
        Message.SettledLoadSettings({ result: Result.succeed(desktop) }),
      ),
      model(model => {
        expect(model.settings).toEqual(SettingsData.Success({ data: desktop }))
      }),
    )
  })

  test('a switch shows the asked state while Rust keeps it, then the kept one', () => {
    story(
      update,
      given(loaded),
      message(Message.ToggledCloseToTray({ isOn: false })),
      Command.expectExact(SetCloseToTray({ isOn: false })),
      model(model => {
        expect(model.closeToTray).toEqual(Change.Saving({ isOn: false }))
      }),
      Command.resolve(
        SetCloseToTray,
        Message.SucceededSetCloseToTray({
          settings: { ...desktop, closeToTray: false },
        }),
      ),
      model(model => {
        expect(model.closeToTray).toEqual(Change.Idle())
        expect(model.settings).toEqual(
          SettingsData.Success({ data: { ...desktop, closeToTray: false } }),
        )
      }),
    )
  })

  test('a switch being saved ignores another toggle', () => {
    const saving: Model = {
      ...loaded,
      closeToTray: Change.Saving({ isOn: false }),
    }
    story(
      update,
      given(saving),
      message(Message.ToggledCloseToTray({ isOn: true })),
      Command.expectNone(),
      model(model => {
        expect(model).toEqual(saving)
      }),
    )
  })

  test('a refused tray change shows why', () => {
    story(
      update,
      given(loaded),
      message(Message.ToggledCloseToTray({ isOn: false })),
      Command.resolve(
        SetCloseToTray,
        Message.FailedSetCloseToTray({ reason: "Couldn't save the setting." }),
      ),
      model(model => {
        expect(model.closeToTray).toEqual(
          Change.Failed({ reason: "Couldn't save the setting." }),
        )
        expect(model.settings).toEqual(loaded.settings)
      }),
    )
  })

  test("Rust's refusal shows and the setting stays as Rust keeps it", () => {
    story(
      update,
      given(loaded),
      message(Message.ToggledStartAtLogin({ isOn: true })),
      Command.expectExact(SetStartAtLogin({ isOn: true })),
      Command.resolve(
        SetStartAtLogin,
        Message.FailedSetStartAtLogin({
          reason: "Couldn't change start at login.",
        }),
      ),
      model(model => {
        expect(model.startAtLogin).toEqual(
          Change.Failed({ reason: "Couldn't change start at login." }),
        )
        expect(model.settings).toEqual(loaded.settings)
      }),
      message(Message.ToggledStartAtLogin({ isOn: true })),
      Command.expectExact(SetStartAtLogin({ isOn: true })),
      Command.resolve(
        SetStartAtLogin,
        Message.SucceededSetStartAtLogin({
          settings: { closeToTray: false, startAtLogin: true, desktop: true },
        }),
      ),
      model(model => {
        expect(model.startAtLogin).toEqual(Change.Idle())
        // A file mended since start: Rust's answer carries the other setting as it now is.
        expect(model.settings).toEqual(
          SettingsData.Success({
            data: { closeToTray: false, startAtLogin: true, desktop: true },
          }),
        )
      }),
    )
  })
})
