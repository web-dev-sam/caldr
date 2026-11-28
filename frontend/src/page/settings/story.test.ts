import { Option, Result } from 'effect'
import { Command, given, message, model, story } from 'foldkit/story'
import { describe, expect, test } from 'vitest'

import {
  LoadSettings,
  SetCloseToTray,
  SetMaps,
  SetStartAtLogin,
} from './command'
import { Message } from './message'
import {
  BackupStatusData,
  Change,
  MapsChange,
  type Model,
  SettingsData,
} from './model'
import { init, update } from './update'

const desktop = {
  closeToTray: true,
  startAtLogin: false,
  maps: 'system',
  systemMaps: 'openStreetMap',
  desktop: true,
} as const

const loaded: Model = {
  settings: SettingsData.Success({ data: desktop }),
  closeToTray: Change.Idle(),
  startAtLogin: Change.Idle(),
  maps: MapsChange.Idle(),
  backups: BackupStatusData.Loading(),
}

describe('update', () => {
  test('the page asks Rust for the settings as it opens', () => {
    const opened = init()
    expect(opened.commands?.map(command => command.name)).toEqual([
      'LoadSettings',
      'LoadBackupStatus',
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
          settings: { ...desktop, closeToTray: false, startAtLogin: true },
        }),
      ),
      model(model => {
        expect(model.startAtLogin).toEqual(Change.Idle())
        // A file mended since start: Rust's answer carries the other setting as it now is.
        expect(model.settings).toEqual(
          SettingsData.Success({
            data: { ...desktop, closeToTray: false, startAtLogin: true },
          }),
        )
      }),
    )
  })
})

describe('maps', () => {
  const google = { ...desktop, maps: 'google' } as const
  // Google Maps chosen and on its way to Rust.
  const savingGoogle: Model = {
    ...loaded,
    maps: MapsChange.Saving({ maps: 'google', maybeNext: Option.none() }),
  }

  test('a choice shows while Rust keeps it, then the kept one', () => {
    story(
      update,
      given(loaded),
      message(Message.SelectedMaps({ maps: 'google' })),
      Command.expectExact(SetMaps({ maps: 'google' })),
      model(model => {
        expect(model).toEqual(savingGoogle)
      }),
      Command.resolve(SetMaps, Message.SucceededSetMaps({ settings: google })),
      model(model => {
        expect(model.maps).toEqual(MapsChange.Idle())
        expect(model.settings).toEqual(SettingsData.Success({ data: google }))
      }),
    )
  })

  test('a choice made while one is saved waits for its answer, then goes', () => {
    story(
      update,
      given(savingGoogle),
      message(Message.SelectedMaps({ maps: 'system' })),
      Command.expectNone(),
      model(model => {
        expect(model.maps).toEqual(
          MapsChange.Saving({
            maps: 'google',
            maybeNext: Option.some('system'),
          }),
        )
      }),
      message(Message.SucceededSetMaps({ settings: google })),
      Command.expectExact(SetMaps({ maps: 'system' })),
      model(model => {
        expect(model.maps).toEqual(
          MapsChange.Saving({ maps: 'system', maybeNext: Option.none() }),
        )
        expect(model.settings).toEqual(SettingsData.Success({ data: google }))
      }),
      Command.resolve(SetMaps, Message.SucceededSetMaps({ settings: desktop })),
      model(model => {
        expect(model.maps).toEqual(MapsChange.Idle())
        expect(model.settings).toEqual(SettingsData.Success({ data: desktop }))
      }),
    )
  })

  test('a refused choice with a newer one waiting sends the newer one', () => {
    story(
      update,
      given(savingGoogle),
      message(Message.SelectedMaps({ maps: 'system' })),
      message(Message.FailedSetMaps({ reason: "Couldn't save the setting." })),
      Command.expectExact(SetMaps({ maps: 'system' })),
      model(model => {
        expect(model.maps).toEqual(
          MapsChange.Saving({ maps: 'system', maybeNext: Option.none() }),
        )
      }),
      Command.resolve(SetMaps, Message.SucceededSetMaps({ settings: desktop })),
    )
  })

  test("Rust's refusal shows and the choice stays as Rust keeps it", () => {
    story(
      update,
      given(loaded),
      message(Message.SelectedMaps({ maps: 'google' })),
      Command.resolve(
        SetMaps,
        Message.FailedSetMaps({ reason: "Couldn't save the setting." }),
      ),
      model(model => {
        expect(model.maps).toEqual(
          MapsChange.Failed({ reason: "Couldn't save the setting." }),
        )
        expect(model.settings).toEqual(loaded.settings)
      }),
    )
  })
})
