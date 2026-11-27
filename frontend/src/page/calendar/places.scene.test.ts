import { Option } from 'effect'
import {
  Command,
  click,
  expect,
  focusLeave,
  given,
  keydown,
  label,
  role,
  scene,
  selector,
  submit,
  text,
  type,
  withViewInputs,
} from 'foldkit/scene'
import { describe, expect as expectValue, test } from 'vitest'

import * as Editor from './editor'
import {
  FocusLocation,
  FocusOpener,
  FocusTitle,
  OpenLink,
  OpenPlace,
  SearchPlaces,
  UpdateEvent,
  WaitForPlacePause,
} from './editor/command'
import { dentist, refetchedWeek, weekShown } from './fixture'
import { update } from './update'
import { view as pageView } from './view'

const view = withViewInputs(pageView, {
  settingsHref: '/settings',
  transferHref: '/import',
  devicesHref: '/devices',
  maybeSync: Option.none(),
})()

const editForm = role('form', { name: 'Edit event' })
const suggestions = role('listbox', { name: 'Suggested places' })
const bos = { lat: 52.09, lon: 5.12 }

const openDentist = [
  click(role('button', { name: 'Dentist, 09:00–09:30' })),
  Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
] as const

/** Types `query` into Location; once typing rests, Rust answers with `answer` (request 2: opening the
 *  panel took 1). */
const searchFor = (
  query: string,
  answer: Parameters<
    typeof Editor.Message.SucceededSearchPlaces
  >[0]['suggestions'],
) =>
  [
    type(label('Location'), query),
    Command.expectExact(WaitForPlacePause({ request: 2 })),
    Command.resolve(
      WaitForPlacePause,
      Editor.Message.CompletedWaitForPlacePause({ request: 2 }),
    ),
    Command.expectExact(SearchPlaces({ query, request: 2 })),
    Command.resolve(
      SearchPlaces,
      Editor.Message.SucceededSearchPlaces({
        request: 2,
        suggestions: answer,
      }),
    ),
  ] as const

describe('the location field', () => {
  test('suggests past places first; ↓ and Enter take one, and saving sends where it is', () => {
    scene(
      { update, view },
      given(weekShown),
      ...openDentist,
      expect(suggestions).toBeAbsent(),
      ...searchFor('Bo', {
        suggestions: [
          { place: { label: 'Practice Bos', latLon: bos }, source: 'past' },
          { place: { label: 'Bosweg 3', latLon: bos }, source: 'search' },
        ],
        offline: false,
      }),
      expect(label('Location')).toHaveAttr('aria-expanded', 'true'),
      expect(role('option', { name: 'Practice Bos' })).toHaveAttr(
        'aria-selected',
        'false',
      ),
      keydown(label('Location'), 'ArrowDown'),
      expect(role('option', { name: 'Practice Bos' })).toHaveAttr(
        'aria-selected',
        'true',
      ),
      keydown(label('Location'), 'ArrowDown'),
      keydown(label('Location'), 'ArrowUp'),
      keydown(label('Location'), 'Enter'),
      Command.expectExact(FocusLocation()),
      Command.resolve(FocusLocation, Editor.Message.CompletedFocusLocation()),
      expect(suggestions).toBeAbsent(),
      expect(label('Location')).toHaveValue('Practice Bos'),
      submit(editForm),
      Command.expectExact(
        UpdateEvent({
          id: dentist.eventId,
          patch: {
            typeId: null,
            title: null,
            when: null,
            completable: null,
            location: 'Practice Bos',
            locationLatLon: bos,
            description: null,
          },
          request: 1,
        }),
      ),
      Command.resolve(
        UpdateEvent,
        Editor.Message.SucceededSaveEvent({ request: 1 }),
      ),
      Command.resolveAll(...refetchedWeek),
      Command.resolve(FocusOpener, Editor.Message.CompletedFocusOpener()),
    )
  })

  test('a click takes a suggestion; typing over it keeps the text but not where it was', () => {
    scene(
      { update, view },
      given(weekShown),
      ...openDentist,
      ...searchFor('Bo', {
        suggestions: [
          { place: { label: 'Bosweg 3', latLon: bos }, source: 'search' },
        ],
        offline: false,
      }),
      click(role('option', { name: 'Bosweg 3' })),
      Command.resolve(FocusLocation, Editor.Message.CompletedFocusLocation()),
      expect(label('Location')).toHaveValue('Bosweg 3'),
      type(label('Location'), 'Bosweg 3a'),
      Command.expectExact(WaitForPlacePause({ request: 4 })),
      Command.resolve(
        WaitForPlacePause,
        Editor.Message.CompletedWaitForPlacePause({ request: 4 }),
      ),
      Command.resolve(
        SearchPlaces,
        Editor.Message.SucceededSearchPlaces({
          request: 4,
          suggestions: { suggestions: [], offline: false },
        }),
      ),
      submit(editForm),
      Command.expectExact(
        UpdateEvent({
          id: dentist.eventId,
          patch: {
            typeId: null,
            title: null,
            when: null,
            completable: null,
            location: 'Bosweg 3a',
            description: null,
          },
          request: 1,
        }),
      ),
      Command.resolve(
        UpdateEvent,
        Editor.Message.SucceededSaveEvent({ request: 1 }),
      ),
      Command.resolveAll(...refetchedWeek),
      Command.resolve(FocusOpener, Editor.Message.CompletedFocusOpener()),
    )
  })

  test('offline, past places still answer and the field says so; Escape puts them away, not the panel', () => {
    scene(
      { update, view },
      given(weekShown),
      ...openDentist,
      ...searchFor('Main', {
        suggestions: [{ place: { label: 'Main street 1' }, source: 'past' }],
        offline: true,
      }),
      expect(role('option', { name: 'Main street 1' })).toExist(),
      expect(text('Search is offline.')).toExist(),
      keydown(editForm, 'Escape'),
      expect(suggestions).toBeAbsent(),
      expect(text('Search is offline.')).toBeAbsent(),
      expect(editForm).toExist(),
    )
  })

  test('leaving the field before the answer arrives keeps the suggestions away', () => {
    const typed = Editor.update(
      Editor.openExisting(
        Editor.closed,
        dentist,
        'Europe/Amsterdam',
        'opener',
        false,
      ).model,
      Editor.Message.UpdatedLocation({ value: 'Bo' }),
    ).model
    const left = Editor.update(typed, Editor.Message.LeftLocation()).model
    expectValue(
      Editor.update(
        left,
        Editor.Message.CompletedWaitForPlacePause({ request: 2 }),
      ).commands ?? [],
    ).toEqual([])
    const answered = Editor.update(
      left,
      Editor.Message.SucceededSearchPlaces({
        request: 2,
        suggestions: {
          suggestions: [{ place: { label: 'Bosweg 3' }, source: 'search' }],
          offline: false,
        },
      }),
    ).model
    expectValue(answered).toEqual(left)
  })

  test('focus leaving the field puts the suggestions away', () => {
    scene(
      { update, view },
      given(weekShown),
      ...openDentist,
      ...searchFor('Bo', {
        suggestions: [{ place: { label: 'Bosweg 3' }, source: 'search' }],
        offline: false,
      }),
      expect(suggestions).toExist(),
      focusLeave(selector('#event-location-field')),
      expect(suggestions).toBeAbsent(),
    )
  })

  test('only the text typed last is searched, and only its answer shows', () => {
    const opened = Editor.openExisting(
      Editor.closed,
      dentist,
      'Europe/Amsterdam',
      'opener',
      false,
    ).model
    const typedM = Editor.update(
      opened,
      Editor.Message.UpdatedLocation({ value: 'M' }),
    ).model
    const typedMa = Editor.update(
      typedM,
      Editor.Message.UpdatedLocation({ value: 'Ma' }),
    ).model
    expectValue(
      Editor.update(
        typedMa,
        Editor.Message.CompletedWaitForPlacePause({ request: 2 }),
      ).commands ?? [],
    ).toEqual([])
    expectValue(
      Editor.update(
        typedMa,
        Editor.Message.CompletedWaitForPlacePause({ request: 3 }),
      ).commands?.map(({ name, args }) => ({ name, args })),
    ).toEqual([{ name: 'SearchPlaces', args: { query: 'Ma', request: 3 } }])
    const late = Editor.update(
      typedMa,
      Editor.Message.SucceededSearchPlaces({
        request: 2,
        suggestions: {
          suggestions: [{ place: { label: 'Mill lane' }, source: 'past' }],
          offline: false,
        },
      }),
    ).model
    expectValue(late).toEqual(typedMa)
  })

  test('a search that could not be asked says why, quietly; Escape then closes the panel', () => {
    scene(
      { update, view },
      given(weekShown),
      ...openDentist,
      type(label('Location'), 'Bo'),
      Command.resolve(
        WaitForPlacePause,
        Editor.Message.CompletedWaitForPlacePause({ request: 2 }),
      ),
      Command.resolve(
        SearchPlaces,
        Editor.Message.FailedSearchPlaces({
          request: 2,
          reason: 'caldr could not be reached: stopped',
        }),
      ),
      expect(suggestions).toBeAbsent(),
      expect(text('caldr could not be reached: stopped')).toExist(),
      expect(label('Location')).toHaveAttr('aria-expanded', 'false'),
      keydown(editForm, 'Escape'),
      expect(editForm).toBeAbsent(),
      Command.resolve(FocusOpener, Editor.Message.CompletedFocusOpener()),
    )
  })

  test("a saved event's place opens in maps, and a refusal is said in plain words", () => {
    scene(
      { update, view },
      given(weekShown),
      ...openDentist,
      click(role('button', { name: 'Open in maps' })),
      Command.expectExact(OpenPlace({ place: { label: 'Main street 1' } })),
      Command.resolve(
        OpenPlace,
        Editor.Message.FailedOpenPlace({ reason: "Couldn't open the map." }),
      ),
      expect(role('alert')).toHaveText("Couldn't open the map."),
    )
  })
})

describe('the description', () => {
  test('stays plain text, with its web and email addresses below it as links', () => {
    scene(
      { update, view },
      given(weekShown),
      ...openDentist,
      expect(role('list', { name: 'Links' })).toBeAbsent(),
      type(
        label('Description'),
        'Call <b>first</b> (https://example.org/a_(b)), or mail desk@example.org.',
      ),
      expect(label('Description')).toHaveValue(
        'Call <b>first</b> (https://example.org/a_(b)), or mail desk@example.org.',
      ),
      expect(role('button', { name: 'https://example.org/a_(b)' })).toExist(),
      click(role('button', { name: 'desk@example.org' })),
      Command.expectExact(OpenLink({ url: 'mailto:desk@example.org' })),
      Command.resolve(OpenLink, Editor.Message.SucceededOpenLink()),
      expect(role('alert')).toBeAbsent(),
      click(role('button', { name: 'desk@example.org' })),
      Command.resolve(
        OpenLink,
        Editor.Message.FailedOpenLink({ reason: "Couldn't open the link." }),
      ),
      expect(role('alert')).toHaveText("Couldn't open the link."),
    )
  })
})
