import { type EventPart, type Grabbed, type GridPoint } from './model'
import { minutesPerDay, shortestBlockMinutes } from './time'

/** Where on the grid a drag lands: minutes snapped to the 10-minute steps, kept on the grid. */

/** Drags snap to 10 minutes. */
export const snapMinutes = 10

export const clampMinute = (minute: number): number =>
  Math.min(Math.max(minute, 0), minutesPerDay)

export const snapDown = (minute: number): number =>
  Math.floor(minute / snapMinutes) * snapMinutes

/** How far up from a block's bottom a press takes its end: 0.375rem (6 px) of a grid 3rem an hour. */
const edgeMinutes = 7.5

/** Whether `point` is on the bottom edge of the block holding `grabbed`'s end, drawn at least
 *  `shortestBlockMinutes` tall. */
export const isOnBottomEdge = (grabbed: Grabbed, point: GridPoint): boolean => {
  const bottom = Math.max(grabbed.end, grabbed.start + shortestBlockMinutes)
  const at = point.day * minutesPerDay + point.minute
  return at >= bottom - edgeMinutes && at <= bottom
}

/** Where a dragged event lands with the pointer at `point`, the grid holding `days` day columns. The
 *  start (or, by the edge, the end) snaps to 10 minutes once the pointer has moved half a step, so an
 *  event set at 09:05 stays there until it is really moved. A move keeps the length and at least 10
 *  minutes of the event on the grid; a resize stays in the day it was grabbed and keeps 10 minutes. */
export const dragTo = (
  grabbed: Grabbed,
  part: EventPart,
  grabPoint: GridPoint,
  point: GridPoint,
  days: number,
): Readonly<{ start: number; end: number }> => {
  const snapped = (from: number, by: number): number =>
    Math.abs(by) < snapMinutes / 2
      ? from
      : Math.round((from + by) / snapMinutes) * snapMinutes
  const minutes = clampMinute(point.minute) - grabPoint.minute
  if (part === 'edge') {
    return {
      start: grabbed.start,
      end: Math.min(
        Math.max(snapped(grabbed.end, minutes), grabbed.start + snapMinutes),
        days * minutesPerDay,
      ),
    }
  }
  const day = Math.min(Math.max(point.day, 0), days - 1)
  const length = grabbed.end - grabbed.start
  const start = Math.min(
    Math.max(
      snapped(grabbed.start, (day - grabPoint.day) * minutesPerDay + minutes),
      snapMinutes - length,
    ),
    days * minutesPerDay - snapMinutes,
  )
  return { start, end: start + length }
}

/** A new event dragged out from the slot `anchor` to `minute`, in either direction. */
export const createTo = (
  anchor: number,
  minute: number,
): Readonly<{ start: number; end: number }> => {
  const clamped = clampMinute(minute)
  return clamped >= anchor
    ? {
        start: anchor,
        end: Math.min(
          Math.max(
            anchor + snapMinutes,
            Math.ceil(clamped / snapMinutes) * snapMinutes,
          ),
          minutesPerDay,
        ),
      }
    : { start: snapDown(clamped), end: anchor + snapMinutes }
}
