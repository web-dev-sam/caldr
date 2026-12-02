import { Option, Redacted, Result } from 'effect'
import { AsyncData } from 'foldkit'
import { UrlRequest } from 'foldkit/navigation'
import { Command, given, message, model, story } from 'foldkit/story'
import { modifyFields } from 'foldkit/struct'
import { fromString } from 'foldkit/url'
import { describe, expect, test } from 'vitest'

import { Message } from './message'
import { type Model } from './model'
import { Backups, Calendar, Devices, Settings, Transfer } from './page'
import {
  AppRoute,
  homeRouter,
  monthRouter,
  placeOf,
  placeRouter,
  settingsRouter,
  transferRouter,
  urlToAppRoute,
} from './route'
import { NavigateInternal, RedirectInternal, update } from './update'

const at = (route: AppRoute): Model => ({
  route,
  calendar: Calendar.init(Option.none()).model,
  settings: Settings.init().model,
  backups: Backups.init().model,
  transfer: Transfer.init().model,
  devices: Devices.init().model,
  backupNotice: Backups.Notice.init().model,
})

const url = (path: string) =>
  Option.getOrThrowWith(
    fromString(`http://tauri.localhost${path}`),
    () => new Error(`not a url: ${path}`),
  )

const calendarMessage = (message: Calendar.Message) =>
  Message.GotCalendarMessage({ message })

const clock = { now: '2026-11-26T10:04:30', zone: 'Europe/Amsterdam' }

/** Rust cannot be reached: each of `places` is asked for (by the `generation`th read) and refused. */
const unreachable = (places: ReadonlyArray<Calendar.Place>, generation = 0) =>
  places.map(
    place =>
      [
        Calendar.LoadGrid({ place, generation }),
        Calendar.Message.SettledLoadGrid({
          place,
          generation,
          result: Result.fail('unreachable'),
        }),
      ] as const,
  )

const week = (date: string) => ({ view: 'week' as const, date })
const day = (date: string) => ({ view: 'day' as const, date })

describe('update', () => {
  test('leaving the devices page stops the code it shows', () => {
    const offer = {
      code: '1234 5678',
      uri: 'caldr://pair?key=ab&secret=cd',
      qr: '<svg xmlns="http://www.w3.org/2000/svg"></svg>',
      closesAt: '2026-11-27T10:05:00Z',
    }
    story(
      update,
      given(at(AppRoute.Devices())),
      message(
        Message.GotDevicesMessage({
          message: Devices.Message.ClickedPairNewDevice(),
        }),
      ),
      Command.resolve(
        Devices.StartPairing,
        Devices.Message.SucceededStartPairing({ request: 1, offer }),
      ),
      Command.resolve(Devices.Focus, Devices.Message.CompletedFocus()),
      message(Message.ChangedUrl({ url: url('/settings') })),
      Command.expectHas(Devices.StopPairing()),
      model(model => {
        expect(model.devices.offer).toEqual({ _tag: 'Closed' })
      }),
      Command.resolveAll(
        [
          Devices.StopPairing,
          Devices.Message.SucceededStopPairing({
            status: {
              name: 'Desk',
              devices: [],
              pairing: false,
              canScan: false,
            },
          }),
        ],
        [
          Settings.LoadSettings,
          Settings.Message.SettledLoadSettings({ result: Result.fail('no') }),
        ],
        [
          Settings.LoadActiveHours,
          Settings.Message.SettledLoadActiveHours({
            result: Result.fail('no'),
          }),
        ],
        [
          Settings.LoadBackupStatus,
          Settings.Message.SettledLoadBackupStatus({
            result: Result.fail('no'),
          }),
        ],
      ),
    )
  })

  test('an address names its page', () => {
    story(
      update,
      given(at(AppRoute.Home())),
      message(Message.ChangedUrl({ url: url('/nowhere') })),
      model(model => {
        expect(model.route).toEqual(AppRoute.NotFound({ path: '/nowhere' }))
      }),
      message(Message.ChangedUrl({ url: url('/week/2026-13') })),
      model(model => {
        expect(model.route).toEqual(AppRoute.Home())
      }),
      message(
        Message.ChangedUrl({
          url: url(placeRouter(day('2026-11-26'))),
        }),
      ),
      model(model => {
        expect(model.route).toEqual(
          AppRoute.Calendar({ view: 'day', date: '2026-11-26' }),
        )
      }),
      // NOTE: the calendar left for /nowhere and back reads its days afresh, so its answers count
      // from the next generation.
      Command.resolveAll(
        ...unreachable(
          [day('2026-11-26'), day('2026-11-27'), day('2026-11-25')],
          1,
        ),
      ),
    )
  })

  test('a month has an address of its own, and opens on its 1st', () => {
    expect(placeRouter({ view: 'month', date: '2026-11-26' })).toBe(
      '/month/2026-11',
    )
    expect(urlToAppRoute(url('/month/2026-11'))).toEqual(
      AppRoute.Month({ month: '2026-11' }),
    )
    expect(placeOf(AppRoute.Month({ month: '2026-11' }))).toEqual(
      Option.some({ view: 'month', date: '2026-11-01' }),
    )
    expect(monthRouter({ month: '2027-01' })).toBe('/month/2027-01')
    expect(urlToAppRoute(url('/month/2026-13'))).toEqual(AppRoute.Home())
    expect(urlToAppRoute(url('/month/2026-11-26'))).toEqual(AppRoute.Home())
    expect(urlToAppRoute(url('/week/2026-11'))).toEqual(AppRoute.Home())
  })

  test("at / the calendar's choice replaces the address, so Back does not return to /", () => {
    const home = at(AppRoute.Home())
    story(
      update,
      given(
        modifyFields(home, {
          calendar: calendar =>
            modifyFields(calendar, {
              clock: () => AsyncData.Success({ data: clock }),
            }),
        }),
      ),
      message(Message.ChangedUrl({ url: url('/') })),
      Command.expectExact(
        RedirectInternal({ url: placeRouter(week('2026-11-26')) }),
      ),
      Command.resolve(RedirectInternal, Message.CompletedNavigateInternal()),
      message(Message.ChangedUrl({ url: url('/week/2026-11-26') })),
      model(model => {
        expect(model.calendar.maybePlace).toEqual(
          Option.some(week('2026-11-26')),
        )
      }),
      Command.resolveAll(
        ...unreachable([
          week('2026-11-26'),
          week('2026-12-03'),
          week('2026-11-19'),
        ]),
      ),
    )
  })

  test('the arrows and the view switch load the new place and go to its address once', () => {
    const shown = week('2026-11-26')
    story(
      update,
      given({
        route: AppRoute.Calendar(shown),
        calendar: Calendar.init(Option.some(shown)).model,
        settings: Settings.init().model,
        transfer: Transfer.init().model,
        devices: Devices.init().model,
        backupNotice: Backups.Notice.init().model,
      }),
      message(
        calendarMessage(
          Calendar.Message.SettledLoadGrid({
            place: shown,
            generation: 0,
            result: Result.succeed({
              view: 'week',
              days: [
                '2026-11-23',
                '2026-11-24',
                '2026-11-25',
                '2026-11-26',
                '2026-11-27',
                '2026-11-28',
                '2026-11-29',
              ],
              previous: '2026-11-19',
              next: '2026-12-03',
              allDayRows: 0,
              allDay: [],
              timed: [],
              draft: [],
              activeHours: { startMinute: 480, endMinute: 1260 },
            }),
          }),
        ),
      ),
      Command.resolve(
        Calendar.ScrollToActiveHours,
        Calendar.Message.CompletedScrollToActiveHours(),
      ),
      message(calendarMessage(Calendar.Message.ClickedNext())),
      Command.expectExact(
        NavigateInternal({ url: placeRouter(week('2026-12-03')) }),
        Calendar.LoadGrid({ place: week('2026-12-10'), generation: 0 }),
      ),
      Command.resolve(NavigateInternal, Message.CompletedNavigateInternal()),
      Command.resolveAll(...unreachable([week('2026-12-10')])),
      message(Message.ChangedUrl({ url: url('/week/2026-12-03') })),
      Command.expectNone(),
      message(
        calendarMessage(Calendar.Message.SelectedView({ view: 'month' })),
      ),
      Command.expectExact(
        NavigateInternal({ url: '/month/2026-12' }),
        Calendar.LoadGrid({
          place: { view: 'month', date: '2026-12-03' },
          generation: 0,
        }),
        Calendar.LoadGrid({
          place: { view: 'month', date: '2027-01-01' },
          generation: 0,
        }),
        Calendar.LoadGrid({
          place: { view: 'month', date: '2026-11-01' },
          generation: 0,
        }),
      ),
      Command.resolve(NavigateInternal, Message.CompletedNavigateInternal()),
      Command.resolveAll(
        ...unreachable([
          { view: 'month', date: '2026-12-03' },
          { view: 'month', date: '2027-01-01' },
          { view: 'month', date: '2026-11-01' },
        ]),
      ),
      message(Message.ChangedUrl({ url: url('/month/2026-12') })),
      Command.expectNone(),
    )
  })

  test('Today within the days shown replaces the address instead of adding to the history', () => {
    const shown = week('2026-11-23')
    story(
      update,
      given({
        route: AppRoute.Calendar(shown),
        calendar: modifyFields(Calendar.init(Option.some(shown)).model, {
          clock: () => AsyncData.Success({ data: clock }),
        }),
        settings: Settings.init().model,
        backups: Backups.init().model,
        transfer: Transfer.init().model,
        devices: Devices.init().model,
        backupNotice: Backups.Notice.init().model,
      }),
      message(
        calendarMessage(
          Calendar.Message.SettledLoadGrid({
            place: shown,
            generation: 0,
            result: Result.succeed({
              view: 'week',
              days: [
                '2026-11-23',
                '2026-11-24',
                '2026-11-25',
                '2026-11-26',
                '2026-11-27',
                '2026-11-28',
                '2026-11-29',
              ],
              previous: '2026-11-16',
              next: '2026-11-30',
              allDayRows: 0,
              allDay: [],
              timed: [],
              draft: [],
              activeHours: { startMinute: 480, endMinute: 1260 },
            }),
          }),
        ),
      ),
      Command.resolve(
        Calendar.ScrollToActiveHours,
        Calendar.Message.CompletedScrollToActiveHours(),
      ),
      message(calendarMessage(Calendar.Message.ClickedToday())),
      Command.expectExact(
        RedirectInternal({ url: placeRouter(week('2026-11-26')) }),
      ),
      Command.resolve(RedirectInternal, Message.CompletedNavigateInternal()),
    )
  })

  test('a date that is no day opens like /: today, and the address is replaced', () => {
    expect(urlToAppRoute(url('/week/2026-02-30'))).toEqual(AppRoute.Home())
    expect(urlToAppRoute(url('/day/soon'))).toEqual(AppRoute.Home())
    expect(urlToAppRoute(url('/day/2028-02-29'))).toEqual(
      AppRoute.Calendar({ view: 'day', date: '2028-02-29' }),
    )
    const shown = week('2026-11-26')
    story(
      update,
      given({
        route: AppRoute.Calendar(shown),
        calendar: modifyFields(Calendar.init(Option.some(shown)).model, {
          clock: () => AsyncData.Success({ data: clock }),
        }),
        settings: Settings.init().model,
        backups: Backups.init().model,
        transfer: Transfer.init().model,
        devices: Devices.init().model,
        backupNotice: Backups.Notice.init().model,
      }),
      message(Message.ChangedUrl({ url: url('/week/2026-02-30') })),
      Command.expectExact(
        RedirectInternal({ url: placeRouter(week('2026-11-26')) }),
      ),
      Command.resolve(RedirectInternal, Message.CompletedNavigateInternal()),
      model(model => {
        expect(model.route).toEqual(AppRoute.Home())
      }),
    )
  })

  test('an in-app link is followed without reloading', () => {
    story(
      update,
      given(at(AppRoute.NotFound({ path: '/nowhere' }))),
      message(
        Message.ClickedLink({
          request: UrlRequest.Internal({ url: url(homeRouter()) }),
        }),
      ),
      Command.expectExact(
        NavigateInternal({ url: `http://tauri.localhost${homeRouter()}` }),
      ),
      Command.resolve(NavigateInternal, Message.CompletedNavigateInternal()),
    )
  })

  test('leaving the backups page drops the words of a new key from the Model', () => {
    const backups = Backups.init().model
    story(
      update,
      given({
        ...at(AppRoute.Backups()),
        backups: {
          ...backups,
          newKey: {
            _tag: 'Shown',
            words: Redacted.make(['abandon']),
            fileText: Redacted.make('AGE-SECRET-KEY-1…'),
            publicKey: 'age1key',
            copy: { _tag: 'Idle' },
            save: { _tag: 'Idle' },
          },
        },
      }),
      message(Message.ChangedUrl({ url: url(settingsRouter()) })),
      model(model => {
        expect(model.backups.newKey).toEqual({ _tag: 'Idle' })
      }),
      Command.resolveAll(
        [
          Settings.LoadSettings,
          Settings.Message.SettledLoadSettings({ result: Result.fail('no') }),
        ],
        [
          Settings.LoadActiveHours,
          Settings.Message.SettledLoadActiveHours({
            result: Result.fail('no'),
          }),
        ],
        [
          Settings.LoadBackupStatus,
          Settings.Message.SettledLoadBackupStatus({
            result: Result.fail('no'),
          }),
        ],
        // NOTE: what was done on the page may change the calendar's backup notice.
        [
          Backups.Notice.LoadNoticeStatus,
          Backups.Notice.Message.SettledLoadNoticeStatus({
            request: 2,
            result: Result.fail('no'),
          }),
        ],
      ),
    )
  })

  test('following the Settings link opens the settings page, which asks Rust for them', () => {
    const settings = {
      closeToTray: true,
      startAtLogin: false,
      maps: 'system',
      systemMaps: 'openStreetMap',
      desktop: true,
      weatherPlace: null,
      precipitation: 'chance',
    } as const
    story(
      update,
      given(at(AppRoute.Home())),
      message(
        Message.ClickedLink({
          request: UrlRequest.Internal({ url: url(settingsRouter()) }),
        }),
      ),
      Command.expectExact(
        NavigateInternal({ url: `http://tauri.localhost${settingsRouter()}` }),
      ),
      Command.resolve(NavigateInternal, Message.CompletedNavigateInternal()),
      message(Message.ChangedUrl({ url: url(settingsRouter()) })),
      model(model => {
        expect(model.route).toEqual(AppRoute.Settings())
      }),
      Command.expectExact(
        Settings.LoadSettings(),
        Settings.LoadActiveHours(),
        Settings.LoadBackupStatus(),
      ),
      Command.resolve(
        Settings.LoadActiveHours,
        Settings.Message.SettledLoadActiveHours({ result: Result.fail('no') }),
      ),
      Command.resolve(
        Settings.LoadSettings,
        Settings.Message.SettledLoadSettings({
          result: Result.succeed(settings),
        }),
      ),
      Command.resolve(
        Settings.LoadBackupStatus,
        Settings.Message.SettledLoadBackupStatus({ result: Result.fail('no') }),
      ),
      model(model => {
        expect(model.settings.settings).toEqual(
          AsyncData.Success({ data: settings }),
        )
      }),
    )
  })

  test('leaving the calendar puts its open drawer away, so it comes back with its page in reach', () => {
    story(
      update,
      given(at(AppRoute.Calendar(week('2026-11-23')))),
      message(calendarMessage(Calendar.Message.ClickedOpenDrawer())),
      Command.resolve(
        Calendar.FocusDrawerControl,
        Calendar.Message.CompletedFocusDrawerControl(),
      ),
      model(model => {
        expect(model.calendar.drawer).toEqual({ _tag: 'Open' })
      }),
      message(Message.ChangedUrl({ url: url(settingsRouter()) })),
      model(model => {
        expect(model.calendar.drawer).toEqual({ _tag: 'Closed' })
      }),
      Command.resolve(
        Settings.LoadSettings,
        Settings.Message.SettledLoadSettings({ result: Result.fail('no') }),
      ),
      Command.resolve(
        Settings.LoadBackupStatus,
        Settings.Message.SettledLoadBackupStatus({ result: Result.fail('no') }),
      ),
      Command.resolve(
        Settings.LoadActiveHours,
        Settings.Message.SettledLoadActiveHours({ result: Result.fail('no') }),
      ),
    )
  })

  test('a file dropped on the calendar is imported on the import page', () => {
    const path = '/home/ana/you@gmail.com.zip'
    story(
      update,
      given(at(AppRoute.Home())),
      message(
        Message.GotTransferMessage({
          message: Transfer.Message.DroppedFile({ path }),
        }),
      ),
      Command.expectExact(
        Transfer.ImportFile({ path }),
        NavigateInternal({ url: transferRouter() }),
      ),
      model(model => {
        expect(model.transfer.import).toEqual(Transfer.Import.Importing())
      }),
      Command.resolveAll(
        [NavigateInternal, Message.CompletedNavigateInternal()],
        [
          Transfer.ImportFile,
          Transfer.Message.FailedImportFile({
            reason: "Couldn't read that file.",
          }),
        ],
      ),
    )
  })

  test('an import refreshes the calendar, keeping what it has open', () => {
    const report = {
      fileName: 'you@gmail.com.zip',
      calendars: [],
      unreadable: [],
    }
    const importing = modifyFields(at(AppRoute.Import()), {
      calendar: calendar =>
        modifyFields(calendar, {
          clock: () => AsyncData.Success({ data: clock }),
          types: () => AsyncData.Success({ data: [] }),
        }),
      transfer: transfer =>
        modifyFields(transfer, {
          import: () => Transfer.Import.Importing(),
        }),
    })
    story(
      update,
      given(importing),
      message(
        Message.GotTransferMessage({
          message: Transfer.Message.SucceededImportFile({ report }),
        }),
      ),
      model(model => {
        expect(model.calendar.types).toEqual(AsyncData.Refreshing({ data: [] }))
        expect(model.calendar.clock).toEqual(importing.calendar.clock)
        expect(model.calendar.editor).toEqual(importing.calendar.editor)
        expect(model.calendar.toast).toEqual(importing.calendar.toast)
        expect(model.transfer.import).toEqual(
          Transfer.Import.Imported({ report }),
        )
      }),
      Command.expectExact(Transfer.ListExportTypes(), Calendar.ListTypes()),
      Command.resolveAll(
        [
          Transfer.ListExportTypes,
          Transfer.Message.SettledListExportTypes({
            result: Result.succeed([]),
          }),
        ],
        [
          Calendar.ListTypes,
          Calendar.Message.SettledListTypes({ result: Result.succeed([]) }),
        ],
      ),
    )
  })
})
