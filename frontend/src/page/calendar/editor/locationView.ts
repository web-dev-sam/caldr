import { Array, Option, String } from 'effect'
import { Html, HtmlBuilder } from 'foldkit/html'
import { History, MapPin, MapPinned } from 'lucide'

import { button } from '@/components/ui/button'
import {
  inputClass,
  inputLabelClass,
  inputWrapperClass,
} from '@/components/ui/input'
import { icon } from '@/lib/icons'
import { cn } from '@/lib/utils'

import { type PlaceSuggestion } from '../../../backend'
import { locationInputId } from './command'
import { Message } from './message'
import { type Open, type OpenRefusal, PlaceList, Target } from './model'

const placesListId = 'event-places'
const placeOptionId = (index: number) => `event-place-${index}`
const placeRefusalId = 'event-place-refusal'

/** The location as typed, with suggestions as Rust answers them (past places first): ↓ and ↑ move
 *  through them, Enter or a click takes one, Escape puts them away and leaves the panel open. A saved
 *  event's place opens in the system's maps. */
// NOTE: a combobox of its own rather than @foldkit/ui's Combobox, which picks from its items: on
// close or blur it puts the input back to the chosen item's text, while a location is free text that
// a suggestion only fills in.
export const locationView = (open: Open, h: HtmlBuilder<Message>): Html => {
  const { fields, places } = open
  const maybeShown = Option.liftPredicate(places, PlaceList.guards.Shown)
  const isExpanded = Option.exists(maybeShown, shown =>
    Array.isReadonlyArrayNonEmpty(shown.suggestions),
  )
  const maybeHighlighted = Option.flatMap(
    maybeShown,
    shown => shown.maybeHighlighted,
  )
  const maybeRefusal = Option.filter(
    open.maybeOpenRefusal,
    refusal => refusal.of === 'place',
  )
  const canOpen =
    Target.guards.Existing(open.target) &&
    String.isNonEmpty(String.trim(fields.location))
  return h.div(
    [
      h.Id('event-location-field'),
      h.Class(cn(inputWrapperClass, 'relative')),
      h.OnFocusLeave(Message.LeftLocation()),
    ],
    [
      h.div(
        [h.Class('flex items-baseline justify-between gap-2')],
        [
          h.label(
            [h.For(locationInputId), h.Class(inputLabelClass)],
            ['Location'],
          ),
          // NOTE: the live region stays while the panel is open, so a note filled in later is
          // announced; beside the label, the suggestions never cover it.
          h.p(
            [
              h.AriaLive('polite'),
              h.Class('truncate text-xs text-muted-foreground'),
            ],
            Array.fromOption(
              Option.flatMap(maybeShown, shown => shown.maybeNote),
            ),
          ),
        ],
      ),
      h.div(
        [h.Class('flex items-center gap-1')],
        [
          h.input([
            h.Id(locationInputId),
            h.Type('text'),
            h.Value(fields.location),
            h.Autocomplete('off'),
            h.Role('combobox'),
            h.AriaAutocomplete('list'),
            h.AriaExpanded(isExpanded),
            h.AriaControls(placesListId),
            ...Option.match(maybeHighlighted, {
              onNone: () => [],
              onSome: index => [h.AriaActiveDescendant(placeOptionId(index))],
            }),
            ...(Option.isSome(maybeRefusal)
              ? [h.AriaDescribedBy(placeRefusalId)]
              : []),
            h.Class(inputClass),
            h.OnInput(value => Message.UpdatedLocation({ value })),
            h.OnKeyDownPreventDefault(key =>
              key === 'ArrowDown'
                ? Option.some(Message.PressedPlaceArrow({ direction: 'down' }))
                : key === 'ArrowUp' && isExpanded
                  ? Option.some(Message.PressedPlaceArrow({ direction: 'up' }))
                  : key === 'Enter' && isExpanded
                    ? Option.map(maybeHighlighted, index =>
                        Message.SelectedPlace({ index }),
                      )
                    : Option.none(),
            ),
          ]),
          canOpen
            ? button(
                {
                  onClick: Message.ClickedOpenPlace(),
                  variant: 'ghost',
                  size: 'icon-sm',
                  attributes: [
                    h.AriaLabel('Open in maps'),
                    h.Title('Open in maps'),
                  ],
                },
                icon(h, MapPinned),
                h,
              )
            : h.empty,
        ],
      ),
      Option.match(maybeShown, {
        onNone: () => h.empty,
        onSome: shown => placesView(shown, h),
      }),
      refusalView(placeRefusalId, maybeRefusal, h),
    ],
  )
}

const placesView = (
  shown: typeof PlaceList.Shown.Type,
  h: HtmlBuilder<Message>,
): Html =>
  Array.match(shown.suggestions, {
    onEmpty: () => h.empty,
    onNonEmpty: suggestions =>
      h.ul(
        [
          h.Id(placesListId),
          h.Role('listbox'),
          h.AriaLabel('Suggested places'),
          h.Class(
            'absolute inset-x-0 top-full z-10 mt-1 max-h-60 overflow-y-auto rounded-md border border-foreground/10 bg-popover p-1 text-sm text-popover-foreground shadow-md',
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
          'flex cursor-default items-center gap-2 rounded-sm px-2 py-1.5 outline-none hover:bg-accent pointer-coarse:min-h-11',
          isHighlighted && 'bg-accent text-accent-foreground',
        ),
      ),
      h.OnClick(Message.SelectedPlace({ index })),
    ],
    [
      icon(
        h,
        suggestion.source === 'past' ? History : MapPin,
        'size-3.5 text-muted-foreground',
      ),
      h.span([h.Class('truncate')], [suggestion.place.label]),
    ],
  )

/** Why the system would not open the place or a link, under what it was asked to open. */
export const refusalView = (
  id: string,
  maybeRefusal: Option.Option<OpenRefusal>,
  h: HtmlBuilder<Message>,
): Html =>
  Option.match(maybeRefusal, {
    onNone: () => h.empty,
    onSome: ({ reason }) =>
      h.p(
        [h.Id(id), h.Role('alert'), h.Class('text-xs text-destructive')],
        [reason],
      ),
  })
