import { type Option } from 'effect'

import {
  type Color,
  type Occurrence,
  type TimeGrid,
  type Weather,
} from '../../../backend'
import { type Draft } from '../draft'
import { type HoldTarget } from './holdFill'

/** An event drawn away from its blocks, `start` to `end` minutes from the first shown day's midnight:
 *  dragged by a mouse or pen, carried by a finger, resting lifted (it takes presses and shows its
 *  resize handle), or dropped and on its way to Rust. Its blocks stay, hidden, for the press that
 *  picked it up. */
export type Floating = Readonly<{
  occurrence: Occurrence
  start: number
  end: number
  look: 'dragged' | 'carried' | 'lifted' | 'dropped'
}>

export type TimeGridInputs = Readonly<{
  grid: TimeGrid
  colorOf: (typeId: string) => Color
  /** Whether an occurrence shows checked off, a check-off on its way included. */
  isCompleted: (occurrence: Occurrence) => boolean
  maybeToday: Option.Option<string>
  /** The weather Rust gave an occurrence, if any. */
  weatherOf: (occurrence: Occurrence) => Option.Option<Weather>
  /** Minutes since midnight on the home clock, drawn as the now-line in today's column. */
  nowMinute: number
  maybeDraft: Option.Option<Draft>
  /** Rust's last layout of the draft in the panel among these days' events: the draft's column and
   *  the columns it gives the events beside it. `None` for a draft a drag is drawing. */
  maybeDraftLayout: Option.Option<TimeGrid>
  /** The occurrence open in the panel, marked on the grid. */
  maybeOpenOccurrence: Option.Option<Occurrence>
  /** Whether the panel holds changes another event's opening would put at stake. */
  holdsChanges: boolean
  floating: ReadonlyArray<Floating>
  /** The pointer while a mouse or pen drags: moving an event, or setting a time. */
  maybeDragCursor: Option.Option<'grabbing' | 'resize'>
  /** Whether the editor panel sits beside the grid, narrowing its columns on a wide window. */
  isPanelOpen: boolean
  /** The day a finger's hold is opening, drawn filling up. */
  maybeHoldTarget: Option.Option<HoldTarget>
}>
