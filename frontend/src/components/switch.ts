import { Option } from 'effect'
import { type Html, type HtmlBuilder } from 'foldkit/html'

import { cn } from '@/lib/utils'
import { Switch } from '@foldkit/ui'

import { pressOnDown } from './pressOnDown'

// VIEW

export type SwitchConfig<Message> = Readonly<{
  id: string
  label: string
  /** What the switch shows: the state asked for while it is saved, else what Rust keeps. */
  isChecked: boolean
  /** While a change is saved: the switch takes no other. */
  isReadOnly: boolean
  onToggle: (isOn: boolean) => Message
  /** A refusal under the switch, which also describes it, read out when it is focused. */
  maybeRefusal: Option.Option<string>
}>

const rowClass =
  'flex items-center justify-between gap-4 pointer-coarse:min-h-12'
const trackClass =
  "relative inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full bg-muted-foreground/30 transition-colors focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none data-[checked]:bg-primary data-[readonly]:cursor-progress pointer-coarse:scale-125 pointer-coarse:before:absolute pointer-coarse:before:-inset-y-2.5 pointer-coarse:before:inset-x-0 pointer-coarse:before:content-['']"
const knobClass =
  'pointer-events-none size-4 rounded-full bg-primary-foreground shadow-sm transition-transform'

/** A labelled switch, label on the left and the switch on the right; a refusal under it. A mouse
 *  turns it as its button goes down (`pressOnDown`), on the label too: one more press turns it back. */
export const switchView = <Message>(
  {
    id,
    label,
    isChecked,
    isReadOnly,
    onToggle,
    maybeRefusal,
  }: SwitchConfig<Message>,
  h: HtmlBuilder<Message>,
): Html =>
  Switch.view(
    {
      id,
      isChecked,
      onToggle,
      isReadOnly,
      hasDescription: Option.isSome(maybeRefusal),
      toView: attributes =>
        h.div(
          [h.Class('flex flex-col gap-1')],
          [
            h.div(
              [h.Class(rowClass)],
              [
                h.label(
                  [
                    ...attributes.label,
                    pressOnDown(h),
                    h.Class('text-sm select-none'),
                  ],
                  [label],
                ),
                h.button(
                  [...attributes.button, pressOnDown(h), h.Class(trackClass)],
                  [
                    h.span([
                      h.Class(
                        cn(
                          knobClass,
                          isChecked ? 'translate-x-4.5' : 'translate-x-0.5',
                        ),
                      ),
                    ]),
                  ],
                ),
              ],
            ),
            Option.match(maybeRefusal, {
              onNone: () => h.empty,
              onSome: reason =>
                h.p(
                  [
                    ...attributes.description,
                    h.Role('alert'),
                    h.Class('text-xs text-destructive'),
                  ],
                  [reason],
                ),
            }),
          ],
        ),
    },
    h,
  )
