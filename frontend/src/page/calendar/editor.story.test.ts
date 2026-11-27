import { Option } from 'effect'
import { AsyncData } from 'foldkit'
import {
  Command,
  expectNoOutMessage,
  expectOutMessage,
  given,
  message,
  model,
  story,
} from 'foldkit/story'
import { describe, expect, test } from 'vitest'

import { newEventButtonId } from './command'
import * as Editor from './editor'
import {
  DeleteEvent,
  FocusOpener,
  OpenPlace,
  PreviewRepeat,
  SearchPlaces,
  UpdateEvent,
  WaitForPlacePause,
  WaitForPreviewPause,
} from './editor/command'
import { Panel, PlaceList } from './editor/model'
import { deletedDentist, dentist } from './fixture'

/** The dentist open in the panel, opened from the control `opener`. */
const dentistOpen = Editor.openExisting(
  Editor.closed,
  dentist,
  'Europe/Amsterdam',
  'opener',
  false,
).model

/** A draft on Thursday 26 November at 10:10, opened with New event. */
const draftOpen = Editor.openNew(Editor.closed, {
  kind: 'timed',
  date: '2026-11-26',
  time: '10:10',
  minutes: 20,
  maybeTypeId: Option.none(),
  zone: 'Europe/Amsterdam',
  opener: newEventButtonId,
}).model

const openPanel = (model: Editor.Model) =>
  Panel.match(model.panel, {
    Closed: () => {
      throw new Error('the panel is closed')
    },
    Open: open => open,
  })

/** Rust's answer to place search `request`: past places with `labels`. */
const placesAnswer = (request: number, labels: ReadonlyArray<string>) =>
  Editor.Message.SucceededSearchPlaces({
    request,
    suggestions: {
      suggestions: labels.map(label => ({ place: { label }, source: 'past' })),
      offline: false,
    },
  })

/** The location typed rests, and Rust is asked about `query` as request `request`. */
const searched = (query: string, request: number) => [
  Command.expectExact(WaitForPlacePause({ request })),
  Command.resolve(
    WaitForPlacePause,
    Editor.Message.CompletedWaitForPlacePause({ request }),
  ),
  Command.expectExact(SearchPlaces({ query, request })),
]

/** The draft's repeat, every `interval` days from Thursday 26 at 10:10, rests; Rust is asked for its
 *  preview as request `request`. */
const previewed = (interval: number, request: number) => [
  Command.expectExact(WaitForPreviewPause({ request })),
  Command.resolve(
    WaitForPreviewPause,
    Editor.Message.CompletedWaitForPreviewPause({ request }),
  ),
  Command.expectExact(
    PreviewRepeat({
      repeat: {
        kind: 'rule',
        freq: 'day',
        interval,
        byWeekday: [],
        byMonthDay: [],
        byMonth: [],
        bySetPos: [],
        weekStart: 'monday',
      },
      end: { kind: 'never' },
      firstDate: '2026-11-26',
      firstTime: '10:10',
      from: null,
      request,
    }),
  ),
]

const daily = ['2026-11-26T10:10:00', '2026-11-27T10:10:00']
const everyFifth = ['2026-11-26T10:10:00', '2026-12-01T10:10:00']

/** Replies to an earlier request arrive late: each asks nothing, and the model stays as it was. */
const droppedLate = (...late: ReadonlyArray<Editor.Message>) => {
  let before: Editor.Model | undefined
  return [
    model((current: Editor.Model) => {
      before = current
    }),
    ...late.flatMap(reply => [message(reply), Command.expectNone()]),
    model((current: Editor.Model) => {
      expect(current).toEqual(before)
    }),
  ]
}

describe('the location suggestions', () => {
  test('after leaving the field, a late pause asks nothing and a late answer keeps the suggestions away', () => {
    story(
      Editor.update,
      given(dentistOpen),
      message(Editor.Message.UpdatedLocation({ value: 'Bo' })),
      ...searched('Bo', 2),
      Command.resolve(SearchPlaces, placesAnswer(2, ['Bosweg 3'])),
      message(Editor.Message.LeftLocation()),
      Command.expectNone(),
      model(model => {
        expect(openPanel(model).places).toEqual(PlaceList.Hidden())
      }),
      ...droppedLate(
        Editor.Message.CompletedWaitForPlacePause({ request: 2 }),
        placesAnswer(2, ['Bosweg 5']),
      ),
    )
  })

  test('a late pause for text typed over asks nothing, and a late answer to it is dropped', () => {
    story(
      Editor.update,
      given(dentistOpen),
      message(Editor.Message.UpdatedLocation({ value: 'M' })),
      ...searched('M', 2),
      Command.resolve(SearchPlaces, placesAnswer(2, ['Mill lane'])),
      message(Editor.Message.UpdatedLocation({ value: 'Ma' })),
      ...searched('Ma', 3),
      Command.resolve(SearchPlaces, placesAnswer(3, ['Main street 1'])),
      ...droppedLate(
        Editor.Message.CompletedWaitForPlacePause({ request: 2 }),
        placesAnswer(2, ['Market square']),
      ),
      model(model => {
        expect(openPanel(model).places).toEqual(
          PlaceList.Shown({
            suggestions: [
              { place: { label: 'Main street 1' }, source: 'past' },
            ],
            maybeHighlighted: Option.none(),
            maybeNote: Option.none(),
          }),
        )
      }),
    )
  })
})

describe('the repeat preview', () => {
  test('a late pause for a repeat changed since asks nothing, and a late answer to it is dropped', () => {
    story(
      Editor.update,
      given(draftOpen),
      message(Editor.Message.SelectedRepeatMode({ mode: 'every' })),
      ...previewed(1, 2),
      Command.resolve(
        PreviewRepeat,
        Editor.Message.SucceededPreviewRepeat({ request: 2, starts: daily }),
      ),
      message(Editor.Message.UpdatedRepeatInterval({ value: '5' })),
      ...previewed(5, 3),
      Command.resolve(
        PreviewRepeat,
        Editor.Message.SucceededPreviewRepeat({
          request: 3,
          starts: everyFifth,
        }),
      ),
      ...droppedLate(
        Editor.Message.CompletedWaitForPreviewPause({ request: 2 }),
        Editor.Message.SucceededPreviewRepeat({ request: 2, starts: daily }),
      ),
      model(model => {
        expect(openPanel(model).preview).toEqual(
          AsyncData.Success({ data: everyFifth }),
        )
      }),
    )
  })
})

describe('what the panel tells the page', () => {
  test('a saved edit closes the panel, focus goes back to its opener, and the page hears of it', () => {
    story(
      Editor.update,
      given(dentistOpen),
      message(Editor.Message.UpdatedTitle({ value: 'Checkup' })),
      message(Editor.Message.SubmittedEvent()),
      Command.expectExact(
        UpdateEvent({
          id: dentist.eventId,
          patch: {
            typeId: null,
            title: 'Checkup',
            when: null,
            completable: null,
            location: null,
            description: null,
          },
          request: 1,
        }),
      ),
      Command.resolve(
        UpdateEvent,
        Editor.Message.SucceededSaveEvent({ request: 1 }),
      ),
      expectOutMessage(Editor.OutMessage.SavedEvent()),
      Command.expectExact(FocusOpener({ elementId: 'opener' })),
      Command.resolve(FocusOpener, Editor.Message.CompletedFocusOpener()),
      model(model => {
        expect(model.panel).toEqual(Panel.Closed())
      }),
    )
  })

  test('a save answered after its panel closed still tells the page, which reads the grid again', () => {
    story(
      Editor.update,
      given(Editor.closed),
      message(Editor.Message.SucceededSaveEvent({ request: 1 })),
      expectOutMessage(Editor.OutMessage.SavedEvent()),
      Command.expectNone(),
    )
  })

  test('a deleted event closes the panel and hands the page what undoes it', () => {
    story(
      Editor.update,
      given(dentistOpen),
      message(Editor.Message.ClickedDelete()),
      Command.expectExact(
        DeleteEvent({
          occurrence: dentist,
          maybeScope: Option.none(),
          request: 1,
        }),
      ),
      Command.resolve(
        DeleteEvent,
        Editor.Message.SucceededDeleteEvent({
          request: 1,
          deleted: deletedDentist,
        }),
      ),
      expectOutMessage(
        Editor.OutMessage.DeletedEvent({ deleted: deletedDentist }),
      ),
      Command.expectNone(),
      model(model => {
        expect(model.panel).toEqual(Panel.Closed())
      }),
    )
  })

  test('opening the place in maps again clears the last refusal, and a success says nothing', () => {
    const openMaps = OpenPlace({ place: { label: 'Main street 1' } })
    story(
      Editor.update,
      given(dentistOpen),
      message(Editor.Message.ClickedOpenPlace()),
      Command.expectExact(openMaps),
      Command.resolve(
        OpenPlace,
        Editor.Message.FailedOpenPlace({ reason: "Couldn't open the map." }),
      ),
      model(model => {
        expect(openPanel(model).maybeOpenRefusal).toEqual(
          Option.some({ of: 'place', reason: "Couldn't open the map." }),
        )
      }),
      message(Editor.Message.ClickedOpenPlace()),
      Command.expectExact(openMaps),
      model(model => {
        expect(openPanel(model).maybeOpenRefusal).toEqual(Option.none())
      }),
      Command.resolve(OpenPlace, Editor.Message.SucceededOpenPlace()),
      expectNoOutMessage(),
      model(model => {
        expect(openPanel(model).maybeOpenRefusal).toEqual(Option.none())
      }),
    )
  })
})
