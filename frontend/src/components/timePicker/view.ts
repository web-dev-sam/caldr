import { Array, Option } from 'effect'
import { type Attribute, type Html, type HtmlBuilder } from 'foldkit/html'

import { button } from '@/components/ui/button'

import { Message } from './message'
import {
  type Column,
  type Dial,
  Model,
  type Picking,
  columnId,
  hours,
  minutesOf,
} from './model'
import { columnAttribute } from './subscription'

// VIEW

export type FieldConfig<M> = Readonly<{
  fieldId: string
  dial: Dial
  /** What the field holds now. */
  text: string
  /** The keyboard the field asks for once "Type" is pressed. */
  inputMode: 'text' | 'numeric'
  toParentMessage: (message: Message) => M
}>

/** Opens the field's flick columns on a finger's tap.
 *  NOTE: on letting go rather than on the click, which carries no pointer type: a mouse's click must
 *  not open the columns. A finger that scrolls the page from the field never lets go on it (the
 *  browser cancels its pointer), so only a tap opens them. */
const tapToOpen = <M>(
  config: FieldConfig<M>,
  h: HtmlBuilder<M>,
): Attribute<M> =>
  h.OnPointerUp((_screenX, _screenY, pointerType) =>
    pointerType === 'mouse'
      ? Option.none()
      : Option.some(
          config.toParentMessage(
            Message.TappedField({
              fieldId: config.fieldId,
              dial: config.dial,
              text: config.text,
            }),
          ),
        ),
  )

/** What makes a time or minutes field open its flick columns on a finger's tap: no keyboard comes up
 *  until "Type" asks for it. A mouse and a keyboard type into it as before. */
export const fieldAttributes = <M>(
  model: Model,
  config: FieldConfig<M>,
  h: HtmlBuilder<M>,
): ReadonlyArray<Attribute<M>> => {
  const isTyped = Model.guards.Typing(model) && model.fieldId === config.fieldId
  return [
    h.InputMode(isTyped ? config.inputMode : 'none'),
    tapToOpen(config, h),
    ...(isTyped
      ? [h.OnBlur(config.toParentMessage(Message.BlurredTypedField()))]
      : []),
  ]
}

/** A visible label's share: a finger on the label opens the columns too, since it focuses a field
 *  that brings no keyboard up. */
export const labelAttributes = <M>(
  config: FieldConfig<M>,
  h: HtmlBuilder<M>,
): ReadonlyArray<Attribute<M>> => [tapToOpen(config, h)]

/** The flick columns of field `fieldId`, under it while they are open; nothing otherwise. A column
 *  sets its value as it comes to rest, or as one of its rows is tapped. */
export const pickerView = <M>(
  model: Model,
  config: Readonly<{
    fieldId: string
    label: string
    toParentMessage: (message: Message) => M
  }>,
  h: HtmlBuilder<M>,
): Html =>
  Model.guards.Picking(model) && model.fieldId === config.fieldId
    ? h.div(
        [
          h.Role('group'),
          h.AriaLabel(config.label),
          h.Class('flex flex-col gap-2 rounded-md bg-muted p-2'),
        ],
        [
          h.div(
            [h.Class('relative flex justify-center gap-4')],
            [
              h.div([
                h.AriaHidden(true),
                h.Class(
                  'pointer-events-none absolute inset-x-0 top-1/2 h-12 -translate-y-1/2 rounded-md bg-background',
                ),
              ]),
              columnView(model, 'hour', config.toParentMessage, h),
              model.dial.kind === 'clock'
                ? h.span(
                    [
                      h.AriaHidden(true),
                      h.Class('relative self-center text-lg font-medium'),
                    ],
                    [':'],
                  )
                : h.empty,
              columnView(model, 'minute', config.toParentMessage, h),
            ],
          ),
          h.div(
            [h.Class('flex justify-end gap-2')],
            [
              button(
                {
                  onClick: config.toParentMessage(Message.ClickedType()),
                  variant: 'ghost',
                },
                'Type',
                h,
              ),
              button(
                { onClick: config.toParentMessage(Message.ClickedDone()) },
                'Done',
                h,
              ),
            ],
          ),
        ],
      )
    : h.empty

/** A row's words: `09` and `30` beside the colon of a time, `1 h` and `30 min` for a length. */
const rowLabel = (dial: Dial, column: Column, value: number): string =>
  dial.kind === 'clock'
    ? `${value}`.padStart(2, '0')
    : `${value} ${column === 'hour' ? 'h' : 'min'}`

/** One column, three rows tall with the chosen one in the middle; flicked, it rests on a row. */
const columnView = <M>(
  picking: Picking,
  column: Column,
  toParentMessage: (message: Message) => M,
  h: HtmlBuilder<M>,
): Html => {
  const chosen = column === 'hour' ? picking.hour : picking.minute
  return h.div(
    [
      h.Id(columnId(picking.fieldId, column)),
      h.Role('listbox'),
      h.AriaLabel(column === 'hour' ? 'Hours' : 'Minutes'),
      h.DataAttribute(columnAttribute, column),
      h.Class(
        'relative h-36 w-20 snap-y snap-mandatory overflow-y-auto overscroll-contain py-12 [scrollbar-width:none]',
      ),
    ],
    Array.map(
      column === 'hour' ? hours : minutesOf(picking.dial),
      (value, index) =>
        h.div(
          [
            h.Role('option'),
            h.AriaSelected(value === chosen),
            h.Class(
              'flex h-12 cursor-pointer snap-center items-center justify-center text-lg text-muted-foreground tabular-nums aria-selected:font-medium aria-selected:text-foreground',
            ),
            h.OnClick(
              toParentMessage(Message.ClickedOption({ column, index })),
            ),
          ],
          [rowLabel(picking.dial, column, value)],
        ),
    ),
  )
}
