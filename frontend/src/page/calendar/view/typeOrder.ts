import { type Html, HtmlBuilder } from 'foldkit/html'
import { ArrowDown, ArrowUp } from 'lucide'

import { button } from '@/components/ui/button'
import { icon } from '@/lib/icons'

import { type MoveStep, type Type } from '../../../backend'
import { moveTypeButtonId } from '../command'
import { Message } from '../message'
import { type Model, TypeMoving } from '../model'

// VIEW

/** Where a type's row is in the list. */
export type ListEnds = Readonly<{ isFirst: boolean; isLast: boolean }>

const refusalId = (id: string) => `type-move-refusal-${id}`

/** Under a type's colours and reminder, a row like the reminder's: "Move" with "Up" and "Down", one
 *  step along the list, whose first calendar shown is where a new event goes. Each button is named
 *  in full ("Move up"), so the visible "Move" is left out of what a screen reader reads. A button at
 *  its end of the list is disabled but keeps focus, which a move gives back to the button pressed.
 *  Rust's refusal shows under them; a lone calendar shows neither. */
export const typeOrderView = (
  type: Type,
  ends: ListEnds,
  typeMoving: Model['typeMoving'],
  h: HtmlBuilder<Message>,
): Html => {
  if (ends.isFirst && ends.isLast) {
    return h.empty
  }
  const isRefused =
    TypeMoving.guards.Failed(typeMoving) && typeMoving.id === type.id
  const moveButton = (
    step: MoveStep,
    label: string,
    glyph: Html,
    isAtEnd: boolean,
  ): Html =>
    button(
      {
        onClick: Message.ClickedMoveType({ id: type.id, step }),
        variant: 'ghost',
        size: 'xs',
        isDisabled: isAtEnd,
        attributes: [
          h.Id(moveTypeButtonId(type.id, step)),
          h.AriaLabel(`Move ${step}`),
          ...(isRefused ? [h.AriaDescribedBy(refusalId(type.id))] : []),
        ],
      },
      [glyph, label],
      h,
    )
  return h.div(
    [h.Class('flex flex-col items-start')],
    [
      h.div(
        [h.Class('flex items-center gap-1 py-1 pr-1 pl-8')],
        [
          h.span(
            [h.AriaHidden(true), h.Class('mr-1 text-xs text-muted-foreground')],
            ['Move'],
          ),
          moveButton('up', 'Up', icon(h, ArrowUp), ends.isFirst),
          moveButton('down', 'Down', icon(h, ArrowDown), ends.isLast),
        ],
      ),
      isRefused
        ? h.p(
            [
              h.Id(refusalId(type.id)),
              h.Role('alert'),
              h.Class('pr-2 pl-10 text-xs text-destructive'),
            ],
            [typeMoving.reason],
          )
        : h.empty,
    ],
  )
}
