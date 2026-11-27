import { Array, Option } from 'effect'
import { AsyncData } from 'foldkit'
import { Html, HtmlBuilder } from 'foldkit/html'
import {
  CheckCheck,
  ChevronLeft,
  ChevronRight,
  Menu,
  Plus,
  RefreshCw,
  RefreshCwOff,
} from 'lucide'

import { button } from '@/components/ui/button'
import { icon } from '@/lib/icons'
import { cn } from '@/lib/utils'

import { type GridView } from '../../../backend'
import { type SyncIndicator } from '../../../domain/syncIndicator'
import { drawerButtonId, newEventButtonId } from '../command'
import { Message } from '../message'
import { Drawer, type Model } from '../model'
import { gridTitle } from '../time'
import { isPanelBeside, typesDrawerId } from './sidebar'

// VIEW

const views: ReadonlyArray<
  Readonly<{ view: GridView; label: string; key: string }>
> = [
  { view: 'day', label: 'Day', key: 'D' },
  { view: 'week', label: 'Week', key: 'W' },
  { view: 'month', label: 'Month', key: 'M' },
]

/** The top bar's icon buttons on a touch screen: still a fingertip tall, but 36 px wide, so the
 *  header's controls, the sync icon too, fit one row of a 360 px phone. */
const narrowOnTouch = 'pointer-coarse:min-w-9'

/** The arrows in the phone's bottom bar: a fingertip square, with a larger chevron. */
const phoneIcon = 'phone:min-w-11 phone:[&_svg]:size-5'

/** A button's keyboard shortcut, announced (`aria-keyshortcuts`) and shown on hover (`title`). */
const shortcutAttributes = (
  h: HtmlBuilder<Message>,
  title: string,
  keys: string,
) => [h.Title(title), h.AriaKeyshortcuts(keys)]

/** Sync, quietly: an icon linking to the devices page, a shape per state (two ticks synced, turning
 *  arrows syncing, struck arrows not connected), each device's state in the tooltip. Nothing while no
 *  device is paired. */
const syncView = (
  devicesHref: string,
  indicator: SyncIndicator,
  h: HtmlBuilder<Message>,
): Html =>
  h.a(
    [
      h.Href(devicesHref),
      h.AriaLabel(`Sync: ${indicator.label}`),
      h.Title(`${indicator.label}\n${indicator.detail}`),
      h.Class(
        cn(
          'flex size-7 items-center justify-center rounded-md hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none pointer-coarse:h-11 pointer-coarse:w-9',
          indicator.state === 'syncing'
            ? 'text-primary'
            : 'text-muted-foreground hover:text-foreground',
        ),
      ),
    ],
    [
      icon(
        h,
        indicator.state === 'synced'
          ? CheckCheck
          : indicator.state === 'syncing'
            ? RefreshCw
            : RefreshCwOff,
        'size-3.5',
      ),
    ],
  )

/** The types drawer (when the sidebar is not beside the grid), Today and the arrows on the left, the
 *  shown days as the title (compact when the room is short), sync, the view switch and a new event on
 *  the right. Beside the open panel below 1100 px, the room is as short as on a phone-narrow window.
 *  On a phone, Today, the arrows and New event sit in a bar at the bottom of the screen instead, in
 *  a thumb's reach, and the top keeps the drawer, the title, sync and the view switch. */
export const topBarView = (
  model: Model,
  {
    devicesHref,
    maybeSync,
  }: Readonly<{
    devicesHref: string
    maybeSync: Option.Option<SyncIndicator>
  }>,
  h: HtmlBuilder<Message>,
): Html => {
  const maybeView = Option.map(model.maybePlace, place => place.view)
  const unit = Option.getOrElse(maybeView, (): GridView => 'week')
  const title = Option.map(AsyncData.getData(model.grid), gridTitle)
  const isCrowded = isPanelBeside(model)
  return h.header(
    [
      h.Class(
        'flex h-12 min-w-0 shrink-0 items-center gap-1 px-2 sm:px-3 pointer-coarse:gap-0.5',
      ),
    ],
    [
      button(
        {
          onClick: Message.ClickedOpenDrawer(),
          variant: 'ghost',
          size: 'icon-sm',
          className: cn(
            narrowOnTouch,
            isCrowded ? 'min-[1100px]:hidden' : 'sm:hidden',
          ),
          attributes: [
            h.Id(drawerButtonId),
            h.AriaLabel('Types'),
            h.AriaExpanded(Drawer.guards.Open(model.drawer)),
            h.AriaControls(typesDrawerId),
          ],
        },
        icon(h, Menu),
        h,
      ),
      // NOTE: on a phone this group leaves the header for a bar fixed to the bottom of the screen,
      // 3.5 rem tall above the safe area; the main area keeps that much free at its foot.
      h.div(
        [
          h.Class(
            'flex items-center gap-1 pointer-coarse:gap-0.5 phone:fixed phone:inset-x-0 phone:bottom-0 phone:z-20 phone:border-t phone:border-border phone:bg-background phone:pt-1.5 phone:pr-[calc(0.5rem+var(--safe-right))] phone:pb-[calc(0.375rem+var(--safe-bottom))] phone:pl-[calc(0.5rem+var(--safe-left))]',
          ),
        ],
        [
          button(
            {
              onClick: Message.ClickedToday(),
              variant: 'secondary',
              size: 'sm',
              className: 'phone:px-4 phone:text-sm',
              attributes: shortcutAttributes(h, 'Today (T)', 'T'),
            },
            'Today',
            h,
          ),
          button(
            {
              onClick: Message.ClickedPrevious(),
              variant: 'ghost',
              size: 'icon-sm',
              className: cn(narrowOnTouch, 'phone:-order-1', phoneIcon),
              attributes: [
                h.AriaLabel(`Previous ${unit}`),
                ...shortcutAttributes(
                  h,
                  `Previous ${unit} (← or K)`,
                  'ArrowLeft K',
                ),
              ],
            },
            icon(h, ChevronLeft),
            h,
          ),
          button(
            {
              onClick: Message.ClickedNext(),
              variant: 'ghost',
              size: 'icon-sm',
              className: cn(narrowOnTouch, phoneIcon),
              attributes: [
                h.AriaLabel(`Next ${unit}`),
                ...shortcutAttributes(
                  h,
                  `Next ${unit} (→ or J)`,
                  'ArrowRight J',
                ),
              ],
            },
            icon(h, ChevronRight),
            h,
          ),
        ],
      ),
      h.h2(
        [
          h.Class(
            'ml-1 min-w-0 truncate text-sm font-medium phone:flex-1 phone:text-base phone:font-semibold',
          ),
          ...Option.match(title, {
            onNone: () => [],
            onSome: ({ full }) => [h.AriaLabel(full)],
          }),
        ],
        Option.match(title, {
          onNone: () => [],
          onSome: ({ full, compact }) => [
            h.span(
              [
                h.Class(
                  isCrowded ? 'hidden min-[1100px]:inline' : 'hidden sm:inline',
                ),
              ],
              [full],
            ),
            h.span(
              [h.Class(isCrowded ? 'min-[1100px]:hidden' : 'sm:hidden')],
              [compact],
            ),
          ],
        }),
      ),
      h.div(
        [
          h.Class(
            'ml-auto flex shrink-0 items-center gap-1 pointer-coarse:gap-0.5',
          ),
        ],
        [
          Option.match(maybeSync, {
            onNone: () => h.empty,
            onSome: indicator => syncView(devicesHref, indicator, h),
          }),
          // NOTE: a phone-narrow window under a mouse has no room for three buttons beside the title:
          // one native select names the view shown instead. A phone keeps the buttons, a fingertip
          // each, since the day controls went to the bottom bar; its select would open a system dialog.
          h.select(
            [
              h.AriaLabel('View'),
              h.Class(
                'h-7 rounded-md bg-muted px-1.5 text-xs font-medium text-foreground outline-none focus-visible:ring-2 focus-visible:ring-ring sm:hidden phone:hidden',
              ),
              h.OnChange(value =>
                Message.ClickedView({
                  view: Option.match(
                    Array.findFirst(views, choice => choice.view === value),
                    { onNone: () => unit, onSome: choice => choice.view },
                  ),
                }),
              ),
            ],
            Array.map(views, ({ view, label }) =>
              h.option(
                [h.Value(view), h.Selected(Option.contains(maybeView, view))],
                [label],
              ),
            ),
          ),
          h.div(
            [
              h.Role('group'),
              h.AriaLabel('View'),
              h.Class('hidden rounded-md bg-muted p-0.5 sm:flex phone:flex'),
            ],
            Array.map(views, ({ view, label, key }) => {
              const isShown = Option.contains(maybeView, view)
              return button(
                {
                  onClick: Message.ClickedView({ view }),
                  variant: 'ghost',
                  size: 'xs',
                  className: isShown
                    ? 'bg-background text-foreground shadow-xs hover:bg-background'
                    : 'text-muted-foreground hover:bg-transparent hover:text-foreground',
                  attributes: [
                    h.AriaPressed(String(isShown)),
                    ...shortcutAttributes(h, `${label} (${key})`, key),
                  ],
                },
                label,
                h,
              )
            }),
          ),
          button(
            {
              onClick: Message.ClickedNewEvent(),
              size: 'sm',
              className:
                'phone:fixed phone:right-[calc(0.5rem+var(--safe-right))] phone:bottom-[calc(0.375rem+var(--safe-bottom))] phone:z-20 phone:px-4 phone:text-sm',
              attributes: [
                h.Id(newEventButtonId),
                h.AriaLabel('New event'),
                ...shortcutAttributes(h, 'New event (N)', 'N'),
              ],
            },
            [
              icon(h, Plus, 'size-3.5 phone:size-4', 'inline-start'),
              h.span(
                [
                  h.Class(
                    isCrowded
                      ? 'hidden min-[1100px]:inline phone:inline'
                      : 'hidden sm:inline phone:inline',
                  ),
                ],
                ['New event'],
              ),
            ],
            h,
          ),
        ],
      ),
    ],
  )
}
