import { Option, Redacted } from 'effect'
import { AsyncData, type Command, Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import { type BackupStatus } from '../../backend'
import * as LatestRequest from '../../domain/latestRequest'
import {
  ChooseBackupFile,
  ChooseBackupFolder,
  ConfirmBackupKeySaved,
  CopyWords,
  Focus,
  KeepBackupDevice,
  LoadBackupStatus,
  MakeBackupKey,
  OpenBackup,
  ReadKeyFile,
  RestoreBackup,
  SaveBackupKey,
  SetBackupDevice,
  UseNewBackupKey,
  chooseBackupFileButtonId,
  headingId,
  keyInputId,
  previewHeadingId,
  wordsHeadingId,
} from './command'
import { Message, OutMessage } from './message'
import {
  Change,
  Copy,
  KeyStep,
  type Model,
  NewKey,
  PreviewStep,
  Restore,
  Save,
  StatusData,
  isKeyBusy,
} from './model'

type UpdateReturn = Update.Return<Model, Message>

// INIT

/** The page with nothing asked yet; request numbers go on from `statusRequest` and
 *  `restoreRequest`, so an answer to an earlier visit never passes for one to this. */
const blank = (statusRequest: number, restoreRequest: number): Model => ({
  status: StatusData.Loading(),
  statusRequest,
  change: Change.Idle(),
  newKey: NewKey.Idle(),
  restore: Restore.Idle(),
  restoreRequest,
  maybeNow: Option.none(),
})

const load = (model: Model): UpdateReturn => {
  const request = LatestRequest.next(model.statusRequest)
  return {
    model: modifyFields(model, { statusRequest: () => request }),
    commands: [LoadBackupStatus({ request })],
  }
}

/** The page as the app starts at `/backups`: it asks Rust for the backups. */
export const init = (): UpdateReturn =>
  load(blank(LatestRequest.none, LatestRequest.none))

/** The page left: a new key's words and a typed key go with it. Answers still on their way find
 *  their requests stale. */
export const left = (model: Model): Model =>
  blank(
    LatestRequest.next(model.statusRequest),
    LatestRequest.next(model.restoreRequest),
  )

/** The page opened again: afresh, asking Rust for the backups. */
export const opened = (model: Model): UpdateReturn => load(left(model))

// UPDATE

/** Sends a change to the backups, the only one in flight; another waits for nothing and is let go. */
const startChange = (
  model: Model,
  toCommand: (request: number) => Command.Command<Message>,
  maybeDeviceId: Option.Option<string> = Option.none(),
): UpdateReturn => {
  if (Change.guards.Saving(model.change)) {
    return { model }
  }
  const request = LatestRequest.next(model.statusRequest)
  return {
    model: modifyFields(model, {
      statusRequest: () => request,
      change: () =>
        Change.Saving({
          request,
          maybeDeviceId,
          maybeNextDeviceId: Option.none(),
        }),
    }),
    commands: [toCommand(request)],
  }
}

/** Writes the status an answer numbered `request` brought, when no newer request was sent. */
const writeStatus = (
  model: Model,
  {
    request,
    status,
    now,
  }: { request: number; status: BackupStatus; now: number },
): Model =>
  LatestRequest.isLatest(model.statusRequest, request)
    ? modifyFields(model, {
        status: () => StatusData.Success({ data: status }),
        maybeNow: () => Option.some(now),
      })
    : model

/** Ends the change numbered `request` with `after`; another change's answer leaves it saving. A
 *  device chosen while it was saved goes now. */
const endChange = (
  model: Model,
  request: number,
  after: Change,
): UpdateReturn => {
  const change = model.change
  if (!Change.guards.Saving(change) || change.request !== request) {
    return { model }
  }
  const ended = modifyFields(model, { change: () => after })
  return Option.match(change.maybeNextDeviceId, {
    onNone: () => ({ model: ended }),
    onSome: id => chooseDevice(ended, id),
  })
}

const chooseDevice = (model: Model, id: string): UpdateReturn =>
  startChange(
    model,
    request => SetBackupDevice({ request, id }),
    Option.some(id),
  )

const settleChange = (
  model: Model,
  answer: { request: number; status: BackupStatus; now: number },
): UpdateReturn =>
  endChange(writeStatus(model, answer), answer.request, Change.Idle())

const refuseChange = (
  model: Model,
  { request, reason }: { request: number; reason: string },
): UpdateReturn => endChange(model, request, Change.Failed({ reason }))

/** Whether `request` answers the make shown as being made now. */
const isMakeAnswer = (newKey: NewKey, request: number): boolean =>
  NewKey.guards.Making(newKey) &&
  LatestRequest.isLatest(newKey.request, request)

/** A new restore request: its number becomes the latest, so any earlier answer is stale. */
const startRestore = (
  model: Model,
  restore: (request: number) => Restore,
  toCommand: (request: number) => Command.Command<Message>,
): UpdateReturn => {
  const request = LatestRequest.next(model.restoreRequest)
  return {
    model: modifyFields(model, {
      restoreRequest: () => request,
      restore: () => restore(request),
    }),
    commands: [toCommand(request)],
  }
}

/** Changes the restore when `request` is the latest and it is in the Keying state. */
const withKeying = (
  model: Model,
  request: number,
  change: (keying: typeof Restore.Keying.Type) => Restore,
): UpdateReturn => {
  const restore = model.restore
  return LatestRequest.isLatest(model.restoreRequest, request) &&
    Restore.guards.Keying(restore)
    ? { model: modifyFields(model, { restore: () => change(restore) }) }
    : { model }
}

/** Changes the words' Copy or Save state while they are shown. */
const withShown = (
  model: Model,
  change: (shown: typeof NewKey.Shown.Type) => NewKey,
): UpdateReturn => {
  const newKey = model.newKey
  return NewKey.guards.Shown(newKey)
    ? { model: modifyFields(model, { newKey: () => change(newKey) }) }
    : { model }
}

/** The public half "I saved it" names: the key whose words are shown, else the calendar's. */
const keyToConfirm = (model: Model): Option.Option<string> =>
  NewKey.guards.Shown(model.newKey)
    ? Option.some(model.newKey.publicKey)
    : Option.flatMap(AsyncData.getData(model.status), status =>
        Option.fromNullishOr(status.publicKey),
      )

export const update = (model: Model, message: Message) =>
  Message.match<Update.ReturnWithOutMessage<Model, Message, OutMessage>>(
    message,
    {
      SettledLoadBackupStatus: ({ request, result, now }) =>
        LatestRequest.isLatest(model.statusRequest, request)
          ? {
              model: modifyFields(model, {
                status: AsyncData.settle(result),
                maybeNow: () => Option.some(now),
              }),
            }
          : { model },

      ClickedRetryLoadBackupStatus: () =>
        load(modifyFields(model, { status: () => StatusData.Loading() })),

      ClickedMakeKey: () => {
        if (
          NewKey.guards.Making(model.newKey) ||
          NewKey.guards.Shown(model.newKey) ||
          Change.guards.Saving(model.change)
        ) {
          return { model }
        }
        const request = LatestRequest.next(model.statusRequest)
        return {
          model: modifyFields(model, {
            statusRequest: () => request,
            newKey: () => NewKey.Making({ request }),
          }),
          commands: [MakeBackupKey({ request })],
        }
      },

      // NOTE: the words land only on the page that asked for them, from the make it shows.
      SucceededMakeBackupKey: ({ words, fileText, publicKey, ...answer }) =>
        isMakeAnswer(model.newKey, answer.request)
          ? {
              model: modifyFields(writeStatus(model, answer), {
                newKey: () =>
                  NewKey.Shown({
                    words,
                    fileText,
                    publicKey,
                    copy: Copy.Idle(),
                    save: Save.Idle(),
                  }),
              }),
              commands: [Focus({ elementId: wordsHeadingId })],
            }
          : { model },

      FailedMakeBackupKey: ({ request, reason }) =>
        isMakeAnswer(model.newKey, request)
          ? {
              model: modifyFields(model, {
                newKey: () => NewKey.Failed({ reason }),
              }),
            }
          : { model },

      ClickedCopyWords: () =>
        NewKey.guards.Shown(model.newKey)
          ? { model, commands: [CopyWords({ words: model.newKey.words })] }
          : { model },

      SucceededCopyWords: () =>
        withShown(model, shown =>
          NewKey.Shown({ ...shown, copy: Copy.Copied() }),
        ),

      FailedCopyWords: ({ reason }) =>
        withShown(model, shown =>
          NewKey.Shown({ ...shown, copy: Copy.Failed({ reason }) }),
        ),

      ClickedSaveKeyFile: () => {
        const newKey = model.newKey
        return NewKey.guards.Shown(newKey) && !Save.guards.Saving(newKey.save)
          ? {
              model: modifyFields(model, {
                newKey: () => NewKey.Shown({ ...newKey, save: Save.Saving() }),
              }),
              commands: [SaveBackupKey({ fileText: newKey.fileText })],
            }
          : { model }
      },

      SucceededSaveBackupKey: ({ maybeFileName }) =>
        withShown(model, shown =>
          NewKey.Shown({
            ...shown,
            save: Option.match(maybeFileName, {
              onNone: () => Save.Idle(),
              onSome: fileName => Save.Saved({ fileName }),
            }),
          }),
        ),

      FailedSaveBackupKey: ({ reason }) =>
        withShown(model, shown =>
          NewKey.Shown({ ...shown, save: Save.Failed({ reason }) }),
        ),

      // NOTE: the words go at once; a refusal to note it shows on the page, with the reminder.
      ClickedKeySaved: () =>
        Option.match(keyToConfirm(model), {
          onNone: () => ({ model }),
          onSome: publicKey =>
            NewKey.guards.Making(model.newKey) ||
            Change.guards.Saving(model.change)
              ? { model }
              : Update.combine(model, [
                  stepModel =>
                    startChange(stepModel, request =>
                      ConfirmBackupKeySaved({ request, publicKey }),
                    ),
                  stepModel =>
                    NewKey.guards.Shown(stepModel.newKey)
                      ? {
                          model: modifyFields(stepModel, {
                            newKey: () => NewKey.Idle(),
                          }),
                          commands: [Focus({ elementId: headingId })],
                        }
                      : { model: stepModel },
                ]),
        }),

      SucceededConfirmBackupKeySaved: answer => settleChange(model, answer),
      FailedConfirmBackupKeySaved: answer => refuseChange(model, answer),

      ClickedUseNewKey: () =>
        startChange(model, request => UseNewBackupKey({ request })),
      SucceededUseNewBackupKey: answer => settleChange(model, answer),
      FailedUseNewBackupKey: answer => refuseChange(model, answer),

      ClickedKeepBackupDevice: () =>
        startChange(model, request => KeepBackupDevice({ request })),
      SucceededKeepBackupDevice: answer => settleChange(model, answer),
      FailedKeepBackupDevice: answer => refuseChange(model, answer),

      SelectedBackupDevice: ({ id }) => {
        const change = model.change
        if (Change.guards.Saving(change)) {
          return Option.isSome(change.maybeDeviceId)
            ? {
                model: modifyFields(model, {
                  change: () =>
                    Change.Saving({
                      ...change,
                      maybeNextDeviceId: Option.some(id),
                    }),
                }),
              }
            : { model }
        }
        return chooseDevice(model, id)
      },
      SucceededSetBackupDevice: answer => settleChange(model, answer),
      FailedSetBackupDevice: answer => refuseChange(model, answer),

      ClickedChooseFolder: () =>
        startChange(model, request => ChooseBackupFolder({ request })),
      SucceededChooseBackupFolder: answer => settleChange(model, answer),
      FailedChooseBackupFolder: answer => refuseChange(model, answer),

      ClickedChooseBackupFile: () =>
        Restore.guards.Choosing(model.restore)
          ? { model }
          : startRestore(
              model,
              () => Restore.Choosing(),
              request => ChooseBackupFile({ request }),
            ),

      SucceededChooseBackupFile: ({ request, maybePath }) =>
        LatestRequest.isLatest(model.restoreRequest, request) &&
        Restore.guards.Choosing(model.restore)
          ? Option.match(maybePath, {
              onNone: () => ({
                model: modifyFields(model, { restore: () => Restore.Idle() }),
              }),
              onSome: path => ({
                model: modifyFields(model, {
                  restore: () =>
                    Restore.Keying({
                      path,
                      keyText: Redacted.make(''),
                      step: KeyStep.Editing(),
                    }),
                }),
                commands: [Focus({ elementId: keyInputId })],
              }),
            })
          : { model },

      FailedChooseBackupFile: ({ request, reason }) =>
        LatestRequest.isLatest(model.restoreRequest, request)
          ? {
              model: modifyFields(model, {
                restore: () => Restore.Failed({ reason }),
              }),
            }
          : { model },

      // NOTE: the key stays as it is while in use, so what opened is what restores.
      UpdatedKeyText: ({ value }) =>
        withKeying(model, model.restoreRequest, keying =>
          isKeyBusy(keying.step)
            ? keying
            : Restore.Keying({
                ...keying,
                keyText: value,
                step: KeyStep.Editing(),
              }),
        ),

      ClickedLoadKeyFile: () => {
        const restore = model.restore
        return Restore.guards.Keying(restore) && !isKeyBusy(restore.step)
          ? startRestore(
              model,
              () =>
                Restore.Keying({ ...restore, step: KeyStep.LoadingKeyFile() }),
              request => ReadKeyFile({ request }),
            )
          : { model }
      },

      SucceededReadKeyFile: ({ request, maybeText }) =>
        withKeying(model, request, keying =>
          Restore.Keying({
            ...keying,
            keyText: Option.getOrElse(maybeText, () => keying.keyText),
            step: KeyStep.Editing(),
          }),
        ),

      FailedReadKeyFile: ({ request, reason }) =>
        withKeying(model, request, keying =>
          Restore.Keying({ ...keying, step: KeyStep.Failed({ reason }) }),
        ),

      SubmittedKey: () => {
        const restore = model.restore
        return Restore.guards.Keying(restore) && !isKeyBusy(restore.step)
          ? startRestore(
              model,
              () => Restore.Keying({ ...restore, step: KeyStep.Opening() }),
              request =>
                OpenBackup({
                  request,
                  path: restore.path,
                  key: restore.keyText,
                }),
            )
          : { model }
      },

      SucceededOpenBackup: ({ request, preview }) => {
        const opened = withKeying(model, request, keying =>
          Restore.Previewing({
            path: keying.path,
            keyText: keying.keyText,
            preview,
            step: PreviewStep.Ready(),
          }),
        )
        return opened.model === model
          ? opened
          : { ...opened, commands: [Focus({ elementId: previewHeadingId })] }
      },

      FailedOpenBackup: ({ request, reason }) =>
        withKeying(model, request, keying =>
          Restore.Keying({ ...keying, step: KeyStep.Failed({ reason }) }),
        ),

      ClickedRestore: ({ mode }) => {
        const restore = model.restore
        return Restore.guards.Previewing(restore) &&
          !PreviewStep.guards.Restoring(restore.step)
          ? startRestore(
              model,
              () =>
                Restore.Previewing({
                  ...restore,
                  step: PreviewStep.Restoring(),
                }),
              request =>
                RestoreBackup({
                  request,
                  path: restore.path,
                  key: restore.keyText,
                  mode,
                }),
            )
          : { model }
      },

      // NOTE: the calendar changed whether or not the page is still there to say so.
      SucceededRestoreBackup: ({ request, mode, restored }) =>
        LatestRequest.isLatest(model.restoreRequest, request)
          ? {
              ...Update.combine(model, [
                stepModel => ({
                  model: modifyFields(stepModel, {
                    restore: () =>
                      Restore.Restored({
                        mode,
                        types: restored.types,
                        events: restored.events,
                      }),
                  }),
                  commands: [Focus({ elementId: chooseBackupFileButtonId })],
                }),
                load,
              ]),
              outMessage: OutMessage.Restored(),
            }
          : { model, outMessage: OutMessage.Restored() },

      FailedRestoreBackup: ({ request, reason }) => {
        const restore = model.restore
        return LatestRequest.isLatest(model.restoreRequest, request) &&
          Restore.guards.Previewing(restore)
          ? {
              model: modifyFields(model, {
                restore: () =>
                  Restore.Previewing({
                    ...restore,
                    step: PreviewStep.Failed({ reason }),
                  }),
              }),
            }
          : { model }
      },

      // NOTE: a restore can't be called back, so Cancel waits for its answer; anything else in
      // flight is made stale.
      ClickedCancelRestore: () =>
        Restore.guards.Previewing(model.restore) &&
        PreviewStep.guards.Restoring(model.restore.step)
          ? { model }
          : {
              model: modifyFields(model, {
                restore: () => Restore.Idle(),
                restoreRequest: LatestRequest.next,
              }),
              commands: [Focus({ elementId: chooseBackupFileButtonId })],
            },

      CompletedFocus: () => ({ model }),
    },
  )
