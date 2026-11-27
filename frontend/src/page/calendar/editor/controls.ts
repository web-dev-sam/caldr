import { Array } from 'effect'
import { Html, HtmlBuilder } from 'foldkit/html'

import { inputClass } from '@/components/ui/input'
import { cn } from '@/lib/utils'

import { type Choice } from '../view/nativeSelect'
import { type Message } from './message'

// VIEW

// The small controls the panel's sentences are built from: "Every [2] [weeks]", "[10] [minutes]
// before the start".

export const rowClass = 'flex flex-wrap items-center gap-1.5 text-sm'

/** How a unit ("weeks", "minutes") is sized inside a sentence. */
export const unitSelectClass = 'h-9 w-auto pr-7 sm:h-7'

/** A row of choices that reads as one control. `label` names it unless a legend already does.
 *  NOTE: native radios rather than Foldkit's RadioGroup Submodel, as the type picker does: the browser
 *  gives arrow keys between them for free, and the choice lives in the panel's fields, so a Submodel
 *  would only hold a second copy of it. */
export const segmentedView = <V extends string>(
  config: Readonly<{
    name: string
    label?: string
    choices: ReadonlyArray<Choice<V>>
    chosen: V
    onChoose: (value: V) => Message
  }>,
  h: HtmlBuilder<Message>,
): Html =>
  h.div(
    [
      h.Role('radiogroup'),
      ...(config.label === undefined ? [] : [h.AriaLabel(config.label)]),
      h.Class('flex w-full rounded-md bg-muted p-0.5 sm:w-fit'),
    ],
    Array.map(config.choices, choice =>
      h.label(
        [
          h.For(`${config.name}-${choice.value}`),
          h.Class(
            'flex h-9 flex-1 cursor-pointer items-center justify-center rounded-[5px] px-2.5 text-xs whitespace-nowrap text-muted-foreground hover:text-foreground has-checked:bg-background has-checked:text-foreground has-checked:shadow-sm has-focus-visible:ring-2 has-focus-visible:ring-ring sm:h-7 sm:flex-none',
          ),
        ],
        [
          h.input([
            h.Id(`${config.name}-${choice.value}`),
            h.Type('radio'),
            h.Name(config.name),
            h.Value(choice.value),
            h.Checked(choice.value === config.chosen),
            h.Class('sr-only'),
            h.OnChange(() => config.onChoose(choice.value)),
          ]),
          choice.label,
        ],
      ),
    ),
  )

/** A small number field read by Rust as typed.
 *  NOTE: a bare input, not the foldcn `input`: it sits inside a sentence ("Every [2] weeks"), which
 *  names it, so it has no visible label of its own and an aria-label instead. */
export const numberView = (
  config: Readonly<{
    id: string
    label: string
    value: string
    onInput: (value: string) => Message
  }>,
  h: HtmlBuilder<Message>,
): Html =>
  h.input([
    h.Id(config.id),
    h.Type('text'),
    h.InputMode('numeric'),
    h.Autocomplete('off'),
    h.AriaLabel(config.label),
    h.Value(config.value),
    h.Class(cn(inputClass, 'h-9 w-14 text-center sm:h-7')),
    h.OnInput(config.onInput),
  ])
