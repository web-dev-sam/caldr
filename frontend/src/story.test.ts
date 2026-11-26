import { Option } from 'effect'
import { UrlRequest } from 'foldkit/navigation'
import { Command, given, message, model, story } from 'foldkit/story'
import { fromString } from 'foldkit/url'
import { describe, expect, test } from 'vitest'

import { Message } from './message'
import { type Model } from './model'
import { Calendars } from './page'
import { AppRoute, calendarsRouter } from './route'
import { NavigateInternal, update } from './update'

const at = (route: AppRoute): Model => ({
  route,
  calendars: Calendars.init().model,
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
      given(at(AppRoute.Calendars())),
      message(Message.ChangedUrl({ url: url('/nowhere') })),
      model(model => {
        expect(model.route).toEqual(AppRoute.NotFound({ path: '/nowhere' }))
      }),
      message(Message.ChangedUrl({ url: url(calendarsRouter()) })),
      model(model => {
        expect(model.route).toEqual(AppRoute.Calendars())
      }),
    )
  })

  test('an in-app link is followed without reloading', () => {
    story(
      update,
      given(at(AppRoute.NotFound({ path: '/nowhere' }))),
      message(
        Message.ClickedLink({
          request: UrlRequest.Internal({ url: url(calendarsRouter()) }),
        }),
      ),
      Command.expectExact(
        NavigateInternal({ url: `http://tauri.localhost${calendarsRouter()}` }),
      ),
      Command.resolve(NavigateInternal, Message.CompletedNavigateInternal()),
    )
  })
})
