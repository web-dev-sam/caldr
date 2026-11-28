import { Option, Result } from 'effect'
import { AsyncData } from 'foldkit'
import {
  Command,
  click,
  expect,
  given,
  label,
  role,
  scene,
  text,
  type,
  within,
} from 'foldkit/scene'
import { modifyFields } from 'foldkit/struct'
import { describe, test } from 'vitest'

import { type Model } from './model'
import { Backups, Calendar, Devices, Settings, Transfer } from './page'
import { AppRoute } from './route'
import { update } from './update'
import { view } from './view'

const at = (route: AppRoute): Model => ({
  route,
  calendar: Calendar.init(Option.none()).model,
  settings: Settings.init().model,
  backups: Backups.init().model,
  transfer: Transfer.init().model,
  devices: Devices.init().model,
  backupNotice: Backups.Notice.init().model,
})

describe('app', () => {
  test('the root address shows the calendar with its types and its controls', () => {
    scene(
      { update, view },
      given(at(AppRoute.Home())),
      expect(role('heading', { name: 'Calendars' })).toExist(),
      expect(role('button', { name: 'Today' })).toExist(),
      expect(role('button', { name: 'New event' })).toExist(),
      type(label('New calendar name'), 'Work'),
      expect(label('New calendar name')).toHaveValue('Work'),
    )
  })

  test('the calendar links to the settings page from the foot of its sidebar', () => {
    scene(
      { update, view },
      given(at(AppRoute.Home())),
      expect(
        within(
          role('complementary', { name: 'Calendars' }),
          role('link', { name: 'Settings' }),
        ),
      ).toHaveAttr('href', '/settings'),
    )
  })

  test('the calendar links to import and export above the settings', () => {
    scene(
      { update, view },
      given(at(AppRoute.Home())),
      expect(
        within(
          role('complementary', { name: 'Calendars' }),
          role('link', { name: 'Import and export' }),
        ),
      ).toHaveAttr('href', '/import'),
    )
  })

  test('the import address shows the import and export page, not the calendar', () => {
    scene(
      { update, view },
      given(at(AppRoute.Import())),
      expect(role('heading', { name: 'Import and export' })).toExist(),
      expect(role('button', { name: 'Import a file…' })).toExist(),
      expect(role('link', { name: 'Calendar' })).toHaveAttr('href', '/'),
      expect(role('button', { name: 'New event' })).not.toExist(),
    )
  })

  test('the devices address shows the devices page, linked from the sidebar', () => {
    scene(
      { update, view },
      given(at(AppRoute.Home())),
      expect(
        within(
          role('complementary', { name: 'Calendars' }),
          role('link', { name: 'Devices' }),
        ),
      ).toHaveAttr('href', '/devices'),
    )
    scene(
      { update, view },
      given(at(AppRoute.Devices())),
      expect(role('heading', { name: 'Devices' })).toExist(),
      expect(role('link', { name: 'Calendar' })).toHaveAttr('href', '/'),
      expect(role('button', { name: 'New event' })).not.toExist(),
    )
  })

  test('an unknown address offers the way back', () => {
    scene(
      { update, view },
      given(at(AppRoute.NotFound({ path: '/nowhere' }))),
      expect(text('caldr has no page at /nowhere.')).toExist(),
      expect(role('link', { name: 'Back to the calendar' })).toHaveAttr(
        'href',
        '/',
      ),
    )
  })

  test('the settings address shows the settings page, not the calendar', () => {
    scene(
      { update, view },
      given(at(AppRoute.Settings())),
      expect(role('heading', { name: 'Settings' })).toExist(),
      expect(role('link', { name: 'Calendar' })).toHaveAttr('href', '/'),
      expect(role('button', { name: 'New event' })).not.toExist(),
    )
  })

  test('a file imported on the import page makes the calendar ask for its types and days again', () => {
    const shown = { view: 'week' as const, date: '2026-11-23' }
    // The calendar keeps the weeks on either side ready, so all three are read again.
    const weeks = ['2026-11-16', '2026-11-23', '2026-11-30'].map(date => ({
      view: 'week' as const,
      date,
    }))
    const path = '/home/ana/you@gmail.com.zip'
    scene(
      { update, view },
      given({
        ...at(AppRoute.Import()),
        calendar: modifyFields(Calendar.init(Option.some(shown)).model, {
          types: () => AsyncData.Success({ data: [] }),
        }),
      }),
      click(role('button', { name: 'Import a file…' })),
      Command.resolve(
        Transfer.ChooseImportFile,
        Transfer.Message.SucceededChooseImportFile({
          maybePath: Option.some(path),
        }),
      ),
      Command.resolve(
        Transfer.ImportFile,
        Transfer.Message.SucceededImportFile({
          report: {
            fileName: 'you@gmail.com.zip',
            calendars: [],
            unreadable: [],
          },
        }),
      ),
      Command.expectExact(
        Transfer.ListExportTypes(),
        Calendar.ListTypes(),
        ...weeks.map(place => Calendar.LoadGrid({ place, generation: 1 })),
      ),
      expect(role('status')).toHaveText('Imported you@gmail.com.zip.'),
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
        ...weeks.map(
          place =>
            [
              Calendar.LoadGrid({ place, generation: 1 }),
              Calendar.Message.SettledLoadGrid({
                place,
                generation: 1,
                result: Result.fail("Couldn't read the calendar."),
              }),
            ] as const,
        ),
      ),
    )
  })

  test('a backup key not saved shows a line above the calendar that leads to the backups', () => {
    const home = at(AppRoute.Home())
    scene(
      { update, view },
      given({
        ...home,
        backupNotice: {
          ...home.backupNotice,
          maybeKind: Option.some('notSaved'),
        },
      }),
      expect(
        text("Save your backup key: without it backups can't be read."),
      ).toExist(),
      expect(role('link', { name: 'Open backups' })).toHaveAttr(
        'href',
        '/backups',
      ),
      expect(role('button', { name: 'New event' })).toExist(),
    )
  })
})
