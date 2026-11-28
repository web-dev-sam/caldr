import { Html, HtmlBuilder } from 'foldkit/html'

import { cn } from '@/lib/utils'

import { type Color, type Occurrence } from '../../../backend'
import { Message } from '../message'
import { dateOf, weekdayAndDay } from '../time'

// VIEW

/** How an occurrence shows as one that can be checked off: not at all, still to do, checked off, or
 *  over and not checked off. */
export type CheckState = 'none' | 'pending' | 'completed' | 'missed'

export const checkStateOf = (
  occurrence: Occurrence,
  isCompleted: boolean,
): CheckState =>
  !occurrence.completable
    ? 'none'
    : isCompleted
      ? 'completed'
      : occurrence.missed
        ? 'missed'
        : 'pending'

/** What an event's label adds about its state, for a screen reader. */
export const checkStateLabels: Readonly<Record<CheckState, string>> = {
  none: '',
  pending: '',
  completed: ', checked off',
  missed: ', missed',
}

/** The looks of an event's title and fill in each state: a checked-off one is faded (its fill washed
 *  toward the background, its text lighter; colours, not opacity, so it needs no layer of its own) and
 *  struck through; a missed one gets a quiet warning tint over its type's fill. */
export const checkStateLooks: Readonly<
  Record<CheckState, Readonly<{ title: string; fill: string }>>
> = {
  none: { title: '', fill: '' },
  pending: { title: '', fill: '' },
  completed: {
    title: 'line-through decoration-foreground/60',
    fill: 'text-foreground/55 bg-[image:linear-gradient(color-mix(in_oklch,var(--background)_45%,transparent),color-mix(in_oklch,var(--background)_45%,transparent))]',
  },
  missed: {
    title: '',
    fill: 'bg-[image:linear-gradient(color-mix(in_oklch,var(--type-amber-strong)_22%,transparent),color-mix(in_oklch,var(--type-amber-strong)_22%,transparent))]',
  },
}

/** The occurrence's checkbox (sized by `boxClassName`) in its type's saturated colour, over its
 *  block, bar or chip. Its label is the checkbox's hit area, anchored at the block's top-left corner
 *  and never above or left of it; `className` places the box in it by padding and, on a touch screen,
 *  sizes the area a finger finds it in: 48 pixels tall, as wide as the gutter the block keeps for it
 *  (or 48 where there is room). It takes no layer of its own, so a block drawn later covers it. */
export const checkBoxView = (
  occurrence: Occurrence,
  isCompleted: boolean,
  color: Color,
  className: string,
  boxClassName: string,
  h: HtmlBuilder<Message>,
): Html =>
  h.label(
    [
      h.Class(
        cn(
          'pointer-events-auto absolute top-0 left-0 flex cursor-pointer items-start',
          className,
        ),
      ),
    ],
    [
      h.input([
        h.Type('checkbox'),
        h.Checked(isCompleted),
        h.AriaLabel(
          `Check off ${occurrence.title}, ${weekdayAndDay(dateOf(occurrence.start))}`,
        ),
        h.Class(
          cn(
            'm-0 shrink-0 cursor-pointer rounded-sm outline-none focus-visible:ring-2 focus-visible:ring-ring',
            boxClassName,
          ),
        ),
        h.Style({ accentColor: `var(--type-${color}-strong)` }),
        h.OnClick(Message.ToggledCheckOff({ occurrence })),
      ]),
    ],
  )
