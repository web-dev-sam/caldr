import { Match, Option } from 'effect'
import { AsyncData, Submodel } from 'foldkit'
import { type Html, type HtmlBuilder } from 'foldkit/html'
import { ChevronLeft, ChevronRight } from 'lucide'

import { pressOnDown } from '@/components/pressOnDown'
import { type Choice, segmentedView } from '@/components/segmented'
import { switchView } from '@/components/switch'
import * as TimePicker from '@/components/timePicker'
import { button } from '@/components/ui/button'
import { inputClass } from '@/components/ui/input'
import { icon } from '@/lib/icons'
import { cn } from '@/lib/utils'

import {
  type BackupStatus,
  type Maps,
  type MapsChoice,
  type Settings,
} from '../../backend'
import { deviceNoun } from '../../domain/backupDevice'
import { missingFolderLine } from '../../domain/backupFolder'
import { activeEndId, activeStartId } from './command'
import { Message } from './message'
import {
  Change,
  HoursChange,
  MapsChange,
  type Model,
  activeHoursDial,
  shownHours,
} from './model'
import { precipitationRow, weatherPlaceRow } from './weatherView'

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
            pressOnDown(h),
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
          onFailure: reason =>
            loadFailureView(reason, Message.ClickedRetryLoadSettings(), h),
          onData: settings => settingsView(settings, model, h),
        }),
        backupsLink(model.backups, backupsHref, h),
      ],
    ),
)

/** The backups' state in a few words, for the line under their link; none until it arrives. */
const backupsSummary = (status: BackupStatus): string => {
  const chosen = status.backupDevice
  if (status.notice?.kind === 'keyChanged') {
    return 'The backup key was changed on another device'
  }
  if (status.notice?.kind === 'deviceChanged') {
    return `Backups moved to ${deviceNoun(status.notice.device)}`
  }
  if (status.key === 'none') {
    return 'No backup key yet'
  }
  if (status.key === 'notSaved') {
    return 'Backup key not saved'
  }
  if (chosen === null) {
    return 'No device makes backups'
  }
  if (chosen.thisDevice) {
    return Option.getOrElse(
      missingFolderLine(status.folder, 'short'),
      () => 'Backing up on this device',
    )
  }
  return chosen.canBackUp
    ? `Backing up on ${deviceNoun(chosen)}`
    : `No backups: ${deviceNoun(chosen)} has no backup folder yet`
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
      pressOnDown(h),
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

const loadFailureView = (
  reason: string,
  retry: Message,
  h: HtmlBuilder<Message>,
): Html =>
  h.div(
    [h.Class('flex flex-col items-start gap-2')],
    [
      h.p([h.Role('alert'), h.Class('text-sm text-destructive')], [reason]),
      button(
        {
          onClick: retry,
          variant: 'outline',
          size: 'sm',
        },
        'Try again',
        h,
      ),
    ],
  )

/** The tray and login switches exist only on a desktop; a phone has neither. Every device chooses its
 *  maps, its weather place and precipitation, and shows the calendar's active hours. */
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
      weatherPlaceRow(settings, model, h),
      precipitationRow(settings, model.precipitation, h),
      AsyncData.matchData(model.activeHours, {
        onEmpty: () => h.empty,
        onFailure: reason =>
          h.li(
            [h.Class('px-3 py-2.5')],
            [loadFailureView(reason, Message.ClickedRetryLoadActiveHours(), h)],
          ),
        onData: () => activeHoursRow(model, h),
      }),
    ],
  )

const toPageMessage = (message: TimePicker.Message): Message =>
  Message.GotTimePickerMessage({ message })

/** The active hours as two times, each saved as it is changed (on leaving the field, or Enter, or as
 *  its flick columns come to rest); Rust's refusal shows under them. */
const activeHoursRow = (model: Model, h: HtmlBuilder<Message>): Html => {
  const isRefused = HoursChange.guards.Failed(model.hoursChange)
  const shown = Option.getOrElse(shownHours(model), () => ({
    start: '',
    end: '',
  }))
  const timeField = (
    id: string,
    label: string,
    value: string,
    onChange: (value: string) => Message,
  ): Html =>
    // NOTE: a bare text field, not the foldcn `input`: the two sit in a sentence ("[08:00] to
    // [21:00]") that names them, as the panel's number fields do, and save on change, not per key.
    // Text, read by Rust as typed: a phone's numeric keypad lacks the ':', and a time input follows
    // the locale's clock, not the 24-hour one.
    h.input([
      h.Id(id),
      h.Type('text'),
      h.Autocomplete('off'),
      h.Placeholder('HH:MM'),
      h.AriaLabel(label),
      ...(isRefused
        ? [h.AriaDescribedBy('active-hours-refusal'), h.AriaInvalid(true)]
        : []),
      ...TimePicker.fieldAttributes(
        model.timePicker,
        {
          fieldId: id,
          dial: activeHoursDial,
          text: value,
          inputMode: 'text',
          toParentMessage: toPageMessage,
        },
        h,
      ),
      h.Value(value),
      h.Class(cn(inputClass, 'h-7 w-16 text-center tabular-nums')),
      h.OnChange(onChange),
    ])
  return h.li(
    [h.Class('flex flex-col gap-1 px-3 py-1.5')],
    [
      h.div(
        [
          h.Role('group'),
          h.AriaLabelledBy('active-hours-label'),
          h.AriaDescribedBy('active-hours-description'),
          h.Class(
            'flex flex-wrap items-center justify-between gap-x-4 gap-y-2',
          ),
        ],
        [
          h.div(
            [h.Class('flex flex-col select-none')],
            [
              h.span(
                [h.Id('active-hours-label'), h.Class('text-sm')],
                ['Active hours'],
              ),
              h.span(
                [
                  h.Id('active-hours-description'),
                  h.Class('text-xs text-muted-foreground'),
                ],
                ["The grid is lighter while you're awake."],
              ),
            ],
          ),
          h.div(
            [h.Class('flex items-center gap-1.5 text-sm')],
            [
              timeField(
                activeStartId,
                'Active hours start',
                shown.start,
                value => Message.ChangedActiveStart({ value }),
              ),
              h.span([h.AriaHidden(true)], ['to']),
              timeField(activeEndId, 'Active hours end', shown.end, value =>
                Message.ChangedActiveEnd({ value }),
              ),
            ],
          ),
        ],
      ),
      TimePicker.pickerView(
        model.timePicker,
        {
          fieldId: activeStartId,
          label: 'Active hours start',
          toParentMessage: toPageMessage,
        },
        h,
      ),
      TimePicker.pickerView(
        model.timePicker,
        {
          fieldId: activeEndId,
          label: 'Active hours end',
          toParentMessage: toPageMessage,
        },
        h,
      ),
      HoursChange.guards.Failed(model.hoursChange)
        ? h.p(
            [
              h.Id('active-hours-refusal'),
              h.Role('alert'),
              h.Class('text-xs text-destructive'),
            ],
            [model.hoursChange.reason],
          )
        : h.empty,
    ],
  )
}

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

/** A labelled switch in the list; a refusal under it is also its description. */
const switchRow = (
  { id, label, isKeptOn, change, onToggle }: SwitchRow,
  h: HtmlBuilder<Message>,
): Html =>
  h.li(
    [h.Class('px-3 py-2.5')],
    [
      switchView(
        {
          id,
          label,
          isChecked: Change.guards.Saving(change) ? change.isOn : isKeptOn,
          isReadOnly: Change.guards.Saving(change),
          onToggle,
          maybeRefusal: Change.guards.Failed(change)
            ? Option.some(change.reason)
            : Option.none(),
        },
        h,
      ),
    ],
  )
