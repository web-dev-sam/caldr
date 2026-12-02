import { Option } from 'effect'
import { AsyncData, Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import * as TimePicker from '@/components/timePicker'

import { type MapsChoice } from '../../backend'
import * as LatestRequest from '../../domain/latestRequest'
import {
  LoadActiveHours,
  LoadBackupStatus,
  LoadSettings,
  SetActiveHours,
  SetCloseToTray,
  SetMaps,
  SetStartAtLogin,
  activeEndId,
  activeStartId,
} from './command'
import { Message } from './message'
import {
  ActiveHoursData,
  BackupStatusData,
  Change,
  HoursChange,
  MapsChange,
  type Model,
  PrecipitationChange,
  SettingsData,
  type TypedHours,
  WeatherPlaceChange,
  WeatherPlaces,
  shownHours,
} from './model'
import { weatherCases } from './weatherUpdate'

type UpdateReturn = Update.Return<Model, Message>

// INIT

/** Opens the page and asks Rust for this device's settings, the calendar's active hours, and the
 *  backups' state for the line under their link. */
export const init = (): UpdateReturn => ({
  model: {
    settings: SettingsData.Loading(),
    closeToTray: Change.Idle(),
    startAtLogin: Change.Idle(),
    maps: MapsChange.Idle(),
    activeHours: ActiveHoursData.Loading(),
    maybeTypedHours: Option.none(),
    hoursChange: HoursChange.Idle(),
    timePicker: TimePicker.idle,
    backups: BackupStatusData.Loading(),
    weatherQuery: '',
    weatherPlaces: WeatherPlaces.Hidden(),
    lastWeatherRequest: LatestRequest.none,
    weatherPlaceChange: WeatherPlaceChange.Idle(),
    precipitation: PrecipitationChange.Idle(),
  },
  commands: [LoadSettings(), LoadActiveHours(), LoadBackupStatus()],
})

// UPDATE

export const update = (model: Model, message: Message) =>
  Message.match<UpdateReturn>(message, {
    ...weatherCases(model),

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

    SettledLoadActiveHours: ({ result }) => ({
      model: modifyFields(model, { activeHours: AsyncData.settle(result) }),
    }),

    ClickedRetryLoadActiveHours: () => ({
      model: modifyFields(model, {
        activeHours: () => ActiveHoursData.Loading(),
      }),
      commands: [LoadActiveHours()],
    }),

    ChangedActiveStart: ({ value }) =>
      changeHours(model, shown => ({ ...shown, start: value })),

    ChangedActiveEnd: ({ value }) =>
      changeHours(model, shown => ({ ...shown, end: value })),

    // NOTE: the fields then show the hours as Rust keeps them ("7:45" reads "07:45"), unless a pair
    // typed meanwhile waits.
    SucceededSetActiveHours: ({ hours }) =>
      sendNextHours(
        modifyFields(model, {
          activeHours: () => ActiveHoursData.Success({ data: hours }),
          maybeTypedHours: () => Option.none(),
          hoursChange: () => HoursChange.Idle(),
        }),
        model.hoursChange,
      ),

    // NOTE: the fields keep what was typed, so the person fixes the time the refusal is about.
    FailedSetActiveHours: ({ reason }) =>
      sendNextHours(
        modifyFields(model, {
          hoursChange: () => HoursChange.Failed({ reason }),
        }),
        model.hoursChange,
      ),

    GotTimePickerMessage: ({ message }) => foldTimePicker(model, message),
  })

/** A picked time goes into its field as one typed does, and is saved. */
const foldTimePicker = Update.foldChild({
  update: TimePicker.update,
  read: (model: Model) => Option.some(model.timePicker),
  write: (model, timePicker) =>
    modifyFields(model, { timePicker: () => timePicker }),
  toParentMessage: message => Message.GotTimePickerMessage({ message }),
  foldOutMessage: TimePicker.OutMessage.match<Update.Step<Model, Message>>({
    PickedTime:
      ({ fieldId, text }) =>
      model =>
        fieldId === activeStartId
          ? changeHours(model, shown => ({ ...shown, start: text }))
          : fieldId === activeEndId
            ? changeHours(model, shown => ({ ...shown, end: text }))
            : { model },
  }),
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

/** One field changed: the pair goes to Rust, or waits for the answer to the pair already sent. */
const changeHours = (
  model: Model,
  edit: (shown: TypedHours) => TypedHours,
): UpdateReturn =>
  Option.match(Option.map(shownHours(model), edit), {
    onNone: () => ({ model }),
    onSome: typed => {
      const change = model.hoursChange
      return HoursChange.guards.Saving(change)
        ? {
            model: modifyFields(model, {
              maybeTypedHours: () => Option.some(typed),
              hoursChange: () =>
                HoursChange.Saving({
                  sent: change.sent,
                  maybeNext: Option.some(typed),
                }),
            }),
          }
        : saveHours(model, typed)
    },
  })

/** Sends `hours` to Rust, the only active hours request in flight. */
const saveHours = (model: Model, hours: TypedHours): UpdateReturn => ({
  model: modifyFields(model, {
    maybeTypedHours: () => Option.some(hours),
    hoursChange: () =>
      HoursChange.Saving({ sent: hours, maybeNext: Option.none() }),
  }),
  commands: [SetActiveHours({ hours })],
})

/** After an answer: the pair typed while it was on its way is sent, otherwise `answered` stands. */
const sendNextHours = (answered: Model, saving: HoursChange): UpdateReturn =>
  Option.match(
    HoursChange.guards.Saving(saving) ? saving.maybeNext : Option.none(),
    {
      onNone: () => ({ model: answered }),
      onSome: next => saveHours(answered, next),
    },
  )
