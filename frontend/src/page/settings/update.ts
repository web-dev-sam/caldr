import { AsyncData, Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import { LoadSettings, SetCloseToTray, SetStartAtLogin } from './command'
import { Message } from './message'
import { Change, type Model, SettingsData } from './model'

type UpdateReturn = Update.Return<Model, Message>

// INIT

/** Opens the page and asks Rust for this device's settings. */
export const init = (): UpdateReturn => ({
  model: {
    settings: SettingsData.Loading(),
    closeToTray: Change.Idle(),
    startAtLogin: Change.Idle(),
  },
  commands: [LoadSettings()],
})

// UPDATE

export const update = (model: Model, message: Message) =>
  Message.match<UpdateReturn>(message, {
    SettledLoadSettings: ({ result }) => ({
      model: modifyFields(model, { settings: AsyncData.settle(result) }),
    }),

    ClickedRetryLoadSettings: () => ({
      model: modifyFields(model, { settings: () => SettingsData.Loading() }),
      commands: [LoadSettings()],
    }),

    ToggledCloseToTray: ({ isOn }) =>
      Change.guards.Saving(model.closeToTray)
        ? { model }
        : {
            model: modifyFields(model, {
              closeToTray: () => Change.Saving({ isOn }),
            }),
            commands: [SetCloseToTray({ isOn })],
          },

    // NOTE: Rust answers every setting, so a switch that changed with this one (a mended file) shows too.
    SucceededSetCloseToTray: ({ settings }) => ({
      model: modifyFields(model, {
        settings: () => SettingsData.Success({ data: settings }),
        closeToTray: () => Change.Idle(),
      }),
    }),

    FailedSetCloseToTray: ({ reason }) => ({
      model: modifyFields(model, {
        closeToTray: () => Change.Failed({ reason }),
      }),
    }),

    ToggledStartAtLogin: ({ isOn }) =>
      Change.guards.Saving(model.startAtLogin)
        ? { model }
        : {
            model: modifyFields(model, {
              startAtLogin: () => Change.Saving({ isOn }),
            }),
            commands: [SetStartAtLogin({ isOn })],
          },

    SucceededSetStartAtLogin: ({ settings }) => ({
      model: modifyFields(model, {
        settings: () => SettingsData.Success({ data: settings }),
        startAtLogin: () => Change.Idle(),
      }),
    }),

    FailedSetStartAtLogin: ({ reason }) => ({
      model: modifyFields(model, {
        startAtLogin: () => Change.Failed({ reason }),
      }),
    }),
  })
