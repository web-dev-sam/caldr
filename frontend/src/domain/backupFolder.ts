import { Match, Option } from 'effect'

import { type BackupStatus } from '../backend'

/** Why this device makes no backups, or keeps no copies, for want of a folder: none chosen yet, or
 *  one caldr can no longer reach; none when its folder is chosen. `full` for the backups page,
 *  `short` for the line under Settings' link to it, `copies` for a device keeping copies. */
export const missingFolderLine = (
  folder: BackupStatus['folder'],
  wording: 'full' | 'short' | 'copies',
): Option.Option<string> =>
  Match.value(folder).pipe(
    Match.discriminatorsExhaustive('kind')({
      none: () =>
        Option.some(
          Match.value(wording).pipe(
            Match.when(
              'full',
              () =>
                'Choose a folder for the backups: none are made until then.',
            ),
            Match.when('short', () => 'No backups: choose a backup folder'),
            Match.when(
              'copies',
              () => 'Choose a folder for the copies: none are kept until then.',
            ),
            Match.exhaustive,
          ),
        ),
      gone: () =>
        Option.some(
          Match.value(wording).pipe(
            Match.when(
              'full',
              () =>
                "caldr can't reach the backup folder any more. Choose the folder again: no backups are made until then.",
            ),
            Match.when(
              'short',
              () => 'No backups: choose the backup folder again',
            ),
            Match.when(
              'copies',
              () =>
                "caldr can't reach the folder any more. Choose the folder again: no copies are kept until then.",
            ),
            Match.exhaustive,
          ),
        ),
      chosen: () => Option.none(),
    }),
  )
