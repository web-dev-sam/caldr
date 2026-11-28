import { type Html, HtmlBuilder } from 'foldkit/html'

import { button } from '@/components/ui/button'

import { type Type } from '../../../backend'
import { cancelDeleteTypeId, deleteTypeButtonId } from '../command'
import { Message } from '../message'
import { type Model, TypeDeleting } from '../model'

// VIEW

/** `Delete Work and its 3 events?`: what deleting the type takes along, named before it goes. */
const questionText = (name: string, events: number): string =>
  events === 0
    ? `Delete ${name}? It has no events.`
    : `Delete ${name} and its ${events} ${events === 1 ? 'event' : 'events'}?`

const questionId = (id: string) => `type-delete-question-${id}`
const refusalId = (id: string) => `type-delete-refusal-${id}`

/** At the foot of a type's colours and reminder: "Delete type…", which first asks, naming how many
 *  events go with it, and then offers Undo. Rust's refusal (the last type) shows under it. */
export const typeDeleteView = (
  type: Type,
  typeDeleting: Model['typeDeleting'],
  h: HtmlBuilder<Message>,
): Html => {
  const isThisType = typeDeleting._tag !== 'Idle' && typeDeleting.id === type.id
  if (
    isThisType &&
    (TypeDeleting.guards.Asking(typeDeleting) ||
      TypeDeleting.guards.Deleting(typeDeleting))
  ) {
    const isDeleting = TypeDeleting.guards.Deleting(typeDeleting)
    return h.div(
      [
        h.Role('group'),
        h.AriaLabelledBy(questionId(type.id)),
        h.Class(
          'mt-1 mr-1 ml-8 flex flex-col gap-2 rounded-md border border-destructive/30 bg-destructive/5 p-2',
        ),
      ],
      [
        h.p(
          [h.Id(questionId(type.id)), h.Class('text-xs')],
          [
            TypeDeleting.guards.Asking(typeDeleting)
              ? questionText(type.name, typeDeleting.events)
              : `Deleting ${type.name}…`,
          ],
        ),
        h.div(
          [h.Class('flex gap-1')],
          [
            button(
              {
                onClick: Message.ClickedConfirmDeleteType(),
                variant: 'destructive',
                size: 'xs',
                isDisabled: isDeleting,
              },
              'Delete',
              h,
            ),
            button(
              {
                onClick: Message.ClickedCancelDeleteType(),
                variant: 'ghost',
                size: 'xs',
                isDisabled: isDeleting,
                attributes: [h.Id(cancelDeleteTypeId(type.id))],
              },
              'Cancel',
              h,
            ),
          ],
        ),
      ],
    )
  }
  const isRefused = isThisType && TypeDeleting.guards.Failed(typeDeleting)
  return h.div(
    [h.Class('flex flex-col items-start py-1 pl-8')],
    [
      button(
        {
          onClick: Message.ClickedDeleteType({ id: type.id }),
          variant: 'ghost',
          size: 'xs',
          className: 'text-muted-foreground hover:text-destructive',
          isDisabled: isThisType && TypeDeleting.guards.Counting(typeDeleting),
          attributes: [
            h.Id(deleteTypeButtonId(type.id)),
            ...(isRefused ? [h.AriaDescribedBy(refusalId(type.id))] : []),
          ],
        },
        'Delete calendar…',
        h,
      ),
      isRefused && TypeDeleting.guards.Failed(typeDeleting)
        ? h.p(
            [
              h.Id(refusalId(type.id)),
              h.Role('alert'),
              h.Class('px-2 text-xs text-destructive'),
            ],
            [typeDeleting.reason],
          )
        : h.empty,
    ],
  )
}
