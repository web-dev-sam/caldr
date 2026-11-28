import { Option, Redacted, Result, Schema } from 'effect'
import {
  Command,
  expectOutMessage,
  given,
  message,
  model,
  story,
} from 'foldkit/story'
import { describe, expect, test } from 'vitest'

import {
  ChooseBackupFolder,
  Focus,
  KeepBackupDevice,
  LoadBackupStatus,
  MakeBackupKey,
  ReadKeyFile,
  SetBackupDevice,
  SetKeepCopies,
} from './command'
import {
  backingUp,
  keepingCopies,
  newKey,
  noKey,
  notKeepingCopies,
  notSaved,
  now,
  pixel,
  preview,
  showing,
} from './fixture'
import { Message, OutMessage } from './message'
import {
  Asked,
  Change,
  Copy,
  KeyStep,
  Model,
  NewKey,
  PreviewStep,
  Restore,
  Save,
  StatusData,
} from './model'
import { init, left, update } from './update'

const key = Redacted.make('abandon')

const keying = (step: KeyStep, restoreRequest: number) => ({
  ...showing(backingUp),
  restoreRequest,
  restore: Restore.Keying({ path: '/b.age', keyText: key, step }),
})

const shown = {
  ...showing(notSaved),
  newKey: NewKey.Shown({
    ...newKey,
    copy: Copy.Idle(),
    save: Save.Idle(),
  }),
}

describe('update', () => {
  test('the page asks Rust for the backups as it opens, and keeps the time they came', () => {
    const opened = init()
    expect(opened.commands?.map(command => command.name)).toEqual([
      'LoadBackupStatus',
    ])
    story(
      update,
      given(opened.model),
      message(
        Message.SettledLoadBackupStatus({
          request: 1,
          result: Result.succeed(noKey),
          now,
        }),
      ),
      model(model => {
        expect(model.status).toEqual(StatusData.Success({ data: noKey }))
        expect(model.maybeNow).toEqual(Option.some(now))
      }),
    )
  })

  test('the words never reach the JSON the dev server keeps the Model in', () => {
    const encoded = JSON.stringify(
      Schema.encodeUnknownSync(Schema.toCodecJson(Model))(shown),
    )
    expect(encoded).not.toContain('word0')
    expect(encoded).not.toContain('AGE-SECRET-KEY')
  })

  test('leaving the page drops the words and keeps the request numbers going', () => {
    const after = left({ ...shown, statusRequest: 4, restoreRequest: 2 })
    expect(after.newKey).toEqual(NewKey.Idle())
    expect(after.statusRequest).toBe(5)
    expect(after.restoreRequest).toBe(3)
  })

  test('a new key that arrives after the page was left is dropped', () => {
    story(
      update,
      given(showing(noKey)),
      message(
        Message.SucceededMakeBackupKey({
          request: 1,
          status: notSaved,
          now,
          ...newKey,
        }),
      ),
      model(model => {
        expect(model.newKey).toEqual(NewKey.Idle())
      }),
    )
  })

  test('Make while a key is made sends nothing more, nor does "I saved it"', () => {
    story(
      update,
      given({ ...showing(notSaved), newKey: NewKey.Making({ request: 1 }) }),
      message(Message.ClickedMakeKey()),
      Command.expectNone(),
      message(Message.ClickedKeySaved()),
      Command.expectNone(),
      model(model => {
        expect(model.newKey).toEqual(NewKey.Making({ request: 1 }))
      }),
    )
  })

  test('the words come with a newer status, which a late make leaves alone', () => {
    story(
      update,
      given({
        ...showing(noKey),
        newKey: NewKey.Making({ request: 1 }),
        statusRequest: 2,
      }),
      message(
        Message.SucceededMakeBackupKey({
          request: 1,
          status: notSaved,
          now,
          ...newKey,
        }),
      ),
      Command.resolve(Focus, Message.CompletedFocus()),
      model(model => {
        const shownKey = model.newKey
        expect(NewKey.guards.Shown(shownKey)).toBe(true)
        if (NewKey.guards.Shown(shownKey)) {
          expect(Redacted.value(shownKey.words)).toEqual(
            Redacted.value(newKey.words),
          )
        }
        expect(model.status).toEqual(StatusData.Success({ data: noKey }))
      }),
    )
  })

  test('a make from an earlier visit is not taken for a newer make', () => {
    story(
      update,
      given(left({ ...showing(noKey), newKey: NewKey.Making({ request: 1 }) })),
      message(Message.ClickedMakeKey()),
      Command.resolve(
        MakeBackupKey,
        Message.SucceededMakeBackupKey({
          request: 1,
          status: notSaved,
          now,
          ...newKey,
        }),
      ),
      model(model => {
        expect(model.newKey).toEqual(NewKey.Making({ request: 2 }))
      }),
    )
  })

  test('a status overtaken by a newer request is dropped, and leaves the change saving', () => {
    const saving = Change.Saving({
      request: 2,
      asked: Asked.Device({ id: pixel.id, maybeNextId: Option.none() }),
    })
    story(
      update,
      given({ ...showing(noKey), statusRequest: 2, change: saving }),
      message(
        Message.SucceededSetBackupDevice({
          request: 1,
          status: backingUp,
          now,
        }),
      ),
      model(model => {
        expect(model.status).toEqual(StatusData.Success({ data: noKey }))
        expect(model.change).toEqual(saving)
      }),
    )
  })

  test('a device chosen while another is saved waits and goes when the answer comes', () => {
    story(
      update,
      given({
        ...showing(backingUp),
        statusRequest: 1,
        change: Change.Saving({
          request: 1,
          asked: Asked.Device({ id: pixel.id, maybeNextId: Option.none() }),
        }),
      }),
      message(Message.SelectedBackupDevice({ id: 'cc' })),
      message(
        Message.SucceededSetBackupDevice({
          request: 1,
          status: backingUp,
          now,
        }),
      ),
      Command.expectExact(SetBackupDevice({ request: 2, id: 'cc' })),
      Command.resolve(
        SetBackupDevice,
        Message.FailedSetBackupDevice({ request: 2, reason: 'gone' }),
      ),
      model(model => {
        expect(model.change).toEqual(Change.Failed({ reason: 'gone' }))
      }),
    )
  })

  test('other changes wait for nothing while one is saved', () => {
    story(
      update,
      given({
        ...showing(backingUp),
        change: Change.Saving({
          request: 1,
          asked: Asked.Nothing(),
        }),
      }),
      message(Message.SelectedBackupDevice({ id: pixel.id })),
      message(Message.ClickedMakeKey()),
      Command.expectNone(),
    )
  })

  test('keeping copies turned on shows as asked while saved, then as Rust keeps it', () => {
    story(
      update,
      given(showing(notKeepingCopies)),
      message(Message.ToggledKeepCopies({ isOn: true })),
      model(model => {
        expect(model.change).toEqual(
          Change.Saving({
            request: 1,
            asked: Asked.KeepCopies({ isOn: true }),
          }),
        )
      }),
      Command.expectExact(SetKeepCopies({ request: 1, isOn: true })),
      Command.resolve(
        SetKeepCopies,
        Message.SucceededSetKeepCopies({
          request: 1,
          status: keepingCopies,
          now,
        }),
      ),
      model(model => {
        expect(model.change).toEqual(Change.Idle())
        expect(model.status).toEqual(
          StatusData.Success({ data: keepingCopies }),
        )
      }),
    )
  })

  test('a copy kept here asks for the status again', () => {
    const later = { ...keepingCopies, lastCopy: '2026-11-28T11:59:00Z' }
    story(
      update,
      given(showing(keepingCopies)),
      message(Message.ChangedBackups()),
      Command.expectExact(LoadBackupStatus({ request: 1 })),
      Command.resolve(
        LoadBackupStatus,
        Message.SettledLoadBackupStatus({
          request: 1,
          result: Result.succeed(later),
          now,
        }),
      ),
      model(model => {
        expect(model.status).toEqual(StatusData.Success({ data: later }))
      }),
    )
  })

  test('the keep and folder changes settle the status, or say why not', () => {
    story(
      update,
      given(showing(backingUp)),
      message(Message.ClickedKeepBackupDevice()),
      Command.resolve(
        KeepBackupDevice,
        Message.SucceededKeepBackupDevice({
          request: 1,
          status: notSaved,
          now,
        }),
      ),
      message(Message.ClickedChooseFolder()),
      Command.resolve(
        ChooseBackupFolder,
        Message.FailedChooseBackupFolder({
          request: 2,
          reason: "Couldn't save the setting.",
        }),
      ),
      model(model => {
        expect(model.status).toEqual(StatusData.Success({ data: notSaved }))
        expect(model.change).toEqual(
          Change.Failed({ reason: "Couldn't save the setting." }),
        )
      }),
    )
  })

  test('the backup being opened is not opened again, and its key not changed', () => {
    story(
      update,
      given(keying(KeyStep.Opening(), 2)),
      message(Message.SubmittedKey()),
      Command.expectNone(),
      message(Message.UpdatedKeyText({ value: Redacted.make('other') })),
      model(model => {
        expect(model.restore).toEqual(
          Restore.Keying({
            path: '/b.age',
            keyText: key,
            step: KeyStep.Opening(),
          }),
        )
      }),
    )
  })

  test('an answer to a backup opened before Cancel is dropped', () => {
    story(
      update,
      given(keying(KeyStep.Opening(), 2)),
      message(Message.ClickedCancelRestore()),
      Command.resolve(Focus, Message.CompletedFocus()),
      message(Message.SucceededOpenBackup({ request: 2, preview })),
      model(model => {
        expect(model.restore).toEqual(Restore.Idle())
      }),
    )
  })

  test('a picker answer from an earlier visit is dropped', () => {
    story(
      update,
      given(
        left({
          ...showing(backingUp),
          restore: Restore.Choosing(),
          restoreRequest: 1,
        }),
      ),
      message(
        Message.SucceededChooseBackupFile({
          request: 1,
          maybePath: Option.some('/old.age'),
        }),
      ),
      model(model => {
        expect(model.restore).toEqual(Restore.Idle())
      }),
    )
  })

  test('a key file that could not be read says why; a cancelled one leaves the words', () => {
    story(
      update,
      given(keying(KeyStep.LoadingKeyFile(), 1)),
      message(
        Message.SucceededReadKeyFile({ request: 1, maybeText: Option.none() }),
      ),
      message(Message.ClickedLoadKeyFile()),
      Command.resolve(
        ReadKeyFile,
        Message.FailedReadKeyFile({
          request: 2,
          reason: "That file isn't a backup key.",
        }),
      ),
      model(model => {
        expect(model.restore).toEqual(
          Restore.Keying({
            path: '/b.age',
            keyText: key,
            step: KeyStep.Failed({ reason: "That file isn't a backup key." }),
          }),
        )
      }),
    )
  })

  test('a restore that lands after the page moved on still tells the app the calendar changed', () => {
    story(
      update,
      given({ ...showing(backingUp), restoreRequest: 5 }),
      message(
        Message.SucceededRestoreBackup({
          request: 4,
          mode: 'bringBack',
          restored: { types: 0, events: 1 },
        }),
      ),
      expectOutMessage(OutMessage.Restored()),
      model(model => {
        expect(model.restore).toEqual(Restore.Idle())
      }),
    )
  })

  test('a restore tells the app the calendar changed and asks for the backups again', () => {
    story(
      update,
      given({
        ...showing(backingUp),
        restoreRequest: 3,
        restore: Restore.Previewing({
          path: '/b.age',
          keyText: key,
          preview: { ...preview, calendarEmpty: true },
          step: PreviewStep.Restoring(),
        }),
      }),
      message(Message.ClickedCancelRestore()),
      Command.expectNone(),
      message(
        Message.SucceededRestoreBackup({
          request: 3,
          mode: 'startFrom',
          restored: { types: 2, events: 14 },
        }),
      ),
      expectOutMessage(OutMessage.Restored()),
      Command.resolve(Focus, Message.CompletedFocus()),
      Command.resolve(
        LoadBackupStatus,
        Message.SettledLoadBackupStatus({
          request: 1,
          result: Result.succeed(backingUp),
          now,
        }),
      ),
      model(model => {
        expect(model.restore).toEqual(
          Restore.Restored({ mode: 'startFrom', types: 2, events: 14 }),
        )
      }),
    )
  })
})
