import { Option } from 'effect'
import { expect, given, role, scene, text, withViewInputs } from 'foldkit/scene'
import { modifyFields } from 'foldkit/struct'
import { describe, test } from 'vitest'

import { type SyncIndicator } from '../../domain/syncIndicator'
import * as Editor from './editor'
import { type Elsewhere } from './editor/model'
import { dentist, weekShown } from './fixture'
import { type Model } from './model'
import { update } from './update'
import { view as pageView } from './view'

const viewWith = (maybeSync: Option.Option<SyncIndicator>) =>
  withViewInputs(pageView, {
    settingsHref: '/settings',
    transferHref: '/import',
    devicesHref: '/devices',
    maybeSync,
  })()

const synced: SyncIndicator = {
  state: 'synced',
  label: 'Synced',
  detail: 'Pixel 8: Connected\nLaptop: Last synced 5 min ago',
  maybeAgo: Option.some('just now'),
}

/** The dentist open in the panel; another device then did `elsewhere` to it. */
const openDentist = (elsewhere: Elsewhere): Model => {
  const opened = Editor.openExisting(
    weekShown.editor,
    dentist,
    'Europe/Amsterdam',
    'event-dentist',
    false,
  ).model
  return modifyFields(weekShown, {
    editor: () =>
      modifyFields(opened, {
        panel: panel =>
          Editor.Panel.guards.Open(panel)
            ? modifyFields(panel, { elsewhere: () => elsewhere })
            : panel,
      }),
  })
}

describe('the sync indicator', () => {
  test('with no device paired, the top bar shows nothing of sync', () => {
    scene(
      { update, view: viewWith(Option.none()) },
      given(weekShown),
      expect(role('link', { name: /^Sync/ })).toBeAbsent(),
    )
  })

  test('with a device paired, a quiet link to the devices page says the state and each device', () => {
    scene(
      { update, view: viewWith(Option.some(synced)) },
      given(weekShown),
      expect(role('link', { name: 'Sync: Synced' })).toHaveAttr(
        'href',
        '/devices',
      ),
      expect(role('link', { name: 'Sync: Synced' })).toHaveAttr(
        'title',
        'Synced\nPixel 8: Connected\nLaptop: Last synced 5 min ago',
      ),
    )
  })

  test('how long ago the last sync was shows beside the dot, once there was one', () => {
    scene(
      {
        update,
        view: viewWith(
          Option.some({
            ...synced,
            state: 'notConnected',
            label: 'Not connected',
            maybeAgo: Option.some('13h ago'),
          }),
        ),
      },
      given(weekShown),
      expect(role('link', { name: 'Sync: Not connected' })).toHaveText(
        '13h ago',
      ),
    )
    scene(
      {
        update,
        view: viewWith(Option.some({ ...synced, maybeAgo: Option.none() })),
      },
      given(weekShown),
      expect(role('link', { name: 'Sync: Synced' })).toHaveText(''),
    )
  })

  test('syncing and not connected read as such', () => {
    scene(
      {
        update,
        view: viewWith(
          Option.some({ ...synced, state: 'syncing', label: 'Syncing' }),
        ),
      },
      given(weekShown),
      expect(role('link', { name: 'Sync: Syncing' })).toExist(),
    )
    scene(
      {
        update,
        view: viewWith(
          Option.some({
            ...synced,
            state: 'notConnected',
            label: 'Not connected',
          }),
        ),
      },
      given(weekShown),
      expect(role('link', { name: 'Sync: Not connected' })).toExist(),
    )
  })

  test('the devices page is linked from the foot of the sidebar', () => {
    scene(
      { update, view: viewWith(Option.none()) },
      given(weekShown),
      expect(role('link', { name: 'Devices' })).toHaveAttr('href', '/devices'),
    )
  })
})

describe('the panel after another device changed its event', () => {
  test('a changed event says so quietly, the edits made here staying', () => {
    scene(
      { update, view: viewWith(Option.none()) },
      given(openDentist('changed')),
      expect(role('form', { name: 'Edit event' })).toExist(),
      expect(
        text('Changed on another device. Your edits here stay.'),
      ).toExist(),
    )
  })

  test('a deleted event says so, the panel still open', () => {
    scene(
      { update, view: viewWith(Option.none()) },
      given(openDentist('deleted')),
      expect(role('form', { name: 'Edit event' })).toExist(),
      expect(
        text('Deleted on another device. Saving keeps it deleted.'),
      ).toExist(),
    )
  })
})
