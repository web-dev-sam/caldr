import { Html, HtmlBuilder } from 'foldkit/html'

import { inputClass } from '@/components/ui/input'
import { cn } from '@/lib/utils'

import { type Message } from './message'

// VIEW

// The small controls the panel's sentences are built from: "Every [2] [weeks]", "[10] [minutes]
// before the start".

export const rowClass = 'flex flex-wrap items-center gap-1.5 text-sm'

/** How a unit ("weeks", "minutes") is sized inside a sentence. */
export const unitSelectClass = 'h-9 w-auto pr-7 sm:h-7'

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
