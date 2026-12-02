import { Option, Result } from 'effect'
import { Command, given, message, model, story } from 'foldkit/story'
import { describe, expect, test } from 'vitest'

import * as TimePicker from '@/components/timePicker'

import {
  FocusWeatherPlace,
  LoadActiveHours,
  LoadSettings,
  SearchWeatherPlaces,
  SetActiveHours,
  SetCloseToTray,
  SetMaps,
  SetPrecipitation,
  SetStartAtLogin,
  SetWeatherPlace,
  WaitForWeatherPause,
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
  WeatherPlaceChange,
  WeatherPlaces,
  shownHours,
} from './model'
import { init, update } from './update'

const desktop = {
  closeToTray: true,
  startAtLogin: false,
  maps: 'system',
  systemMaps: 'openStreetMap',
  desktop: true,
  weatherPlace: null,
  precipitation: 'chance',
} as const

const loaded: Model = {
  settings: SettingsData.Success({ data: desktop }),
  closeToTray: Change.Idle(),
  startAtLogin: Change.Idle(),
  maps: MapsChange.Idle(),
  activeHours: ActiveHoursData.Success({
    data: { startMinute: 480, endMinute: 1260 },
  }),
  maybeTypedHours: Option.none(),
  hoursChange: HoursChange.Idle(),
  timePicker: TimePicker.idle,
  backups: BackupStatusData.Loading(),
  weatherQuery: '',
  weatherPlaces: WeatherPlaces.Hidden(),
  lastWeatherRequest: 0,
  weatherPlaceChange: WeatherPlaceChange.Idle(),
  precipitation: PrecipitationChange.Idle(),
}

describe('update', () => {
  test('the page asks Rust for the settings as it opens', () => {
    const opened = init()
    expect(opened.commands?.map(command => command.name)).toEqual([
      'LoadSettings',
      'LoadActiveHours',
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

describe('active hours', () => {
  const defaultHours = { startMinute: 480, endMinute: 1260 }
  const refusal = 'Active hours end after they start, on the same day.'

  test('the page asks Rust for them as it opens, and asks again after a failure', () => {
    story(
      update,
      given(init().model),
      message(
        Message.SettledLoadActiveHours({ result: Result.fail('unreachable') }),
      ),
      model(model => {
        expect(model.activeHours).toEqual(
          ActiveHoursData.Failure({ error: 'unreachable' }),
        )
      }),
      message(Message.ClickedRetryLoadActiveHours()),
      Command.expectExact(LoadActiveHours()),
      Command.resolve(
        LoadActiveHours,
        Message.SettledLoadActiveHours({
          result: Result.succeed(defaultHours),
        }),
      ),
      model(model => {
        expect(model.activeHours).toEqual(
          ActiveHoursData.Success({ data: defaultHours }),
        )
      }),
    )
  })

  test('a changed time goes to Rust with the other as shown, then shows as Rust keeps it', () => {
    story(
      update,
      given(loaded),
      message(Message.ChangedActiveStart({ value: '7:45' })),
      Command.expectExact(
        SetActiveHours({ hours: { start: '7:45', end: '21:00' } }),
      ),
      model(model => {
        expect(shownHours(model)).toEqual(
          Option.some({ start: '7:45', end: '21:00' }),
        )
      }),
      Command.resolve(
        SetActiveHours,
        Message.SucceededSetActiveHours({
          hours: { startMinute: 465, endMinute: 1260 },
        }),
      ),
      model(model => {
        expect(model.hoursChange).toEqual(HoursChange.Idle())
        expect(model.maybeTypedHours).toEqual(Option.none())
        expect(shownHours(model)).toEqual(
          Option.some({ start: '07:45', end: '21:00' }),
        )
      }),
    )
  })

  test("Rust's refusal shows, and the fields keep what was typed for the other time to be fixed", () => {
    story(
      update,
      given(loaded),
      message(Message.ChangedActiveStart({ value: '22:00' })),
      Command.resolve(
        SetActiveHours,
        Message.FailedSetActiveHours({ reason: refusal }),
      ),
      model(model => {
        expect(model.hoursChange).toEqual(
          HoursChange.Failed({ reason: refusal }),
        )
        expect(model.activeHours).toEqual(loaded.activeHours)
        expect(shownHours(model)).toEqual(
          Option.some({ start: '22:00', end: '21:00' }),
        )
      }),
      message(Message.ChangedActiveEnd({ value: '23:30' })),
      Command.expectExact(
        SetActiveHours({ hours: { start: '22:00', end: '23:30' } }),
      ),
      Command.resolve(
        SetActiveHours,
        Message.SucceededSetActiveHours({
          hours: { startMinute: 1320, endMinute: 1410 },
        }),
      ),
      model(model => {
        expect(model.hoursChange).toEqual(HoursChange.Idle())
        expect(shownHours(model)).toEqual(
          Option.some({ start: '22:00', end: '23:30' }),
        )
      }),
    )
  })

  test('a time changed while a pair is saved waits for its answer, then goes', () => {
    const sent = { start: '07:00', end: '21:00' }
    const saving: Model = {
      ...loaded,
      maybeTypedHours: Option.some(sent),
      hoursChange: HoursChange.Saving({ sent, maybeNext: Option.none() }),
    }
    story(
      update,
      given(saving),
      message(Message.ChangedActiveEnd({ value: '23:00' })),
      Command.expectNone(),
      model(model => {
        expect(model.hoursChange).toEqual(
          HoursChange.Saving({
            sent,
            maybeNext: Option.some({ start: '07:00', end: '23:00' }),
          }),
        )
      }),
      message(
        Message.SucceededSetActiveHours({
          hours: { startMinute: 420, endMinute: 1260 },
        }),
      ),
      Command.expectExact(
        SetActiveHours({ hours: { start: '07:00', end: '23:00' } }),
      ),
      model(model => {
        expect(shownHours(model)).toEqual(
          Option.some({ start: '07:00', end: '23:00' }),
        )
      }),
      Command.resolve(
        SetActiveHours,
        Message.SucceededSetActiveHours({
          hours: { startMinute: 420, endMinute: 1380 },
        }),
      ),
      model(model => {
        expect(model.hoursChange).toEqual(HoursChange.Idle())
        expect(model.activeHours).toEqual(
          ActiveHoursData.Success({
            data: { startMinute: 420, endMinute: 1380 },
          }),
        )
      }),
    )
  })
})

describe('weather place', () => {
  const berlin = { label: 'Berlin', latLon: { lat: 52.52, lon: 13.405 } }
  const bern = { label: 'Bern', latLon: { lat: 46.95, lon: 7.45 } }
  const inBerlin = { ...desktop, weatherPlace: berlin }

  const answer = (
    request: number,
    places: ReadonlyArray<typeof berlin>,
    offline = false,
  ) =>
    Message.SucceededSearchWeatherPlaces({
      request,
      suggestions: {
        suggestions: places.map(place => ({ place, source: 'search' })),
        offline,
      },
    })

  /** Typing `query` rests, and Rust is asked about it as request `request`. */
  const searched = (query: string, request: number) => [
    message(Message.UpdatedWeatherQuery({ value: query })),
    Command.expectExact(WaitForWeatherPause({ request })),
    Command.resolve(
      WaitForWeatherPause,
      Message.CompletedWaitForWeatherPause({ request }),
    ),
    Command.expectExact(SearchWeatherPlaces({ query, request })),
  ]

  test('a picked suggestion goes to Rust, and the list closes with the field emptied', () => {
    story(
      update,
      given(loaded),
      ...searched('Ber', 1),
      Command.resolve(SearchWeatherPlaces, answer(1, [berlin, bern])),
      model(model => {
        expect(model.weatherPlaces).toEqual(
          WeatherPlaces.Shown({
            suggestions: [
              { place: berlin, source: 'search' },
              { place: bern, source: 'search' },
            ],
            maybeHighlighted: Option.none(),
            maybeNote: Option.none(),
          }),
        )
      }),
      message(Message.SelectedWeatherPlace({ index: 0 })),
      Command.expectExact(
        SetWeatherPlace({ place: berlin }),
        FocusWeatherPlace(),
      ),
      model(model => {
        expect(model.weatherQuery).toBe('')
        expect(model.weatherPlaces).toEqual(WeatherPlaces.Hidden())
        expect(model.weatherPlaceChange).toEqual(
          WeatherPlaceChange.Saving({
            place: berlin,
            maybeNext: Option.none(),
          }),
        )
      }),
      Command.resolve(FocusWeatherPlace, Message.CompletedFocusWeatherPlace()),
      Command.resolve(
        SetWeatherPlace,
        Message.SucceededSetWeatherPlace({ settings: inBerlin }),
      ),
      model(model => {
        expect(model.weatherPlaceChange).toEqual(WeatherPlaceChange.Idle())
        expect(model.settings).toEqual(SettingsData.Success({ data: inBerlin }))
      }),
    )
  })

  test('Clear takes the place away', () => {
    story(
      update,
      given({ ...loaded, settings: SettingsData.Success({ data: inBerlin }) }),
      message(Message.ClickedClearWeatherPlace()),
      Command.expectExact(
        SetWeatherPlace({ place: null }),
        FocusWeatherPlace(),
      ),
      Command.resolve(FocusWeatherPlace, Message.CompletedFocusWeatherPlace()),
      Command.resolve(
        SetWeatherPlace,
        Message.SucceededSetWeatherPlace({ settings: desktop }),
      ),
      model(model => {
        expect(model.settings).toEqual(SettingsData.Success({ data: desktop }))
      }),
    )
  })

  test("Rust's refusal shows and the place stays as Rust keeps it", () => {
    const reason =
      'Pick the place from the suggestions: it needs a spot on the map.'
    story(
      update,
      given(loaded),
      ...searched('Ber', 1),
      Command.resolve(SearchWeatherPlaces, answer(1, [berlin])),
      message(Message.SelectedWeatherPlace({ index: 0 })),
      Command.resolve(FocusWeatherPlace, Message.CompletedFocusWeatherPlace()),
      Command.resolve(
        SetWeatherPlace,
        Message.FailedSetWeatherPlace({ reason }),
      ),
      model(model => {
        expect(model.weatherPlaceChange).toEqual(
          WeatherPlaceChange.Failed({ reason }),
        )
        expect(model.settings).toEqual(loaded.settings)
      }),
    )
  })

  // "Ber" typed after "Be": Rust was asked twice, and has answered the second.
  const answeredBer: Model = {
    ...loaded,
    weatherQuery: 'Ber',
    lastWeatherRequest: 2,
    weatherPlaces: WeatherPlaces.Shown({
      suggestions: [{ place: berlin, source: 'search' }],
      maybeHighlighted: Option.none(),
      maybeNote: Option.none(),
    }),
  }

  test('a late answer, or a late pause, for text typed over since is dropped', () => {
    story(
      update,
      given(answeredBer),
      message(answer(1, [bern])),
      Command.expectNone(),
      message(Message.CompletedWaitForWeatherPause({ request: 1 })),
      Command.expectNone(),
      model(model => {
        expect(model).toEqual(answeredBer)
      }),
    )
  })

  test('Escape puts the list away, and an answer on its way then stays away', () => {
    story(
      update,
      given({ ...answeredBer, lastWeatherRequest: 1 }),
      message(Message.PressedWeatherEscape()),
      Command.expectNone(),
      message(answer(1, [berlin])),
      model(model => {
        expect(model.weatherPlaces).toEqual(WeatherPlaces.Hidden())
        expect(model.weatherQuery).toBe('Ber')
      }),
    )
  })

  test('offline, past places show with a quiet note', () => {
    story(
      update,
      given(loaded),
      ...searched('Ber', 1),
      Command.resolve(SearchWeatherPlaces, answer(1, [], true)),
      model(model => {
        expect(model.weatherPlaces).toEqual(
          WeatherPlaces.Shown({
            suggestions: [],
            maybeHighlighted: Option.none(),
            maybeNote: Option.some('Search is offline: only past places.'),
          }),
        )
      }),
    )
  })

  test('↓ highlights the first suggestion and on, ↑ goes back to the field', () => {
    story(
      update,
      given(loaded),
      ...searched('Ber', 1),
      Command.resolve(SearchWeatherPlaces, answer(1, [berlin, bern])),
      message(Message.PressedWeatherArrow({ direction: 'down' })),
      message(Message.PressedWeatherArrow({ direction: 'down' })),
      message(Message.PressedWeatherArrow({ direction: 'down' })),
      model(model => {
        expect(
          WeatherPlaces.guards.Shown(model.weatherPlaces) &&
            model.weatherPlaces.maybeHighlighted,
        ).toEqual(Option.some(1))
      }),
      message(Message.PressedWeatherArrow({ direction: 'up' })),
      message(Message.PressedWeatherArrow({ direction: 'up' })),
      model(model => {
        expect(
          WeatherPlaces.guards.Shown(model.weatherPlaces) &&
            model.weatherPlaces.maybeHighlighted,
        ).toEqual(Option.none())
      }),
    )
  })
})

describe('precipitation', () => {
  const amount = { ...desktop, precipitation: 'amount' } as const

  test('a choice shows while Rust keeps it, then the kept one', () => {
    story(
      update,
      given(loaded),
      message(Message.SelectedPrecipitation({ shown: 'amount' })),
      Command.expectExact(SetPrecipitation({ shown: 'amount' })),
      model(model => {
        expect(model.precipitation).toEqual(
          PrecipitationChange.Saving({
            shown: 'amount',
            maybeNext: Option.none(),
          }),
        )
      }),
      Command.resolve(
        SetPrecipitation,
        Message.SucceededSetPrecipitation({ settings: amount }),
      ),
      model(model => {
        expect(model.precipitation).toEqual(PrecipitationChange.Idle())
        expect(model.settings).toEqual(SettingsData.Success({ data: amount }))
      }),
    )
  })

  test('a choice made while one is saved waits for its answer, then goes', () => {
    story(
      update,
      given({
        ...loaded,
        precipitation: PrecipitationChange.Saving({
          shown: 'amount',
          maybeNext: Option.none(),
        }),
      }),
      message(Message.SelectedPrecipitation({ shown: 'chance' })),
      Command.expectNone(),
      message(Message.SucceededSetPrecipitation({ settings: amount })),
      Command.expectExact(SetPrecipitation({ shown: 'chance' })),
      Command.resolve(
        SetPrecipitation,
        Message.SucceededSetPrecipitation({ settings: desktop }),
      ),
      model(model => {
        expect(model.precipitation).toEqual(PrecipitationChange.Idle())
        expect(model.settings).toEqual(SettingsData.Success({ data: desktop }))
      }),
    )
  })

  test("Rust's refusal shows and the choice stays as Rust keeps it", () => {
    story(
      update,
      given(loaded),
      message(Message.SelectedPrecipitation({ shown: 'amount' })),
      Command.resolve(
        SetPrecipitation,
        Message.FailedSetPrecipitation({
          reason: "Couldn't save the setting.",
        }),
      ),
      model(model => {
        expect(model.precipitation).toEqual(
          PrecipitationChange.Failed({ reason: "Couldn't save the setting." }),
        )
        expect(model.settings).toEqual(loaded.settings)
      }),
    )
  })
})
