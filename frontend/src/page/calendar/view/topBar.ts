import { Array, Option } from 'effect'
import { AsyncData } from 'foldkit'
import { Html, HtmlBuilder } from 'foldkit/html'
import { ChevronLeft, ChevronRight, Menu, Plus } from 'lucide'

import { pressOnDown } from '@/components/pressOnDown'
import { button } from '@/components/ui/button'
import { icon } from '@/lib/icons'
import { cn } from '@/lib/utils'

import { type GridView } from '../../../backend'
import { type SyncIndicator } from '../../../domain/syncIndicator'
import { drawerButtonId, newEventButtonId } from '../command'
import { Message } from '../message'
import { Drawer, type Model, isSidebarBeside } from '../model'
import { gridTitle } from '../time'
import { typesDrawerId } from './sidebar'

// VIEW

const views: ReadonlyArray<
  Readonly<{ view: GridView; label: string; key: string }>
> = [
  { view: 'day', label: 'Day', key: 'D' },
  { view: 'week', label: 'Week', key: 'W' },
  { view: 'month', label: 'Month', key: 'M' },
]

/** A button's keyboard shortcut, announced (`aria-keyshortcuts`) and shown on hover (`title`). */
const shortcutAttributes = (
  h: HtmlBuilder<Message>,
  title: string,
  keys: string,
) => [h.Title(title), h.AriaKeyshortcuts(keys)]

/** Sync, quietly: a dot linking to the devices page, filled green while a paired device is connected
 *  (pulsing while it catches up), an empty grey ring while none is, with how long ago the last sync
 *  was to its left; each device's state in the tooltip. Nothing while no device is paired. */
const syncView = (
  devicesHref: string,
  indicator: SyncIndicator,
  h: HtmlBuilder<Message>,
): Html =>
  h.a(
    [
      h.Href(devicesHref),
      pressOnDown(h),
      h.AriaLabel(`Sync: ${indicator.label}`),
      h.Title(`${indicator.label}\n${indicator.detail}`),
      h.Class(
        cn(
          'flex h-7 min-w-7 items-center justify-center gap-1.5 rounded-md hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none pointer-coarse:h-12 pointer-coarse:min-w-12',
          Option.isSome(indicator.maybeAgo) && 'px-2',
        ),
      ),
    ],
    [
      Option.match(indicator.maybeAgo, {
        onNone: () => h.empty,
        onSome: ago =>
          h.span(
            [
              h.Class(
                'text-xs whitespace-nowrap text-muted-foreground tabular-nums',
              ),
            ],
            [ago],
          ),
      }),
      h.span([
        h.AriaHidden(true),
        h.Class(
          cn(
            'size-2.5 shrink-0 rounded-full phone:size-3.5',
            indicator.state === 'notConnected'
              ? 'border-[1.5px] border-muted-foreground phone:border-2'
              : 'bg-(--type-green-strong)',
            indicator.state === 'syncing' && 'animate-pulse',
          ),
        ),
      ]),
    ],
  )

/** The types drawer (when the sidebar is not beside the grid), Today and the arrows on the left, the
 *  shown days as the title (compact when the room is short), sync, the view switch and a new event on
 *  the right. The room is short exactly where the sidebar does not fit beside the grid: a narrow
 *  window, or a medium one beside the open panel. On a phone the view switch sits in a bar at the
 *  bottom of the screen instead, in a thumb's reach, New event floats above that bar's right end,
 *  and the top keeps the drawer, the title, sync, and Today between the arrows on the right. */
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
  const maybeTitle = Option.map(AsyncData.getData(model.grid), gridTitle)
  const isRoomy = isSidebarBeside(model)
  return h.header(
    [
      h.Class(
        'flex h-12 min-w-0 shrink-0 items-center gap-1 px-2 sm:px-3 pointer-coarse:gap-0.5 phone:h-14',
      ),
    ],
    [
      button(
        {
          onClick: Message.ClickedOpenDrawer(),
          variant: 'ghost',
          size: 'icon-sm',
          className: isRoomy ? 'hidden' : '',
          attributes: [
            h.Id(drawerButtonId),
            pressOnDown(h),
            h.AriaLabel('Calendars'),
            h.AriaExpanded(Drawer.guards.Open(model.drawer)),
            h.AriaControls(typesDrawerId),
          ],
        },
        icon(h, Menu),
        h,
      ),
      // NOTE: on a phone this group goes to the header's right end, after the title and sync. Only
      // the look moves (`order`): a screen reader still meets the arrows and Today before the title.
      h.div(
        [
          h.Class(
            'flex items-center gap-1 pointer-coarse:gap-0.5 phone:order-1',
          ),
        ],
        [
          button(
            {
              onClick: Message.ClickedToday(),
              variant: 'secondary',
              size: 'sm',
              className: 'phone:px-3',
              attributes: [
                pressOnDown(h),
                ...shortcutAttributes(h, 'Today (T)', 'T'),
              ],
            },
            'Today',
            h,
          ),
          button(
            {
              onClick: Message.ClickedPrevious(),
              variant: 'ghost',
              size: 'icon-sm',
              className: 'phone:-order-1',
              attributes: [
                h.AriaLabel(`Previous ${unit}`),
                pressOnDown(h),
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
              attributes: [
                h.AriaLabel(`Next ${unit}`),
                pressOnDown(h),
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
            'ml-1 min-w-0 truncate text-sm font-medium phone:flex-1 phone:text-[1.375rem]',
          ),
          ...Option.match(maybeTitle, {
            onNone: () => [],
            onSome: ({ full }) => [h.AriaLabel(full)],
          }),
        ],
        Option.match(maybeTitle, {
          onNone: () => [],
          onSome: ({ full, compact }) => [
            h.span([h.Class(isRoomy ? 'inline' : 'hidden')], [full]),
            h.span([h.Class(isRoomy ? 'hidden' : 'inline')], [compact]),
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
          // each, in the bottom bar; its select would open a system dialog.
          h.select(
            [
              h.AriaLabel('View'),
              h.Class(
                'h-7 rounded-md bg-muted px-1.5 text-xs font-medium text-foreground outline-none focus-visible:ring-2 focus-visible:ring-ring sm:hidden phone:hidden',
              ),
              h.OnChange(value =>
                Message.SelectedView({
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
          // NOTE: on a phone the switch leaves the header for a bar fixed to the bottom of the
          // screen, 3.5 rem tall above the safe area (the 1 px border, 1 px above the 52 px switch,
          // 2 px below); the main area keeps that much free at its foot.
          h.div(
            [
              h.Class(
                'contents phone:fixed phone:inset-x-0 phone:bottom-0 phone:z-20 phone:flex phone:justify-center phone:border-t phone:border-border phone:bg-background phone:pt-px phone:pr-[calc(0.5rem+var(--safe-right))] phone:pb-[calc(2px+var(--safe-bottom))] phone:pl-[calc(0.5rem+var(--safe-left))]',
              ),
            ],
            [
              h.div(
                [
                  h.Role('group'),
                  h.AriaLabel('View'),
                  h.Class(
                    'hidden rounded-md bg-muted p-0.5 sm:flex phone:flex',
                  ),
                ],
                Array.map(views, ({ view, label, key }) => {
                  const isShown = Option.contains(maybeView, view)
                  return button(
                    {
                      onClick: Message.SelectedView({ view }),
                      variant: 'ghost',
                      size: 'xs',
                      className: cn(
                        'phone:px-5',
                        isShown
                          ? 'bg-background text-foreground shadow-xs hover:bg-background'
                          : 'text-muted-foreground hover:bg-transparent hover:text-foreground',
                      ),
                      attributes: [
                        h.AriaPressed(String(isShown)),
                        pressOnDown(h),
                        ...shortcutAttributes(h, `${label} (${key})`, key),
                      ],
                    },
                    label,
                    h,
                  )
                }),
              ),
            ],
          ),
          // NOTE: on a phone, a floating button 1 rem above the bottom bar's right end, Android's
          // place for the screen's main action.
          button(
            {
              onClick: Message.ClickedNewEvent(),
              size: 'icon-lg',
              className:
                'phone:fixed phone:right-[calc(1rem+var(--safe-right))] phone:bottom-[calc(4.5rem+var(--safe-bottom))] phone:z-20 phone:size-15 phone:rounded-2xl phone:shadow-lg phone:[&_svg]:size-7.5',
              attributes: [
                h.Id(newEventButtonId),
                h.AriaLabel('New event'),
                ...shortcutAttributes(h, 'New event (N)', 'N'),
              ],
            },
            icon(h, Plus, 'size-[1.125rem]'),
            h,
          ),
        ],
      ),
    ],
  )
}
