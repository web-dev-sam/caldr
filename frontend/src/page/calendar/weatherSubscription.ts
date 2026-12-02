import { Duration, Effect, Option, Schema, Stream } from 'effect'
import { Subscription } from 'foldkit'

import { gridWeather } from '../../backend'
import { Message } from './message'
import { type Model, WeatherAsk, weatherAskOf } from './model'

// SUBSCRIPTION

/** The DWD updates its forecast every few hours; the weather on screen follows within this. */
const refreshEvery = Duration.minutes(30)

/** The weather of the grid on screen: asked as a read grid shows, again after every save, and every
 *  half hour while it stays. Leaving the place, or the calendar's page, stops the asking; coming
 *  back asks afresh, so a default place changed in the settings shows. */
export const weatherSubscriptions = Subscription.make<Model, Message>()(
  entry => ({
    weather: entry(
      { maybeAsk: Schema.Option(WeatherAsk) },
      {
        modelToDependencies: model => ({ maybeAsk: weatherAskOf(model) }),
        dependenciesToStream: ({ maybeAsk }) =>
          Option.match(maybeAsk, {
            onNone: () => Stream.empty,
            onSome: asked =>
              Stream.tick(refreshEvery).pipe(
                Stream.mapEffect(() =>
                  gridWeather(asked.view, asked.date).pipe(
                    Effect.result,
                    Effect.map(result =>
                      Message.SettledLoadWeather({ asked, result }),
                    ),
                  ),
                ),
              ),
          }),
      },
    ),
  }),
)
