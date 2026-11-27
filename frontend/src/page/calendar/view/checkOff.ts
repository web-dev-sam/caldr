import { Html, HtmlBuilder } from 'foldkit/html'

import { cn } from '@/lib/utils'

import { type Color, type Occurrence } from '../../../backend'
import { Message } from '../message'
import { dateOf, dayOfMonth, weekdayName } from '../time'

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

/** The occurrence's checkbox, placed by `className` over its block, bar or chip, in its type's
 *  saturated colour. Its label is the checkbox's hit area: on a touch screen it reaches past the
 *  box to 24 pixels, so a finger finds it. */
export const checkBoxView = (
  occurrence: Occurrence,
  isCompleted: boolean,
  color: Color,
  className: string,
  h: HtmlBuilder<Message>,
): Html =>
  h.label(
    [
      h.Class(
        cn(
          "pointer-events-auto absolute z-[1] flex cursor-pointer pointer-coarse:before:absolute pointer-coarse:before:-inset-1.5 pointer-coarse:before:content-['']",
          className,
        ),
      ),
    ],
    [
      h.input([
        h.Type('checkbox'),
        h.Checked(isCompleted),
        h.AriaLabel(
          `Check off ${occurrence.title}, ${shortDate(dateOf(occurrence.start))}`,
        ),
        h.Class(
          'm-0 size-full cursor-pointer rounded-sm outline-none focus-visible:ring-2 focus-visible:ring-ring',
        ),
        h.Style({ accentColor: `var(--type-${color}-strong)` }),
        h.OnClick(Message.ToggledCheckOff({ occurrence })),
      ]),
    ],
  )

/** `Thu 26`: the day an occurrence is on, as its checkbox names it. */
const shortDate = (date: string): string =>
  `${weekdayName(date)} ${dayOfMonth(date)}`
