import { Option, Result } from 'effect'
import {
  Command,
  change,
  click,
  expect,
  expectIgnored,
  given,
  keydown,
  pointerUp,
  role,
  scene,
  text,
  type,
  withViewInputs,
  within,
} from 'foldkit/scene'
import { describe, test } from 'vitest'

import * as TimePicker from '@/components/timePicker'
import { ScrollColumn } from '@/components/timePicker/command'
import { Switch } from '@foldkit/ui'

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
} from './model'
import { update } from './update'
import { view } from './view'

const sceneView = withViewInputs(view, {
  calendarHref: '/',
  backupsHref: '/backups',
})()

const desktop = {
  closeToTray: true,
  startAtLogin: false,
  maps: 'system',
  systemMaps: 'openStreetMap',
  desktop: true,
  weatherPlace: null,
  precipitation: 'chance',
} as const

const phone = { ...desktop, systemMaps: 'geo', desktop: false } as const

const showing = (settings: typeof SettingsData.schema.Type): Model => ({
  settings,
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

  test('a phone shows neither switch, only where places open', () => {
    scene(
      { update, view: sceneView },
      given(showing(SettingsData.Success({ data: phone }))),
      expect(role('heading', { name: 'Settings' })).toExist(),
      expect(role('link', { name: 'Calendar' })).toExist(),
      expect(role('switch')).not.toExist(),
      expect(role('radiogroup', { name: 'Open places in' })).toExist(),
      expect(role('radio', { name: 'Maps app' })).toBeChecked(),
      expect(role('radio', { name: 'Google Maps' })).not.toBeChecked(),
    )
  })

  test('places open in the maps Rust names for this platform until Google Maps is chosen', () => {
    scene(
      { update, view: sceneView },
      given(showing(SettingsData.Success({ data: desktop }))),
      expect(role('radio', { name: 'OpenStreetMap' })).toBeChecked(),
      change(role('radio', { name: 'Google Maps' }), 'google'),
      Command.expectExact(SetMaps({ maps: 'google' })),
      expect(role('radio', { name: 'Google Maps' })).toBeChecked(),
      Command.resolve(
        SetMaps,
        Message.SucceededSetMaps({ settings: { ...desktop, maps: 'google' } }),
      ),
      expect(role('radio', { name: 'Google Maps' })).toBeChecked(),
      expect(role('radio', { name: 'OpenStreetMap' })).not.toBeChecked(),
    )
  })

  test('a refused maps choice explains why, with the choice back as it was', () => {
    scene(
      { update, view: sceneView },
      given(showing(SettingsData.Success({ data: desktop }))),
      change(role('radio', { name: 'Google Maps' }), 'google'),
      Command.resolve(
        SetMaps,
        Message.FailedSetMaps({ reason: "Couldn't save the setting." }),
      ),
      expect(role('alert')).toHaveText("Couldn't save the setting."),
      expect(role('radiogroup', { name: 'Open places in' })).toHaveAttr(
        'aria-describedby',
        'maps-refusal',
      ),
      expect(role('radio', { name: 'OpenStreetMap' })).toBeChecked(),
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

  test('the way to the backups says their state under it', () => {
    const status = {
      key: 'notSaved',
      publicKey: 'age1key',
      backupDevice: null,
      devices: [],
      notice: null,
      folder: { kind: 'none' },
      lastBackup: null,
      keepsCopies: false,
      lastCopy: null,
    } as const
    scene(
      { update, view: sceneView },
      given({
        ...showing(SettingsData.Success({ data: phone })),
        backups: BackupStatusData.Success({ data: status }),
      }),
      expect(role('link', { name: 'Backups' })).toHaveAttr('href', '/backups'),
      expect(text('Backup key not saved')).toExist(),
    )
  })

  test('the active hours show as two times with plain words, and a changed one is saved', () => {
    scene(
      { update, view: sceneView },
      given(showing(SettingsData.Success({ data: phone }))),
      expect(
        role('group', { name: 'Active hours' }),
      ).toHaveAccessibleDescription("The grid is lighter while you're awake."),
      expect(role('textbox', { name: 'Active hours start' })).toHaveValue(
        '08:00',
      ),
      expect(role('textbox', { name: 'Active hours end' })).toHaveValue(
        '21:00',
      ),
      change(role('textbox', { name: 'Active hours start' }), '6:30'),
      Command.expectExact(
        SetActiveHours({ hours: { start: '6:30', end: '21:00' } }),
      ),
      Command.resolve(
        SetActiveHours,
        Message.SucceededSetActiveHours({
          hours: { startMinute: 390, endMinute: 1260 },
        }),
      ),
      expect(role('textbox', { name: 'Active hours start' })).toHaveValue(
        '06:30',
      ),
      expect(role('alert')).toBeAbsent(),
    )
  })

  test("Rust's refusal of the active hours shows under them, with what was typed kept", () => {
    const refusal = 'Active hours end after they start, on the same day.'
    scene(
      { update, view: sceneView },
      given(showing(SettingsData.Success({ data: phone }))),
      change(role('textbox', { name: 'Active hours end' }), '07:00'),
      Command.resolve(
        SetActiveHours,
        Message.FailedSetActiveHours({ reason: refusal }),
      ),
      expect(role('alert')).toHaveText(refusal),
      expect(role('textbox', { name: 'Active hours end' })).toHaveValue(
        '07:00',
      ),
      expect(
        role('textbox', { name: 'Active hours end' }),
      ).toHaveAccessibleDescription(
        'Active hours end after they start, on the same day.',
      ),
      expect(role('textbox', { name: 'Active hours start' })).toHaveValue(
        '08:00',
      ),
    )
  })

  test('a finger on an active hours field opens its hours and quarter hours, and a tapped one is saved', () => {
    const scrolled = [
      ScrollColumn,
      TimePicker.Message.CompletedScrollColumn(),
    ] as const
    const start = role('textbox', { name: 'Active hours start' })
    scene(
      { update, view: sceneView },
      given(showing(SettingsData.Success({ data: phone }))),
      expect(start).toHaveAttr('inputmode', 'none'),
      pointerUp(start, { pointerType: 'touch' }),
      Command.resolveAll(scrolled, scrolled),
      expect(role('option', { name: '08', selected: true })).toExist(),
      expect(
        within(
          role('listbox', { name: 'Minutes' }),
          role('option', { name: '45' }),
        ),
      ).toExist(),
      expect(
        within(
          role('listbox', { name: 'Minutes' }),
          role('option', { name: '10' }),
        ),
      ).toBeAbsent(),
      click(role('option', { name: '07' })),
      Command.expectHas(
        SetActiveHours({ hours: { start: '07:00', end: '21:00' } }),
      ),
      Command.resolveAll(scrolled, [
        SetActiveHours,
        Message.SucceededSetActiveHours({
          hours: { startMinute: 420, endMinute: 1260 },
        }),
      ]),
      expect(start).toHaveValue('07:00'),
      click(role('button', { name: 'Done' })),
      expect(role('listbox', { name: 'Hours' })).toBeAbsent(),
    )
  })

  test('a mouse in an active hours field types into it, with no columns', () => {
    scene(
      { update, view: sceneView },
      given(showing(SettingsData.Success({ data: phone }))),
      pointerUp(role('textbox', { name: 'Active hours start' })),
      expectIgnored(),
      expect(role('listbox', { name: 'Hours' })).toBeAbsent(),
    )
  })

  test('active hours that failed to load explain why and can be asked for again', () => {
    scene(
      { update, view: sceneView },
      given({
        ...showing(SettingsData.Success({ data: phone })),
        activeHours: ActiveHoursData.Failure({ error: 'unreachable' }),
      }),
      expect(role('alert')).toHaveText('unreachable'),
      click(role('button', { name: 'Try again' })),
      Command.expectExact(LoadActiveHours()),
      Command.resolve(
        LoadActiveHours,
        Message.SettledLoadActiveHours({
          result: Result.succeed({ startMinute: 480, endMinute: 1260 }),
        }),
      ),
      expect(role('textbox', { name: 'Active hours start' })).toHaveValue(
        '08:00',
      ),
    )
  })
})

describe('weather', () => {
  const berlin = { label: 'Berlin', latLon: { lat: 52.52, lon: 13.405 } }
  const bern = { label: 'Bern', latLon: { lat: 46.95, lon: 7.45 } }
  const inBerlin = { ...desktop, weatherPlace: berlin }
  const field = role('combobox', { name: 'Search a weather place' })
  const suggestions = role('listbox', { name: 'Suggested weather places' })

  /** Types `query`; once typing rests, Rust answers `places` as request 1. */
  const searchFor = (
    query: string,
    places: ReadonlyArray<typeof berlin>,
    offline = false,
  ) =>
    [
      type(field, query),
      Command.expectExact(WaitForWeatherPause({ request: 1 })),
      Command.resolve(
        WaitForWeatherPause,
        Message.CompletedWaitForWeatherPause({ request: 1 }),
      ),
      Command.expectExact(SearchWeatherPlaces({ query, request: 1 })),
      Command.resolve(
        SearchWeatherPlaces,
        Message.SucceededSearchWeatherPlaces({
          request: 1,
          suggestions: {
            suggestions: places.map(place => ({ place, source: 'search' })),
            offline,
          },
        }),
      ),
    ] as const

  test('with no place set, a picked suggestion becomes the weather place', () => {
    scene(
      { update, view: sceneView },
      given(showing(SettingsData.Success({ data: desktop }))),
      expect(text('Weather place')).toExist(),
      expect(text('None set')).toExist(),
      ...searchFor('Ber', [berlin, bern]),
      expect(field).toHaveAttr('aria-expanded', 'true'),
      expect(within(suggestions, role('option', { name: 'Bern' }))).toExist(),
      click(role('option', { name: 'Berlin' })),
      Command.expectExact(
        SetWeatherPlace({ place: berlin }),
        FocusWeatherPlace(),
      ),
      Command.resolve(FocusWeatherPlace, Message.CompletedFocusWeatherPlace()),
      expect(suggestions).not.toExist(),
      expect(field).toHaveValue(''),
      expect(text('Berlin')).toExist(),
      Command.resolve(
        SetWeatherPlace,
        Message.SucceededSetWeatherPlace({ settings: inBerlin }),
      ),
      expect(text('Berlin')).toExist(),
      expect(role('button', { name: 'Clear weather place' })).toExist(),
    )
  })

  test('Enter takes the first suggestion, Escape puts them away', () => {
    scene(
      { update, view: sceneView },
      given(showing(SettingsData.Success({ data: desktop }))),
      ...searchFor('Ber', [berlin, bern]),
      keydown(field, 'Escape'),
      expect(suggestions).not.toExist(),
      keydown(field, 'ArrowDown'),
      Command.expectExact(SearchWeatherPlaces({ query: 'Ber', request: 3 })),
      Command.resolve(
        SearchWeatherPlaces,
        Message.SucceededSearchWeatherPlaces({
          request: 3,
          suggestions: {
            suggestions: [{ place: berlin, source: 'past' }],
            offline: false,
          },
        }),
      ),
      keydown(field, 'Enter'),
      Command.expectExact(
        SetWeatherPlace({ place: berlin }),
        FocusWeatherPlace(),
      ),
      Command.resolve(FocusWeatherPlace, Message.CompletedFocusWeatherPlace()),
      Command.resolve(
        SetWeatherPlace,
        Message.SucceededSetWeatherPlace({ settings: inBerlin }),
      ),
      expect(text('Berlin')).toExist(),
    )
  })

  test('offline, a quiet note says search is unreachable', () => {
    scene(
      { update, view: sceneView },
      given(showing(SettingsData.Success({ data: desktop }))),
      ...searchFor('Ber', [], true),
      expect(text('Search is offline: only past places.')).toExist(),
    )
  })

  test('Clear takes the weather place away', () => {
    scene(
      { update, view: sceneView },
      given(showing(SettingsData.Success({ data: inBerlin }))),
      expect(text('Berlin')).toExist(),
      click(role('button', { name: 'Clear weather place' })),
      Command.expectExact(
        SetWeatherPlace({ place: null }),
        FocusWeatherPlace(),
      ),
      Command.resolve(FocusWeatherPlace, Message.CompletedFocusWeatherPlace()),
      expect(text('None set')).toExist(),
      Command.resolve(
        SetWeatherPlace,
        Message.SucceededSetWeatherPlace({ settings: desktop }),
      ),
      expect(text('None set')).toExist(),
      expect(role('button', { name: 'Clear weather place' })).not.toExist(),
    )
  })

  test("Rust's refusal of a place shows under the row, with the place back as Rust keeps it", () => {
    const reason =
      'Pick the place from the suggestions: it needs a spot on the map.'
    scene(
      { update, view: sceneView },
      given(showing(SettingsData.Success({ data: desktop }))),
      ...searchFor('Ber', [berlin]),
      click(role('option', { name: 'Berlin' })),
      Command.resolve(FocusWeatherPlace, Message.CompletedFocusWeatherPlace()),
      Command.resolve(
        SetWeatherPlace,
        Message.FailedSetWeatherPlace({ reason }),
      ),
      expect(role('alert')).toHaveText(reason),
      expect(field).toHaveAttr(
        'aria-describedby',
        'weather-place-description weather-place-refusal',
      ),
      expect(text('None set')).toExist(),
    )
  })

  test('precipitation shows as a chance until the amount is chosen', () => {
    scene(
      { update, view: sceneView },
      given(showing(SettingsData.Success({ data: phone }))),
      expect(role('radio', { name: 'Chance (%)' })).toBeChecked(),
      change(role('radio', { name: 'Amount (mm)' }), 'amount'),
      Command.expectExact(SetPrecipitation({ shown: 'amount' })),
      expect(role('radio', { name: 'Amount (mm)' })).toBeChecked(),
      Command.resolve(
        SetPrecipitation,
        Message.SucceededSetPrecipitation({
          settings: { ...phone, precipitation: 'amount' },
        }),
      ),
      expect(role('radio', { name: 'Amount (mm)' })).toBeChecked(),
      expect(role('radio', { name: 'Chance (%)' })).not.toBeChecked(),
    )
  })

  test('a refused precipitation choice explains why, with the choice back as it was', () => {
    scene(
      { update, view: sceneView },
      given(showing(SettingsData.Success({ data: phone }))),
      change(role('radio', { name: 'Amount (mm)' }), 'amount'),
      Command.resolve(
        SetPrecipitation,
        Message.FailedSetPrecipitation({
          reason: "Couldn't save the setting.",
        }),
      ),
      expect(role('alert')).toHaveText("Couldn't save the setting."),
      expect(role('radiogroup', { name: 'Precipitation' })).toHaveAttr(
        'aria-describedby',
        'precipitation-refusal',
      ),
      expect(role('radio', { name: 'Chance (%)' })).toBeChecked(),
    )
  })
})
