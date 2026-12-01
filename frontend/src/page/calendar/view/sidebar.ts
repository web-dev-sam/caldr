import { Array, Option, String } from 'effect'
import { AsyncData } from 'foldkit'
import { Html, HtmlBuilder } from 'foldkit/html'
import { ArrowDownUp, MonitorSmartphone, Plus, Settings, X } from 'lucide'

import { pressOnDown } from '@/components/pressOnDown'
import { button } from '@/components/ui/button'
import { input } from '@/components/ui/input'
import { icon } from '@/lib/icons'
import { cn } from '@/lib/utils'

import { type Color, type Type, palette } from '../../../backend'
import {
  colorButtonId,
  drawerCloseId,
  nameButtonId,
  renameInputId,
} from '../command'
import { Message } from '../message'
import {
  Adding,
  Drawer,
  Editing,
  type Model,
  Recoloring,
  Reminding,
  Renaming,
  isSidebarBeside,
  isTypeHidden,
} from '../model'
import {
  defaultLeadOf,
  describeDefault,
  describeLead,
  typeLeadChoices,
} from '../reminder'
import { nativeSelectView } from './nativeSelect'
import { typeDeleteView } from './typeDelete'
import { type ListEnds, typeOrderView } from './typeOrder'
import { hideRefusalId, visibilityButtonView } from './visibility'

// VIEW

/** The types, beside the grid where they fit (`isSidebarBeside`). Elsewhere (a narrow window, or a
 *  medium one beside the open panel) they are a drawer, opened from the top bar and closed with its
 *  close button, Escape, or a tap beside it; open, it lies over the page, inert under it, until it
 *  closes or the sidebar fits beside the grid again. Escape anywhere in it (a tap on its bare
 *  background keeps focus in it) first puts away the rename field or the palette. The import and
 *  export, devices and settings links sit at its foot.
 *  NOTE: one element rather than Foldkit's Dialog: the drawer is the sidebar itself, which a wider
 *  window shows beside the grid, so only its classes change; the page under it is made inert (`view`)
 *  instead. */
export const sidebarView = (
  model: Model,
  links: Readonly<{
    settingsHref: string
    transferHref: string
    devicesHref: string
  }>,
  h: HtmlBuilder<Message>,
): Html => {
  const isDrawerOpen = Drawer.guards.Open(model.drawer)
  return h.aside(
    [
      h.Id(typesDrawerId),
      h.AriaLabelledBy(typesHeadingId),
      ...(isDrawerOpen ? [h.Tabindex(-1)] : []),
      h.Class(
        cn(
          'shrink-0 flex-col gap-3 overflow-y-auto bg-sidebar p-3 text-sidebar-foreground outline-none',
          isDrawerOpen
            ? 'fixed inset-y-0 left-0 z-50 flex w-72 max-w-[85vw] pt-[calc(0.75rem+var(--safe-top))] pb-[calc(0.75rem+var(--safe-bottom))] pl-[calc(0.75rem+var(--safe-left))] shadow-2xl'
            : isSidebarBeside(model)
              ? 'flex w-60'
              : 'hidden',
        ),
      ),
      h.OnKeyDownPreventDefault(key =>
        key === 'Escape'
          ? Option.some(Message.PressedSidebarEscape())
          : Option.none(),
      ),
    ],
    [
      h.div(
        [h.Class('flex items-center justify-between')],
        [
          h.h2(
            [
              h.Id(typesHeadingId),
              h.Class('px-2 pt-1 text-xs font-medium text-muted-foreground'),
            ],
            ['Calendars'],
          ),
          isDrawerOpen
            ? button(
                {
                  onClick: Message.ClickedCloseDrawer(),
                  variant: 'ghost',
                  size: 'icon-sm',
                  attributes: [
                    h.Id(drawerCloseId),
                    pressOnDown(h),
                    h.AriaLabel('Close calendars'),
                  ],
                },
                icon(h, X),
                h,
              )
            : h.empty,
        ],
      ),
      typesView(model, h),
      newTypeFormView(model, h),
      footLink(
        links.transferHref,
        'mt-auto',
        icon(h, ArrowDownUp),
        'Import and export',
        h,
      ),
      footLink(links.devicesHref, '', icon(h, MonitorSmartphone), 'Devices', h),
      footLink(links.settingsHref, '', icon(h, Settings), 'Settings', h),
    ],
  )
}

/** A quiet link at the sidebar's foot, to a page of its own. */
const footLink = (
  href: string,
  className: string,
  glyph: Html,
  label: string,
  h: HtmlBuilder<Message>,
): Html =>
  h.a(
    [
      h.Href(href),
      pressOnDown(h),
      h.Class(
        cn(
          'flex items-center gap-2 rounded-md px-2 py-1.5 text-sm text-muted-foreground hover:bg-muted hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none pointer-coarse:h-12 phone:[&_svg]:size-6',
          className,
        ),
      ),
    ],
    [glyph, label],
  )

export const typesDrawerId = 'types-drawer'

/** Dims the page under the open drawer, the bottom sheet and the notices too; a tap on it closes the
 *  drawer. */
export const drawerBackdropView = (
  model: Model,
  h: HtmlBuilder<Message>,
): Html =>
  Drawer.guards.Open(model.drawer)
    ? h.div([
        h.Id('types-drawer-backdrop'),
        h.AriaHidden(true),
        h.Class('fixed inset-0 z-45 bg-black/40'),
        h.OnClick(Message.ClickedDrawerBackdrop()),
        pressOnDown(h),
      ])
    : h.empty

const typesHeadingId = 'types-heading'

const typesView = (model: Model, h: HtmlBuilder<Message>): Html =>
  AsyncData.matchDataSplitEmpty(model.types, {
    onIdle: () => h.empty,
    // NOTE: the list arrives in milliseconds; a loading line would only flicker.
    onLoading: () => h.empty,
    onFailure: reason => listFailureView(reason, h),
    onData: types =>
      h.div(
        [h.Class('flex flex-col gap-2')],
        [
          Option.match(AsyncData.getError(model.types), {
            onNone: () => h.empty,
            onSome: reason => listFailureView(reason, h),
          }),
          typeListView(types, model, h),
        ],
      ),
  })

const typeListView = (
  types: ReadonlyArray<Type>,
  model: Model,
  h: HtmlBuilder<Message>,
): Html =>
  Array.match(types, {
    onEmpty: () =>
      h.p(
        [h.Class('px-2 text-sm text-muted-foreground')],
        ['No calendars yet.'],
      ),
    onNonEmpty: nonEmpty =>
      h.ul(
        [h.AriaLabelledBy(typesHeadingId), h.Class('flex flex-col')],
        Array.map(nonEmpty, (type, index) =>
          typeView(
            type,
            { isFirst: index === 0, isLast: index === nonEmpty.length - 1 },
            model,
            h,
          ),
        ),
      ),
  })

const typeView = (
  type: Type,
  ends: ListEnds,
  model: Model,
  h: HtmlBuilder<Message>,
): Html => {
  const { editing, renaming, recoloring, reminding } = model
  const isHidden = isTypeHidden(model, type.id)
  const maybeHideRefusal = Option.map(
    Option.filter(model.maybeHideRefusal, refusal => refusal.id === type.id),
    refusal => refusal.reason,
  )
  const isChoosingColor =
    Editing.guards.Color(editing) && editing.id === type.id
  const maybeRenameRefusal =
    Renaming.guards.Failed(renaming) && renaming.id === type.id
      ? Option.some(renaming.reason)
      : Option.none()
  const maybeRecolorRefusal =
    Recoloring.guards.Failed(recoloring) && recoloring.id === type.id
      ? Option.some(recoloring.reason)
      : Option.none()
  const maybeReminderRefusal =
    Reminding.guards.Failed(reminding) && reminding.id === type.id
      ? Option.some(reminding.reason)
      : Option.none()
  return h.keyed('li')(
    type.id,
    [h.Class('flex flex-col')],
    [
      h.div(
        [
          h.Class(
            'flex h-8 items-center rounded-md hover:bg-sidebar-accent has-[input]:bg-transparent pointer-coarse:h-12',
          ),
        ],
        [
          colorButtonView(
            type,
            isChoosingColor,
            Option.isSome(maybeRecolorRefusal),
            isHidden,
            h,
          ),
          Editing.guards.Name(editing) && editing.id === type.id
            ? renameFieldView(
                type,
                editing.value,
                Option.isSome(maybeRenameRefusal),
                h,
              )
            : nameButtonView(type, renaming, isHidden, h),
          visibilityButtonView(
            type,
            isHidden,
            Option.isSome(maybeHideRefusal),
            h,
          ),
        ],
      ),
      isChoosingColor
        ? h.div(
            [h.Id(typeSettingsId(type.id)), h.Class('flex flex-col')],
            [
              paletteView(type, h),
              reminderPickerView(
                type,
                reminding,
                Option.isSome(maybeReminderRefusal),
                h,
              ),
              typeOrderView(type, ends, model.typeMoving, h),
              typeDeleteView(type, model.typeDeleting, h),
            ],
          )
        : h.empty,
      Option.match(maybeRenameRefusal, {
        onNone: () => h.empty,
        onSome: reason => alertView(renameRefusalId(type.id), reason, h),
      }),
      Option.match(maybeRecolorRefusal, {
        onNone: () => h.empty,
        onSome: reason => alertView(recolorRefusalId(type.id), reason, h),
      }),
      Option.match(maybeReminderRefusal, {
        onNone: () => h.empty,
        onSome: reason => alertView(reminderRefusalId(type.id), reason, h),
      }),
      Option.match(maybeHideRefusal, {
        onNone: () => h.empty,
        onSome: reason => alertView(hideRefusalId(type.id), reason, h),
      }),
    ],
  )
}

const typeSettingsId = (id: string) => `type-settings-${id}`
const paletteId = (id: string) => `type-palette-${id}`
const renameRefusalId = (id: string) => `type-rename-refusal-${id}`
const recolorRefusalId = (id: string) => `type-recolor-refusal-${id}`
const reminderSelectId = (id: string) => `type-reminder-${id}`
const reminderRefusalId = (id: string) => `type-reminder-refusal-${id}`

/** The type's default reminder, one select under its palette. A pick is sent at once; the select
 *  shows it until a fresh list carries it. */
const reminderPickerView = (
  type: Type,
  reminding: typeof Reminding.Type,
  isRefused: boolean,
  h: HtmlBuilder<Message>,
): Html => {
  const maybeSaved = defaultLeadOf(type)
  const maybeShown =
    (Reminding.guards.Saving(reminding) || Reminding.guards.Saved(reminding)) &&
    reminding.id === type.id
      ? reminding.maybeMinutesBefore
      : maybeSaved
  const selectId = reminderSelectId(type.id)
  return h.div(
    [h.Class('flex items-center gap-2 py-1 pr-1 pl-8')],
    [
      h.label(
        [h.For(selectId), h.Class('text-xs text-muted-foreground')],
        ['Reminder'],
      ),
      nativeSelectView<Message, string>(
        {
          id: selectId,
          choices: [
            { value: 'none', label: 'No reminder' },
            ...Array.map(typeLeadChoices(maybeSaved), lead => ({
              value: `${lead}`,
              label: describeLead(lead),
            })),
          ],
          chosen: Option.match(maybeShown, {
            onNone: () => 'none',
            onSome: minutesBefore => `${minutesBefore}`,
          }),
          onChoose: value =>
            Message.SelectedTypeReminder({
              id: type.id,
              maybeMinutesBefore:
                value === 'none' ? Option.none() : Option.some(Number(value)),
            }),
          className: 'h-7 pr-6 pl-2 text-xs',
          attributes: isRefused
            ? [h.AriaDescribedBy(reminderRefusalId(type.id))]
            : [],
        },
        h,
      ),
    ],
  )
}

const colorButtonView = (
  type: Type,
  isChoosingColor: boolean,
  isRefused: boolean,
  isHidden: boolean,
  h: HtmlBuilder<Message>,
): Html =>
  button(
    {
      onClick: Message.ClickedTypeColor({ id: type.id }),
      variant: 'ghost',
      size: 'icon',
      className: 'hover:bg-transparent',
      attributes: [
        h.Id(colorButtonId(type.id)),
        pressOnDown(h),
        h.AriaLabel(`Colour and reminder of ${type.name}`),
        h.AriaDescription(
          `${String.capitalize(type.color)}, ${describeDefault(defaultLeadOf(type)).toLowerCase()}`,
        ),
        h.AriaExpanded(isChoosingColor),
        ...(isChoosingColor ? [h.AriaControls(typeSettingsId(type.id))] : []),
        ...(isRefused ? [h.AriaDescribedBy(recolorRefusalId(type.id))] : []),
      ],
    },
    dotView(type.color, cn('size-2.5', isHidden && 'opacity-40'), h),
    h,
  )

const dotView = (color: Color, size: string, h: HtmlBuilder<Message>): Html =>
  h.span([
    h.Class(`${size} rounded-full`),
    h.Style({ backgroundColor: `var(--type-${color}-strong)` }),
  ])

/** While a rename is on its way, and until a fresh list carries it, the name already reads as typed.
 *  A type this device hides is dimmed. */
const nameButtonView = (
  type: Type,
  renaming: typeof Renaming.Type,
  isHidden: boolean,
  h: HtmlBuilder<Message>,
): Html => {
  const name =
    (Renaming.guards.Saving(renaming) || Renaming.guards.Saved(renaming)) &&
    renaming.id === type.id
      ? renaming.name
      : type.name
  return button(
    {
      onClick: Message.ClickedTypeName({ id: type.id, name }),
      variant: 'ghost',
      className: cn(
        'min-w-0 flex-1 justify-start truncate pl-0 font-normal hover:bg-transparent',
        isHidden && 'text-muted-foreground',
      ),
      attributes: [h.Id(nameButtonId(type.id)), h.AriaLabel(`Rename ${name}`)],
    },
    name,
    h,
  )
}

const renameFieldView = (
  type: Type,
  value: string,
  isRefused: boolean,
  h: HtmlBuilder<Message>,
): Html =>
  h.form(
    [
      h.AriaLabel(`Rename ${type.name}`),
      h.Class('flex min-w-0 flex-1 items-center gap-1'),
      h.OnSubmit(Message.SubmittedRename()),
      h.OnFocusLeave(Message.LeftRenameField()),
    ],
    [
      input(
        {
          id: renameInputId(type.id),
          label: `Name of ${type.name}`,
          labelClass: 'sr-only',
          className: 'h-7',
          wrapperClass: 'min-w-0 flex-1',
          value,
          isInvalid: isRefused,
          onInput: value => Message.UpdatedRename({ value }),
          attributes: [
            ...(isRefused ? [h.AriaDescribedBy(renameRefusalId(type.id))] : []),
            h.Autocomplete('off'),
            h.EnterKeyHint('done'),
          ],
        },
        h,
      ),
      button(
        {
          onClick: Message.ClickedCancelRename(),
          variant: 'ghost',
          size: 'icon-xs',
          attributes: [
            h.AriaLabel('Cancel rename'),
            // NOTE: a mouse cancels on pointerdown, before the field loses focus and leaving it would
            // save (WebKit never focuses a clicked button). A finger waits for the click: the X takes
            // focus inside the form, and cancelling on pointerdown swapped the name button in under
            // the finger, which then took the click and opened the rename again.
            h.OnPointerDown((pointerType, button) =>
              pointerType === 'mouse' && button === 0
                ? Option.some(Message.ClickedCancelRename())
                : Option.none(),
            ),
          ],
        },
        icon(h, X, 'size-3.5'),
        h,
      ),
    ],
  )

const paletteView = (type: Type, h: HtmlBuilder<Message>): Html =>
  h.div(
    [
      h.Id(paletteId(type.id)),
      h.Role('group'),
      h.AriaLabel(`Colour of ${type.name}`),
      h.Class('flex flex-wrap gap-1 py-1 pl-8'),
    ],
    Array.map(palette, color =>
      button(
        {
          onClick: Message.ClickedSwatch({ id: type.id, color }),
          variant: 'ghost',
          size: 'icon-xs',
          className: 'aria-[current=true]:bg-sidebar-accent',
          attributes: [
            h.AriaLabel(String.capitalize(color)),
            ...(color === type.color ? [h.AriaCurrent('true')] : []),
          ],
        },
        dotView(color, 'size-3.5', h),
        h,
      ),
    ),
  )

const alertView = (id: string, reason: string, h: HtmlBuilder<Message>): Html =>
  h.p(
    [h.Id(id), h.Role('alert'), h.Class('px-2 text-xs text-destructive')],
    [reason],
  )

const listFailureView = (reason: string, h: HtmlBuilder<Message>): Html =>
  h.div(
    [h.Class('flex flex-col items-start gap-2 px-2')],
    [
      h.p([h.Role('alert'), h.Class('text-sm text-destructive')], [reason]),
      button(
        {
          onClick: Message.ClickedRetryListTypes(),
          variant: 'outline',
          size: 'sm',
        },
        'Try again',
        h,
      ),
    ],
  )

const newTypeFormView = (model: Model, h: HtmlBuilder<Message>): Html => {
  const isSaving = Adding.guards.Saving(model.adding)
  const isRefused = Adding.guards.Failed(model.adding)
  return h.form(
    [
      h.AriaLabel('Add a calendar'),
      h.Class('flex flex-col gap-1'),
      h.OnSubmit(Message.SubmittedNewType()),
    ],
    [
      h.div(
        [h.Class('flex items-center gap-1')],
        [
          input(
            {
              id: 'new-type-name',
              label: 'New calendar name',
              labelClass: 'sr-only',
              wrapperClass: 'min-w-0 flex-1',
              value: model.newName,
              placeholder: 'New calendar',
              isReadOnly: isSaving,
              isInvalid: isRefused,
              onInput: value => Message.UpdatedNewName({ value }),
              attributes: [
                ...(isRefused ? [h.AriaDescribedBy(newTypeRefusalId)] : []),
                h.Autocomplete('off'),
                h.EnterKeyHint('done'),
              ],
            },
            h,
          ),
          button(
            {
              type: 'submit',
              variant: 'ghost',
              size: 'icon',
              isDisabled: isSaving,
              attributes: [h.AriaLabel('Add calendar')],
            },
            icon(h, Plus),
            h,
          ),
        ],
      ),
      Adding.guards.Failed(model.adding)
        ? alertView(newTypeRefusalId, model.adding.reason, h)
        : h.empty,
    ],
  )
}

const newTypeRefusalId = 'new-type-refusal'
