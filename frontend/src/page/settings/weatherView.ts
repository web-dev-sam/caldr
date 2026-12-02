import { Array, Option } from 'effect'
import { type Html, type HtmlBuilder } from 'foldkit/html'
import { History, MapPin } from 'lucide'

import { type Choice, segmentedView } from '@/components/segmented'
import { button } from '@/components/ui/button'
import { inputClass } from '@/components/ui/input'
import { icon } from '@/lib/icons'
import { cn } from '@/lib/utils'

import {
  type PlaceSuggestion,
  type PrecipitationShown,
  type Settings,
} from '../../backend'
import { weatherPlaceInputId } from './command'
import { Message } from './message'
import {
  type Model,
  PrecipitationChange,
  WeatherPlaceChange,
  WeatherPlaces,
} from './model'

// VIEW

const placesListId = 'weather-places'
const placeOptionId = (index: number) => `weather-suggestion-${index}`

/** The weather's default place: the one set, a way to clear it, and a field whose suggestions (past
 *  places first, as Rust answers them) set another. ↓ and ↑ move through them, Enter or a click takes
 *  one (the first when none is highlighted), Escape puts them away. Rust's refusal shows under it. */
// NOTE: a combobox of its own, as the event panel's location field, rather than @foldkit/ui's
// Combobox: the field is only a search, emptied once a suggestion is taken.
export const weatherPlaceRow = (
  settings: Settings,
  model: Model,
  h: HtmlBuilder<Message>,
): Html => {
  const change = model.weatherPlaceChange
  const place = WeatherPlaceChange.guards.Saving(change)
    ? Option.getOrElse(change.maybeNext, () => change.place)
    : settings.weatherPlace
  const isRefused = WeatherPlaceChange.guards.Failed(change)
  const maybeShown = Option.liftPredicate(
    model.weatherPlaces,
    WeatherPlaces.guards.Shown,
  )
  const isExpanded = Option.exists(maybeShown, shown =>
    Array.isReadonlyArrayNonEmpty(shown.suggestions),
  )
  const maybeHighlighted = Option.flatMap(
    maybeShown,
    shown => shown.maybeHighlighted,
  )
  return h.li(
    [h.Class('flex flex-col gap-1.5 px-3 py-1.5')],
    [
      h.div(
        [
          h.Class(
            'flex flex-wrap items-center justify-between gap-x-4 gap-y-1',
          ),
        ],
        [
          h.div(
            [h.Class('flex flex-col select-none')],
            [
              h.span(
                [h.Id('weather-place-label'), h.Class('text-sm')],
                ['Weather place'],
              ),
              h.span(
                [
                  h.Id('weather-place-description'),
                  h.Class('text-xs text-muted-foreground'),
                ],
                ["For events without a place that's on the map."],
              ),
            ],
          ),
          h.div(
            [h.Class('flex items-center gap-1.5 text-sm')],
            place === null
              ? [h.span([h.Class('text-muted-foreground')], ['None set'])]
              : [
                  h.span([h.Class('truncate')], [place.label]),
                  button(
                    {
                      onClick: Message.ClickedClearWeatherPlace(),
                      variant: 'ghost',
                      size: 'sm',
                      attributes: [h.AriaLabel('Clear weather place')],
                    },
                    'Clear',
                    h,
                  ),
                ],
          ),
        ],
      ),
      h.div(
        [
          h.Class('flex flex-col gap-1'),
          h.OnFocusLeave(Message.LeftWeatherPlace()),
        ],
        [
          h.input([
            h.Id(weatherPlaceInputId),
            h.Type('text'),
            h.Value(model.weatherQuery),
            h.Autocomplete('off'),
            h.Placeholder('Search a place'),
            h.AriaLabel('Search a weather place'),
            h.Role('combobox'),
            h.AriaAutocomplete('list'),
            h.AriaExpanded(isExpanded),
            h.AriaControls(placesListId),
            ...Option.match(maybeHighlighted, {
              onNone: () => [],
              onSome: index => [h.AriaActiveDescendant(placeOptionId(index))],
            }),
            h.AriaDescribedBy(
              isRefused
                ? 'weather-place-description weather-place-refusal'
                : 'weather-place-description',
            ),
            ...(isRefused ? [h.AriaInvalid(true)] : []),
            h.Class(inputClass),
            h.OnInput(value => Message.UpdatedWeatherQuery({ value })),
            h.OnKeyDownPreventDefault(key =>
              key === 'ArrowDown'
                ? Option.some(
                    Message.PressedWeatherArrow({ direction: 'down' }),
                  )
                : key === 'ArrowUp' && isExpanded
                  ? Option.some(
                      Message.PressedWeatherArrow({ direction: 'up' }),
                    )
                  : key === 'Enter' && isExpanded
                    ? Option.some(
                        Message.SelectedWeatherPlace({
                          index: Option.getOrElse(maybeHighlighted, () => 0),
                        }),
                      )
                    : key === 'Escape' && Option.isSome(maybeShown)
                      ? Option.some(Message.PressedWeatherEscape())
                      : Option.none(),
            ),
          ]),
          // NOTE: the live region stays, so a note filled in later is announced.
          h.p(
            [h.AriaLive('polite'), h.Class('text-xs text-muted-foreground')],
            Array.fromOption(
              Option.flatMap(maybeShown, shown => shown.maybeNote),
            ),
          ),
          Option.match(maybeShown, {
            onNone: () => h.empty,
            onSome: shown => placesView(shown, h),
          }),
        ],
      ),
      isRefused
        ? h.p(
            [
              h.Id('weather-place-refusal'),
              h.Role('alert'),
              h.Class('text-xs text-destructive'),
            ],
            [change.reason],
          )
        : h.empty,
    ],
  )
}

const placesView = (
  shown: typeof WeatherPlaces.Shown.Type,
  h: HtmlBuilder<Message>,
): Html =>
  Array.match(shown.suggestions, {
    onEmpty: () => h.empty,
    onNonEmpty: suggestions =>
      h.ul(
        [
          h.Id(placesListId),
          h.Role('listbox'),
          h.AriaLabel('Suggested weather places'),
          h.Class(
            'max-h-60 overflow-y-auto rounded-md border border-foreground/10 bg-popover p-1 text-sm text-popover-foreground',
          ),
        ],
        Array.map(suggestions, (suggestion, index) =>
          placeOptionView(
            suggestion,
            index,
            Option.contains(shown.maybeHighlighted, index),
            h,
          ),
        ),
      ),
  })

const placeOptionView = (
  suggestion: PlaceSuggestion,
  index: number,
  isHighlighted: boolean,
  h: HtmlBuilder<Message>,
): Html =>
  h.li(
    [
      h.Id(placeOptionId(index)),
      h.Role('option'),
      h.Tabindex(-1),
      h.AriaSelected(isHighlighted),
      h.Class(
        cn(
          'flex cursor-default items-center gap-2 rounded-sm px-2 py-1.5 outline-none hover:bg-accent pointer-coarse:min-h-12',
          isHighlighted && 'bg-accent text-accent-foreground',
        ),
      ),
      h.OnClick(Message.SelectedWeatherPlace({ index })),
    ],
    [
      icon(
        h,
        suggestion.source === 'past' ? History : MapPin,
        'size-3.5 shrink-0 text-muted-foreground',
      ),
      h.span([h.Class('truncate')], [suggestion.place.label]),
    ],
  )

const precipitationChoices: ReadonlyArray<Choice<PrecipitationShown>> = [
  { value: 'chance', label: 'Chance (%)' },
  { value: 'amount', label: 'Amount (mm)' },
]

/** How the event panel shows precipitation, as two segments. */
export const precipitationRow = (
  settings: Settings,
  change: PrecipitationChange,
  h: HtmlBuilder<Message>,
): Html =>
  h.li(
    [h.Class('flex flex-col gap-1 px-3 py-1.5')],
    [
      h.div(
        [
          h.Class(
            'flex flex-wrap items-center justify-between gap-x-4 gap-y-2',
          ),
        ],
        [
          h.span(
            [h.Id('precipitation-label'), h.Class('text-sm select-none')],
            ['Precipitation'],
          ),
          segmentedView(
            {
              name: 'precipitation',
              labelledBy: 'precipitation-label',
              ...(PrecipitationChange.guards.Failed(change)
                ? { describedBy: 'precipitation-refusal' }
                : {}),
              choices: precipitationChoices,
              chosen: PrecipitationChange.guards.Saving(change)
                ? Option.getOrElse(change.maybeNext, () => change.shown)
                : settings.precipitation,
              onChoose: shown => Message.SelectedPrecipitation({ shown }),
            },
            h,
          ),
        ],
      ),
      PrecipitationChange.guards.Failed(change)
        ? h.p(
            [
              h.Id('precipitation-refusal'),
              h.Role('alert'),
              h.Class('text-xs text-destructive'),
            ],
            [change.reason],
          )
        : h.empty,
    ],
  )
