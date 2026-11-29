import { Attribute, Html, HtmlBuilder } from 'foldkit/html'

import * as TimePicker from '@/components/timePicker'
import { inputClass } from '@/components/ui/input'
import { cn } from '@/lib/utils'

import { notchMinutes } from '../../../domain/wheelStep'
import { Message } from './message'

// The panel's time and minutes fields step 10 minutes at a time, on the wheel and in the flick
// columns alike.
export const clockDial: TimePicker.Dial = { kind: 'clock', grain: notchMinutes }
export const lengthDial: TimePicker.Dial = {
  kind: 'length',
  grain: notchMinutes,
}

export const toPanelMessage = (message: TimePicker.Message): Message =>
  Message.GotTimePickerMessage({ message })

// VIEW

// The small controls the panel's sentences are built from: "Every [2] [weeks]", "[10] [minutes]
// before the start".

export const rowClass = 'flex flex-wrap items-center gap-1.5 text-sm'

/** How a unit ("weeks", "minutes") is sized inside a sentence. */
export const unitSelectClass = 'h-7 w-auto pr-7'

/** A small number field read by Rust as typed, with the numeric keypad unless `attributes` (a time
 *  picker's) say otherwise.
 *  NOTE: a bare input, not the foldcn `input`: it sits inside a sentence ("Every [2] weeks"), which
 *  names it, so it has no visible label of its own and an aria-label instead. */
export const numberView = (
  config: Readonly<{
    id: string
    label: string
    value: string
    onInput: (value: string) => Message
    attributes?: ReadonlyArray<Attribute<Message>>
  }>,
  h: HtmlBuilder<Message>,
): Html =>
  h.input([
    h.Id(config.id),
    h.Type('text'),
    ...(config.attributes ?? [h.InputMode('numeric')]),
    h.Autocomplete('off'),
    h.AriaLabel(config.label),
    h.Value(config.value),
    h.Class(cn(inputClass, 'h-7 w-14 text-center')),
    h.OnInput(config.onInput),
  ])
