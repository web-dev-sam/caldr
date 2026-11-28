import { Option } from 'effect'
import { Html, HtmlBuilder } from 'foldkit/html'

import { cn } from '@/lib/utils'

import { holdOpenMillis } from '../hold'
import { type Message } from '../message'

// VIEW

/** The day or week a finger's hold is opening (`date`: the day, or the week's Monday), and the press
 *  that started it. */
export type HoldTarget = Readonly<{ date: string; pressedAt: number }>

/** A see-through fill over `date` while a hold is opening it, nothing otherwise. It grows from where
 *  `className`'s `starting:` utilities put it as it is drawn, over the hold's whole time, so it is
 *  complete as the place opens; a hold let go removes it. Keyed by its press, so it is always a new
 *  element (an unkeyed sibling could be patched into it), which `starting:` needs. */
export const holdFillView = (
  maybeHoldTarget: Option.Option<HoldTarget>,
  date: string,
  className: string,
  h: HtmlBuilder<Message>,
): Html =>
  Option.match(
    Option.filter(maybeHoldTarget, target => target.date === date),
    {
      onNone: () => h.empty,
      onSome: ({ pressedAt }) =>
        h.keyed('div')(`hold-${pressedAt}`, [
          h.AriaHidden(true),
          h.Class(
            cn(
              'pointer-events-none absolute bg-primary/20 transition-[scale,opacity] ease-linear',
              className,
            ),
          ),
          h.Style({ transitionDuration: `${holdOpenMillis}ms` }),
        ]),
    },
  )
