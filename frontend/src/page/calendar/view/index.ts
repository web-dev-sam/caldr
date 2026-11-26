import { Array, Option } from 'effect'
import { AsyncData, Submodel } from 'foldkit'
import { Html, HtmlBuilder } from 'foldkit/html'

import { button } from '@/components/ui/button'

import { type Color, type TimeGrid } from '../../../backend'
import * as Editor from '../editor'
import { Message } from '../message'
import { type Model } from '../model'
import { minuteOf, minutesPerDay, today } from '../time'
import { type MonthDraft, monthGridView } from './monthGrid'
import { drawerBackdropView, sidebarView } from './sidebar'
import { type Draft, timeGridView } from './timeGrid'
import { topBarView } from './topBar'

// VIEW

/** The types on the left (a drawer on a narrow window), the top bar and the grid in the middle, the
 *  editor panel on the right (a bottom sheet on a narrow window). */
export const view = Submodel.defineView<Model, Message>((model, h) => {
  const types = AsyncData.getOrElse(model.types, () => [])
  const maybeClock = AsyncData.getData(model.clock)
  return h.div(
    [h.Class('flex h-dvh overflow-hidden')],
    [
      h.h1([h.Class('sr-only')], ['caldr']),
      sidebarView(model, h),
      drawerBackdropView(model, h),
      h.main(
        [h.Class('flex min-w-0 flex-1 flex-col')],
        [topBarView(model, h), gridAreaView(model, h)],
      ),
      h.submodel({
        slotId: 'editor',
        model: model.editor,
        view: Editor.view,
        viewInputs: {
          types,
          homeZone: Option.match(maybeClock, {
            onNone: () => '',
            onSome: clock => clock.zone,
          }),
        },
        toParentMessage: message => Message.GotEditorMessage({ message }),
      }),
    ],
  )
})

const gridAreaView = (model: Model, h: HtmlBuilder<Message>): Html =>
  AsyncData.matchDataSplitEmpty(model.grid, {
    onIdle: () => h.empty,
    // NOTE: the grid arrives in milliseconds; a loading line would only flicker.
    onLoading: () => h.empty,
    onFailure: reason =>
      h.div(
        [h.Class('flex flex-col items-start gap-2 p-4')],
        [
          h.p([h.Role('alert'), h.Class('text-sm text-destructive')], [reason]),
          button(
            {
              onClick: Message.ClickedRetryLoadGrid(),
              variant: 'outline',
              size: 'sm',
            },
            'Try again',
            h,
          ),
        ],
      ),
    onData: grid => {
      const types = AsyncData.getOrElse(model.types, () => [])
      const maybeClock = AsyncData.getData(model.clock)
      const common = {
        grid,
        colorOf: (typeId: string) =>
          Option.match(
            Array.findFirst(types, type => type.id === typeId),
            {
              onNone: (): Color => 'slate',
              onSome: type => type.color,
            },
          ),
        maybeToday: Option.map(maybeClock, today),
        maybeOpenEventId: Editor.Panel.match(model.editor.panel, {
          Closed: () => Option.none(),
          Open: ({ target }) =>
            Editor.Target.guards.Existing(target)
              ? Option.some(target.eventId)
              : Option.none(),
        }),
      }
      return grid.view === 'month'
        ? monthGridView(
            { ...common, maybeDraft: monthDraftOf(model.editor, grid) },
            h,
          )
        : timeGridView(
            {
              ...common,
              nowMinute: Option.match(maybeClock, {
                onNone: () => 0,
                onSome: clock => minuteOf(clock.now),
              }),
              maybeDraft: draftOf(model.editor, grid),
            },
            h,
          )
    },
  })

/** A new event in the panel, as a chip on its day if that day is shown. */
const monthDraftOf = (
  editor: Editor.Model,
  grid: TimeGrid,
): Option.Option<MonthDraft> =>
  Editor.Panel.match(editor.panel, {
    Closed: () => Option.none(),
    Open: ({ target, fields }) =>
      Editor.Target.guards.New(target) && grid.days.includes(fields.date)
        ? Option.some({ date: fields.date, title: fields.title })
        : Option.none(),
  })

/** A new timed event in the panel, drawn on its day if that day is shown. */
const draftOf = (editor: Editor.Model, grid: TimeGrid): Option.Option<Draft> =>
  Editor.Panel.match(editor.panel, {
    Closed: () => Option.none(),
    Open: ({ target, fields }) => {
      const day = grid.days.indexOf(fields.date)
      const startMinute = minuteOf(`${fields.date}T${fields.time}`)
      if (
        !Editor.Target.guards.New(target) ||
        fields.kind !== 'timed' ||
        day < 0 ||
        Number.isNaN(startMinute) ||
        startMinute >= minutesPerDay
      ) {
        return Option.none()
      }
      const duration = Number.parseInt(fields.duration, 10)
      return Option.some({
        day,
        startMinute,
        endMinute: Math.min(
          startMinute +
            (Number.isNaN(duration) ? Editor.newEventMinutes : duration),
          minutesPerDay,
        ),
        title: fields.title,
      })
    },
  })
