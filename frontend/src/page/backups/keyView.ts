import { Match, Redacted } from 'effect'
import { type Html, type HtmlBuilder } from 'foldkit/html'
import { Copy as CopyIcon, Download } from 'lucide'

import { button } from '@/components/ui/button'
import { icon } from '@/lib/icons'

import { type BackupStatus } from '../../backend'
import { refusalClass, sectionHeadingClass } from './classes'
import { confirmMakeKeyId, makeKeyButtonId, wordsHeadingId } from './command'
import { Message } from './message'
import { Change, Copy, NewKey, Save } from './model'

/** The backup key's state and the way to make one; until the person says they saved it, a quiet
 *  reminder with "I saved it". Nothing else is sent while a key is made or a change saved. */
export const keyView = (
  status: BackupStatus,
  newKey: NewKey,
  change: Change,
  h: HtmlBuilder<Message>,
): Html => {
  const isMaking = NewKey.guards.Making(newKey)
  const makeButton = (label: string, variant: 'default' | 'outline') =>
    button(
      {
        onClick: Message.ClickedMakeKey(),
        isDisabled: isMaking || Change.guards.Saving(change),
        variant,
        attributes: [h.Id(makeKeyButtonId)],
      },
      label,
      h,
    )
  const [text, actions] = Match.value(status.key).pipe(
    Match.withReturnType<readonly [string, ReadonlyArray<Html>]>(),
    Match.when('none', () => [
      'No backup key yet. The key locks the backups, so only you can read them.',
      [makeButton('Make a backup key', 'default')],
    ]),
    Match.when('notSaved', () => [
      "You haven't saved the backup key yet. Without it, the backups can't be read.",
      [
        button(
          {
            onClick: Message.ClickedKeySaved(),
            variant: 'outline',
            isDisabled: isMaking || Change.guards.Saving(change),
          },
          'I saved it',
          h,
        ),
        makeButton('Make a new key', 'outline'),
      ],
    ]),
    Match.when('saved', () => [
      'The backup key is saved. A new key locks the backups from now on; earlier ones still need the old key.',
      [makeButton('Make a new key', 'outline')],
    ]),
    Match.exhaustive,
  )
  return h.section(
    [h.AriaLabelledBy('backup-key-heading'), h.Class('flex flex-col gap-3')],
    [
      h.h2(
        [h.Id('backup-key-heading'), h.Class(sectionHeadingClass)],
        ['Backup key'],
      ),
      h.p([h.Class('text-sm')], [text]),
      NewKey.guards.Confirming(newKey)
        ? confirmView(h)
        : h.div([h.Class('flex flex-wrap gap-2')], actions),
      NewKey.guards.Failed(newKey)
        ? h.p([h.Role('alert'), h.Class(refusalClass)], [newKey.reason])
        : h.empty,
    ],
  )
}

/** "Make a new key" while a key exists asks first, in place of the key's buttons. */
const confirmView = (h: HtmlBuilder<Message>): Html =>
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
