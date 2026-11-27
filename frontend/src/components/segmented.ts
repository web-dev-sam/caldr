import { Array } from 'effect'
import { Html, HtmlBuilder } from 'foldkit/html'

// VIEW

export type Choice<V extends string> = Readonly<{ value: V; label: string }>

export type SegmentedConfig<M, V extends string> = Readonly<{
  /** The radios' group name, and the prefix of their ids. */
  name: string
  /** Names the group with an aria-label; unset when a legend or `labelledBy` already does. */
  label?: string
  /** The id of a visible element naming the group. */
  labelledBy?: string
  /** The id of a refusal describing the group. */
  describedBy?: string
  choices: ReadonlyArray<Choice<V>>
  chosen: V
  onChoose: (value: V) => M
}>

/** A row of choices that reads as one control.
 *  NOTE: native radios rather than Foldkit's RadioGroup Submodel: the browser gives arrow keys between
 *  them and a tap picks one, and the choice lives in the caller's Model, so a Submodel would only hold
 *  a second copy of it. */
export const segmentedView = <M, V extends string>(
  config: SegmentedConfig<M, V>,
  h: HtmlBuilder<M>,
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
      h.Class('flex w-full rounded-md bg-muted p-0.5 sm:w-fit'),
    ],
    Array.map(config.choices, choice =>
      h.label(
        [
          h.For(`${config.name}-${choice.value}`),
          h.Class(
            'flex h-7 flex-1 cursor-pointer items-center justify-center rounded-[5px] px-2.5 text-xs whitespace-nowrap text-muted-foreground hover:text-foreground has-checked:bg-background has-checked:text-foreground has-checked:shadow-sm has-focus-visible:ring-2 has-focus-visible:ring-ring sm:flex-none pointer-coarse:h-11',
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
