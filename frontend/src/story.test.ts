import { Option } from 'effect'
import { UrlRequest } from 'foldkit/navigation'
import { Command, given, message, model, story } from 'foldkit/story'
import { fromString } from 'foldkit/url'
import { describe, expect, test } from 'vitest'

import { Message } from './message'
import { type Model } from './model'
import { Calendar } from './page'
import { AppRoute, calendarRouter } from './route'
import { NavigateInternal, update } from './update'

const at = (route: AppRoute): Model => ({
  route,
  calendar: Calendar.init().model,
})

const url = (path: string) =>
  Option.getOrThrowWith(
    fromString(`http://tauri.localhost${path}`),
    () => new Error(`not a url: ${path}`),
  )

describe('update', () => {
  test('an address names its page', () => {
    story(
      update,
      given(at(AppRoute.Calendar())),
      message(Message.ChangedUrl({ url: url('/nowhere') })),
      model(model => {
        expect(model.route).toEqual(AppRoute.NotFound({ path: '/nowhere' }))
      }),
      message(Message.ChangedUrl({ url: url(calendarRouter()) })),
      model(model => {
        expect(model.route).toEqual(AppRoute.Calendar())
      }),
    )
  })

  test('an in-app link is followed without reloading', () => {
    story(
      update,
      given(at(AppRoute.NotFound({ path: '/nowhere' }))),
      message(
        Message.ClickedLink({
          request: UrlRequest.Internal({ url: url(calendarRouter()) }),
        }),
      ),
      Command.expectExact(
        NavigateInternal({ url: `http://tauri.localhost${calendarRouter()}` }),
      ),
      Command.resolve(NavigateInternal, Message.CompletedNavigateInternal()),
    )
  })
})
