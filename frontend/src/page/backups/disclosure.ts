import { Effect } from 'effect'
import { Mount } from 'foldkit'
import { type Html, type HtmlBuilder } from 'foldkit/html'
import { ChevronDown } from 'lucide'

import { pressOnDown } from '@/components/pressOnDown'
import { icon } from '@/lib/icons'

import { Message } from './message'

const summaryClass =
  'flex cursor-pointer list-none items-center gap-2 rounded-sm px-3 py-2.5 text-sm select-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none pointer-coarse:py-4'

/** Opens a row once, as it enters the page; after that it is the person's to close. */
export const OpenRow = Mount.define('OpenRow', {
  messages: [Message.CompletedOpenRow],
  execute: ({ element }) =>
    Effect.sync(() => {
      if (element instanceof HTMLDetailsElement) {
        element.open = true
      }
      return Message.CompletedOpenRow()
    }),
})

/** A row that opens in place: a name, what it is set to, and its controls under it. A native
 *  `details`, so the page keeps no state for it and it is closed again on the next visit.
 *  `isOpenOnArrival`: a row that asks for something opens as the page shows it.
 *  NOTE: opened once (a Mount), not held open: `Open` would be set again on every render, so a
 *  choice made inside would neither let it close nor, once it stops asking, keep it open. */
export const disclosureView = (
  name: string,
  value: string,
  content: ReadonlyArray<Html>,
  h: HtmlBuilder<Message>,
  isOpenOnArrival = false,
): Html =>
  h.details(
    [h.Class('group'), ...(isOpenOnArrival ? [h.OnMount(OpenRow())] : [])],
    [
      h.summary(
        [h.Class(summaryClass), pressOnDown(h)],
        [
          h.span([h.Class('font-medium')], [name]),
          h.span([h.Class('min-w-0 truncate text-muted-foreground')], [value]),
          h.span(
            [
              h.AriaHidden(true),
              h.Class(
                'ml-auto text-muted-foreground transition-transform group-open:rotate-180 [&_svg]:size-4 phone:[&_svg]:size-5',
              ),
            ],
            [icon(h, ChevronDown)],
          ),
        ],
      ),
      h.div([h.Class('flex flex-col items-start gap-3 px-3 pb-3')], content),
    ],
  )
