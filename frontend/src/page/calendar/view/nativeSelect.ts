import { Array, Equal, Option } from 'effect'
import { type Attribute, Html, HtmlBuilder } from 'foldkit/html'
import { ChevronDown } from 'lucide'

import { type Choice } from '@/components/segmented'
import { inputClass } from '@/components/ui/input'
import { icon } from '@/lib/icons'
import { cn } from '@/lib/utils'

// VIEW

export type NativeSelectConfig<Message, Value extends string> = Readonly<{
  id: string
  choices: ReadonlyArray<Choice<Value>>
  chosen: Value
  onChoose: (value: Value) => Message
  /** Sizes the select on top of the theme's input look. */
  className: string
  /** Names it: an aria-label, or a description of a refusal. */
  attributes: ReadonlyArray<Attribute<Message>>
}>

/** A small choice among a few values: the system's own picker on a touch screen, arrow keys on a
 *  keyboard.
 *  NOTE: a native select with its own chevron: WebKitGTK cuts the text of a natively drawn one at the
 *  heights these sit at. */
export const nativeSelectView = <Message, Value extends string>(
  config: NativeSelectConfig<Message, Value>,
  h: HtmlBuilder<Message>,
): Html =>
  h.span(
    [h.Class('relative flex min-w-0 items-center')],
    [
      h.select(
        [
          h.Id(config.id),
          h.Value(config.chosen),
          h.Class(
            cn(inputClass, 'appearance-none py-0 phone:pr-9', config.className),
          ),
          ...config.attributes,
          h.OnChange(value =>
            config.onChoose(
              Option.match(
                Array.findFirst(config.choices, choice =>
                  Equal.equals(choice.value, value),
                ),
                { onNone: () => config.chosen, onSome: choice => choice.value },
              ),
            ),
          ),
        ],
        Array.map(config.choices, choice =>
          h.option(
            [h.Value(choice.value), h.Selected(choice.value === config.chosen)],
            [choice.label],
          ),
        ),
      ),
      h.span(
        [
          h.AriaHidden(true),
          h.Class(
            'pointer-events-none absolute right-1.5 text-muted-foreground',
          ),
        ],
        [icon(h, ChevronDown, 'size-3.5 phone:size-6')],
      ),
    ],
  )
