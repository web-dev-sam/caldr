import { Array, Option } from 'effect'
import { AsyncData } from 'foldkit'

import { type TimeGrid } from '../../backend'
import * as Editor from './editor'
import { type DraftAsk, type Model } from './model'
import { minuteOf, minutesPerDay } from './time'

/** An unsaved draft drawn where it will land: day column and minutes since that day's midnight. */
export type Draft = Readonly<{
  day: number
  startMinute: number
  endMinute: number
  title: string
}>

/** A new timed event in the panel, drawn on its day if that day is shown. */
export const draftOf = (
  editor: Editor.Model,
  grid: TimeGrid,
): Option.Option<Draft> =>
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

/** What Rust is to lay the open draft out for: the time grid on screen, as read after the latest
 *  save, and the draft's time as typed. `None` unless a timed draft is drawn on it. */
export const draftAskOf = (model: Model): Option.Option<DraftAsk> =>
  Option.flatMap(
    Option.filter(AsyncData.getData(model.grid), grid => grid.view !== 'month'),
    grid =>
      Editor.Panel.match(model.editor.panel, {
        Closed: () => Option.none(),
        Open: ({ fields }) =>
          Option.flatMap(draftOf(model.editor, grid), () =>
            Option.map(Array.head(grid.days), date => ({
              view: grid.view,
              date,
              generation: model.generation,
              when: Editor.whenOf(fields),
            })),
          ),
      }),
  )
