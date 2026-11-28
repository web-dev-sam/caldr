import { Redacted, Schema, SchemaGetter } from 'effect'
import { AsyncData } from 'foldkit'
import { defineTaggedUnion } from 'foldkit/schema'

import { BackupPreview, BackupStatus, RestoreMode } from '../../backend'

// MODEL

export const StatusData = AsyncData.Schema(BackupStatus, Schema.String)

/** A private key the page holds for a while (a new key's words, a typed or loaded key): redacted,
 *  so it never shows in a log or in the dev tools.
 *  NOTE: the dev server keeps the Model across a reload as JSON; these encode as `null` there and
 *  come back empty, so a key never reaches it, and the rest of the Model still does. */
export const Secret = Schema.Redacted(Schema.String).annotate({
  toCodecJson: () =>
    Schema.link<Redacted.Redacted<string>>()(Schema.Null, {
      decode: SchemaGetter.transform(() => Redacted.make('')),
      encode: SchemaGetter.transform(() => null),
    }),
})
export const SecretWords = Schema.Redacted(
  Schema.Array(Schema.String),
).annotate({
  toCodecJson: () =>
    Schema.link<Redacted.Redacted<ReadonlyArray<string>>>()(Schema.Null, {
      decode: SchemaGetter.transform(() => Redacted.make([])),
      encode: SchemaGetter.transform(() => null),
    }),
})

/** What a change being saved shows as asked meanwhile: nothing (a notice answered, the folder, "I
 *  saved it"), a device chosen (one chosen meanwhile waits in `maybeNextId` and goes when the
 *  answer comes), or keeping copies turned on or off. */
export const Asked = defineTaggedUnion({
  Nothing: {},
  Device: { id: Schema.String, maybeNextId: Schema.Option(Schema.String) },
  KeepCopies: { isOn: Schema.Boolean },
})
export type Asked = typeof Asked.Type

/** A change to the backups on its way to Rust, numbered `request`: one at a time, shown as
 *  `asked` while it is saved. A refusal shows until the next. */
export const Change = defineTaggedUnion({
  Idle: {},
  Saving: { request: Schema.Number, asked: Asked },
  Failed: { reason: Schema.String },
})
export type Change = typeof Change.Type

/** Copying the words. */
export const Copy = defineTaggedUnion({
  Idle: {},
  Copied: {},
  Failed: { reason: Schema.String },
})
export type Copy = typeof Copy.Type

/** Saving the key file through the save dialog. */
export const Save = defineTaggedUnion({
  Idle: {},
  Saving: {},
  Saved: { fileName: Schema.String },
  Failed: { reason: Schema.String },
})
export type Save = typeof Save.Type

/** A new key: asked about first while a key exists (it replaces that one), being made, then its
 *  words shown until "I saved it" or the page is left; they live nowhere else. `publicKey` names
 *  the key "I saved it" marks. */
export const NewKey = defineTaggedUnion({
  Idle: {},
  /** "Make a new key" pressed while a key exists: the page asks first, in place. */
  Confirming: {},
  /** Numbered: the answer to an earlier make (another visit) is not this one's. */
  Making: { request: Schema.Number },
  Shown: {
    words: SecretWords,
    fileText: Secret,
    publicKey: Schema.String,
    copy: Copy,
    save: Save,
  },
  Failed: { reason: Schema.String },
})
export type NewKey = typeof NewKey.Type

/** Entering the key for a picked backup: typing, a key file being loaded, the backup being opened,
 *  or why it did not open. */
export const KeyStep = defineTaggedUnion({
  Editing: {},
  LoadingKeyFile: {},
  Opening: {},
  Failed: { reason: Schema.String },
})
export type KeyStep = typeof KeyStep.Type

/** A key file loading or the backup opening: the key is in use and stays as it is. */
export const isKeyBusy = KeyStep.isAnyOf(['LoadingKeyFile', 'Opening'])

/** A backup opened: choosing how to restore it, restoring, or why that failed. */
export const PreviewStep = defineTaggedUnion({
  Ready: {},
  Restoring: {},
  Failed: { reason: Schema.String },
})
export type PreviewStep = typeof PreviewStep.Type

/** Restoring: the file picker open, the key asked for, what the backup holds, then what was done. */
export const Restore = defineTaggedUnion({
  Idle: {},
  Choosing: {},
  Keying: { path: Schema.String, keyText: Secret, step: KeyStep },
  Previewing: {
    path: Schema.String,
    keyText: Secret,
    preview: BackupPreview,
    step: PreviewStep,
  },
  Restored: { mode: RestoreMode, types: Schema.Number, events: Schema.Number },
  Failed: { reason: Schema.String },
})
export type Restore = typeof Restore.Type

export const Model = Schema.Struct({
  status: StatusData.schema,
  /** The latest request whose answer is the status: a load, a change, a new key. */
  statusRequest: Schema.Number,
  change: Change,
  newKey: NewKey,
  restore: Restore,
  /** The latest request of the restore: a picker, opening, restoring. */
  restoreRequest: Schema.Number,
  /** Milliseconds since 1970 when the status arrived: for "last backup 3 h ago". */
  maybeNow: Schema.Option(Schema.Number),
})
export type Model = typeof Model.Type
