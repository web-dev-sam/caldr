import { Option, Result } from 'effect'
import {
  Command,
  click,
  expect,
  given,
  role,
  scene,
  text,
  withViewInputs,
  within,
} from 'foldkit/scene'
import { describe, test } from 'vitest'

import {
  ChooseImportFile,
  ExportTo,
  ImportFile,
  ListExportTypes,
} from './command'
import { Message } from './message'
import { Export, Import, type Model, TypesData } from './model'
import { update } from './update'
import { view } from './view'

const sceneView = withViewInputs(view, { calendarHref: '/' })()

const work = {
  id: '00000000-0000-4000-8000-000000000001',
  name: 'Work',
  color: 'blue' as const,
}

const shown: Model = {
  types: TypesData.Success({ data: [work] }),
  import: Import.Idle(),
  export: Export.Idle(),
}

const report = {
  fileName: 'you@gmail.com.zip',
  calendars: [
    {
      kind: { ...work, name: 'Personal' },
      added: 5,
      updated: 1,
      unchanged: 2,
      notes: [
        {
          event: 'Yoga',
          line: 78,
          what: 'VALARM',
          why: 'not imported: a second reminder is not supported',
        },
      ],
    },
  ],
  unreadable: [
    { name: 'broken', reason: 'line 2: BEGIN:VCALENDAR is never closed' },
  ],
}

describe('view', () => {
  test('the page offers import, export everything, and one calendar on its own', () => {
    scene(
      { update, view: sceneView },
      given(shown),
      expect(role('heading', { name: 'Import and export' })).toExist(),
      expect(role('link', { name: 'Calendar' })).toHaveAttr('href', '/'),
      expect(
        text(
          'On a computer, in Google Calendar: a calendar’s ⋮ → Settings and sharing → Calendar settings → Export calendar. All of them at once: Settings → Import & export → Export.',
        ),
      ).toExist(),
      expect(role('button', { name: 'Import a file…' })).toExist(),
      expect(role('button', { name: 'Export everything' })).toExist(),
      expect(role('button', { name: 'Export Work' })).toExist(),
    )
  })

  test('importing a file shows, per calendar, what came in and what was not kept', () => {
    scene(
      { update, view: sceneView },
      given(shown),
      click(role('button', { name: 'Import a file…' })),
      Command.resolve(
        ChooseImportFile,
        Message.SucceededChooseImportFile({
          maybePath: Option.some('/home/ana/you@gmail.com.zip'),
        }),
      ),
      expect(role('status')).toHaveText('Importing…'),
      expect(role('button', { name: 'Import a file…' })).toBeDisabled(),
      Command.resolve(ImportFile, Message.SucceededImportFile({ report })),
      Command.resolve(
        ListExportTypes,
        Message.SettledListExportTypes({ result: Result.succeed([work]) }),
      ),
      expect(role('status')).toHaveText(
        'Imported you@gmail.com.zip. 1 calendar was not imported.',
      ),
      expect(text('5 added, 1 updated, 2 unchanged')).toExist(),
      expect(text('1 thing was not kept as written')).toExist(),
      expect(
        text(
          'Yoga: VALARM (line 78), not imported: a second reminder is not supported',
        ),
      ).toExist(),
      expect(text('broken')).toExist(),
      expect(
        text('Not imported: line 2: BEGIN:VCALENDAR is never closed'),
      ).toExist(),
      expect(role('link', { name: 'Show in calendar' })).toHaveAttr(
        'href',
        '/',
      ),
    )
  })

  test('a refused file is explained in a plain sentence', () => {
    scene(
      { update, view: sceneView },
      given(shown),
      click(role('button', { name: 'Import a file…' })),
      Command.resolve(
        ChooseImportFile,
        Message.SucceededChooseImportFile({
          maybePath: Option.some('/tmp/notes.ics'),
        }),
      ),
      Command.resolve(
        ImportFile,
        Message.FailedImportFile({
          reason: "Couldn't read that file: it is not a calendar file.",
        }),
      ),
      expect(role('alert')).toHaveText(
        "Couldn't read that file: it is not a calendar file.",
      ),
    )
  })

  test('an export names the file it saved under the button that asked for it', () => {
    scene(
      { update, view: sceneView },
      given(shown),
      click(role('button', { name: 'Export Work' })),
      Command.expectExact(ExportTo({ maybeTypeId: Option.some(work.id) })),
      expect(role('button', { name: 'Export everything' })).toBeDisabled(),
      Command.resolve(
        ExportTo,
        Message.SucceededExportTo({
          maybeTypeId: Option.some(work.id),
          maybeFileName: Option.some('Work.ics'),
        }),
      ),
      expect(within(role('list'), role('status'))).toHaveText(
        'Saved Work.ics.',
      ),
      click(role('button', { name: 'Export everything' })),
      Command.resolve(
        ExportTo,
        Message.SucceededExportTo({
          maybeTypeId: Option.none(),
          maybeFileName: Option.some('caldr.zip'),
        }),
      ),
      expect(role('status')).toHaveText('Saved caldr.zip.'),
      expect(within(role('list'), role('status'))).toBeAbsent(),
    )
  })

  test('with no calendars there is nothing to export one by one', () => {
    scene(
      { update, view: sceneView },
      given({ ...shown, types: TypesData.Success({ data: [] }) }),
      expect(text('Export one calendar')).toBeAbsent(),
      expect(role('button', { name: 'Export everything' })).toExist(),
    )
  })

  test('the announced report counts the calendars that were not imported', () => {
    const broken = { name: 'broken', reason: 'line 2: no END:VCALENDAR' }
    scene(
      { update, view: sceneView },
      given({
        ...shown,
        import: Import.Imported({
          report: { ...report, unreadable: [broken, broken] },
        }),
      }),
      expect(role('status')).toHaveText(
        'Imported you@gmail.com.zip. 2 calendars were not imported.',
      ),
    )
    scene(
      { update, view: sceneView },
      given({
        ...shown,
        import: Import.Imported({ report: { ...report, unreadable: [] } }),
      }),
      expect(role('status')).toHaveText('Imported you@gmail.com.zip.'),
    )
  })

  test('a picker that fails to open says why, and can be opened again', () => {
    scene(
      { update, view: sceneView },
      given(shown),
      click(role('button', { name: 'Import a file…' })),
      Command.resolve(
        ChooseImportFile,
        Message.FailedChooseImportFile({
          reason: 'caldr stopped working on that; try again.',
        }),
      ),
      expect(role('alert')).toHaveText(
        'caldr stopped working on that; try again.',
      ),
      expect(role('button', { name: 'Import a file…' })).toBeEnabled(),
    )
  })

  test('an export that fails says why, and can be tried again', () => {
    scene(
      { update, view: sceneView },
      given(shown),
      click(role('button', { name: 'Export everything' })),
      Command.resolve(
        ExportTo,
        Message.FailedExportTo({
          maybeTypeId: Option.none(),
          reason: "Couldn't save the file.",
        }),
      ),
      expect(role('alert')).toHaveText("Couldn't save the file."),
      expect(within(role('list'), role('alert'))).toBeAbsent(),
      expect(role('button', { name: 'Export everything' })).toBeEnabled(),
      click(role('button', { name: 'Export Work' })),
      expect(role('alert')).toBeAbsent(),
      Command.resolve(
        ExportTo,
        Message.FailedExportTo({
          maybeTypeId: Option.some(work.id),
          reason: "Couldn't save the file.",
        }),
      ),
      expect(within(role('list'), role('alert'))).toHaveText(
        "Couldn't save the file.",
      ),
    )
  })

  test('types that failed to load explain why and can be asked for again', () => {
    scene(
      { update, view: sceneView },
      given({
        ...shown,
        types: TypesData.Failure({
          error: 'caldr stopped working on that; try again.',
        }),
      }),
      expect(role('alert')).toHaveText(
        'caldr stopped working on that; try again.',
      ),
      click(role('button', { name: 'Try again' })),
      Command.expectExact(ListExportTypes()),
      Command.resolve(
        ListExportTypes,
        Message.SettledListExportTypes({ result: Result.succeed([work]) }),
      ),
      expect(role('button', { name: 'Export Work' })).toExist(),
    )
  })
})
