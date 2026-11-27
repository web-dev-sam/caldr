import { Array } from 'effect'
import { Html, HtmlBuilder } from 'foldkit/html'

import { button } from '@/components/ui/button'

import { type Scope } from '../../../backend'

// VIEW

const scopeLabels: Readonly<Record<Scope, string>> = {
  this: 'Only this',
  following: 'This and following',
  all: 'All',
}

/** The button for `scope` in the choice whose ids start with `idPrefix`. */
export const scopeButtonId = (idPrefix: string, scope: Scope) =>
  `${idPrefix}-${scope}`

export type ScopeChoiceConfig<Message> = Readonly<{
  idPrefix: string
  /** Says what is about to happen: `Gym repeats. Delete:`. */
  question: string
  scopes: ReadonlyArray<Scope>
  onChoose: (scope: Scope) => Message
  onCancel: Message
}>

/** A change or delete of an occurrence of a series asks which occurrences it is for: a row of small
 *  buttons under the question, never a dialog. Escape is the caller's to listen for. */
export const scopeChoiceView = <Message>(
  config: ScopeChoiceConfig<Message>,
  h: HtmlBuilder<Message>,
): Html => {
  const questionId = `${config.idPrefix}-question`
  return h.div(
    [
      h.Role('group'),
      h.AriaLabelledBy(questionId),
      h.Class('flex flex-col gap-2'),
    ],
    [
      h.p([h.Id(questionId), h.Class('text-sm')], [config.question]),
      h.div(
        [h.Class('flex flex-wrap gap-1.5')],
        [
          ...Array.map(config.scopes, scope =>
            button(
              {
                onClick: config.onChoose(scope),
                variant: 'outline',
                size: 'sm',
                attributes: [h.Id(scopeButtonId(config.idPrefix, scope))],
              },
              scopeLabels[scope],
              h,
            ),
          ),
          button(
            { onClick: config.onCancel, variant: 'ghost', size: 'sm' },
            'Cancel',
            h,
          ),
        ],
      ),
    ],
  )
}
