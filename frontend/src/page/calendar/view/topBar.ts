import { Array, Option } from 'effect'
import { AsyncData } from 'foldkit'
import { Html, HtmlBuilder } from 'foldkit/html'
import { ChevronLeft, ChevronRight, Menu, Plus } from 'lucide'

import { button } from '@/components/ui/button'
import { icon } from '@/lib/icons'

import { type GridView } from '../../../backend'
import { drawerButtonId, newEventButtonId } from '../command'
import { Message } from '../message'
import { Drawer, type Model } from '../model'
import { rangeTitle } from '../time'
import { typesDrawerId } from './sidebar'

// VIEW

const views: ReadonlyArray<Readonly<{ view: GridView; label: string }>> = [
  { view: 'day', label: 'Day' },
  { view: 'week', label: 'Week' },
]

/** The types drawer (phone-narrow windows only), Today and the arrows on the left, the shown days as
 *  the title, the view switch and a new event on the right. */
export const topBarView = (model: Model, h: HtmlBuilder<Message>): Html => {
  const maybeView = Option.map(model.maybePlace, place => place.view)
  const unit = Option.contains(maybeView, 'day') ? 'day' : 'week'
  return h.header(
    [h.Class('flex h-12 shrink-0 items-center gap-1 px-2 sm:px-3')],
    [
      button(
        {
          onClick: Message.ClickedOpenDrawer(),
          variant: 'ghost',
          size: 'icon-sm',
          className: 'sm:hidden',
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
      button(
        { onClick: Message.ClickedToday(), variant: 'secondary', size: 'sm' },
        'Today',
        h,
      ),
      button(
        {
          onClick: Message.ClickedPrevious(),
          variant: 'ghost',
          size: 'icon-sm',
          attributes: [h.AriaLabel(`Previous ${unit}`)],
        },
        icon(h, ChevronLeft),
        h,
      ),
      button(
        {
          onClick: Message.ClickedNext(),
          variant: 'ghost',
          size: 'icon-sm',
          attributes: [h.AriaLabel(`Next ${unit}`)],
        },
        icon(h, ChevronRight),
        h,
      ),
      h.h2(
        [h.Class('ml-1 min-w-0 truncate text-sm font-medium')],
        [
          Option.match(AsyncData.getData(model.grid), {
            onNone: () => '',
            onSome: grid => rangeTitle(grid.days),
          }),
        ],
      ),
      h.div(
        [h.Class('ml-auto flex shrink-0 items-center gap-1')],
        [
          h.div(
            [
              h.Role('group'),
              h.AriaLabel('View'),
              h.Class('flex rounded-md bg-muted p-0.5'),
            ],
            Array.map(views, ({ view, label }) => {
              const isShown = Option.contains(maybeView, view)
              return button(
                {
                  onClick: Message.ClickedView({ view }),
                  variant: 'ghost',
                  size: 'xs',
                  className: isShown
                    ? 'bg-background text-foreground shadow-xs hover:bg-background'
                    : 'text-muted-foreground hover:bg-transparent hover:text-foreground',
                  attributes: [h.AriaPressed(String(isShown))],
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
              attributes: [h.Id(newEventButtonId), h.AriaLabel('New event')],
            },
            [
              icon(h, Plus, 'size-3.5', 'inline-start'),
              h.span([h.Class('hidden sm:inline')], ['New event']),
            ],
            h,
          ),
        ],
      ),
    ],
  )
}
