import { Option, Result } from 'effect'
import {
  Command,
  expectNoOutMessage,
  expectOutMessage,
  given,
  message,
  model,
  story,
} from 'foldkit/story'
import { describe, expect, test } from 'vitest'

import {
  ChooseImportFile,
  ExportTo,
  ImportFile,
  ListExportTypes,
} from './command'
import { Message, OutMessage } from './message'
import { Export, Import, type Model, TypesData } from './model'
import { init, opened, update } from './update'

const work = {
  id: '00000000-0000-4000-8000-000000000001',
  name: 'Work',
  color: 'blue' as const,
}

const report = {
  fileName: 'you@gmail.com.zip',
  calendars: [
    {
      kind: { ...work, name: 'Personal' },
      added: 5,
      updated: 0,
      unchanged: 0,
      notes: [],
    },
  ],
  unreadable: [],
}

const shown: Model = {
  types: TypesData.Success({ data: [work] }),
  import: Import.Idle(),
  export: Export.Idle(),
}

describe('update', () => {
  test('the page asks Rust for the types to export as it opens', () => {
    const start = init()
    expect(start.commands?.map(command => command.name)).toEqual([
      'ListExportTypes',
    ])
    story(
      update,
      given(start.model),
      message(
        Message.SettledListExportTypes({ result: Result.succeed([work]) }),
      ),
      model(model => {
        expect(model.types).toEqual(TypesData.Success({ data: [work] }))
      }),
    )
  })

  test('a picked file is imported, and the report says what it did', () => {
    story(
      update,
      given(shown),
      message(Message.ClickedImportFile()),
      Command.expectExact(ChooseImportFile()),
      model(model => {
        expect(model.import).toEqual(Import.Choosing())
      }),
      Command.resolve(
        ChooseImportFile,
        Message.SucceededChooseImportFile({
          maybePath: Option.some('/home/ana/you@gmail.com.zip'),
        }),
      ),
      Command.expectExact(ImportFile({ path: '/home/ana/you@gmail.com.zip' })),
      model(model => {
        expect(model.import).toEqual(Import.Importing())
      }),
      Command.resolve(ImportFile, Message.SucceededImportFile({ report })),
      expectOutMessage(OutMessage.Imported()),
      model(model => {
        expect(model.import).toEqual(Import.Imported({ report }))
        expect(model.types).toEqual(TypesData.Refreshing({ data: [work] }))
      }),
      Command.resolve(
        ListExportTypes,
        Message.SettledListExportTypes({ result: Result.succeed([work]) }),
      ),
    )
  })

  test('closing the picker without a file imports nothing', () => {
    story(
      update,
      given(shown),
      message(Message.ClickedImportFile()),
      Command.resolve(
        ChooseImportFile,
        Message.SucceededChooseImportFile({ maybePath: Option.none() }),
      ),
      Command.expectNone(),
      model(model => {
        expect(model.import).toEqual(Import.Idle())
      }),
    )
  })

  test('a picker that fails to open says why, and the next click opens it again', () => {
    const reason = 'caldr stopped working on that; try again.'
    story(
      update,
      given(shown),
      message(Message.ClickedImportFile()),
      Command.resolve(
        ChooseImportFile,
        Message.FailedChooseImportFile({ reason }),
      ),
      model(model => {
        expect(model.import).toEqual(Import.Failed({ reason }))
      }),
      message(Message.ClickedImportFile()),
      Command.expectExact(ChooseImportFile()),
      Command.resolve(
        ChooseImportFile,
        Message.SucceededChooseImportFile({ maybePath: Option.none() }),
      ),
    )
  })

  test('a file that is no calendar says so', () => {
    const reason = "Couldn't read that file: it is not a calendar file."
    story(
      update,
      given(shown),
      message(Message.DroppedFile({ path: '/home/ana/notes.zip' })),
      expectOutMessage(OutMessage.ReceivedDrop()),
      Command.resolve(ImportFile, Message.FailedImportFile({ reason })),
      model(model => {
        expect(model.import).toEqual(Import.Failed({ reason }))
      }),
    )
  })

  test('a file dropped while one is importing is let go', () => {
    story(
      update,
      given({ ...shown, import: Import.Importing() }),
      message(Message.DroppedFile({ path: '/b.ics' })),
      expectNoOutMessage(),
      Command.expectNone(),
      model(model => {
        expect(model.import).toEqual(Import.Importing())
      }),
    )
  })

  test('an export names the file written, and a cancelled one says nothing', () => {
    story(
      update,
      given(shown),
      message(Message.ClickedExport({ maybeTypeId: Option.some(work.id) })),
      Command.expectExact(ExportTo({ maybeTypeId: Option.some(work.id) })),
      Command.resolve(
        ExportTo,
        Message.SucceededExportTo({
          maybeTypeId: Option.some(work.id),
          maybeFileName: Option.some('Work.ics'),
        }),
      ),
      model(model => {
        expect(model.export).toEqual(
          Export.Exported({
            maybeTypeId: Option.some(work.id),
            fileName: 'Work.ics',
          }),
        )
      }),
      message(Message.ClickedExport({ maybeTypeId: Option.none() })),
      model(model => {
        expect(model.export).toEqual(Export.Exporting())
      }),
      Command.resolve(
        ExportTo,
        Message.SucceededExportTo({
          maybeTypeId: Option.none(),
          maybeFileName: Option.none(),
        }),
      ),
      model(model => {
        expect(model.export).toEqual(Export.Idle())
      }),
    )
  })

  test('an export that fails says why, and the buttons work again', () => {
    const reason = "Couldn't save the file."
    story(
      update,
      given(shown),
      message(Message.ClickedExport({ maybeTypeId: Option.none() })),
      Command.resolve(
        ExportTo,
        Message.FailedExportTo({ maybeTypeId: Option.none(), reason }),
      ),
      model(model => {
        expect(model.export).toEqual(
          Export.Failed({ maybeTypeId: Option.none(), reason }),
        )
      }),
      message(Message.ClickedExport({ maybeTypeId: Option.none() })),
      Command.expectExact(ExportTo({ maybeTypeId: Option.none() })),
      Command.resolve(
        ExportTo,
        Message.SucceededExportTo({
          maybeTypeId: Option.none(),
          maybeFileName: Option.none(),
        }),
      ),
    )
  })

  test('types that fail to load can be asked for again', () => {
    const reason = 'caldr stopped working on that; try again.'
    story(
      update,
      given(init().model),
      message(Message.SettledListExportTypes({ result: Result.fail(reason) })),
      model(model => {
        expect(model.types).toEqual(TypesData.Failure({ error: reason }))
      }),
      message(Message.ClickedRetryListExportTypes()),
      Command.expectExact(ListExportTypes()),
      model(model => {
        expect(model.types).toEqual(TypesData.Loading())
      }),
      Command.resolve(
        ListExportTypes,
        Message.SettledListExportTypes({ result: Result.succeed([work]) }),
      ),
      model(model => {
        expect(model.types).toEqual(TypesData.Success({ data: [work] }))
      }),
    )
  })

  test('opened again, the page keeps the last report and asks for the types again', () => {
    const imported = { ...shown, import: Import.Imported({ report }) }
    const reopened = opened(imported)
    expect(reopened.model.import).toEqual(Import.Imported({ report }))
    expect(reopened.model.types).toEqual(TypesData.Refreshing({ data: [work] }))
    expect(reopened.commands?.map(command => command.name)).toEqual([
      'ListExportTypes',
    ])
  })
})
