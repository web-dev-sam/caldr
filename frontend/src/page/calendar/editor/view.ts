import { Array, Option, String } from 'effect'
import { Submodel } from 'foldkit'
import { Html, HtmlBuilder } from 'foldkit/html'
import { History, MapPin, MapPinned } from 'lucide'

import { button } from '@/components/ui/button'
import {
  input,
  inputClass,
  inputLabelClass,
  inputWrapperClass,
} from '@/components/ui/input'
import { icon } from '@/lib/icons'
import { cn } from '@/lib/utils'

import { type PlaceSuggestion, type Type } from '../../../backend'
import { scopeChoiceView } from '../view/scopeChoice'
import {
  deleteButtonId,
  locationInputId,
  saveButtonId,
  scopeChoiceId,
  titleInputId,
} from './command'
import { linksIn } from './links'
import { Message } from './message'
import {
  type Fields,
  type Model,
  type Open,
  type OpenRefusal,
  Panel,
  PlaceList,
  Saving,
  Target,
} from './model'
import { repeatView } from './repeatView'

// VIEW

export type ViewInputs = Readonly<{
  types: ReadonlyArray<Type>
  homeZone: string
}>

/** Every field in one panel, never a second screen: on the right on a wide window, a bottom sheet on a
 *  narrow one. Escape anywhere in it discards the draft or the changes. The fields are not checked here
 *  (`Novalidate`): Rust reads them on save and its refusal is shown. */
export const view = Submodel.defineView<Model, Message, ViewInputs>(
  (model, inputs, h) =>
    Panel.match(model.panel, {
      Closed: () => h.empty,
      Open: open => panelView(open, inputs, h),
    }),
)

const refusalId = 'event-refusal'

const panelView = (
  open: Open,
  inputs: ViewInputs,
  h: HtmlBuilder<Message>,
): Html => {
  const { fields } = open
  const isNew = Target.guards.New(open.target)
  const heading = isNew ? 'New event' : 'Edit event'
  const maybeRefusal = Saving.guards.Failed(open.saving)
    ? Option.some(open.saving.reason)
    : Option.none()
  return h.div(
    [
      h.Class(
        'fixed inset-x-0 bottom-0 z-30 max-h-[85vh] overflow-y-auto rounded-t-2xl bg-card p-4 shadow-2xl sm:static sm:z-auto sm:h-full sm:max-h-none sm:w-80 sm:shrink-0 sm:rounded-none sm:bg-sidebar sm:shadow-none',
      ),
    ],
    [
      h.form(
        [
          h.AriaLabel(heading),
          h.Novalidate(true),
          h.Class('flex flex-col gap-4'),
          h.OnSubmit(Message.SubmittedEvent()),
          h.OnKeyDownPreventDefault(key =>
            key === 'Escape'
              ? Option.some(Message.PressedEscape())
              : Option.none(),
          ),
        ],
        [
          h.h2(
            [h.Class('text-xs font-medium text-muted-foreground')],
            [heading],
          ),
          input(
            {
              id: titleInputId,
              label: 'Title',
              labelClass: 'sr-only',
              placeholder: 'Title',
              className: 'h-9 text-base font-medium',
              value: fields.title,
              isInvalid: Option.isSome(maybeRefusal),
              onInput: value => Message.UpdatedTitle({ value }),
              attributes: [
                h.Autocomplete('off'),
                h.EnterKeyHint('done'),
                ...(Option.isSome(maybeRefusal)
                  ? [h.AriaDescribedBy(refusalId)]
                  : []),
              ],
            },
            h,
          ),
          typesView(fields, inputs.types, h),
          timingView(fields, inputs.homeZone, h),
          repeatView(fields, open.preview, h),
          completableView(open, h),
          locationView(open, h),
          descriptionView(open, h),
          Option.match(maybeRefusal, {
            onNone: () => h.empty,
            onSome: reason =>
              h.p(
                [
                  h.Id(refusalId),
                  h.Role('alert'),
                  h.Class('text-sm text-destructive'),
                ],
                [reason],
              ),
          }),
          Saving.guards.Choosing(open.saving)
            ? scopeChoiceView(
                {
                  idPrefix: scopeChoiceId,
                  question:
                    open.saving.action === 'save'
                      ? 'This event repeats. Save the changes for:'
                      : 'This event repeats. Delete:',
                  scopes: open.saving.scopes,
                  onChoose: scope => Message.ChoseScope({ scope }),
                  onCancel: Message.ClickedCancelScope(),
                },
                h,
              )
            : actionsView(open, h),
        ],
      ),
    ],
  )
}

const placesListId = 'event-places'
const placeOptionId = (index: number) => `event-place-${index}`
const placeRefusalId = 'event-place-refusal'

/** The location as typed, with suggestions as Rust answers them (past places first): ↓ and ↑ move
 *  through them, Enter or a click takes one, Escape puts them away and leaves the panel open. A saved
 *  event's place opens in the system's maps. */
// NOTE: a combobox of its own rather than @foldkit/ui's Combobox, which picks from its items: on
// close or blur it puts the input back to the chosen item's text, while a location is free text that
// a suggestion only fills in.
const locationView = (open: Open, h: HtmlBuilder<Message>): Html => {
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
                        Message.ChosePlace({ index }),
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
          'flex cursor-default items-center gap-2 rounded-sm px-2 py-1.5 outline-none hover:bg-accent',
          isHighlighted && 'bg-accent text-accent-foreground',
        ),
      ),
      h.OnClick(Message.ChosePlace({ index })),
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

const linkRefusalId = 'event-link-refusal'

/** The description as plain text, and below it the web and email addresses in it, each opening in
 *  the browser or mail app. Nothing in it is read as markup. */
const descriptionView = (open: Open, h: HtmlBuilder<Message>): Html => {
  const maybeRefusal = Option.filter(
    open.maybeOpenRefusal,
    refusal => refusal.of === 'link',
  )
  return h.div(
    [h.Class(inputWrapperClass)],
    [
      h.label(
        [h.For('event-description'), h.Class(inputLabelClass)],
        ['Description'],
      ),
      h.textarea([
        h.Id('event-description'),
        h.Rows(4),
        h.Value(open.fields.description),
        h.Class(cn(inputClass, 'h-auto resize-y py-1.5')),
        h.OnInput(value => Message.UpdatedDescription({ value })),
      ]),
      Array.match(linksIn(open.fields.description), {
        onEmpty: () => h.empty,
        onNonEmpty: links =>
          h.ul(
            [h.AriaLabel('Links'), h.Class('flex flex-col items-start')],
            Array.map(links, link =>
              h.keyed('li')(
                link.url,
                [h.Class('max-w-full')],
                [
                  button(
                    {
                      onClick: Message.ClickedLink({ url: link.url }),
                      variant: 'link',
                      size: 'xs',
                      className: 'h-auto max-w-full px-0 py-0.5 font-normal',
                    },
                    h.span([h.Class('truncate')], [link.text]),
                    h,
                  ),
                ],
              ),
            ),
          ),
      }),
      refusalView(linkRefusalId, maybeRefusal, h),
    ],
  )
}

const refusalView = (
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

/** Save and Cancel (Discard for a draft), and Delete for a saved event. */
const actionsView = (open: Open, h: HtmlBuilder<Message>): Html => {
  const isNew = Target.guards.New(open.target)
  const isSaving = Saving.guards.Saving(open.saving)
  return h.div(
    [h.Class('flex gap-2')],
    [
      button(
        {
          type: 'submit',
          isDisabled: isSaving,
          attributes: [h.Id(saveButtonId)],
        },
        'Save',
        h,
      ),
      button(
        { onClick: Message.ClickedDiscard(), variant: 'ghost' },
        isNew ? 'Discard' : 'Cancel',
        h,
      ),
      isNew
        ? h.empty
        : button(
            {
              onClick: Message.ClickedDelete(),
              isDisabled: isSaving,
              variant: 'destructive',
              className: 'ml-auto',
              attributes: [h.Id(deleteButtonId)],
            },
            'Delete',
            h,
          ),
    ],
  )
}

/** The "Can be checked off" toggle. A series repeating after each check-off is always checked off,
 *  so with that repeat chosen it shows checked and cannot be changed. */
const completableView = (open: Open, h: HtmlBuilder<Message>): Html => {
  const isAfterCompleted = open.fields.repeat.mode === 'afterCompleted'
  return h.div(
    [h.Class('flex flex-col gap-1')],
    [
      h.label(
        [
          h.For('event-completable'),
          h.Class(
            cn(
              'flex w-fit items-center gap-2 text-sm',
              isAfterCompleted && 'text-muted-foreground',
            ),
          ),
        ],
        [
          h.input([
            h.Id('event-completable'),
            h.Type('checkbox'),
            h.Checked(isAfterCompleted || open.fields.completable),
            h.Disabled(isAfterCompleted),
            h.Class('size-4 accent-primary disabled:opacity-60'),
            ...(isAfterCompleted
              ? [h.AriaDescribedBy('event-completable-note')]
              : [h.OnClick(Message.ToggledCompletable())]),
          ]),
          'Can be checked off',
        ],
      ),
      isAfterCompleted
        ? h.p(
            [
              h.Id('event-completable-note'),
              h.Class('text-xs text-muted-foreground'),
            ],
            ['It repeats after each check-off.'],
          )
        : h.empty,
    ],
  )
}

const typesView = (
  fields: Fields,
  types: ReadonlyArray<Type>,
  h: HtmlBuilder<Message>,
): Html =>
  h.fieldset(
    [h.Class('flex flex-col gap-1.5')],
    [
      h.legend([h.Class(cn(inputLabelClass, 'mb-1.5'))], ['Type']),
      Array.match(types, {
        onEmpty: () =>
          h.p(
            [h.Class('text-sm text-muted-foreground')],
            ['No types yet: add one in the sidebar.'],
          ),
        onNonEmpty: nonEmpty =>
          h.div(
            [h.Class('flex flex-wrap gap-1')],
            Array.map(nonEmpty, type =>
              typeOptionView(
                type,
                Option.contains(fields.maybeTypeId, type.id),
                h,
              ),
            ),
          ),
      }),
    ],
  )

const typeOptionView = (
  type: Type,
  isChosen: boolean,
  h: HtmlBuilder<Message>,
): Html =>
  h.label(
    [
      h.For(typeOptionId(type.id)),
      h.Class(
        'flex h-7 cursor-pointer items-center gap-1.5 rounded-md px-2 text-sm text-muted-foreground hover:bg-muted has-checked:bg-muted has-checked:text-foreground has-focus-visible:ring-2 has-focus-visible:ring-ring',
      ),
    ],
    [
      h.input([
        h.Id(typeOptionId(type.id)),
        h.Type('radio'),
        h.Name('event-type'),
        h.Value(type.id),
        h.Checked(isChosen),
        h.Class('sr-only'),
        h.OnChange(typeId => Message.SelectedType({ typeId })),
      ]),
      h.span([
        h.AriaHidden(true),
        h.Class('size-2.5 rounded-full'),
        h.Style({ backgroundColor: `var(--type-${type.color}-strong)` }),
      ]),
      type.name,
    ],
  )

const typeOptionId = (typeId: string) => `event-type-${typeId}`

const timingView = (
  fields: Fields,
  homeZone: string,
  h: HtmlBuilder<Message>,
): Html =>
  h.div(
    [h.Class('flex flex-col gap-3')],
    [
      h.label(
        [
          h.For('event-all-day'),
          h.Class('flex w-fit items-center gap-2 text-sm'),
        ],
        [
          h.input([
            h.Id('event-all-day'),
            h.Type('checkbox'),
            h.Checked(fields.kind === 'allDay'),
            h.Class('size-4 accent-primary'),
            h.OnClick(Message.ToggledAllDay()),
          ]),
          'All day',
        ],
      ),
      h.div(
        [h.Class('grid grid-cols-2 gap-2')],
        fields.kind === 'timed'
          ? [
              dateFieldView('Date', fields.date, h),
              input(
                {
                  id: 'event-time',
                  label: 'Start',
                  placeholder: 'HH:MM',
                  value: fields.time,
                  onInput: value => Message.UpdatedTime({ value }),
                  // NOTE: no numeric keypad: a phone's lacks the ':' a time needs.
                  attributes: [h.Autocomplete('off')],
                },
                h,
              ),
              input(
                {
                  id: 'event-duration',
                  label: 'Minutes',
                  type: 'number',
                  value: fields.duration,
                  onInput: value => Message.UpdatedDuration({ value }),
                  attributes: [h.InputMode('numeric')],
                },
                h,
              ),
            ]
          : [
              dateFieldView('First day', fields.date, h),
              input(
                {
                  id: 'event-days',
                  label: 'Days',
                  type: 'number',
                  value: fields.days,
                  onInput: value => Message.UpdatedDays({ value }),
                  attributes: [h.InputMode('numeric')],
                },
                h,
              ),
            ],
      ),
      fields.kind === 'timed' && fields.zone !== homeZone
        ? h.p(
            [h.Class('text-xs text-muted-foreground')],
            [`Times in ${fields.zone}`],
          )
        : h.empty,
    ],
  )

/** A date as text, `YYYY-MM-DD`: a date picker would show it in the device's own order. */
const dateFieldView = (
  label: string,
  date: string,
  h: HtmlBuilder<Message>,
): Html =>
  input(
    {
      id: 'event-date',
      label,
      placeholder: 'YYYY-MM-DD',
      value: date,
      onInput: value => Message.UpdatedDate({ value }),
      attributes: [h.Autocomplete('off')],
    },
    h,
  )
