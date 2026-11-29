import { Option } from 'effect'
import { AsyncData, type Command, Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import { type BackupStatus } from '../../backend'
import * as LatestRequest from '../../domain/latestRequest'
import { load } from './cases'
import {
  ChooseBackupFolder,
  ConfirmBackupKeySaved,
  CopyWords,
  Focus,
  KeepBackupDevice,
  MakeBackupKey,
  SaveBackupKey,
  SetBackupDevice,
  SetKeepCopies,
  UseNewBackupKey,
  confirmMakeKeyId,
  headingId,
  makeKeyButtonId,
  wordsHeadingId,
} from './command'
import { Message, type OutMessage } from './message'
import {
  Asked,
  Change,
  Copy,
  type Model,
  NewKey,
  Restore,
  Save,
  StatusData,
} from './model'
import { restoreCases } from './restore'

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

/** Sends a change to the backups, the only one in flight, shown as `asked` while it is saved;
 *  another waits for nothing and is let go. */
const startChange = (
  model: Model,
  toCommand: (request: number) => Command.Command<Message>,
  asked: Asked = Asked.Nothing(),
): UpdateReturn => {
  if (Change.guards.Saving(model.change)) {
    return { model }
  }
  const request = LatestRequest.next(model.statusRequest)
  return {
    model: modifyFields(model, {
      statusRequest: () => request,
      change: () => Change.Saving({ request, asked }),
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
  const maybeNextId = Asked.guards.Device(change.asked)
    ? change.asked.maybeNextId
    : Option.none()
  return Option.match(maybeNextId, {
    onNone: () => ({ model: ended }),
    onSome: id => chooseDevice(ended, id),
  })
}

const chooseDevice = (model: Model, id: string): UpdateReturn =>
  startChange(
    model,
    request => SetBackupDevice({ request, id }),
    Asked.Device({ id, maybeNextId: Option.none() }),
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

/** Nothing else in flight: no key being made or shown, no change being saved. */
const canMake = (model: Model): boolean =>
  !NewKey.guards.Making(model.newKey) &&
  !NewKey.guards.Shown(model.newKey) &&
  !Change.guards.Saving(model.change)

/** Asks Rust for a new key, as the latest status request. */
const makeKey = (model: Model): UpdateReturn => {
  const request = LatestRequest.next(model.statusRequest)
  return {
    model: modifyFields(model, {
      statusRequest: () => request,
      newKey: () => NewKey.Making({ request }),
    }),
    commands: [MakeBackupKey({ request })],
  }
}

/** Whether `request` answers the make shown as being made now. */
const isMakeAnswer = (newKey: NewKey, request: number): boolean =>
  NewKey.guards.Making(newKey) &&
  LatestRequest.isLatest(newKey.request, request)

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
        if (!canMake(model)) {
          return { model }
        }
        const hasKey = Option.exists(
          AsyncData.getData(model.status),
          status => status.key !== 'none',
        )
        return hasKey
          ? {
              model: modifyFields(model, { newKey: () => NewKey.Confirming() }),
              commands: [Focus({ elementId: confirmMakeKeyId })],
            }
          : makeKey(model)
      },

      ConfirmedMakeKey: () =>
        NewKey.guards.Confirming(model.newKey) && canMake(model)
          ? makeKey(model)
          : { model },

      ClickedCancelMakeKey: () =>
        NewKey.guards.Confirming(model.newKey)
          ? {
              model: modifyFields(model, { newKey: () => NewKey.Idle() }),
              commands: [Focus({ elementId: makeKeyButtonId })],
            }
          : { model },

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
        if (!Change.guards.Saving(change)) {
          return chooseDevice(model, id)
        }
        const asked = change.asked
        return Asked.guards.Device(asked)
          ? {
              model: modifyFields(model, {
                change: () =>
                  Change.Saving({
                    request: change.request,
                    asked: Asked.Device({
                      id: asked.id,
                      maybeNextId: Option.some(id),
                    }),
                  }),
              }),
            }
          : { model }
      },
      SucceededSetBackupDevice: answer => settleChange(model, answer),
      FailedSetBackupDevice: answer => refuseChange(model, answer),

      ClickedChooseFolder: () =>
        startChange(model, request => ChooseBackupFolder({ request })),
      SucceededChooseBackupFolder: answer => settleChange(model, answer),
      FailedChooseBackupFolder: answer => refuseChange(model, answer),

      ToggledKeepCopies: ({ isOn }) =>
        startChange(
          model,
          request => SetKeepCopies({ request, isOn }),
          Asked.KeepCopies({ isOn }),
        ),
      SucceededSetKeepCopies: answer => settleChange(model, answer),
      FailedSetKeepCopies: answer => refuseChange(model, answer),

      ChangedBackups: () => load(model),

      CompletedFocus: () => ({ model }),
      CompletedOpenRow: () => ({ model }),

      // NOTE: last, so a restore Message handled above too fails to compile (ts2783).
      ...restoreCases(model),
    },
  )
