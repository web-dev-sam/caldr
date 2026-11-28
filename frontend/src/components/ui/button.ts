import type { Attribute, Html, HtmlBuilder } from 'foldkit/html'

import { cn } from '@/lib/utils'
import { Button as FoldkitButton } from '@foldkit/ui'

/** Button variant keys. Sync with `buttonVariants` is compiler-enforced:
 *  `buttonVariants` is `Record<ButtonVariant, string>` (missing key = error)
 *  and annotated object literals reject unknown keys. */
export const buttonVariantKeys = [
  'default',
  'destructive',
  'outline',
  'secondary',
  'ghost',
  'link',
] as const

/** Quiet by default: fills, no borders but the outline variant's hairline,
 *  hover a shade darker or lighter (the primary only darkens, so its text
 *  contrast only rises), nothing that moves. */
export const buttonVariants: Record<ButtonVariant, string> = {
  default:
    'bg-primary text-primary-foreground hover:bg-[color-mix(in_oklch,var(--primary),black_8%)]',
  destructive:
    'bg-destructive/10 text-destructive hover:bg-destructive/15 focus-visible:ring-destructive/40',
  outline: 'border-border bg-transparent hover:bg-muted aria-expanded:bg-muted',
  secondary:
    'bg-secondary text-secondary-foreground hover:bg-[color-mix(in_oklch,var(--secondary),var(--foreground)_5%)] aria-expanded:bg-[color-mix(in_oklch,var(--secondary),var(--foreground)_5%)]',
  ghost: 'hover:bg-muted aria-expanded:bg-muted',
  link: 'cursor-pointer text-ring underline-offset-4 hover:underline',
}

export type ButtonVariant = (typeof buttonVariantKeys)[number]

/** Button size keys. Sync with `buttonSizes` is compiler-enforced (see above). */
export const buttonSizeKeys = [
  'default',
  'xs',
  'sm',
  'lg',
  'icon',
  'icon-xs',
  'icon-sm',
  'icon-lg',
] as const

export const buttonSizes: Record<ButtonSize, string> = {
  default:
    'h-8 gap-1.5 px-3 has-data-[icon=inline-end]:pr-2.5 has-data-[icon=inline-start]:pl-2.5',
  xs: "h-6 gap-1 rounded-sm px-2 text-xs has-data-[icon=inline-end]:pr-1.5 has-data-[icon=inline-start]:pl-1.5 [&_svg:not([class*='size-'])]:size-3",
  sm: "h-7 gap-1 px-2.5 text-[0.8125rem] has-data-[icon=inline-end]:pr-2 has-data-[icon=inline-start]:pl-2 [&_svg:not([class*='size-'])]:size-3.5",
  lg: 'h-9 gap-2 px-4 has-data-[icon=inline-end]:pr-3 has-data-[icon=inline-start]:pl-3',
  icon: 'size-8',
  'icon-xs': "size-6 rounded-sm [&_svg:not([class*='size-'])]:size-3",
  'icon-sm': "size-7 [&_svg:not([class*='size-'])]:size-3.5",
  'icon-lg': 'size-9',
}

export type ButtonSize = (typeof buttonSizeKeys)[number]

/** The ring shows for keyboard focus only (`focus-visible`), never on click. On a touch screen every
 *  size grows to a 48 px square at least, Android's touch target; on a phone the label is 14 px and an
 *  icon 24 px, as Android's own buttons. Nothing changes under a mouse. */
const buttonBase =
  "group/button inline-flex shrink-0 items-center justify-center whitespace-nowrap rounded-md border border-transparent bg-clip-padding text-sm font-medium transition-colors duration-100 outline-none select-none focus-visible:ring-2 focus-visible:ring-ring aria-invalid:ring-2 aria-invalid:ring-destructive/40 [&_svg:not([class*='size-'])]:size-4 [&_svg]:pointer-events-none [&_svg]:shrink-0 disabled:pointer-events-none disabled:opacity-50 aria-disabled:pointer-events-none aria-disabled:opacity-50 data-disabled:pointer-events-none data-disabled:opacity-50 pointer-coarse:min-h-12 pointer-coarse:min-w-12 phone:text-sm phone:[&_svg]:size-6"

export type ButtonConfig<M> = Readonly<{
  onClick?: M
  isDisabled?: boolean
  type?: 'button' | 'submit' | 'reset'
  isAutofocus?: boolean
  variant?: ButtonVariant
  size?: ButtonSize
  className?: string
  /** Extra attributes merged onto the button element (ids, handlers,
   *  popoover anchors, …). */
  attributes?: ReadonlyArray<Attribute<M>>
}>

export type ButtonLabel = Html | string | ReadonlyArray<Html | string>

/** Styled button built on the @foldkit/ui Button helper. */
export const button = <M>(
  config: ButtonConfig<M>,
  label: ButtonLabel,
  h: HtmlBuilder<M>,
): Html => {
  // The rest keeps unset options absent, as `exactOptionalPropertyTypes` requires.
  const { variant, size, className, attributes, ...buttonConfig } = config
  return FoldkitButton.view<M>(
    {
      ...buttonConfig,
      toView: buttonAttributes =>
        h.button(
          [
            ...buttonAttributes.button,
            h.Class(
              cn(
                buttonBase,
                buttonVariants[variant ?? 'default'],
                buttonSizes[size ?? 'default'],
                className,
              ),
            ),
            h.DataAttribute('slot', 'button'),
            ...(attributes ?? []),
          ],
          Array.isArray(label) ? label : [label],
        ),
    },
    h,
  )
}
