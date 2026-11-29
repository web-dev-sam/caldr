import { Array, Option } from 'effect'
import { AsyncData, Submodel } from 'foldkit'
import { type Html, type HtmlBuilder } from 'foldkit/html'
import { ChevronLeft } from 'lucide'

import { pressOnDown } from '@/components/pressOnDown'
import { segmentedView } from '@/components/segmented'
import { button } from '@/components/ui/button'
import { icon } from '@/lib/icons'

import { type BackupStatus } from '../../backend'
import { deviceNoun } from '../../domain/backupDevice'
import { noteClass, refusalClass, rowsClass } from './classes'
import { headingId } from './command'
import { copiesView } from './copiesView'
import { disclosureView } from './disclosure'
import { folderView } from './folderView'
import {
  confirmView,
  keyNeed,
  keyRowView,
  makeKeyButton,
  wordsView,
} from './keyView'
import { Message } from './message'
import { Change, type Model, NewKey, Restore } from './model'
import { restoreView } from './restoreView'
import { chosenDeviceId, deviceLine, isBackupDevice } from './state'

// VIEW

export type ViewInputs = Readonly<{
  /** The settings page's address, for the way back. */
  settingsHref: string
}>

const backLinkClass =
  'flex items-center gap-1 self-start rounded-sm text-sm text-muted-foreground hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none pointer-coarse:h-12 phone:[&_svg]:size-6'

/** The words of a new key take the whole page while they are shown: nothing else to do meanwhile. */
export const view = Submodel.defineView<Model, Message, ViewInputs>(
  (model, { settingsHref }, h) =>
    h.main(
      [h.Class('mx-auto flex min-h-safe w-full max-w-xl flex-col gap-6 p-4')],
      [
        h.div(
          [h.Class('flex flex-col gap-3')],
          [
            h.a(
              [
                h.Href(settingsHref),
                // NOTE: leaving drops the words shown or the backup key being typed: then the way
                // back waits for the click.
                ...(NewKey.guards.Shown(model.newKey) ||
                Restore.isAnyOf(['Keying', 'Previewing'])(model.restore)
                  ? []
                  : [pressOnDown(h)]),
                h.Class(backLinkClass),
              ],
              [icon(h, ChevronLeft), 'Settings'],
            ),
            NewKey.guards.Shown(model.newKey)
              ? h.empty
              : h.h1(
                  [
                    h.Id(headingId),
                    h.Tabindex(-1),
                    h.Class('text-xl font-semibold outline-none'),
                  ],
                  ['Backups'],
                ),
          ],
        ),
        NewKey.guards.Shown(model.newKey)
          ? wordsView(model.newKey, model.change, h)
          : AsyncData.matchData(model.status, {
              // NOTE: the status arrives in milliseconds; a loading line would only flicker.
              onEmpty: () => h.empty,
              onFailure: reason => loadFailureView(reason, h),
              onData: status => statusView(status, model, h),
            }),
      ],
    ),
)

const loadFailureView = (reason: string, h: HtmlBuilder<Message>): Html =>
  h.div(
    [h.Class('flex flex-col items-start gap-2')],
    [
      h.p([h.Role('alert'), h.Class(refusalClass)], [reason]),
      button(
        {
          onClick: Message.ClickedRetryLoadBackupStatus(),
          variant: 'outline',
          size: 'sm',
        },
        'Try again',
        h,
      ),
    ],
  )

/** The state on top (a notice, then what matters: what the backups need or where they are made,
 *  with the one action it calls for), then short rows for the rest, then restoring. */
const statusView = (
  status: BackupStatus,
  model: Model,
  h: HtmlBuilder<Message>,
): Html =>
  h.div(
    [h.Class('flex flex-col gap-6')],
    [
      noticeView(status, model.change, model.newKey, h),
      topView(status, model, h),
      rowsView(status, model, h),
      restoreView(model.restore, h),
    ],
  )

/** The line that matters and the action for it: a key to make or save, else where the backups are
 *  made, with "Choose a folder…" while this device makes them without one. */
const topView = (
  status: BackupStatus,
  model: Model,
  h: HtmlBuilder<Message>,
): Html => {
  const maybeDeviceLine = deviceLine(status, model.maybeNow)
  const needsFolder =
    status.key !== 'none' &&
    isBackupDevice(status) &&
    status.folder.kind !== 'chosen'
  const [lines, actions] = Option.match(
    keyNeed(status, model.newKey, model.change, h),
    {
      onSome: ([keyLine, keyActions]) => [
        [keyLine, ...Option.toArray(maybeDeviceLine)],
        needsFolder
          ? [
              ...keyActions,
              folderView(status.folder, model.change, h, 'outline'),
            ]
          : keyActions,
      ],
      onNone: () => [
        Option.toArray(maybeDeviceLine),
        needsFolder ? [folderView(status.folder, model.change, h)] : [],
      ],
    },
  )
  return h.div(
    [h.Class('flex flex-col items-start gap-3')],
    [
      ...lines.map((line, index) =>
        h.p([h.Class(index === 0 ? 'text-base' : noteClass)], [line]),
      ),
      NewKey.guards.Confirming(model.newKey)
        ? confirmView(h)
        : Array.match(actions, {
            onEmpty: () => h.empty,
            onNonEmpty: buttons =>
              h.div([h.Class('flex flex-wrap gap-2')], buttons),
          }),
      NewKey.guards.Failed(model.newKey)
        ? h.p([h.Role('alert'), h.Class(refusalClass)], [model.newKey.reason])
        : h.empty,
      Change.guards.Failed(model.change)
        ? h.p([h.Role('alert'), h.Class(refusalClass)], [model.change.reason])
        : h.empty,
    ],
  )
}

/** Backup device and folder, copies, the saved key: one short row each, those there are. The key
 *  row stays out while the key-changed notice offers a new key itself. */
const rowsView = (
  status: BackupStatus,
  model: Model,
  h: HtmlBuilder<Message>,
): Html => {
  const rows = Array.getSomes([
    deviceView(status, model.change, h),
    copiesView(status, model.change, model.maybeNow, h),
    status.key === 'saved' && status.notice?.kind !== 'keyChanged'
      ? Option.some(keyRowView(model.newKey, model.change, h))
      : Option.none(),
  ])
  return Array.match(rows, {
    onEmpty: () => h.empty,
    onNonEmpty: some => h.div([h.Class(rowsClass)], some),
  })
}

/** What this device waits on the person for: a key or a backup device changed on another device. */
const noticeView = (
  status: BackupStatus,
  change: Change,
  newKey: NewKey,
  h: HtmlBuilder<Message>,
): Html => {
  const notice = status.notice
  if (notice === null) {
    return h.empty
  }
  const isSaving = Change.guards.Saving(change)
  const thisDevice = Array.findFirst(
    status.devices,
    device => device.thisDevice,
  )
  const [text, actions] =
    notice.kind === 'keyChanged'
      ? [
          "The backup key was changed on another device. Your saved key won't open new backups.",
          [
            button(
              { onClick: Message.ClickedUseNewKey(), isDisabled: isSaving },
              'Use the new key',
              h,
            ),
            makeKeyButton('Make a new key', 'outline', newKey, change, h),
          ],
        ]
      : [
          `Backups are made on ${deviceNoun(notice.device)} now: another device chose it.`,
          [
            button(
              {
                onClick: Message.ClickedKeepBackupDevice(),
                isDisabled: isSaving,
              },
              `Keep backups on ${deviceNoun(notice.device)}`,
              h,
            ),
            ...Option.match(thisDevice, {
              onNone: () => [],
              onSome: device => [
                button(
                  {
                    onClick: Message.SelectedBackupDevice({ id: device.id }),
                    variant: 'outline',
                    isDisabled: isSaving,
                  },
                  'Back up on this device',
                  h,
                ),
              ],
            }),
          ],
        ]
  return h.div(
    [
      h.Role('status'),
      h.Class(
        'flex flex-col gap-3 rounded-md border border-border bg-muted/40 p-3',
      ),
    ],
    [
      h.p([h.Class('text-sm')], [text]),
      h.div([h.Class('flex flex-wrap gap-2')], actions),
    ],
  )
}

/** Which device makes the backups, and the folder this device writes them to, behind a row;
 *  opened on arrival while no paired device can make them. */
const deviceView = (
  status: BackupStatus,
  change: Change,
  h: HtmlBuilder<Message>,
): Option.Option<Html> => {
  // A device to choose other than the chosen one: a paired one, or this one, even alone, taking
  // over from a device no longer paired.
  const hasChoice = Array.some(
    status.devices,
    device => device.id !== status.backupDevice?.id,
  )
  // NOTE: a folder still to choose is asked for on top; a device keeping copies shows its folder
  // with them.
  const showsFolder =
    status.folder.kind === 'chosen' &&
    (isBackupDevice(status) || !status.keepsCopies)
  const chosen = status.backupDevice
  if (status.key === 'none' || (!hasChoice && !showsFolder)) {
    return Option.none()
  }
  return Option.some(
    disclosureView(
      'Backup device',
      chosen === null || chosen.name === null
        ? 'None'
        : chosen.thisDevice
          ? 'This device'
          : chosen.name,
      [
        hasChoice ? deviceChoiceView(status, change, h) : h.empty,
        showsFolder ? folderView(status.folder, change, h) : h.empty,
      ],
      h,
      chosen === null ||
        chosen.name === null ||
        (!chosen.thisDevice && !chosen.canBackUp),
    ),
  )
}

/** The devices that can make the backups; while a choice is saved it shows as chosen. */
const deviceChoiceView = (
  status: BackupStatus,
  change: Change,
  h: HtmlBuilder<Message>,
): Html =>
  h.div(
    [h.Class('flex flex-wrap items-center gap-x-4 gap-y-2')],
    [
      h.span(
        [h.Id('backup-device-label'), h.Class('text-sm select-none')],
        ['Make backups on'],
      ),
      segmentedView(
        {
          name: 'backup-device',
          labelledBy: 'backup-device-label',
          choices: Array.map(status.devices, device => ({
            value: device.id,
            label: device.thisDevice
              ? `${deviceNoun(device)} (this device)`
              : deviceNoun(device),
          })),
          chosen: chosenDeviceId(status, change),
          onChoose: id => Message.SelectedBackupDevice({ id }),
        },
        h,
      ),
    ],
  )
