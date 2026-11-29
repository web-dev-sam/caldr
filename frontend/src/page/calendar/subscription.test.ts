import { Effect, Fiber, Stream } from 'effect'
import { afterEach, describe, expect, test } from 'vitest'

import { slotTouchMouseEvents } from './subscription'

/** Listens with `slotTouchMouseEvents` while `run` dispatches. */
const listening = async (run: () => void) => {
  const fiber = Effect.runFork(Stream.runDrain(slotTouchMouseEvents))
  await Effect.runPromise(Effect.yieldNow)
  run()
  await Effect.runPromise(Fiber.interrupt(fiber))
}

const press = (target: Element, pointerType: 'touch' | 'mouse') =>
  target.dispatchEvent(
    new PointerEvent('pointerdown', { bubbles: true, pointerType }),
  )

/** Dispatches a mouse event of `type` on `target`: whether it was cancelled and reached the target. */
const mouse = (
  target: Element,
  type: string,
  detail = 1,
): Readonly<{ isCancelled: boolean; isReached: boolean }> => {
  let isReached = false
  const reach = () => {
    isReached = true
  }
  target.addEventListener(type, reach)
  const event = new MouseEvent(type, {
    bubbles: true,
    cancelable: true,
    detail,
  })
  target.dispatchEvent(event)
  target.removeEventListener(type, reach)
  return { isCancelled: event.defaultPrevented, isReached }
}

const dropped = { isCancelled: true, isReached: false }
const passed = { isCancelled: false, isReached: true }

const slotAndControl = () => {
  const slot = document.createElement('div')
  slot.setAttribute('data-slot-day', '0')
  const control = document.createElement('label')
  document.body.append(slot, control)
  return { slot, control }
}

afterEach(() => {
  document.body.replaceChildren()
})

describe("a finger's press on free space of the time grid", () => {
  test('drops the mouse events and click that follow it, wherever they land, then lets clicks through', async () => {
    const { slot, control } = slotAndControl()
    const seen: Array<unknown> = []
    await listening(() => {
      press(slot, 'touch')
      seen.push(mouse(control, 'mousedown'))
      seen.push(mouse(control, 'mouseup'))
      seen.push(mouse(control, 'click', 0))
      seen.push(mouse(control, 'click'))
      seen.push(mouse(control, 'click'))
    })
    expect(seen).toEqual([dropped, dropped, passed, dropped, passed])
  })

  test('that ends without a click (a scroll, a hold) costs a mouse pressing next nothing', async () => {
    const { slot, control } = slotAndControl()
    const seen: Array<unknown> = []
    await listening(() => {
      press(slot, 'touch')
      press(control, 'mouse')
      seen.push(mouse(control, 'mousedown'))
      seen.push(mouse(control, 'click'))
    })
    expect(seen).toEqual([passed, passed])
  })

  test('followed by a touch elsewhere leaves that touch its click', async () => {
    const { slot, control } = slotAndControl()
    const seen: Array<unknown> = []
    await listening(() => {
      press(slot, 'touch')
      press(control, 'touch')
      seen.push(mouse(control, 'mousedown'))
      seen.push(mouse(control, 'click'))
    })
    expect(seen).toEqual([passed, passed])
  })

  test("a mouse's press on free space keeps its click", async () => {
    const { slot } = slotAndControl()
    const seen: Array<unknown> = []
    await listening(() => {
      press(slot, 'mouse')
      seen.push(mouse(slot, 'click'))
    })
    expect(seen).toEqual([passed])
  })
})
