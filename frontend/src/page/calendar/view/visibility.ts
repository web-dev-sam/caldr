import { Html, HtmlBuilder } from 'foldkit/html'
import { Eye, EyeOff } from 'lucide'

import { pressOnDown } from '@/components/pressOnDown'
import { button } from '@/components/ui/button'
import { icon } from '@/lib/icons'

import { type Type } from '../../../backend'
import { Message } from '../message'

// VIEW

/** The alert under a type's row saying why hiding or showing it failed. */
export const hideRefusalId = (id: string) => `type-hide-refusal-${id}`

/** The eye at the end of a type's row: hides the type's events from this device's views, or shows
 *  them again. Named for what it does ("Hide Work", "Show Work"), so it has no pressed state: a
 *  toggle's name must not change with it. A mouse acts as its button goes down; one more press
 *  undoes it. */
export const visibilityButtonView = (
  type: Type,
  isHidden: boolean,
  isRefused: boolean,
  h: HtmlBuilder<Message>,
): Html =>
  button(
    {
      onClick: Message.ClickedTypeVisibility({ id: type.id }),
      variant: 'ghost',
      size: 'icon',
      className:
        'shrink-0 text-muted-foreground hover:bg-transparent hover:text-foreground',
      attributes: [
        pressOnDown(h),
        h.AriaLabel(`${isHidden ? 'Show' : 'Hide'} ${type.name}`),
        ...(isRefused ? [h.AriaDescribedBy(hideRefusalId(type.id))] : []),
      ],
    },
    icon(h, isHidden ? EyeOff : Eye),
    h,
  )
