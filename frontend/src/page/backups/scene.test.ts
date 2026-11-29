import { Option, Result } from 'effect'
import {
  Command,
  Mount,
  all,
  change,
  click,
  expect,
  expectAll,
  first,
  given,
  label,
  last,
  role,
  scene,
  selector,
  submit,
  text,
  type,
  withViewInputs,
  within,
} from 'foldkit/scene'
import { describe, test } from 'vitest'

import {
  ChooseBackupFile,
  ChooseBackupFolder,
  ConfirmBackupKeySaved,
  CopyWords,
  Focus,
  LoadBackupStatus,
  MakeBackupKey,
  OpenBackup,
  RestoreBackup,
  SaveBackupKey,
  SetBackupDevice,
  SetKeepCopies,
  UseNewBackupKey,
} from './command'
import { OpenRow } from './disclosure'
import {
  backingUp,
  deviceChanged,
  keepingCopies,
  keyChanged,
  newKey,
  noKey,
  notKeepingCopies,
  notSaved,
  now,
  onPhone,
  phoneAlone,
  phoneChosen,
  pixel,
  preview,
  showing,
} from './fixture'
import { Message } from './message'
import { madeAtText } from './state'
import { update } from './update'
import { view } from './view'

const sceneView = withViewInputs(view, { settingsHref: '/settings' })()

const keyLabel = 'Backup key: the 24 words, or load the key file'

/** Picks a backup file (request 1) and types `key` into the key field; opening is request 2. */
const pickAndType = (key: string) => [
  click(role('button', { name: 'Choose a backup file…' })),
  Command.resolve(
    ChooseBackupFile,
    Message.SucceededChooseBackupFile({
      request: 1,
      maybePath: Option.some('/home/ana/caldr-2026-11-27.age'),
    }),
  ),
  Command.resolve(Focus, Message.CompletedFocus()),
  type(label(keyLabel), key),
  submit(role('form', { name: 'Backup key' })),
]

describe('view', () => {
  test('without a key, the page says so and makes one; the words show numbered until "I saved it"', () => {
    scene(
      { update, view: sceneView },
      given(showing(noKey)),
      expect(role('heading', { name: 'Backups' })).toExist(),
      expect(role('link', { name: 'Settings' })).toHaveAttr(
        'href',
        '/settings',
      ),
      expect(
        text(
          'No backup key yet. The key locks the backups, so only you can read them.',
        ),
      ).toExist(),
      click(role('button', { name: 'Make a backup key' })),
      expect(role('button', { name: 'Make a backup key' })).toBeDisabled(),
      Command.resolve(
        MakeBackupKey,
        Message.SucceededMakeBackupKey({
          request: 1,
          status: notSaved,
          now,
          ...newKey,
        }),
      ),
      Command.resolve(Focus, Message.CompletedFocus()),
      expect(role('heading', { name: 'Your backup key' })).toExist(),
      expect(role('list', { name: 'The backup key' })).toExist(),
      expect(text('word0')).toExist(),
      expect(text('24.')).toExist(),
      click(role('button', { name: 'Copy' })),
      Command.resolve(CopyWords, Message.SucceededCopyWords()),
      expect(text('Copied.')).toExist(),
      click(role('button', { name: 'Save as file…' })),
      Command.resolve(
        SaveBackupKey,
        Message.SucceededSaveBackupKey({ maybeFileName: Option.none() }),
      ),
      expect(text('Saved as caldr backup key.txt.')).not.toExist(),
      click(role('button', { name: 'Save as file…' })),
      Command.resolve(
        SaveBackupKey,
        Message.SucceededSaveBackupKey({
          maybeFileName: Option.some('caldr backup key.txt'),
        }),
      ),
      expect(text('Saved as caldr backup key.txt.')).toExist(),
      click(role('button', { name: 'I saved it' })),
      Command.expectExact(
        ConfirmBackupKeySaved({ request: 2, publicKey: 'age1second' }),
        Focus({ elementId: 'backups-heading' }),
      ),
      Command.resolve(
        ConfirmBackupKeySaved,
        Message.SucceededConfirmBackupKeySaved({
          request: 2,
          status: backingUp,
          now,
        }),
      ),
      Command.resolve(Focus, Message.CompletedFocus()),
      expect(text('word0')).not.toExist(),
      expect(
        text('Backing up on this device (Desk). Last backup 3 h ago.'),
      ).toExist(),
    )
  })

  test('copying and saving the words that fail say why', () => {
    scene(
      { update, view: sceneView },
      given(showing(noKey)),
      click(role('button', { name: 'Make a backup key' })),
      Command.resolve(
        MakeBackupKey,
        Message.SucceededMakeBackupKey({
          request: 1,
          status: notSaved,
          now,
          ...newKey,
        }),
      ),
      Command.resolve(Focus, Message.CompletedFocus()),
      click(role('button', { name: 'Copy' })),
      Command.resolve(
        CopyWords,
        Message.FailedCopyWords({ reason: "Couldn't copy." }),
      ),
      expect(text("Couldn't copy.")).toExist(),
      click(role('button', { name: 'Save as file…' })),
      Command.resolve(
        SaveBackupKey,
        Message.FailedSaveBackupKey({ reason: "Couldn't save the file." }),
      ),
      expect(text("Couldn't save the file.")).toExist(),
    )
  })

  test('"Make a new key" while a key exists asks first, on top, with one button to make it; Cancel keeps the key', () => {
    const asked =
      "A new key replaces the current one on every device. Your saved words won't open new backups."
    scene(
      { update, view: sceneView },
      given(showing(backingUp)),
      click(role('button', { name: 'Make a new key' })),
      Command.expectExact(Focus({ elementId: 'confirm-new-backup-key' })),
      Command.resolve(Focus, Message.CompletedFocus()),
      expect(text(asked)).toExist(),
      expect(role('dialog')).not.toExist(),
      expectAll(all.role('button', { name: 'Make a new key' })).toHaveCount(2),
      expect(
        last(all.role('button', { name: 'Make a new key' })),
      ).toBeDisabled(),
      click(role('button', { name: 'Cancel' })),
      Command.expectExact(Focus({ elementId: 'make-backup-key' })),
      Command.resolve(Focus, Message.CompletedFocus()),
      expect(text(asked)).not.toExist(),
      click(role('button', { name: 'Make a new key' })),
      Command.resolve(Focus, Message.CompletedFocus()),
      click(first(all.role('button', { name: 'Make a new key' }))),
      Command.expectExact(MakeBackupKey({ request: 1 })),
      Command.resolve(
        MakeBackupKey,
        Message.SucceededMakeBackupKey({
          request: 1,
          status: notSaved,
          now,
          ...newKey,
        }),
      ),
      Command.resolve(Focus, Message.CompletedFocus()),
      expect(role('heading', { name: 'Your backup key' })).toExist(),
    )
  })

  test('a key that could not be made says why', () => {
    scene(
      { update, view: sceneView },
      given(showing(noKey)),
      click(role('button', { name: 'Make a backup key' })),
      Command.resolve(
        MakeBackupKey,
        Message.FailedMakeBackupKey({
          request: 1,
          reason: "Couldn't make a backup key.",
        }),
      ),
      expect(role('alert')).toHaveText("Couldn't make a backup key."),
    )
  })

  test('a key nobody saved yet keeps a quiet reminder; "I saved it" names the key it was shown', () => {
    scene(
      { update, view: sceneView },
      given(showing(notSaved)),
      expect(
        text(
          "You haven't saved the backup key yet. Without it, the backups can't be read.",
        ),
      ).toExist(),
      click(role('button', { name: 'I saved it' })),
      Command.expectExact(
        ConfirmBackupKeySaved({ request: 1, publicKey: 'age1first' }),
      ),
      expect(role('button', { name: 'I saved it' })).toBeDisabled(),
      Command.resolve(
        ConfirmBackupKeySaved,
        Message.FailedConfirmBackupKeySaved({
          request: 1,
          reason: "Couldn't save the setting.",
        }),
      ),
      expect(role('alert')).toHaveText("Couldn't save the setting."),
    )
  })

  test('a key changed on another device stops the backups until the new key is used', () => {
    scene(
      { update, view: sceneView },
      given(showing(keyChanged)),
      expect(
        text(
          "The backup key was changed on another device. Your saved key won't open new backups.",
        ),
      ).toExist(),
      expect(
        text('Backups on this device wait until you choose a key.'),
      ).toExist(),
      click(role('button', { name: 'Use the new key' })),
      expect(role('button', { name: 'Use the new key' })).toBeDisabled(),
      Command.resolve(
        UseNewBackupKey,
        Message.SucceededUseNewBackupKey({
          request: 1,
          status: backingUp,
          now,
        }),
      ),
      expect(role('button', { name: 'Use the new key' })).not.toExist(),
    )
  })

  test('with the key changed elsewhere, the notice makes the new key, and Cancel returns to its button', () => {
    scene(
      { update, view: sceneView },
      given(showing(keyChanged)),
      expect(text('Saved')).not.toExist(),
      click(role('button', { name: 'Make a new key' })),
      Command.resolve(Focus, Message.CompletedFocus()),
      click(role('button', { name: 'Cancel' })),
      Command.expectExact(Focus({ elementId: 'make-backup-key' })),
      Command.resolve(Focus, Message.CompletedFocus()),
      expect(selector('#make-backup-key')).toHaveText('Make a new key'),
      expect(
        within(role('status'), role('button', { name: 'Make a new key' })),
      ).toExist(),
    )
  })

  test('a backup device chosen elsewhere says which device backs up now', () => {
    scene(
      { update, view: sceneView },
      given(showing(deviceChanged)),
      expect(
        text('Backups are made on Pixel 8 now: another device chose it.'),
      ).toExist(),
      expect(text('Backing up on Pixel 8.')).toExist(),
      click(role('button', { name: 'Back up on this device' })),
      Command.resolve(
        SetBackupDevice,
        Message.SucceededSetBackupDevice({
          request: 1,
          status: backingUp,
          now,
        }),
      ),
      expect(
        text('Backing up on this device (Desk). Last backup 3 h ago.'),
      ).toExist(),
    )
  })

  test('the backup device chosen by name shows as chosen while saved, and a refusal shows', () => {
    scene(
      { update, view: sceneView },
      given(showing(backingUp)),
      expect(role('radio', { name: 'Desk (this device)' })).toBeChecked(),
      expect(text('/home/ana/Documents/caldr')).toExist(),
      change(role('radio', { name: 'Pixel 8' }), pixel.id),
      expect(role('radio', { name: 'Pixel 8' })).toBeChecked(),
      Command.resolve(
        SetBackupDevice,
        Message.FailedSetBackupDevice({
          request: 1,
          reason: 'That device is no longer paired.',
        }),
      ),
      expect(role('alert')).toHaveText('That device is no longer paired.'),
      expect(role('radio', { name: 'Desk (this device)' })).toBeChecked(),
    )
  })

  test('a desktop whose backup device has no folder says plainly that none are made', () => {
    scene(
      { update, view: sceneView },
      given(showing(phoneChosen)),
      expect(
        text(
          'Pixel 8 is the backup device but has no backup folder yet, so no backups are made: choose a folder there, or this device below.',
        ),
      ).toExist(),
      Mount.resolve(OpenRow, Message.CompletedOpenRow()),
    )
  })

  test('the rows under the status are opened by a press going down, and open themselves only to ask for a device', () => {
    scene(
      { update, view: sceneView },
      given(showing(backingUp)),
      expect(text('Saved')).toExist(),
      expect(first(all.selector('summary'))).toHaveAttr('data-press', 'down'),
      Mount.expectNone(),
    )
    scene(
      { update, view: sceneView },
      given(showing(phoneChosen)),
      Mount.expectExact(OpenRow),
      Mount.resolve(OpenRow, Message.CompletedOpenRow()),
      expect(role('radio', { name: 'Desk (this device)' })).toExist(),
    )
  })

  test('a phone whose backups another device makes shows no folder to choose', () => {
    scene(
      { update, view: sceneView },
      given(showing(onPhone)),
      expect(text('Backing up on Desk.')).toExist(),
      expect(role('button', { name: 'Choose a folder…' })).not.toExist(),
      expect(role('button', { name: 'Change…' })).not.toExist(),
    )
  })

  test('a phone making the backups asks for a folder, then shows it', () => {
    const withFolder = { ...pixel, thisDevice: true }
    scene(
      { update, view: sceneView },
      given(showing(phoneAlone)),
      expect(
        text('Choose a folder for the backups: none are made until then.'),
      ).toExist(),
      click(role('button', { name: 'Choose a folder…' })),
      Command.resolve(
        ChooseBackupFolder,
        Message.SucceededChooseBackupFolder({
          request: 1,
          status: {
            ...phoneAlone,
            devices: [withFolder],
            backupDevice: withFolder,
            folder: { kind: 'chosen', name: 'Documents/caldr' },
          },
          now,
        }),
      ),
      expect(text('Documents/caldr')).toExist(),
      expect(role('button', { name: 'Change…' })).toExist(),
      expect(
        text('Backing up on this device (Pixel 8). No backup yet.'),
      ).toExist(),
    )
  })

  test('a sole device can take over from a backup device no longer paired', () => {
    scene(
      { update, view: sceneView },
      given(
        showing({
          ...phoneAlone,
          backupDevice: {
            id: 'cc'.repeat(32),
            name: null,
            thisDevice: false,
            canBackUp: true,
          },
        }),
      ),
      expect(
        text(
          'The backup device is no longer paired with this one: choose another below.',
        ),
      ).toExist(),
      expect(role('radio', { name: 'Pixel 8 (this device)' })).toExist(),
      Mount.resolve(OpenRow, Message.CompletedOpenRow()),
    )
  })

  test('a phone that can no longer reach its folder asks for it again', () => {
    scene(
      { update, view: sceneView },
      given(showing({ ...phoneAlone, folder: { kind: 'gone' } })),
      expect(
        text(
          "caldr can't reach the backup folder any more. Choose the folder again: no backups are made until then.",
        ),
      ).toExist(),
      click(role('button', { name: 'Choose the folder again…' })),
      Command.expectExact(ChooseBackupFolder({ request: 1 })),
      Command.resolve(
        ChooseBackupFolder,
        Message.FailedChooseBackupFolder({
          request: 1,
          reason: "Couldn't use that folder",
        }),
      ),
      expect(role('alert')).toHaveText("Couldn't use that folder"),
    )
  })

  test('a device that is not the backup device keeps copies: the switch saves, then the page says whose and when', () => {
    const name = 'Keep copies of the backups'
    scene(
      { update, view: sceneView },
      given(showing(notKeepingCopies)),
      expect(role('switch', { name })).toHaveAttr('aria-checked', 'false'),
      expect(text('Folder: ')).toExist(),
      click(role('switch', { name })),
      Command.expectExact(SetKeepCopies({ request: 1, isOn: true })),
      expect(role('switch', { name })).toHaveAttr('aria-checked', 'true'),
      expect(role('switch', { name })).toHaveAttr('aria-readonly', 'true'),
      Command.resolve(
        SetKeepCopies,
        Message.SucceededSetKeepCopies({
          request: 1,
          status: keepingCopies,
          now,
        }),
      ),
      expect(role('switch', { name })).toHaveAttr('aria-checked', 'true'),
      expect(
        text("Keeping copies of Pixel 8's backups. Last copy 3 h ago."),
      ).toExist(),
      expect(role('button', { name: 'Change…' })).toExist(),
    )
  })

  test('turning copies off that Rust refuses puts the switch back and says why', () => {
    const name = 'Keep copies of the backups'
    scene(
      { update, view: sceneView },
      given(showing({ ...keepingCopies, lastCopy: null })),
      expect(
        text("Keeping copies of Pixel 8's backups. No copy yet."),
      ).toExist(),
      click(role('switch', { name })),
      Command.resolve(
        SetKeepCopies,
        Message.FailedSetKeepCopies({
          request: 1,
          reason: "Couldn't save the setting",
        }),
      ),
      expect(role('switch', { name })).toHaveAttr('aria-checked', 'true'),
      expect(role('alert')).toHaveText("Couldn't save the setting"),
    )
  })

  test('a phone keeping copies asks for a folder for them', () => {
    scene(
      { update, view: sceneView },
      given(showing({ ...onPhone, keepsCopies: true })),
      expect(
        text('Choose a folder for the copies: none are kept until then.'),
      ).toExist(),
      click(role('button', { name: 'Choose a folder…' })),
      Command.expectExact(ChooseBackupFolder({ request: 1 })),
      Command.resolve(
        ChooseBackupFolder,
        Message.SucceededChooseBackupFolder({
          request: 1,
          status: {
            ...onPhone,
            keepsCopies: true,
            folder: { kind: 'chosen', name: 'Documents/caldr' },
          },
          now,
        }),
      ),
      expect(text("Keeping copies of Desk's backups. No copy yet.")).toExist(),
      expect(text('Documents/caldr')).toExist(),
    )
  })

  test('the backup device itself has no switch for copies', () => {
    scene(
      { update, view: sceneView },
      given(showing(backingUp)),
      expect(
        role('switch', { name: 'Keep copies of the backups' }),
      ).not.toExist(),
    )
  })

  test('copies from a backup device no longer paired say none arrive, in plain words', () => {
    scene(
      { update, view: sceneView },
      given(
        showing({
          ...keepingCopies,
          backupDevice: {
            id: 'cc'.repeat(32),
            name: null,
            thisDevice: false,
            canBackUp: true,
          },
        }),
      ),
      expect(
        text(
          'No copies arrive: the backup device is no longer paired with this one. Last copy 3 h ago.',
        ),
      ).toExist(),
      Mount.resolve(OpenRow, Message.CompletedOpenRow()),
    )
  })

  test('a status that failed to load says why and is asked for again', () => {
    scene(
      { update, view: sceneView },
      given({
        ...showing(noKey),
        status: { _tag: 'Failure', error: "Couldn't read the calendar." },
      }),
      expect(role('alert')).toHaveText("Couldn't read the calendar."),
      click(role('button', { name: 'Try again' })),
      Command.resolve(
        LoadBackupStatus,
        Message.SettledLoadBackupStatus({
          request: 1,
          result: Result.succeed(noKey),
          now,
        }),
      ),
      expect(role('button', { name: 'Make a backup key' })).toExist(),
    )
  })
})

describe('restore', () => {
  test('a backup opened with its words shows its date and counts; a full calendar is offered only "Bring back"', () => {
    scene(
      { update, view: sceneView },
      given(showing(backingUp)),
      ...pickAndType('1. abandon 2. ability'),
      Command.resolve(
        OpenBackup,
        Message.SucceededOpenBackup({ request: 2, preview }),
      ),
      Command.resolve(Focus, Message.CompletedFocus()),
      expect(
        role('heading', {
          name: `Backup of ${madeAtText(preview.madeAt ?? '')}`,
        }),
      ).toExist(),
      expect(text('2 calendars, 14 events.')).toExist(),
      expect(role('button', { name: 'Start from this backup' })).not.toExist(),
      click(role('button', { name: "Bring back what's missing" })),
      expect(role('button', { name: 'Cancel' })).toBeDisabled(),
      Command.resolve(
        RestoreBackup,
        Message.SucceededRestoreBackup({
          request: 3,
          mode: 'bringBack',
          restored: { types: 0, events: 3 },
        }),
      ),
      Command.resolve(Focus, Message.CompletedFocus()),
      Command.resolve(
        LoadBackupStatus,
        Message.SettledLoadBackupStatus({
          request: 1,
          result: Result.succeed(backingUp),
          now,
        }),
      ),
      expect(role('status')).toHaveText(
        'Brought back 0 calendars and 3 events.',
      ),
    )
  })

  test('wrong words are explained under the field, which is read-only while the backup opens', () => {
    scene(
      { update, view: sceneView },
      given(showing(backingUp)),
      ...pickAndType('abandon'),
      Command.resolve(
        OpenBackup,
        Message.FailedOpenBackup({
          request: 2,
          reason: 'The key is 24 words; that was 1.',
        }),
      ),
      expect(role('alert')).toHaveText('The key is 24 words; that was 1.'),
      expect(label(keyLabel)).toHaveAttr('aria-invalid', 'true'),
      type(label(keyLabel), ' ability'),
      expect(role('alert')).not.toExist(),
    )
  })

  test('a damaged or too large file is refused in plain words', () => {
    scene(
      { update, view: sceneView },
      given(showing(backingUp)),
      ...pickAndType('words'),
      Command.resolve(
        OpenBackup,
        Message.FailedOpenBackup({
          request: 2,
          reason: 'The backup file is damaged.',
        }),
      ),
      expect(role('alert')).toHaveText('The backup file is damaged.'),
      submit(role('form', { name: 'Backup key' })),
      Command.resolve(
        OpenBackup,
        Message.FailedOpenBackup({
          request: 3,
          reason: 'That file is larger than any caldr backup.',
        }),
      ),
      expect(role('alert')).toHaveText(
        'That file is larger than any caldr backup.',
      ),
    )
  })

  test('an empty calendar may start from the backup; Rust refusing it shows', () => {
    scene(
      { update, view: sceneView },
      given(showing(backingUp)),
      ...pickAndType('words'),
      Command.resolve(
        OpenBackup,
        Message.SucceededOpenBackup({
          request: 2,
          preview: { ...preview, madeAt: null, calendarEmpty: true },
        }),
      ),
      Command.resolve(Focus, Message.CompletedFocus()),
      expect(role('heading', { name: 'This backup' })).toExist(),
      click(role('button', { name: 'Start from this backup' })),
      Command.resolve(
        RestoreBackup,
        Message.FailedRestoreBackup({
          request: 3,
          reason: 'Only an empty calendar can start from a backup.',
        }),
      ),
      expect(role('alert')).toHaveText(
        'Only an empty calendar can start from a backup.',
      ),
    )
  })

  test('a picker or key file that failed says why', () => {
    scene(
      { update, view: sceneView },
      given(showing(backingUp)),
      click(role('button', { name: 'Choose a backup file…' })),
      Command.resolve(
        ChooseBackupFile,
        Message.FailedChooseBackupFile({
          request: 1,
          reason: "Couldn't read that file.",
        }),
      ),
      expect(role('alert')).toHaveText("Couldn't read that file."),
    )
  })

  test('Cancel puts the restore away and focus back on its button', () => {
    scene(
      { update, view: sceneView },
      given(showing(backingUp)),
      click(role('button', { name: 'Choose a backup file…' })),
      Command.resolve(
        ChooseBackupFile,
        Message.SucceededChooseBackupFile({
          request: 1,
          maybePath: Option.some('/b.age'),
        }),
      ),
      Command.resolve(Focus, Message.CompletedFocus()),
      click(role('button', { name: 'Cancel' })),
      Command.expectExact(Focus({ elementId: 'choose-backup-file' })),
      Command.resolve(Focus, Message.CompletedFocus()),
      expect(label(keyLabel)).not.toExist(),
      expect(role('button', { name: 'Choose a backup file…' })).toExist(),
    )
  })
})
