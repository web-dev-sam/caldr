import { Match } from 'effect'
import { type Html, type HtmlBuilder } from 'foldkit/html'
import { FolderOpen } from 'lucide'

import { button } from '@/components/ui/button'
import { icon } from '@/lib/icons'

import { type BackupStatus } from '../../backend'
import { Message } from './message'
import { Change } from './model'

/** The folder and the way to change it; none chosen, or one caldr can no longer reach, a button
 *  to choose it. The system's folder picker either way. */
export const folderView = (
  folder: BackupStatus['folder'],
  change: Change,
  h: HtmlBuilder<Message>,
  /** Outline next to a more pressing action (a key to save). */
  variant: 'default' | 'outline' = 'default',
): Html => {
  const isDisabled = Change.guards.Saving(change)
  if (folder.kind !== 'chosen') {
    return button(
      {
        onClick: Message.ClickedChooseFolder(),
        isDisabled,
        variant,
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
