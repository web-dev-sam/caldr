import { type Attribute, type HtmlBuilder } from 'foldkit/html'

// NOTE: the rule. A mouse acts on a marked control as its main button goes down, for a quicker feel;
// only a control whose accidental press one more click undoes is marked (navigation, a drawer, a
// disclosure, an event's panel, a choice among options, a switch). Everything else, and every
// control that saves, deletes, sends or cancels something, keeps acting on the click, which a press
// can still be taken back from by moving away before letting go. A finger or a pen always waits for
// the click: a touch that starts a scroll must not act.

const pressAttribute = 'press'
const pressSelector = `[data-${pressAttribute}="down"]`

/** Marks a control a mouse acts on as its button goes down rather than at the click that follows.
 *  The control keeps its click handler: the keyboard, a screen reader, a finger and a pen still go
 *  through it. `listenForPressesOnDown` does the rest. */
export const pressOnDown = <Message>(
  h: HtmlBuilder<Message>,
): Attribute<Message> => h.DataAttribute(pressAttribute, 'down')

/** Marked, and taking presses: neither disabled nor `aria-disabled`. */
const isPressable = (element: Element): boolean =>
  element.matches(pressSelector) &&
  !element.matches(':disabled, [aria-disabled="true"]')

/** Clicks a marked control as a plain press of a mouse's main button goes down, and swallows the
 *  click that press ends in, so the control's Message is sent once. Installed once, at start; returns
 *  the removal.
 *  NOTE: a listener on the window rather than an `OnPointerDown` on each control: Foldkit's `OnClick`
 *  never sees the event, so only the browser's own click can be swallowed, and only here, in the
 *  capture phase, before the control's handler and Foldkit's link routing. The control's click runs
 *  a task later, after the press has moved focus as a click's press would. */
export const listenForPressesOnDown = (target: Window): (() => void) => {
  let isClickSwallowed = false
  let isClicking = false

  const onPointerDown = (event: PointerEvent) => {
    const isPlainMousePress =
      event.pointerType === 'mouse' &&
      event.button === 0 &&
      !event.shiftKey &&
      !event.ctrlKey &&
      !event.altKey &&
      !event.metaKey
    const marked =
      isPlainMousePress && event.target instanceof Element
        ? event.target.closest(pressSelector)
        : null
    const control =
      marked instanceof HTMLElement && isPressable(marked) ? marked : undefined
    isClickSwallowed = control !== undefined
    if (control !== undefined) {
      // NOTE: the view may have changed in between: a control gone, unmarked or disabled is not
      // clicked, and the click the press ends in then acts as usual.
      target.setTimeout(() => {
        if (!control.isConnected || !isPressable(control)) {
          isClickSwallowed = false
          return
        }
        isClicking = true
        try {
          control.click()
        } finally {
          isClicking = false
        }
      }, 0)
    }
  }

  // NOTE: a click with a `detail` of 0 is the keyboard's (Enter or Space) or our own; only a pointer's
  // click, the one the press ends in, is swallowed, wherever the button came up.
  const onClick = (event: MouseEvent) => {
    if (isClicking || !isClickSwallowed || event.detail === 0) {
      return
    }
    isClickSwallowed = false
    event.preventDefault()
    event.stopImmediatePropagation()
  }

  target.addEventListener('pointerdown', onPointerDown, { capture: true })
  target.addEventListener('click', onClick, { capture: true })
  return () => {
    target.removeEventListener('pointerdown', onPointerDown, { capture: true })
    target.removeEventListener('click', onClick, { capture: true })
  }
}
