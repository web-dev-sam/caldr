import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest'

import { listenForPressesOnDown } from './pressOnDown'

// NOTE: the browser's own sequence, on real elements: Scene runs a view's handlers one at a time and
// knows nothing of the click a press ends in, which is what this listener swallows.

let removeListener = (): void => undefined
let sent: Array<string> = []

const control = (name: string, isMarked: boolean): HTMLButtonElement => {
  const element = document.createElement('button')
  element.textContent = name
  if (isMarked) {
    element.dataset['press'] = 'down'
  }
  element.addEventListener('click', () => sent.push(name))
  document.body.append(element)
  return element
}

const pointerDown = (
  target: Element,
  options: Readonly<{ pointerType?: string; shiftKey?: boolean }> = {},
) =>
  target.dispatchEvent(
    new PointerEvent('pointerdown', {
      bubbles: true,
      button: 0,
      pointerType: options.pointerType ?? 'mouse',
      shiftKey: options.shiftKey ?? false,
    }),
  )

/** The click a pointer's press ends in: `detail` counts the clicks, at least 1. */
const pointerClick = (target: Element) =>
  target.dispatchEvent(
    new MouseEvent('click', { bubbles: true, cancelable: true, detail: 1 }),
  )

const nextTask = () => vi.advanceTimersByTime(0)

beforeEach(() => {
  vi.useFakeTimers()
  sent = []
  removeListener = listenForPressesOnDown(window)
})

afterEach(() => {
  removeListener()
  document.body.replaceChildren()
  vi.useRealTimers()
})

describe('presses on down', () => {
  test("a mouse's press sends at once, and the click it ends in sends nothing more", () => {
    const next = control('Next week', true)
    pointerDown(next)
    nextTask()
    expect(sent).toEqual(['Next week'])
    pointerClick(next)
    expect(sent).toEqual(['Next week'])
  })

  test('the click is swallowed wherever the button comes up, and only that one', () => {
    const next = control('Next week', true)
    const elsewhere = control('Elsewhere', false)
    pointerDown(next)
    nextTask()
    pointerClick(elsewhere)
    expect(sent).toEqual(['Next week'])
    pointerDown(elsewhere)
    pointerClick(elsewhere)
    expect(sent).toEqual(['Next week', 'Elsewhere'])
  })

  test('the keyboard still clicks, also after a press dragged away from its control', () => {
    const next = control('Next week', true)
    next.click()
    expect(sent).toEqual(['Next week'])
    pointerDown(next)
    nextTask()
    next.click()
    expect(sent).toEqual(['Next week', 'Next week', 'Next week'])
  })

  test("a finger's or a pen's press sends nothing until the click", () => {
    const next = control('Next week', true)
    pointerDown(next, { pointerType: 'touch' })
    nextTask()
    expect(sent).toEqual([])
    pointerClick(next)
    expect(sent).toEqual(['Next week'])
    pointerDown(next, { pointerType: 'pen' })
    nextTask()
    pointerClick(next)
    expect(sent).toEqual(['Next week', 'Next week'])
  })

  test('a press with a modifier key waits for the click', () => {
    const next = control('Next week', true)
    pointerDown(next, { shiftKey: true })
    nextTask()
    expect(sent).toEqual([])
    pointerClick(next)
    expect(sent).toEqual(['Next week'])
  })

  test('an unmarked control, Delete, ignores the press and acts on the click', () => {
    const remove = control('Delete', false)
    pointerDown(remove)
    nextTask()
    expect(sent).toEqual([])
    pointerClick(remove)
    expect(sent).toEqual(['Delete'])
  })

  test("a press on a marked control's content presses the control; a disabled one does nothing", () => {
    const next = control('', true)
    const glyph = document.createElement('span')
    next.append(glyph)
    pointerDown(glyph)
    nextTask()
    expect(sent).toEqual([''])
    const off = control('Off', true)
    off.disabled = true
    pointerDown(off)
    nextTask()
    expect(sent).toEqual([''])
  })

  test("a marked label chooses its radio on the press, and the click doesn't choose it again", () => {
    const label = document.createElement('label')
    label.dataset['press'] = 'down'
    const radio = document.createElement('input')
    radio.type = 'radio'
    radio.addEventListener('change', () => sent.push('chose'))
    label.append(radio, 'Week')
    document.body.append(label)
    pointerDown(label)
    nextTask()
    expect(radio.checked).toBe(true)
    pointerClick(label)
    expect(radio.checked).toBe(true)
    expect(sent).toEqual(['chose'])
  })

  test('a checkbox in a marked label toggles once: on the press, not again at the click', () => {
    const label = document.createElement('label')
    label.dataset['press'] = 'down'
    const checkbox = document.createElement('input')
    checkbox.type = 'checkbox'
    checkbox.addEventListener('click', () => sent.push('toggled'))
    label.append(checkbox, 'All day')
    document.body.append(label)
    pointerDown(label)
    nextTask()
    expect(checkbox.checked).toBe(true)
    pointerClick(label)
    expect(checkbox.checked).toBe(true)
    expect(sent).toEqual(['toggled'])
  })

  test("a marked press whose click never comes leaves the next press's click alone", () => {
    const next = control('Next week', true)
    const remove = control('Delete', false)
    pointerDown(next)
    nextTask()
    pointerDown(remove)
    pointerClick(remove)
    expect(sent).toEqual(['Next week', 'Delete'])
  })

  test('a control unmarked before its press acts is not clicked, and its click acts as usual', () => {
    const pair = control('Pair a device', true)
    pointerDown(pair)
    delete pair.dataset['press']
    nextTask()
    expect(sent).toEqual([])
    pointerClick(pair)
    expect(sent).toEqual(['Pair a device'])
  })
})
