import { Option } from 'effect'
import { type Html, type HtmlBuilder } from 'foldkit/html'

import { switchView } from '@/components/switch'

import { type BackupStatus } from '../../backend'
import { noteClass } from './classes'
import { folderView } from './folderView'
import { Message } from './message'
import { Change } from './model'
import { copiesLine, isBackupDevice, isKeepingCopiesShown } from './state'

/** Keeping copies of the backup device's backups, on a device that is not it: a row with the
 *  switch, what became of them, and the folder they go to. */
export const copiesView = (
  status: BackupStatus,
  change: Change,
  maybeNow: Option.Option<number>,
  h: HtmlBuilder<Message>,
): Option.Option<Html> => {
  if (
    status.key === 'none' ||
    status.backupDevice === null ||
    isBackupDevice(status)
  ) {
    return Option.none()
  }
  return Option.some(
    h.div(
      [h.Class('flex flex-col gap-3 px-3 py-2.5')],
      [
        switchView(
          {
            id: 'keep-copies',
            label: 'Keep copies of the backups',
            isChecked: isKeepingCopiesShown(status, change),
            isReadOnly: Change.guards.Saving(change),
            onToggle: isOn => Message.ToggledKeepCopies({ isOn }),
            maybeRefusal: Option.none(),
          },
          h,
        ),
        Option.match(copiesLine(status, maybeNow), {
          onNone: () => h.empty,
          // NOTE: a line saying no copies come (a folder to choose, a device gone) is not muted.
          onSome: line =>
            h.p(
              [
                h.Class(
                  status.folder.kind === 'chosen' &&
                    status.backupDevice?.name !== null
                    ? noteClass
                    : 'text-sm',
                ),
              ],
              [line],
            ),
        }),
        status.keepsCopies ? folderView(status.folder, change, h) : h.empty,
      ],
    ),
  )
}
