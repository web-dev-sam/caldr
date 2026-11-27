import { AsyncData, Submodel } from 'foldkit'
import { type Html, type HtmlBuilder } from 'foldkit/html'
import { ChevronLeft } from 'lucide'

import { button } from '@/components/ui/button'
import { icon } from '@/lib/icons'
import { cn } from '@/lib/utils'
import { Switch } from '@foldkit/ui'

import { type Settings } from '../../backend'
import { Message } from './message'
import { Change, type Model } from './model'

// VIEW

export type ViewInputs = Readonly<{
  /** The calendar's address, for the way back. */
  calendarHref: string
}>

export const view = Submodel.defineView<Model, Message, ViewInputs>(
  (model, { calendarHref }, h) =>
    h.main(
      [h.Class('mx-auto flex min-h-screen w-full max-w-xl flex-col gap-3 p-4')],
      [
        h.a(
          [
            h.Href(calendarHref),
            h.Class(
              'flex items-center gap-1 self-start rounded-sm text-sm text-muted-foreground hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none',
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
      ],
    ),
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

/** The tray and login switches exist only on a desktop; a phone has neither, and says so plainly. */
const settingsView = (
  settings: Settings,
  model: Model,
  h: HtmlBuilder<Message>,
): Html =>
  settings.desktop
    ? h.ul(
        [h.Class('divide-y divide-border rounded-md border border-border')],
        [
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
        ],
      )
    : h.p(
        [h.Class('text-sm text-muted-foreground')],
        ['Nothing to set on this device yet.'],
      )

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
                  [h.Class('flex items-center justify-between gap-4')],
                  [
                    h.label(
                      [...attributes.label, h.Class('text-sm select-none')],
                      [label],
                    ),
                    h.button(
                      [
                        ...attributes.button,
                        h.Class(
                          'relative inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full bg-muted-foreground/30 transition-colors focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none data-[checked]:bg-primary data-[readonly]:cursor-progress',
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
