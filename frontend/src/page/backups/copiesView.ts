import { Option } from 'effect'
import { type Html, type HtmlBuilder } from 'foldkit/html'

import { switchView } from '@/components/switch'

import { type BackupStatus } from '../../backend'
import { sectionHeadingClass } from './classes'
import { folderView } from './folderView'
import { Message } from './message'
import { Change } from './model'
import { copiesLine, isBackupDevice, isKeepingCopiesShown } from './state'

const copiesHeadingId = 'copies-heading'

/** Keeping copies of the backup device's backups, on a device that is not it: the switch, what
 *  became of them, and the folder they go to. */
export const copiesView = (
  status: BackupStatus,
  change: Change,
  maybeNow: Option.Option<number>,
  h: HtmlBuilder<Message>,
): Html => {
  if (
    status.key === 'none' ||
    status.backupDevice === null ||
    isBackupDevice(status)
  ) {
    return h.empty
  }
  return h.section(
    [h.AriaLabelledBy(copiesHeadingId), h.Class('flex flex-col gap-3')],
    [
      h.h2([h.Id(copiesHeadingId), h.Class(sectionHeadingClass)], ['Copies']),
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
        onSome: line => h.p([h.Class('text-sm')], [line]),
      }),
      status.keepsCopies ? folderView(status.folder, change, h) : h.empty,
    ],
  )
}
