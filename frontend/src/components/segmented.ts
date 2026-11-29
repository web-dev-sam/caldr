import { Array } from 'effect'
import { Html, HtmlBuilder } from 'foldkit/html'

import { pressOnDown } from './pressOnDown'

// VIEW

export type Choice<Value extends string> = Readonly<{
  value: Value
  label: string
}>

export type SegmentedConfig<Message, Value extends string> = Readonly<{
  /** The radios' group name, and the prefix of their ids. */
  name: string
  /** Names the group with an aria-label; unset when a legend or `labelledBy` already does. */
  label?: string
  /** The id of a visible element naming the group. */
  labelledBy?: string
  /** The id of a refusal describing the group. */
  describedBy?: string
  choices: ReadonlyArray<Choice<Value>>
  chosen: Value
  onChoose: (value: Value) => Message
}>

/** A row of choices that reads as one control.
 *  NOTE: native radios rather than Foldkit's RadioGroup Submodel: the browser already gives arrow
 *  keys between them and a tap picks one, while the Submodel would add a Model of its own (its id
 *  and a roving focus cursor), its Messages and their wiring to every group, for no behaviour the
 *  native radios lack. A mouse chooses as its button goes down (`pressOnDown`): one more press
 *  chooses again. Choices too wide for one row wrap onto a second rather than run off the edge. */
export const segmentedView = <Message, Value extends string>(
  config: SegmentedConfig<Message, Value>,
  h: HtmlBuilder<Message>,
): Html =>
  h.div(
    [
      h.Role('radiogroup'),
      ...(config.label === undefined ? [] : [h.AriaLabel(config.label)]),
      ...(config.labelledBy === undefined
        ? []
        : [h.AriaLabelledBy(config.labelledBy)]),
      ...(config.describedBy === undefined
        ? []
        : [h.AriaDescribedBy(config.describedBy)]),
      h.Class('flex w-full flex-wrap rounded-md bg-muted p-0.5 sm:w-fit'),
    ],
    Array.map(config.choices, choice =>
      h.label(
        [
          h.For(`${config.name}-${choice.value}`),
          pressOnDown(h),
          h.Class(
            'flex h-7 flex-1 cursor-pointer items-center justify-center rounded-[5px] px-1.75 text-xs whitespace-nowrap text-muted-foreground hover:text-foreground has-checked:bg-background has-checked:text-foreground has-checked:shadow-sm has-focus-visible:ring-2 has-focus-visible:ring-ring sm:flex-none pointer-coarse:h-12 phone:text-sm',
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
