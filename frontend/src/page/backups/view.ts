import { Array, Match, Option } from 'effect'
import { AsyncData, Submodel } from 'foldkit'
import { type Html, type HtmlBuilder } from 'foldkit/html'
import { ChevronLeft, FolderOpen } from 'lucide'

import { segmentedView } from '@/components/segmented'
import { button } from '@/components/ui/button'
import { icon } from '@/lib/icons'

import { type BackupStatus } from '../../backend'
import { refusalClass, sectionHeadingClass } from './classes'
import { headingId } from './command'
import { keyView, wordsView } from './keyView'
import { Message } from './message'
import { Change, type Model, NewKey } from './model'
import { restoreView } from './restoreView'
import { deviceLine, isBackupDevice } from './state'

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
              [h.Href(settingsHref), h.Class(backLinkClass)],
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

/** The state on top: a notice, where the backups are made, a refused change; then the sections. */
const statusView = (
  status: BackupStatus,
  model: Model,
  h: HtmlBuilder<Message>,
): Html => {
  const maybeLine = deviceLine(status, model.maybeNow)
  const hasTop =
    status.notice !== null ||
    Option.isSome(maybeLine) ||
    Change.guards.Failed(model.change)
  return h.div(
    [h.Class('flex flex-col gap-6')],
    [
      hasTop
        ? h.div(
            [h.Class('flex flex-col gap-3')],
            [
              noticeView(status, model.change, model.newKey, h),
              Option.match(maybeLine, {
                onNone: () => h.empty,
                onSome: line => h.p([h.Class('text-sm')], [line]),
              }),
              Change.guards.Failed(model.change)
                ? h.p(
                    [h.Role('alert'), h.Class(refusalClass)],
                    [model.change.reason],
                  )
                : h.empty,
            ],
          )
        : h.empty,
      keyView(status, model.newKey, model.change, h),
      deviceView(status, model.change, h),
      restoreView(model.restore, h),
    ],
  )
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
            button(
              {
                onClick: Message.ClickedMakeKey(),
                variant: 'outline',
                isDisabled:
                  NewKey.guards.Making(newKey) || Change.guards.Saving(change),
              },
              'Make a new key',
              h,
            ),
          ],
        ]
      : [
          `Backups are made on ${notice.device.name} now: another device chose it.`,
          [
            button(
              {
                onClick: Message.ClickedKeepBackupDevice(),
                isDisabled: isSaving,
              },
              `Keep backups on ${notice.device.name}`,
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

/** Which device makes the backups, and the folder this device writes them to. */
const deviceView = (
  status: BackupStatus,
  change: Change,
  h: HtmlBuilder<Message>,
): Html => {
  // A device to choose other than the chosen one: a paired one, or this one, even alone, taking
  // over from a device no longer paired.
  const hasChoice = Array.some(
    status.devices,
    device => device.id !== status.backupDevice?.id,
  )
  // NOTE: a folder still to choose matters only on the backup device.
  const showsFolder = status.folder.kind === 'chosen' || isBackupDevice(status)
  if (status.key === 'none' || (!hasChoice && !showsFolder)) {
    return h.empty
  }
  return h.section(
    [h.AriaLabelledBy('backup-device-heading'), h.Class('flex flex-col gap-3')],
    [
      h.h2(
        [h.Id('backup-device-heading'), h.Class(sectionHeadingClass)],
        ['Backup device'],
      ),
      hasChoice ? deviceChoiceView(status, change, h) : h.empty,
      showsFolder ? folderView(status.folder, change, h) : h.empty,
    ],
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
              ? `${device.name} (this device)`
              : device.name,
          })),
          chosen: Change.guards.Saving(change)
            ? Option.getOrElse(
                Option.orElse(
                  change.maybeNextDeviceId,
                  () => change.maybeDeviceId,
                ),
                () => status.backupDevice?.id ?? '',
              )
            : (status.backupDevice?.id ?? ''),
          onChoose: id => Message.SelectedBackupDevice({ id }),
        },
        h,
      ),
    ],
  )

/** The folder and the way to change it; none chosen, or one caldr can no longer reach, a button
 *  to choose it. The system's folder picker either way. */
const folderView = (
  folder: BackupStatus['folder'],
  change: Change,
  h: HtmlBuilder<Message>,
): Html => {
  const isDisabled = Change.guards.Saving(change)
  if (folder.kind !== 'chosen') {
    return button(
      {
        onClick: Message.ClickedChooseFolder(),
        isDisabled,
        className: 'self-start',
      },
      [
        icon(h, FolderOpen),
        Match.value(folder.kind).pipe(
          Match.when('none', () => 'Choose a folder…'),
          Match.when('gone', () => 'Choose the folder again…'),
          Match.exhaustive,
        ),
      ],
      h,
    )
  }
  return h.div(
    [h.Class('flex flex-wrap items-center gap-x-3 gap-y-2')],
    [
      h.p(
        [h.Class('min-w-0 text-sm break-all')],
        [h.span([h.Class('text-muted-foreground')], ['Folder: ']), folder.name],
      ),
      button(
        {
          onClick: Message.ClickedChooseFolder(),
          variant: 'outline',
          size: 'sm',
          isDisabled,
        },
        [icon(h, FolderOpen), 'Change…'],
        h,
      ),
    ],
  )
}
