import { Array, Option } from 'effect'
import { AsyncData, Submodel } from 'foldkit'
import { type Html, type HtmlBuilder } from 'foldkit/html'
import { ChevronDown, ChevronLeft, ScanQrCode } from 'lucide'

import { pressOnDown } from '@/components/pressOnDown'
import { button } from '@/components/ui/button'
import { input } from '@/components/ui/input'
import { icon } from '@/lib/icons'

import { type DeviceStatus, type SyncStatus } from '../../backend'
import {
  codeInputId,
  confirmUnpairButtonId,
  nameInputId,
  pairADeviceButtonId,
  pairButtonId,
  pairPanelId,
  renameButtonId,
  unpairButtonId,
} from './command'
import { Message } from './message'
import { Join, type Model, Offer, Rename, Unpair } from './model'
import { offerView } from './offerView'
import { deviceStateText } from './status'

// VIEW

export type ViewInputs = Readonly<{
  /** The calendar's address, for the way back. */
  calendarHref: string
}>

/** This device's name, the devices it syncs with, and "Pair a device", which opens the ways to
 *  pair: show a code here, or enter (or scan) the one another device shows. */
export const view = Submodel.defineView<Model, Message, ViewInputs>(
  (model, { calendarHref }, h) =>
    h.main(
      [h.Class('mx-auto flex min-h-safe w-full max-w-xl flex-col gap-6 p-4')],
      [
        h.div(
          [h.Class('flex flex-col gap-3')],
          [
            h.a(
              [
                h.Href(calendarHref),
                ...(isUnderway(model) ? [] : [pressOnDown(h)]),
                h.Class(
                  'flex items-center gap-1 self-start rounded-sm text-sm text-muted-foreground hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none pointer-coarse:h-12 phone:[&_svg]:size-6',
                ),
              ],
              [icon(h, ChevronLeft), 'Calendar'],
            ),
            h.h1([h.Class('text-xl font-semibold')], ['Devices']),
          ],
        ),
        AsyncData.matchData(model.status, {
          // NOTE: the status arrives in milliseconds; a loading line would only flicker.
          onEmpty: () => h.empty,
          onFailure: reason => loadFailureView(reason, h),
          onData: status =>
            h.div(
              [h.Class('flex flex-col gap-6')],
              [
                thisDeviceView(status, model.rename, h),
                pairedView(status, model, h),
                pairingView(status, model, h),
              ],
            ),
        }),
      ],
    ),
)

/** Something begun here that leaving drops: a code shown or asked for, a code typed, a join, a
 *  rename or an unpair. The way back then waits for the click. */
const isUnderway = (model: Model): boolean =>
  Offer.isAnyOf(['Opening', 'Shown'])(model.offer) ||
  model.code !== '' ||
  Join.isAnyOf(['Scanning', 'Joining'])(model.join) ||
  !Rename.guards.Idle(model.rename) ||
  Unpair.isAnyOf(['Confirming', 'Unpairing'])(model.unpair)

const sectionClass = 'flex flex-col gap-3'
const headingClass = 'text-sm font-medium'
const noteClass = 'text-sm text-muted-foreground'

const alertView = (reason: string, h: HtmlBuilder<Message>): Html =>
  h.p([h.Role('alert'), h.Class('text-sm text-destructive')], [reason])

const statusView = (line: string, h: HtmlBuilder<Message>): Html =>
  h.p([h.Role('status'), h.Class('text-sm')], [line])

const loadFailureView = (reason: string, h: HtmlBuilder<Message>): Html =>
  h.div(
    [h.Class('flex flex-col items-start gap-2')],
    [
      alertView(reason, h),
      button(
        {
          onClick: Message.ClickedRetryLoadSyncStatus(),
          variant: 'outline',
          size: 'sm',
        },
        'Try again',
        h,
      ),
    ],
  )

const thisDeviceHeadingId = 'this-device-heading'
const pairedHeadingId = 'paired-heading'
const showCodeNoteId = 'show-code-note'
const nameRefusalId = 'device-name-refusal'
const joinNoteId = 'join-note'
const joinRefusalId = 'join-refusal'

/** The name the other devices list this one under, renamed in place. */
const thisDeviceView = (
  status: SyncStatus,
  rename: Rename,
  h: HtmlBuilder<Message>,
): Html =>
  h.section(
    [h.AriaLabelledBy(thisDeviceHeadingId), h.Class(sectionClass)],
    [
      h.h2([h.Id(thisDeviceHeadingId), h.Class(headingClass)], ['This device']),
      Rename.match(rename, {
        Idle: () =>
          h.div(
            [h.Class('flex items-center gap-2')],
            [
              h.span([h.Class('min-w-0 truncate text-sm')], [status.name]),
              button(
                {
                  onClick: Message.ClickedRename(),
                  variant: 'ghost',
                  size: 'sm',
                  attributes: [
                    h.Id(renameButtonId),
                    h.AriaLabel(`Rename ${status.name}`),
                  ],
                },
                'Rename',
                h,
              ),
            ],
          ),
        Editing: ({ name }) => renameFormView(name, Option.none(), false, h),
        Saving: ({ name }) => renameFormView(name, Option.none(), true, h),
        Failed: ({ name, reason }) =>
          renameFormView(name, Option.some(reason), false, h),
      }),
    ],
  )

const renameFormView = (
  name: string,
  maybeRefusal: Option.Option<string>,
  isSaving: boolean,
  h: HtmlBuilder<Message>,
): Html =>
  h.form(
    [
      h.AriaLabel('Rename this device'),
      h.Novalidate(true),
      h.Class('flex flex-col gap-2'),
      h.OnSubmit(Message.SubmittedRename()),
    ],
    [
      h.div(
        [h.Class('flex items-end gap-2')],
        [
          input(
            {
              id: nameInputId,
              label: 'Name',
              labelClass: 'sr-only',
              value: name,
              isInvalid: Option.isSome(maybeRefusal),
              isReadOnly: isSaving,
              onInput: value => Message.UpdatedName({ value }),
              attributes: [
                h.Autocomplete('off'),
                h.EnterKeyHint('done'),
                ...(Option.isSome(maybeRefusal)
                  ? [h.AriaDescribedBy(nameRefusalId)]
                  : []),
              ],
            },
            h,
          ),
          button(
            { type: 'submit', size: 'sm', isDisabled: isSaving },
            'Save',
            h,
          ),
          button(
            {
              onClick: Message.ClickedCancelRename(),
              variant: 'ghost',
              size: 'sm',
            },
            'Cancel',
            h,
          ),
        ],
      ),
      Option.match(maybeRefusal, {
        onNone: () => h.empty,
        onSome: reason =>
          h.p(
            [
              h.Id(nameRefusalId),
              h.Role('alert'),
              h.Class('text-sm text-destructive'),
            ],
            [reason],
          ),
      }),
    ],
  )

/** The devices this one syncs with: each connected now, or when it last synced. */
const pairedView = (
  status: SyncStatus,
  model: Model,
  h: HtmlBuilder<Message>,
): Html =>
  h.section(
    [h.AriaLabelledBy(pairedHeadingId), h.Class(sectionClass)],
    [
      h.h2([h.Id(pairedHeadingId), h.Class(headingClass)], ['Paired devices']),
      Array.match(status.devices, {
        onEmpty: () => h.p([h.Class(noteClass)], ['None yet.']),
        onNonEmpty: devices =>
          h.ul(
            [h.Class('divide-y divide-border rounded-md border border-border')],
            devices.map(device => deviceView(device, model, h)),
          ),
      }),
    ],
  )

const deviceView = (
  device: DeviceStatus,
  model: Model,
  h: HtmlBuilder<Message>,
): Html => {
  const maybeAsked = Option.liftPredicate(
    model.unpair,
    unpair => !Unpair.guards.None(unpair) && unpair.id === device.id,
  )
  return h.keyed('li')(
    device.id,
    [h.Class('flex flex-col gap-2 px-3 py-2')],
    [
      h.div(
        [h.Class('flex items-center gap-2 text-sm')],
        [
          h.div(
            [h.Class('flex min-w-0 flex-1 flex-col')],
            [
              h.span([h.Class('truncate font-medium')], [device.name]),
              h.span(
                [h.Class('text-xs text-muted-foreground')],
                [deviceStateText(device, model)],
              ),
            ],
          ),
          button(
            {
              onClick: Message.ClickedUnpair({ id: device.id }),
              variant: 'ghost',
              size: 'sm',
              isDisabled:
                Option.isSome(maybeAsked) ||
                Unpair.guards.Unpairing(model.unpair),
              attributes: [
                h.Id(unpairButtonId(device.id)),
                h.AriaLabel(`Unpair ${device.name}`),
              ],
            },
            'Unpair',
            h,
          ),
        ],
      ),
      Option.match(maybeAsked, {
        onNone: () => h.empty,
        onSome: unpair => unpairQuestionView(device, unpair, h),
      }),
    ],
  )
}

/** Unpairing is undone only by pairing again, so it asks first and says what happens. */
const unpairQuestionView = (
  device: DeviceStatus,
  unpair: Unpair,
  h: HtmlBuilder<Message>,
): Html =>
  h.div(
    [
      h.Role('group'),
      h.AriaLabel(`Unpair ${device.name}?`),
      h.Class('flex flex-col gap-2'),
    ],
    [
      h.p(
        [h.Class('text-sm')],
        [
          `Unpair ${device.name}? The two stop syncing and each keeps the calendar as it is now. To sync again, pair them again.`,
        ],
      ),
      Unpair.guards.Failed(unpair) ? alertView(unpair.reason, h) : h.empty,
      h.div(
        [h.Class('flex gap-2')],
        [
          button(
            {
              onClick: Message.ClickedConfirmUnpair(),
              variant: 'destructive',
              size: 'sm',
              isDisabled: Unpair.guards.Unpairing(unpair),
              attributes: [h.Id(confirmUnpairButtonId)],
            },
            'Unpair',
            h,
          ),
          button(
            {
              onClick: Message.ClickedCancelUnpair(),
              variant: 'outline',
              size: 'sm',
            },
            'Cancel',
            h,
          ),
        ],
      ),
    ],
  )

/** "Pair a device", the page's main action; under it, once tapped, the ways to pair: show a code
 *  here for the other device to enter or scan, or enter (on a phone also scan) the code it shows. */
const pairingView = (
  status: SyncStatus,
  model: Model,
  h: HtmlBuilder<Message>,
): Html =>
  h.div(
    [h.Class(sectionClass)],
    [
      button(
        {
          onClick: Message.ClickedPairADevice(),
          className: 'self-start',
          attributes: [
            h.Id(pairADeviceButtonId),
            h.AriaExpanded(model.isPairOpen),
            // NOTE: opening acts as a mouse's button goes down; closing stops a code shown, so it
            // waits for the click.
            ...(model.isPairOpen
              ? [h.AriaControls(pairPanelId)]
              : [pressOnDown(h)]),
          ],
        },
        [
          'Pair a device',
          h.span(
            [
              h.Class(
                model.isPairOpen
                  ? 'rotate-180 transition-transform motion-reduce:transition-none'
                  : 'transition-transform motion-reduce:transition-none',
              ),
            ],
            [icon(h, ChevronDown)],
          ),
        ],
        h,
      ),
      model.isPairOpen
        ? h.div(
            [
              h.Id(pairPanelId),
              h.Role('group'),
              h.AriaLabel('Pair a device'),
              h.Class(
                'flex flex-col gap-6 rounded-md border border-border p-4',
              ),
            ],
            [showCodeView(model, h), joinView(status, model, h)],
          )
        : h.empty,
    ],
  )

/** Shows a code for five minutes; the first device to pair with it closes it. */
const showCodeView = (model: Model, h: HtmlBuilder<Message>): Html =>
  h.div(
    [h.Class(sectionClass)],
    [
      Offer.guards.Shown(model.offer)
        ? offerView(model.offer.offer, model.maybeNow, h)
        : h.div(
            [h.Class('flex flex-col items-start gap-1.5')],
            [
              button(
                {
                  onClick: Message.ClickedPairNewDevice(),
                  isDisabled: Offer.guards.Opening(model.offer),
                  variant: 'outline',
                  attributes: [
                    h.Id(pairButtonId),
                    h.AriaDescribedBy(showCodeNoteId),
                  ],
                },
                'Show a code',
                h,
              ),
              h.p(
                [h.Id(showCodeNoteId), h.Class(noteClass)],
                [
                  'The other device enters or scans it, and takes this calendar.',
                ],
              ),
            ],
          ),
      Offer.match(model.offer, {
        Closed: () => h.empty,
        Opening: () => h.empty,
        Shown: () => h.empty,
        Paired: ({ name }) => statusView(`Paired with ${name}.`, h),
        Expired: () =>
          h.p(
            [h.Role('status'), h.Class(noteClass)],
            ['The code closed. Show a new one to pair.'],
          ),
        Failed: ({ reason }) => alertView(reason, h),
      }),
    ],
  )

/** Joins the group of the device showing a code: by typing it, or on a phone by scanning its QR
 *  code. A device already in a group is refused by Rust, in its own words. */
const joinView = (
  status: SyncStatus,
  model: Model,
  h: HtmlBuilder<Message>,
): Html => {
  const isBusy =
    Join.guards.Joining(model.join) || Join.guards.Scanning(model.join)
  const isRefused = Join.guards.Failed(model.join)
  return h.div(
    [h.Class(sectionClass)],
    [
      h.form(
        [
          h.AriaLabel('Join with a code'),
          h.Novalidate(true),
          h.Class('flex items-end gap-2'),
          h.OnSubmit(Message.SubmittedJoin()),
        ],
        [
          input(
            {
              id: codeInputId,
              label: 'Or enter the other device’s code',
              placeholder: '1234 5678',
              value: model.code,
              isInvalid: isRefused,
              onInput: value => Message.UpdatedCode({ value }),
              wrapperClass: 'max-w-56',
              className: 'tabular-nums',
              attributes: [
                h.Autocomplete('off'),
                h.InputMode('numeric'),
                h.EnterKeyHint('go'),
                h.AriaDescribedBy(
                  isRefused ? `${joinNoteId} ${joinRefusalId}` : joinNoteId,
                ),
              ],
            },
            h,
          ),
          button({ type: 'submit', isDisabled: isBusy }, 'Join', h),
        ],
      ),
      h.p(
        [h.Id(joinNoteId), h.Class(noteClass)],
        ['This device then takes its calendar; what’s here is copied in.'],
      ),
      status.canScan
        ? button(
            {
              onClick: Message.ClickedScanCode(),
              variant: 'outline',
              isDisabled: isBusy,
              className: 'self-start',
            },
            [icon(h, ScanQrCode), 'Scan a QR code'],
            h,
          )
        : h.empty,
      Join.match(model.join, {
        Idle: () => h.empty,
        Scanning: () => h.empty,
        Joining: () =>
          h.p([h.Role('status'), h.Class(noteClass)], ['Joining…']),
        Joined: ({ name }) =>
          statusView(
            `Paired with ${name}. This device now shows its calendar.`,
            h,
          ),
        Failed: ({ reason }) =>
          h.p(
            [
              h.Id(joinRefusalId),
              h.Role('alert'),
              h.Class('text-sm text-destructive'),
            ],
            [reason],
          ),
      }),
    ],
  )
}
