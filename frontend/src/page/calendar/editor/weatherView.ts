import { Option } from 'effect'
import { type Html, type HtmlBuilder } from 'foldkit/html'
import { Droplets } from 'lucide'

import { icon } from '@/lib/icons'

import { type OccurrenceWeather } from '../../../backend'
import {
  degreesText,
  precipitationText,
  skyIconView,
  skyName,
} from '../view/weather'
import { type Message } from './message'

/** The DWD's forecast for a saved event, at the top of the panel: the sky's icon and the temperature
 *  large, what it feels like and the precipitation (as this device shows it) small beside them. The
 *  words a sighted reader gets from the layout are there for a screen reader. When the forecast is
 *  for the default place, the event having no place on the map, it says so. Nothing for an event
 *  without a forecast. */
export const weatherView = (
  maybeWeather: Option.Option<OccurrenceWeather>,
  h: HtmlBuilder<Message>,
): Html =>
  Option.match(maybeWeather, {
    onNone: () => h.empty,
    onSome: ({ weather, defaultPlace }) =>
      h.section(
        [h.AriaLabel('Weather'), h.Class('flex items-center gap-3')],
        [
          skyIconView(weather, 'size-9 shrink-0 text-muted-foreground', h),
          h.p([h.Class('sr-only')], [skyName(weather)]),
          h.p(
            [h.Class('text-3xl leading-none font-medium tabular-nums')],
            [degreesText(weather.temperature)],
          ),
          h.div(
            [
              h.Class(
                'flex min-w-0 flex-col gap-0.5 text-xs text-muted-foreground tabular-nums',
              ),
            ],
            [
              h.p(
                [],
                [
                  h.span([h.Class('sr-only')], ['Feels like ']),
                  h.span([], [degreesText(weather.feelsLike)]),
                ],
              ),
              weather.precipitation === null
                ? h.empty
                : h.p(
                    [h.Class('flex items-center gap-1')],
                    [
                      icon(h, Droplets, 'size-3 shrink-0'),
                      h.span([h.Class('sr-only')], ['Precipitation ']),
                      h.span([], [precipitationText(weather.precipitation)]),
                    ],
                  ),
            ],
          ),
          defaultPlace === null
            ? h.empty
            : h.p(
                [
                  h.Class(
                    'ml-auto min-w-0 self-start truncate text-xs text-muted-foreground',
                  ),
                ],
                [`at ${defaultPlace}`],
              ),
        ],
      ),
  })
