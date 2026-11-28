// Restoring a backup: the file picker, the key, what the backup holds, then the restore itself.

import { Option, Redacted } from 'effect'
import { type Command, Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import * as LatestRequest from '../../domain/latestRequest'
import { type Cases, type UpdateReturn, load } from './cases'
import {
  ChooseBackupFile,
  Focus,
  OpenBackup,
  ReadKeyFile,
  RestoreBackup,
  chooseBackupFileButtonId,
  keyInputId,
  previewHeadingId,
} from './command'
import { type Message, OutMessage } from './message'
import { KeyStep, type Model, PreviewStep, Restore, isKeyBusy } from './model'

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

/** The restore's Messages. */
export const restoreCases = (model: Model) =>
  ({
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
  }) satisfies Partial<Cases>
