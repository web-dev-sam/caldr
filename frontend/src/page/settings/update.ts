import { Option } from 'effect'
import { AsyncData, Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import { type MapsChoice } from '../../backend'
import {
  LoadBackupStatus,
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

type UpdateReturn = Update.Return<Model, Message>

// INIT

/** Opens the page and asks Rust for this device's settings, and the backups' state for the line
 *  under their link. */
export const init = (): UpdateReturn => ({
  model: {
    settings: SettingsData.Loading(),
    closeToTray: Change.Idle(),
    startAtLogin: Change.Idle(),
    maps: MapsChange.Idle(),
    backups: BackupStatusData.Loading(),
  },
  commands: [LoadSettings(), LoadBackupStatus()],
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

    SettledLoadBackupStatus: ({ result }) => ({
      model: modifyFields(model, { backups: AsyncData.settle(result) }),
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

    SelectedMaps: ({ maps }) => {
      const change = model.maps
      return MapsChange.guards.Saving(change)
        ? {
            model: modifyFields(model, {
              maps: () =>
                MapsChange.Saving({
                  maps: change.maps,
                  maybeNext: Option.some(maps),
                }),
            }),
          }
        : saveMaps(model, maps)
    },

    SucceededSetMaps: ({ settings }) =>
      sendNextMaps(
        modifyFields(model, {
          settings: () => SettingsData.Success({ data: settings }),
          maps: () => MapsChange.Idle(),
        }),
        model.maps,
      ),

    // NOTE: a newer choice waiting replaces the refused one, so it is sent instead of showing why.
    FailedSetMaps: ({ reason }) =>
      sendNextMaps(
        modifyFields(model, { maps: () => MapsChange.Failed({ reason }) }),
        model.maps,
      ),
  })

/** Sends `maps` to Rust, the only maps request in flight. */
const saveMaps = (model: Model, maps: MapsChoice): UpdateReturn => ({
  model: modifyFields(model, {
    maps: () => MapsChange.Saving({ maps, maybeNext: Option.none() }),
  }),
  commands: [SetMaps({ maps })],
})

/** After an answer: the choice that waited for it is sent, otherwise `answered` stands. */
const sendNextMaps = (answered: Model, saving: MapsChange): UpdateReturn =>
  Option.match(
    MapsChange.guards.Saving(saving) ? saving.maybeNext : Option.none(),
    {
      onNone: () => ({ model: answered }),
      onSome: next => saveMaps(answered, next),
    },
  )
