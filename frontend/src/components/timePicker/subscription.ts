import { Option, Schema, Stream } from 'effect'
import { Dom } from 'foldkit'

import { rowHeightOf } from './command'
import { Message } from './message'
import { Column } from './model'

// SUBSCRIPTION

/** Marks a flick column with which it is. */
export const columnAttribute = 'picker-column'

const columnOf = Schema.decodeUnknownOption(Column)

/** A flick column come to rest, with the row in its middle. Listened to while a page shows columns.
 *  NOTE: at rest rather than on every scroll, so a flick costs the page one Message, not one a frame.
 *  A column's scroll events do not bubble; the listener captures them.
 *  NOTE: a Stream for each page's own entry rather than a Subscription record to lift: the root
 *  aggregates the pages' records, which refuses one key twice. */
export const columnSettles: Stream.Stream<Message> =
  Dom.streamFromEventFilterMap({
    target: document,
    type: 'scrollend',
    options: { capture: true },
    filterMapEvent: event => {
      const target = event.target
      if (!(target instanceof HTMLElement)) {
        return Option.none()
      }
      const rowHeight = rowHeightOf(target)
      return Option.map(
        Option.filter(
          columnOf(target.dataset['pickerColumn']),
          () => rowHeight > 0,
        ),
        column =>
          Message.SettledColumn({
            column,
            index: Math.round(target.scrollTop / rowHeight),
          }),
      )
    },
  })
