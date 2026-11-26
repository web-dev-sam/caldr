import { Schema } from 'effect'
import { AsyncData } from 'foldkit'
import { defineTaggedUnion } from 'foldkit/schema'

import { Types } from '../../backend'

// MODEL

export const TypesData = AsyncData.Schema(Types, Schema.String)

export const Adding = defineTaggedUnion({
  Idle: {},
  Saving: {},
  Failed: { reason: Schema.String },
})

/** What is open for editing: one type's name in a field, or its colour in the palette. */
export const Editing = defineTaggedUnion({
  Nothing: {},
  Name: { id: Schema.String, original: Schema.String, value: Schema.String },
  Color: { id: Schema.String },
})

/** How a rename was sent: Enter keeps the keyboard on that type, leaving the field does not. */
export const RenameTrigger = defineTaggedUnion({
  Submitted: {},
  Blurred: {},
})

/** A rename on its way to Rust. The field closes as it is sent, so other edits can start meanwhile; the
 *  typed name shows until a fresh list carries it (`Saved`). */
export const Renaming = defineTaggedUnion({
  Idle: {},
  Saving: {
    id: Schema.String,
    original: Schema.String,
    name: Schema.String,
    trigger: RenameTrigger,
  },
  Saved: { id: Schema.String, name: Schema.String },
  Failed: { id: Schema.String, reason: Schema.String },
})

export const Recoloring = defineTaggedUnion({
  Idle: {},
  Failed: { id: Schema.String, reason: Schema.String },
})

export const Model = Schema.Struct({
  types: TypesData.schema,
  newName: Schema.String,
  adding: Adding,
  editing: Editing,
  renaming: Renaming,
  recoloring: Recoloring,
})
export type Model = typeof Model.Type
