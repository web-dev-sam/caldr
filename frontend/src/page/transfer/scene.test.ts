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
  test('the page says what it imports and how to get Google’s export', () => {
    scene(
      { update, view: sceneView },
      given(shown),
      expect(role('heading', { name: 'Import and export' })).toExist(),
      expect(role('link', { name: 'Calendar' })).toHaveAttr('href', '/'),
      expect(
        text(
          'To get Google’s export: Google Calendar → Settings → Import & export → Export.',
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
      expect(text('Imported you@gmail.com.zip.')).toExist(),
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

  test('exporting a type names the file it saved', () => {
    scene(
      { update, view: sceneView },
      given(shown),
      click(role('button', { name: 'Export Work' })),
      Command.expectExact(ExportTo({ maybeTypeId: Option.some(work.id) })),
      expect(role('button', { name: 'Export everything' })).toBeDisabled(),
      Command.resolve(
        ExportTo,
        Message.SucceededExportTo({ maybeFileName: Option.some('Work.ics') }),
      ),
      expect(role('status')).toHaveText('Saved Work.ics.'),
    )
  })

  test('with no types there is nothing to export one by one', () => {
    scene(
      { update, view: sceneView },
      given({ ...shown, types: TypesData.Success({ data: [] }) }),
      expect(text('No types to export yet.')).toExist(),
    )
  })
})
