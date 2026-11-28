import { Option } from 'effect'
import { AsyncData, Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import {
  ChooseImportFile,
  ExportTo,
  ImportFile,
  ListExportTypes,
} from './command'
import { Message, OutMessage } from './message'
import { Export, Import, type Model, TypesData } from './model'

// INIT

/** The page as the app starts: it asks Rust for the types to export. */
export const init = (): Update.Return<Model, Message> => ({
  model: {
    types: TypesData.Loading(),
    import: Import.Idle(),
    export: Export.Idle(),
  },
  commands: [ListExportTypes()],
})

/** The page is shown again, or an import changed the document: the types may have changed; the
 *  last import's report stays. */
export const opened = (model: Model): Update.Return<Model, Message> => ({
  model: modifyFields(model, {
    types: types =>
      Option.getOrElse(AsyncData.revalidateOrLoad(types), () => types),
  }),
  commands: [ListExportTypes()],
})

/** The picker is open or a file is on its way in: another import waits for nothing and is let go. */
const isImporting = (state: Import): boolean =>
  Import.guards.Choosing(state) || Import.guards.Importing(state)

const startImport = (
  model: Model,
  path: string,
): Update.Return<Model, Message> => ({
  model: modifyFields(model, { import: () => Import.Importing() }),
  commands: [ImportFile({ path })],
})

// UPDATE

export const update = (model: Model, message: Message) =>
  Message.match<Update.ReturnWithOutMessage<Model, Message, OutMessage>>(
    message,
    {
      SettledListExportTypes: ({ result }) => ({
        model: modifyFields(model, { types: AsyncData.settle(result) }),
      }),

      ClickedRetryListExportTypes: () => ({
        model: modifyFields(model, { types: () => TypesData.Loading() }),
        commands: [ListExportTypes()],
      }),

      ClickedImportFile: () =>
        isImporting(model.import)
          ? { model }
          : {
              model: modifyFields(model, { import: () => Import.Choosing() }),
              commands: [ChooseImportFile()],
            },

      SucceededChooseImportFile: ({ maybePath }) =>
        Option.match(maybePath, {
          onNone: () => ({
            model: modifyFields(model, { import: () => Import.Idle() }),
          }),
          onSome: path => startImport(model, path),
        }),

      FailedChooseImportFile: ({ reason }) => ({
        model: modifyFields(model, { import: () => Import.Failed({ reason }) }),
      }),

      DroppedFile: ({ path }) =>
        isImporting(model.import)
          ? { model }
          : Update.withOutMessage(
              startImport(model, path),
              OutMessage.ReceivedDrop(),
            ),

      SucceededImportFile: ({ report }) =>
        Update.withOutMessage(
          opened(
            modifyFields(model, { import: () => Import.Imported({ report }) }),
          ),
          OutMessage.Imported(),
        ),

      FailedImportFile: ({ reason }) => ({
        model: modifyFields(model, { import: () => Import.Failed({ reason }) }),
      }),

      ClickedExport: ({ maybeTypeId }) =>
        Export.guards.Exporting(model.export)
          ? { model }
          : {
              model: modifyFields(model, {
                export: () => Export.Exporting(),
              }),
              commands: [ExportTo({ maybeTypeId })],
            },

      SucceededExportTo: ({ maybeTypeId, maybeFileName }) => ({
        model: modifyFields(model, {
          export: () =>
            Option.match(maybeFileName, {
              onNone: () => Export.Idle(),
              onSome: fileName => Export.Exported({ maybeTypeId, fileName }),
            }),
        }),
      }),

      FailedExportTo: ({ maybeTypeId, reason }) => ({
        model: modifyFields(model, {
          export: () => Export.Failed({ maybeTypeId, reason }),
        }),
      }),
    },
  )
