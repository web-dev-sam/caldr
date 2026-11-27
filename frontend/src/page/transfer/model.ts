import { Schema } from 'effect'
import { AsyncData } from 'foldkit'
import { defineTaggedUnion } from 'foldkit/schema'

import { ImportReport, Types } from '../../backend'

// MODEL

export const TypesData = AsyncData.Schema(Types, Schema.String)

/** The import: the picker open, a file on its way in, what the last one did, or why it failed. The
 *  last import's report stays until the next, also when the page is left and opened again. */
export const Import = defineTaggedUnion({
  Idle: {},
  Choosing: {},
  Importing: {},
  Imported: { report: ImportReport },
  Failed: { reason: Schema.String },
})
export type Import = typeof Import.Type

/** An export: the save dialog open and the file being written, the name of the file written, or
 *  why it failed. */
export const Export = defineTaggedUnion({
  Idle: {},
  Exporting: {},
  Exported: { fileName: Schema.String },
  Failed: { reason: Schema.String },
})
export type Export = typeof Export.Type

export const Model = Schema.Struct({
  /** The types to export, one by one. */
  types: TypesData.schema,
  import: Import,
  export: Export,
})
export type Model = typeof Model.Type
