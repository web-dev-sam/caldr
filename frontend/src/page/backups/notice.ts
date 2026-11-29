import { Effect, Option, Result, Schema, Stream } from 'effect'
import { Command, Submodel, Subscription, type Update } from 'foldkit'
import { type Html } from 'foldkit/html'
import { defineMessageUnion } from 'foldkit/message'
import { modifyFields } from 'foldkit/struct'
import { X } from 'lucide'

import { pressOnDown } from '@/components/pressOnDown'
import { button } from '@/components/ui/button'
import { icon } from '@/lib/icons'

import { BackupStatus, calendarChanges, loadBackupStatus } from '../../backend'
import * as LatestRequest from '../../domain/latestRequest'

/** The calendar's quiet line about the backups, apart from the backups page: shown while the
 *  backups wait on the person (a key changed on another device, a key not saved yet), until it is
 *  dismissed for this session. Asked for as caldr starts, after another device's changes and when
 *  the backups page is left. */

// MODEL

export const Kind = Schema.Literals(['keyChanged', 'notSaved'])
export type Kind = typeof Kind.Type

export const Model = Schema.Struct({
  /** What the backups wait on, from the latest status. */
  maybeKind: Schema.Option(Kind),
  /** The kind dismissed this session; another kind shows again. */
  maybeDismissed: Schema.Option(Kind),
  /** The latest status request. */
  request: Schema.Number,
})
export type Model = typeof Model.Type

// MESSAGE

export const Message = defineMessageUnion({
  SettledLoadNoticeStatus: {
    request: Schema.Number,
    result: Schema.Result(BackupStatus, Schema.String),
  },
  ChangedCalendarElsewhere: {},
  ClickedDismissNotice: {},
})
export type Message = typeof Message.Type

// COMMAND

export const LoadNoticeStatus = Command.define('LoadNoticeStatus', {
  args: { request: Schema.Number },
  messages: [Message.SettledLoadNoticeStatus],
  execute: ({ request }) =>
    Effect.result(loadBackupStatus).pipe(
      Effect.map(result =>
        Message.SettledLoadNoticeStatus({ request, result }),
      ),
    ),
})

// UPDATE

type UpdateReturn = Update.Return<Model, Message>

/** What a status asks of the person: a changed key stops the backups, so it comes first. */
export const kindOf = (status: BackupStatus): Option.Option<Kind> =>
  status.notice?.kind === 'keyChanged'
    ? Option.some('keyChanged')
    : status.key === 'notSaved'
      ? Option.some('notSaved')
      : Option.none()

/** Asks Rust for the status again, as the latest request. */
export const reload = (model: Model): UpdateReturn => {
  const request = LatestRequest.next(model.request)
  return {
    model: modifyFields(model, { request: () => request }),
    commands: [LoadNoticeStatus({ request })],
  }
}

export const init = (): UpdateReturn =>
  reload({
    maybeKind: Option.none(),
    maybeDismissed: Option.none(),
    request: LatestRequest.none,
  })

export const update = (model: Model, message: Message): UpdateReturn =>
  Message.match<UpdateReturn>(message, {
    // NOTE: a status that failed to load keeps the line as it was; the backups page says why.
    SettledLoadNoticeStatus: ({ request, result }) => ({
      model:
        LatestRequest.isLatest(model.request, request) &&
        Result.isSuccess(result)
          ? modifyFields(model, { maybeKind: () => kindOf(result.success) })
          : model,
    }),
    ChangedCalendarElsewhere: () => reload(model),
    ClickedDismissNotice: () => ({
      model: modifyFields(model, { maybeDismissed: () => model.maybeKind }),
    }),
  })

// SUBSCRIPTION

/** Another device's changes may change the key or say it was saved. */
export const subscriptions = Subscription.make<Model, Message>()(() => ({
  backupNoticeChanges: Subscription.persistentEntry(
    calendarChanges.pipe(Stream.map(() => Message.ChangedCalendarElsewhere())),
  ),
}))

// VIEW

export type ViewInputs = Readonly<{
  /** The backups page's address, for "Open backups". */
  backupsHref: string
}>

const texts: Record<Kind, string> = {
  keyChanged: 'Backups stopped: the backup key was changed on another device.',
  notSaved: "Save your backup key: without it backups can't be read.",
}

/** The kind shown: one the person has not dismissed. */
export const shownKind = (model: Model): Option.Option<Kind> =>
  Option.filter(
    model.maybeKind,
    kind => !Option.contains(model.maybeDismissed, kind),
  )

/** One line on top of the calendar with "Open backups" and a dismiss, in a status region that is
 *  always there, so the line is announced as it comes. */
export const view = Submodel.defineView<Model, Message, ViewInputs>(
  (model, { backupsHref }, h): Html =>
    h.div(
      [h.Role('status'), h.Class('shrink-0')],
      [
        Option.match(shownKind(model), {
          onNone: () => h.empty,
          onSome: kind =>
            h.div(
              [
                h.Class(
                  'flex items-center gap-x-3 border-b border-border bg-muted/40 py-1 pr-1 pl-4 text-sm',
                ),
              ],
              [
                h.p([h.Class('min-w-0 flex-1')], [texts[kind]]),
                h.a(
                  [
                    h.Href(backupsHref),
                    pressOnDown(h),
                    h.Class(
                      'shrink-0 rounded-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none pointer-coarse:flex pointer-coarse:h-12 pointer-coarse:items-center',
                    ),
                  ],
                  ['Open backups'],
                ),
                button(
                  {
                    onClick: Message.ClickedDismissNotice(),
                    variant: 'ghost',
                    size: 'icon-sm',
                    attributes: [h.AriaLabel('Dismiss')],
                  },
                  [icon(h, X)],
                  h,
                ),
              ],
            ),
        }),
      ],
    ),
)
