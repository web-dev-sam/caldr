import { Result } from 'effect'
import {
  Command,
  Subscription,
  click,
  expect,
  given,
  role,
  scene,
  text,
  withViewInputs,
} from 'foldkit/scene'
import { describe, test } from 'vitest'

import { type BackupStatus } from '../../backend'
import { backingUp, keyChanged, notSaved } from './fixture'
import {
  LoadNoticeStatus,
  Message,
  type Model,
  init,
  update,
  view,
} from './notice'

const sceneView = withViewInputs(view, { backupsHref: '/backups' })()

const notSavedText = "Save your backup key: without it backups can't be read."
const keyChangedText =
  'Backups stopped: the backup key was changed on another device.'

/** Another device's changes arrive; the status asked for as `request` is `status`. */
const changedTo = (request: number, status: BackupStatus) => [
  Subscription.emit(Message.ChangedCalendarElsewhere()),
  Command.resolve(
    LoadNoticeStatus,
    Message.SettledLoadNoticeStatus({
      request,
      result: Result.succeed(status),
    }),
  ),
]

const started: Model = init().model

describe('backup notice', () => {
  test('a key not saved shows a line that leads to the backups; sync changing the key updates it', () => {
    scene(
      { update, view: sceneView },
      given(started),
      expect(role('status')).toBeEmpty(),
      ...changedTo(2, notSaved),
      expect(text(notSavedText)).toExist(),
      expect(role('link', { name: 'Open backups' })).toHaveAttr(
        'href',
        '/backups',
      ),
      expect(role('link', { name: 'Open backups' })).toHaveAttr(
        'data-press',
        'down',
      ),
      expect(role('button', { name: 'Dismiss' })).not.toHaveAttr('data-press'),
      ...changedTo(3, keyChanged),
      expect(text(keyChangedText)).toExist(),
      expect(text(notSavedText)).not.toExist(),
      ...changedTo(4, backingUp),
      expect(role('status')).toBeEmpty(),
    )
  })

  test('dismissed, it stays away this session until the backups wait on something else', () => {
    scene(
      { update, view: sceneView },
      given(started),
      ...changedTo(2, keyChanged),
      click(role('button', { name: 'Dismiss' })),
      expect(text(keyChangedText)).not.toExist(),
      ...changedTo(3, keyChanged),
      expect(text(keyChangedText)).not.toExist(),
      ...changedTo(4, notSaved),
      expect(text(notSavedText)).toExist(),
    )
  })

  test('an answer overtaken by a newer request is dropped; a failed one keeps the line', () => {
    scene(
      { update, view: sceneView },
      given({ ...started, request: 3 }),
      Subscription.emit(
        Message.SettledLoadNoticeStatus({
          request: 2,
          result: Result.succeed(notSaved),
        }),
      ),
      expect(role('status')).toBeEmpty(),
      ...changedTo(4, notSaved),
      Subscription.emit(Message.ChangedCalendarElsewhere()),
      Command.resolve(
        LoadNoticeStatus,
        Message.SettledLoadNoticeStatus({
          request: 5,
          result: Result.fail('unreachable'),
        }),
      ),
      expect(text(notSavedText)).toExist(),
    )
  })
})
