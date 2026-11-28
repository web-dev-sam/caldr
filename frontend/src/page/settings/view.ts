import { Match, Option } from 'effect'
import { AsyncData, Submodel } from 'foldkit'
import { type Html, type HtmlBuilder } from 'foldkit/html'
import { ChevronLeft, ChevronRight } from 'lucide'

import { type Choice, segmentedView } from '@/components/segmented'
import { button } from '@/components/ui/button'
import { icon } from '@/lib/icons'
import { cn } from '@/lib/utils'
import { Switch } from '@foldkit/ui'

import {
  type BackupStatus,
  type Maps,
  type MapsChoice,
  type Settings,
} from '../../backend'
import { Message } from './message'
import { Change, MapsChange, type Model } from './model'

// VIEW

export type ViewInputs = Readonly<{
  /** The calendar's address, for the way back. */
  calendarHref: string
  /** The backups page's address. */
  backupsHref: string
}>

export const view = Submodel.defineView<Model, Message, ViewInputs>(
  (model, { calendarHref, backupsHref }, h) =>
    h.main(
      [h.Class('mx-auto flex min-h-safe w-full max-w-xl flex-col gap-3 p-4')],
      [
        h.a(
          [
            h.Href(calendarHref),
            h.Class(
              'flex items-center gap-1 self-start rounded-sm text-sm text-muted-foreground hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none pointer-coarse:h-12 phone:[&_svg]:size-6',
            ),
          ],
          [icon(h, ChevronLeft), 'Calendar'],
        ),
        h.h1([h.Class('text-xl font-semibold')], ['Settings']),
        AsyncData.matchData(model.settings, {
          // NOTE: the settings arrive in milliseconds; a loading line would only flicker.
          onEmpty: () => h.empty,
          onFailure: reason => loadFailureView(reason, h),
          onData: settings => settingsView(settings, model, h),
        }),
        backupsLink(model.backups, backupsHref, h),
      ],
    ),
)

/** The backups' state in a few words, for the line under their link; none until it arrives. */
const backupsSummary = (status: BackupStatus): string => {
  const chosen = status.backupDevice
  const isPhone = !status.canChooseFolder
  if (status.notice?.kind === 'keyChanged') {
    return 'The backup key was changed on another device'
  }
  if (status.notice?.kind === 'deviceChanged') {
    return `Backups moved to ${status.notice.device.name}`
  }
  if (status.key === 'none') {
    return 'No backup key yet'
  }
  if (status.key === 'notSaved') {
    return 'Backup key not saved'
  }
  if (isPhone) {
    return chosen !== null && !chosen.thisDevice && chosen.canBackUp
      ? `This phone doesn't make backups. ${chosen.name} makes them`
      : "This phone doesn't make backups"
  }
  if (chosen === null) {
    return 'No device makes backups'
  }
  if (chosen.thisDevice) {
    return 'Backing up on this device'
  }
  return chosen.canBackUp
    ? `Backing up on ${chosen.name}`
    : `No backups: ${chosen.name} can't make them yet`
}

/** The way to the backups page, with their state under it. */
const backupsLink = (
  backups: AsyncData.AsyncData<BackupStatus, string>,
  backupsHref: string,
  h: HtmlBuilder<Message>,
): Html =>
  h.a(
    [
      h.Href(backupsHref),
      h.AriaLabel('Backups'),
      h.AriaDescribedBy('backups-summary'),
      h.Class(
        'flex items-center justify-between gap-4 rounded-md border border-border px-3 py-2 hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none pointer-coarse:min-h-12 phone:[&_svg]:size-6',
      ),
    ],
    [
      h.span(
        [h.Class('flex flex-col')],
        [
          h.span([h.Class('text-sm')], ['Backups']),
          Option.match(AsyncData.getData(backups), {
            onNone: () => h.empty,
            onSome: status =>
              h.span(
                [
                  h.Id('backups-summary'),
                  h.Class('text-xs text-muted-foreground'),
                ],
                [backupsSummary(status)],
              ),
          }),
        ],
      ),
      icon(h, ChevronRight),
    ],
  )

const loadFailureView = (reason: string, h: HtmlBuilder<Message>): Html =>
  h.div(
    [h.Class('flex flex-col items-start gap-2')],
    [
      h.p([h.Role('alert'), h.Class('text-sm text-destructive')], [reason]),
      button(
        {
          onClick: Message.ClickedRetryLoadSettings(),
          variant: 'outline',
          size: 'sm',
        },
        'Try again',
        h,
      ),
    ],
  )

/** The tray and login switches exist only on a desktop; a phone has neither. Every device chooses its
 *  maps. */
const settingsView = (
  settings: Settings,
  model: Model,
  h: HtmlBuilder<Message>,
): Html =>
  h.ul(
    [h.Class('divide-y divide-border rounded-md border border-border')],
    [
      ...(settings.desktop
        ? [
            switchRow(
              {
                id: 'close-to-tray',
                label: 'Keep caldr in the tray when the window is closed',
                isKeptOn: settings.closeToTray,
                change: model.closeToTray,
                onToggle: isOn => Message.ToggledCloseToTray({ isOn }),
              },
              h,
            ),
            switchRow(
              {
                id: 'start-at-login',
                label: 'Start caldr at login',
                isKeptOn: settings.startAtLogin,
                change: model.startAtLogin,
                onToggle: isOn => Message.ToggledStartAtLogin({ isOn }),
              },
              h,
            ),
          ]
        : []),
      mapsRow(settings, model.maps, h),
    ],
  )

/** What the system choice opens on this platform, as Rust says. */
const mapsName = (maps: Maps): string =>
  Match.value(maps).pipe(
    Match.when('geo', () => 'Maps app'),
    Match.when('apple', () => 'Apple Maps'),
    Match.when('openStreetMap', () => 'OpenStreetMap'),
    Match.when('google', () => 'Google Maps'),
    Match.exhaustive,
  )

/** Where "Open in maps" shows a place, as two segments. */
const mapsRow = (
  settings: Settings,
  change: MapsChange,
  h: HtmlBuilder<Message>,
): Html => {
  const chosen = MapsChange.guards.Saving(change)
    ? Option.getOrElse(change.maybeNext, () => change.maps)
    : settings.maps
  const choices: ReadonlyArray<Choice<MapsChoice>> = [
    { value: 'system', label: mapsName(settings.systemMaps) },
    { value: 'google', label: mapsName('google') },
  ]
  return h.li(
    [h.Class('flex flex-col gap-1 px-3 py-1.5')],
    [
      h.div(
        [
          h.Class(
            'flex flex-wrap items-center justify-between gap-x-4 gap-y-2',
          ),
        ],
        [
          h.span(
            [h.Id('maps-label'), h.Class('text-sm select-none')],
            ['Open places in'],
          ),
          segmentedView(
            {
              name: 'maps',
              labelledBy: 'maps-label',
              ...(MapsChange.guards.Failed(change)
                ? { describedBy: 'maps-refusal' }
                : {}),
              choices,
              chosen,
              onChoose: maps => Message.SelectedMaps({ maps }),
            },
            h,
          ),
        ],
      ),
      MapsChange.guards.Failed(change)
        ? h.p(
            [
              h.Id('maps-refusal'),
              h.Role('alert'),
              h.Class('text-xs text-destructive'),
            ],
            [change.reason],
          )
        : h.empty,
    ],
  )
}

type SwitchRow = Readonly<{
  id: string
  label: string
  /** What Rust keeps. */
  isKeptOn: boolean
  change: Change
  onToggle: (isOn: boolean) => Message
}>

/** A labelled switch; a refusal under it is also its description, read out when it is focused. */
const switchRow = (
  { id, label, isKeptOn, change, onToggle }: SwitchRow,
  h: HtmlBuilder<Message>,
): Html => {
  const isChecked = Change.guards.Saving(change) ? change.isOn : isKeptOn
  return h.li(
    [h.Class('px-3 py-2.5')],
    [
      Switch.view(
        {
          id,
          isChecked,
          onToggle,
          isReadOnly: Change.guards.Saving(change),
          hasDescription: Change.guards.Failed(change),
          toView: attributes =>
            h.div(
              [h.Class('flex flex-col gap-1')],
              [
                h.div(
                  [
                    h.Class(
                      'flex items-center justify-between gap-4 pointer-coarse:min-h-12',
                    ),
                  ],
                  [
                    h.label(
                      [...attributes.label, h.Class('text-sm select-none')],
                      [label],
                    ),
                    h.button(
                      [
                        ...attributes.button,
                        h.Class(
                          "relative inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full bg-muted-foreground/30 transition-colors focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none data-[checked]:bg-primary data-[readonly]:cursor-progress pointer-coarse:scale-125 pointer-coarse:before:absolute pointer-coarse:before:-inset-y-2.5 pointer-coarse:before:inset-x-0 pointer-coarse:before:content-['']",
                        ),
                      ],
                      [
                        h.span([
                          h.Class(
                            cn(
                              'pointer-events-none size-4 rounded-full bg-primary-foreground shadow-sm transition-transform',
                              isChecked ? 'translate-x-4.5' : 'translate-x-0.5',
                            ),
                          ),
                        ]),
                      ],
                    ),
                  ],
                ),
                Change.guards.Failed(change)
                  ? h.p(
                      [
                        ...attributes.description,
                        h.Role('alert'),
                        h.Class('text-xs text-destructive'),
                      ],
                      [change.reason],
                    )
                  : h.empty,
              ],
            ),
        },
        h,
      ),
    ],
  )
}
