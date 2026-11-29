import { Match, Option, Redacted } from 'effect'
import { type Html, type HtmlBuilder } from 'foldkit/html'
import { Copy as CopyIcon, Download } from 'lucide'

import { button } from '@/components/ui/button'
import { icon } from '@/lib/icons'

import { type BackupStatus } from '../../backend'
import { noteClass, refusalClass } from './classes'
import { confirmMakeKeyId, makeKeyButtonId, wordsHeadingId } from './command'
import { disclosureView } from './disclosure'
import { Message } from './message'
import { Change, Copy, NewKey, Save } from './model'

/** "Make a backup key" or "Make a new key"; one at a time, with the id focus returns to. Off
 *  while a key is made, a change saved, or a new key asked about. */
export const makeKeyButton = (
  label: string,
  variant: 'default' | 'outline',
  newKey: NewKey,
  change: Change,
  h: HtmlBuilder<Message>,
): Html =>
  button(
    {
      onClick: Message.ClickedMakeKey(),
      isDisabled:
        NewKey.isAnyOf(['Making', 'Confirming'])(newKey) ||
        Change.guards.Saving(change),
      variant,
      attributes: [h.Id(makeKeyButtonId)],
    },
    label,
    h,
  )

/** What the key still needs, for the top of the page: one to make, or one made and not yet saved
 *  ("I saved it" foremost, unless a notice above asks first). Nothing once it is saved. */
export const keyNeed = (
  status: BackupStatus,
  newKey: NewKey,
  change: Change,
  h: HtmlBuilder<Message>,
): Option.Option<readonly [string, ReadonlyArray<Html>]> =>
  Match.value(status.key).pipe(
    Match.withReturnType<
      Option.Option<readonly [string, ReadonlyArray<Html>]>
    >(),
    Match.when('none', () =>
      Option.some([
        'No backup key yet. The key locks the backups, so only you can read them.',
        [makeKeyButton('Make a backup key', 'default', newKey, change, h)],
      ]),
    ),
    Match.when('notSaved', () =>
      Option.some([
        "You haven't saved the backup key yet. Without it, the backups can't be read.",
        [
          button(
            {
              onClick: Message.ClickedKeySaved(),
              variant: status.notice === null ? 'default' : 'outline',
              isDisabled:
                NewKey.guards.Making(newKey) || Change.guards.Saving(change),
            },
            'I saved it',
            h,
          ),
          makeKeyButton('Make a new key', 'outline', newKey, change, h),
        ],
      ]),
    ),
    Match.when('saved', () => Option.none()),
    Match.exhaustive,
  )

/** A saved key, behind a disclosure: making a new one is rare. */
export const keyRowView = (
  newKey: NewKey,
  change: Change,
  h: HtmlBuilder<Message>,
): Html =>
  disclosureView(
    'Backup key',
    'Saved',
    [
      h.p(
        [h.Class(noteClass)],
        [
          'A new key locks the backups from now on; earlier ones still need the old key.',
        ],
      ),
      makeKeyButton('Make a new key', 'outline', newKey, change, h),
    ],
    h,
  )

/** "Make a new key" while a key exists asks first, on top, in place of what the page needs. */
export const confirmView = (h: HtmlBuilder<Message>): Html =>
  h.div(
    [
      h.Class(
        'flex flex-col gap-3 rounded-md border border-border bg-muted/40 p-3',
      ),
    ],
    [
      h.p(
        [
          h.Id(confirmMakeKeyId),
          h.Tabindex(-1),
          h.Class('text-sm outline-none'),
        ],
        [
          "A new key replaces the current one on every device. Your saved words won't open new backups.",
        ],
      ),
      h.div(
        [h.Class('flex flex-wrap gap-2')],
        [
          button(
            { onClick: Message.ConfirmedMakeKey(), variant: 'default' },
            'Make a new key',
            h,
          ),
          button(
            { onClick: Message.ClickedCancelMakeKey(), variant: 'outline' },
            'Cancel',
            h,
          ),
        ],
      ),
    ],
  )

/** A new key's 24 words, numbered, to write down or keep; Copy, Save as file, and "I saved it",
 *  after which they are gone. The numbers are left out of a selection. */
export const wordsView = (
  shown: typeof NewKey.Shown.Type,
  change: Change,
  h: HtmlBuilder<Message>,
): Html =>
  h.section(
    [h.AriaLabelledBy(wordsHeadingId), h.Class('flex flex-col gap-4')],
    [
      h.h1(
        [
          h.Id(wordsHeadingId),
          h.Tabindex(-1),
          h.Class('text-xl font-semibold outline-none'),
        ],
        ['Your backup key'],
      ),
      h.p(
        [h.Class('text-sm')],
        [
          "Write these 24 words down, or keep them in a password manager. caldr won't show them again, and without them the backups can't be read.",
        ],
      ),
      wordsList(Redacted.value(shown.words), h),
      h.div(
        [h.Class('flex flex-wrap gap-2')],
        [
          button(
            { onClick: Message.ClickedCopyWords(), variant: 'outline' },
            [icon(h, CopyIcon), 'Copy'],
            h,
          ),
          button(
            {
              onClick: Message.ClickedSaveKeyFile(),
              variant: 'outline',
              isDisabled: Save.guards.Saving(shown.save),
            },
            [icon(h, Download), 'Save as file…'],
            h,
          ),
          button(
            {
              onClick: Message.ClickedKeySaved(),
              isDisabled: Change.guards.Saving(change),
            },
            'I saved it',
            h,
          ),
        ],
      ),
      h.div(
        [h.Role('status'), h.Class('flex flex-col gap-1 text-sm')],
        [
          Copy.guards.Copied(shown.copy) ? h.p([], ['Copied.']) : h.empty,
          Save.guards.Saved(shown.save)
            ? h.p([], [`Saved as ${shown.save.fileName}.`])
            : h.empty,
        ],
      ),
      Copy.guards.Failed(shown.copy)
        ? h.p([h.Role('alert'), h.Class(refusalClass)], [shown.copy.reason])
        : h.empty,
      Save.guards.Failed(shown.save)
        ? h.p([h.Role('alert'), h.Class(refusalClass)], [shown.save.reason])
        : h.empty,
    ],
  )

const wordsList = (
  words: ReadonlyArray<string>,
  h: HtmlBuilder<Message>,
): Html =>
  h.ol(
    [
      h.AriaLabel('The backup key'),
      h.Class(
        'grid grid-cols-2 gap-x-4 gap-y-1.5 rounded-md border border-border p-3 font-mono text-sm select-text sm:grid-cols-3 phone:text-base',
      ),
    ],
    words.map((word, index) =>
      h.li(
        [h.Class('flex gap-2')],
        [
          h.span(
            [
              h.AriaHidden(true),
              h.Class(
                'w-6 shrink-0 text-right text-muted-foreground select-none phone:w-8',
              ),
            ],
            [`${index + 1}.`],
          ),
          h.span([], [word]),
        ],
      ),
    ),
  )
