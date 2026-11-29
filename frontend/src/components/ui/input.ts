import type { Attribute, Html, HtmlBuilder } from 'foldkit/html'

import { cn } from '@/lib/utils'
import { Input as FoldkitInput } from '@foldkit/ui'

/** Quiet but recognisable: a faint fill and a hairline that firms up on hover;
 *  the ring marks focus and refusal. 48 px tall at least on a touch screen, as buttons are, with
 *  16 px text on a phone, as Android's own fields. */
export const inputClass =
  'h-8 w-full min-w-0 rounded-md border border-foreground/10 bg-input px-2.5 py-1 text-sm transition-colors duration-100 outline-none placeholder:text-muted-foreground hover:border-foreground/20 focus-visible:border-transparent focus-visible:ring-2 focus-visible:ring-ring aria-invalid:border-transparent aria-invalid:ring-2 aria-invalid:ring-destructive/50 file:inline-flex file:h-6 file:border-0 file:bg-transparent file:text-sm file:font-medium file:text-foreground disabled:pointer-events-none disabled:cursor-not-allowed disabled:opacity-50 aria-disabled:pointer-events-none aria-disabled:cursor-not-allowed aria-disabled:opacity-50 data-disabled:pointer-events-none data-disabled:cursor-not-allowed data-disabled:opacity-50 pointer-coarse:min-h-12 phone:text-base'

/** Upstream label.tsx re-keyed for foldkit: the label precedes the control, so
 *  upstream's native peer-disabled sibling variant can never match; disabled
 *  state flows from the wrapper (group/field + data-disabled, mirroring
 *  switch.ts). Quieter than the value it names. */
export const inputLabelClass =
  'flex items-center gap-2 text-[0.8125rem] leading-none font-medium text-muted-foreground select-none group-data-[disabled]/field:pointer-events-none group-data-[disabled]/field:cursor-not-allowed group-data-[disabled]/field:opacity-50'

export const inputDescriptionClass = 'text-xs text-muted-foreground'

export const inputWrapperClass = 'group/field flex flex-col gap-1.5 w-full'

export type InputConfig<M> = Readonly<{
  id: string
  label: string
  description?: string
  onInput?: (value: string) => M
  value?: string
  isDisabled?: boolean
  isReadOnly?: boolean
  isInvalid?: boolean
  isAutofocus?: boolean
  name?: string
  type?: string
  placeholder?: string
  className?: string
  labelClass?: string
  descriptionClass?: string
  wrapperClass?: string
  /** Extra attributes merged onto the input element (aria links, autocomplete, …). */
  attributes?: ReadonlyArray<Attribute<M>>
  /** Extra attributes merged onto the label element. */
  labelAttributes?: ReadonlyArray<Attribute<M>>
}>

/** Styled text input with label and optional description, built on the
 *  @foldkit/ui Input helper. */
export const input = <M>(config: InputConfig<M>, h: HtmlBuilder<M>): Html => {
  // The rest keeps unset options absent, as `exactOptionalPropertyTypes` requires.
  const {
    label,
    description,
    className,
    labelClass,
    descriptionClass,
    wrapperClass,
    attributes: inputAttributes,
    labelAttributes,
    ...inputConfig
  } = config
  return FoldkitInput.view<M>(
    {
      ...inputConfig,
      hasDescription: description !== undefined,
      toView: attributes =>
        h.div(
          [
            h.Class(cn(inputWrapperClass, wrapperClass)),
            ...(config.isDisabled ? [h.DataAttribute('disabled', '')] : []),
          ],
          [
            h.label(
              [
                ...attributes.label,
                h.DataAttribute('slot', 'label'),
                ...(labelAttributes ?? []),
                h.Class(cn(inputLabelClass, labelClass)),
              ],
              [label],
            ),
            h.input([
              ...attributes.input,
              h.DataAttribute('slot', 'input'),
              h.Class(cn(inputClass, className)),
              ...(inputAttributes ?? []),
            ]),
            description === undefined
              ? h.empty
              : h.span(
                  [
                    ...attributes.description,
                    h.Class(cn(inputDescriptionClass, descriptionClass)),
                  ],
                  [description],
                ),
          ],
        ),
    },
    h,
  )
}
