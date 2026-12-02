import { Option, Result } from 'effect'
import { modifyFields } from 'foldkit/struct'

import { type Model, isSameWeatherAsk, weatherAskOf } from '../model'
import { type Cases } from './cases'

/** The weather of the grid on screen, which the weather subscription asks Rust for. */
export const weatherCases = (model: Model) =>
  ({
    // NOTE: an answer for a place or a save no longer on screen is dropped. A failure leaves the
    // last answer: the events keep the weather they showed.
    SettledLoadWeather: ({ asked, result }) =>
      Option.exists(weatherAskOf(model), shown =>
        isSameWeatherAsk(shown, asked),
      )
        ? Result.match(result, {
            onFailure: () => ({ model }),
            onSuccess: weather => ({
              model: modifyFields(model, { weather: () => weather }),
            }),
          })
        : { model },
  }) satisfies Partial<Cases>
