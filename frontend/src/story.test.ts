import { Option, Result } from 'effect'
import { AsyncData } from 'foldkit'
import { UrlRequest } from 'foldkit/navigation'
import { Command, given, message, model, story } from 'foldkit/story'
import { modifyFields } from 'foldkit/struct'
import { fromString } from 'foldkit/url'
import { describe, expect, test } from 'vitest'

import { Message } from './message'
import { type Model } from './model'
import { Calendar } from './page'
import { AppRoute, calendarRouter, homeRouter, urlToAppRoute } from './route'
import { NavigateInternal, RedirectInternal, update } from './update'

const at = (route: AppRoute): Model => ({
  route,
  calendar: Calendar.init(Option.none()).model,
})

const url = (path: string) =>
  Option.getOrThrowWith(
    fromString(`http://tauri.localhost${path}`),
    () => new Error(`not a url: ${path}`),
  )

const calendarMessage = (message: Calendar.Message) =>
  Message.GotCalendarMessage({ message })

const clock = { now: '2026-11-26T10:04:30', zone: 'Europe/Amsterdam' }

describe('update', () => {
  test('an address names its page', () => {
    story(
      update,
      given(at(AppRoute.Home())),
      message(Message.ChangedUrl({ url: url('/nowhere') })),
      model(model => {
        expect(model.route).toEqual(AppRoute.NotFound({ path: '/nowhere' }))
      }),
      message(Message.ChangedUrl({ url: url('/week/2026-13') })),
      model(model => {
        expect(model.route).toEqual(AppRoute.Home())
      }),
      message(
        Message.ChangedUrl({
          url: url(calendarRouter({ view: 'day', date: '2026-11-26' })),
        }),
      ),
      model(model => {
        expect(model.route).toEqual(
          AppRoute.Calendar({ view: 'day', date: '2026-11-26' }),
        )
      }),
      Command.resolve(
        Calendar.LoadGrid,
        Calendar.Message.SettledLoadGrid({
          request: 2,
          result: Result.fail('unreachable'),
        }),
      ),
    )
  })

  test("at / the calendar's choice replaces the address, so Back does not return to /", () => {
    const home = at(AppRoute.Home())
    story(
      update,
      given(
        modifyFields(home, {
          calendar: calendar =>
            modifyFields(calendar, {
              clock: () => AsyncData.Success({ data: clock }),
            }),
        }),
      ),
      message(
        calendarMessage(
          Calendar.Message.CompletedMeasureScreen({ isNarrow: true }),
        ),
      ),
      Command.expectExact(
        RedirectInternal({
          url: calendarRouter({ view: 'day', date: '2026-11-26' }),
        }),
      ),
      Command.resolve(RedirectInternal, Message.CompletedNavigateInternal()),
      message(Message.ChangedUrl({ url: url('/day/2026-11-26') })),
      model(model => {
        expect(model.calendar.maybePlace).toEqual(
          Option.some({ view: 'day', date: '2026-11-26' }),
        )
      }),
      Command.resolve(
        Calendar.LoadGrid,
        Calendar.Message.SettledLoadGrid({
          request: 2,
          result: Result.fail('unreachable'),
        }),
      ),
    )
  })

  test('the arrows and the view switch load the new place and go to its address once', () => {
    const shown = { view: 'week' as const, date: '2026-11-26' }
    story(
      update,
      given({
        route: AppRoute.Calendar(shown),
        calendar: Calendar.init(Option.some(shown)).model,
      }),
      message(
        calendarMessage(
          Calendar.Message.SettledLoadGrid({
            request: 1,
            result: Result.succeed({
              view: 'week',
              days: ['2026-11-23'],
              previous: '2026-11-19',
              next: '2026-12-03',
              allDayRows: 0,
              allDay: [],
              timed: [],
            }),
          }),
        ),
      ),
      Command.resolve(
        Calendar.ScrollToMorning,
        Calendar.Message.CompletedScrollToMorning(),
      ),
      message(calendarMessage(Calendar.Message.ClickedNext())),
      Command.expectExact(
        NavigateInternal({
          url: calendarRouter({ view: 'week', date: '2026-12-03' }),
        }),
        Calendar.LoadGrid({ view: 'week', date: '2026-12-03', request: 2 }),
      ),
      Command.resolve(NavigateInternal, Message.CompletedNavigateInternal()),
      Command.resolve(
        Calendar.LoadGrid,
        Calendar.Message.SettledLoadGrid({
          request: 2,
          result: Result.fail('unreachable'),
        }),
      ),
      message(Message.ChangedUrl({ url: url('/week/2026-12-03') })),
      Command.expectNone(),
      message(calendarMessage(Calendar.Message.ClickedView({ view: 'day' }))),
      Command.expectExact(
        NavigateInternal({
          url: calendarRouter({ view: 'day', date: '2026-12-03' }),
        }),
        Calendar.LoadGrid({ view: 'day', date: '2026-12-03', request: 3 }),
      ),
      Command.resolve(NavigateInternal, Message.CompletedNavigateInternal()),
      Command.resolve(
        Calendar.LoadGrid,
        Calendar.Message.SettledLoadGrid({
          request: 3,
          result: Result.fail('unreachable'),
        }),
      ),
    )
  })

  test('a date that is no day opens like /: today, and the address is replaced', () => {
    expect(urlToAppRoute(url('/week/2026-02-30'))).toEqual(AppRoute.Home())
    expect(urlToAppRoute(url('/day/soon'))).toEqual(AppRoute.Home())
    expect(urlToAppRoute(url('/day/2028-02-29'))).toEqual(
      AppRoute.Calendar({ view: 'day', date: '2028-02-29' }),
    )
    const shown = { view: 'week' as const, date: '2026-11-26' }
    story(
      update,
      given({
        route: AppRoute.Calendar(shown),
        calendar: modifyFields(Calendar.init(Option.some(shown)).model, {
          clock: () => AsyncData.Success({ data: clock }),
        }),
      }),
      message(Message.ChangedUrl({ url: url('/week/2026-02-30') })),
      Command.expectNone(),
      message(
        calendarMessage(
          Calendar.Message.CompletedMeasureScreen({ isNarrow: true }),
        ),
      ),
      Command.expectExact(
        RedirectInternal({
          url: calendarRouter({ view: 'day', date: '2026-11-26' }),
        }),
      ),
      Command.resolve(RedirectInternal, Message.CompletedNavigateInternal()),
      model(model => {
        expect(model.route).toEqual(AppRoute.Home())
      }),
    )
  })

  test('an in-app link is followed without reloading', () => {
    story(
      update,
      given(at(AppRoute.NotFound({ path: '/nowhere' }))),
      message(
        Message.ClickedLink({
          request: UrlRequest.Internal({ url: url(homeRouter()) }),
        }),
      ),
      Command.expectExact(
        NavigateInternal({ url: `http://tauri.localhost${homeRouter()}` }),
      ),
      Command.resolve(NavigateInternal, Message.CompletedNavigateInternal()),
    )
  })
})
