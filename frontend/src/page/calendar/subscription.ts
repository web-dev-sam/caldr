import {
  Duration,
  Effect,
  Equivalence,
  Option,
  Queue,
  Schema,
  Stream,
} from 'effect'
import { AsyncData, Dom, Subscription } from 'foldkit'

import { backPresses, calendarChanges, zoneChanges } from '../../backend'
import { gridScrollerId, locateGridPoint, slotDayAttribute } from './command'
import * as Editor from './editor'
import { holdOpenMillis } from './hold'
import { Message, type Shortcut } from './message'
import {
  ClientPoint,
  Drawer,
  Gesture,
  type Model,
  ScopePrompt,
  Screen,
  Toast,
} from './model'
import {
  draggingPointer,
  isFingerDown,
  isFingerDragging,
  trackedPointer,
} from './pointer'

// SUBSCRIPTION

// NOTE: a hand-rolled table rather than `Dom.streamFromKeyBindings`. The helper matches Shift exactly,
// so Shift+K (or a letter with Shift held) would no longer navigate, and a held arrow would stop
// repeating unless every binding opted in.
const shortcuts: Readonly<Record<string, Shortcut>> = {
  ArrowLeft: 'previous',
  k: 'previous',
  ArrowRight: 'next',
  j: 'next',
  t: 'today',
  d: 'day',
  w: 'week',
  m: 'month',
  n: 'newEvent',
}

/** Typing in a field: its keys are its own. */
const isTypingTarget = (target: EventTarget | null): boolean =>
  target instanceof HTMLElement &&
  (target.isContentEditable ||
    target instanceof HTMLInputElement ||
    target instanceof HTMLTextAreaElement ||
    target instanceof HTMLSelectElement)

/** A shortcut key on its own (no Ctrl, Alt or Meta, which belong to the system), outside fields and
 *  not taken by a control already. Shift is allowed, so Caps Lock does not turn the letters off. */
const shortcutOf = (event: KeyboardEvent): Option.Option<Shortcut> =>
  event.ctrlKey ||
  event.altKey ||
  event.metaKey ||
  event.defaultPrevented ||
  isTypingTarget(event.target)
    ? Option.none()
    : Option.fromNullishOr(
        shortcuts[event.key.length === 1 ? event.key.toLowerCase() : event.key],
      )

/** Phone-narrow: below Tailwind's `sm` breakpoint, where the panel becomes a bottom sheet. */
const narrowScreenQuery = '(max-width: 639px)'

/** Wide: room for the types sidebar beside both the grid and the open panel. */
const wideScreenQuery = '(min-width: 1100px)'

/** Pixels from the time grid's top (below its sticky headers) or bottom edge where a drag scrolls it. */
const edgePixels = 40

/** Pixels a frame the grid scrolls with the pointer at, or past, its edge. */
const edgeSpeed = 12

/** How long a finger rests on the grid before it creates, lifts, or starts opening a day or week. */
const longPressMillis = 400

/** Scrolls the time grid one frame's worth when `clientY` is near its top or bottom edge, faster the
 *  nearer; whether it moved. */
const scrollNearEdge = (clientY: number): boolean => {
  const scroller = document.getElementById(gridScrollerId)
  if (scroller === null) {
    return false
  }
  const { top, bottom } = scroller.getBoundingClientRect()
  const headersBottom =
    scroller.firstElementChild?.getBoundingClientRect().bottom ?? top
  const intoTop = headersBottom + edgePixels - clientY
  const intoBottom = clientY - (bottom - edgePixels)
  const speed =
    intoTop > 0
      ? -edgeSpeed * Math.min(1, intoTop / edgePixels)
      : intoBottom > 0
        ? edgeSpeed * Math.min(1, intoBottom / edgePixels)
        : 0
  const before = scroller.scrollTop
  scroller.scrollTop = before + speed
  return scroller.scrollTop !== before
}

type ReadGestureDependencies = () => Readonly<{
  maybePointerId: Option.Option<number>
  isUnderWay: boolean
  isScrollHeld: boolean
  isContextMenuHeld: boolean
}>

/** The moves of the pointer a gesture tracks, with where on the time grid it is. */
const pointerMoves = (
  readDependencies: ReadGestureDependencies,
): Stream.Stream<Message> =>
  Dom.streamFromEventFilterMap({
    target: document,
    type: 'pointermove',
    filterMapEvent: (event): Option.Option<Message> => {
      if (
        !Option.contains(readDependencies().maybePointerId, event.pointerId)
      ) {
        return Option.none()
      }
      // NOTE: a mouse or pen moving with no button down was let go where no pointerup
      // reached the page (outside the window, say).
      return event.pointerType !== 'touch' && event.buttons === 0
        ? Option.some(Message.CancelledPointer({ pointerId: event.pointerId }))
        : Option.some(
            Message.MovedPointer({
              pointerId: event.pointerId,
              clientX: event.clientX,
              clientY: event.clientY,
              maybePoint: locateGridPoint(event.clientX, event.clientY),
            }),
          )
    },
  })

/** Every pointer let go, or taken over by the browser. */
const pointerReleases = (): Stream.Stream<Message> =>
  Stream.merge(
    Dom.streamFromEventFilterMap({
      target: document,
      type: 'pointerup',
      filterMapEvent: event =>
        Option.some(
          Message.ReleasedPointer({
            pointerId: event.pointerId,
            clientX: event.clientX,
            clientY: event.clientY,
          }),
        ),
    }),
    Dom.streamFromEventFilterMap({
      target: document,
      type: 'pointercancel',
      filterMapEvent: event =>
        Option.some(Message.CancelledPointer({ pointerId: event.pointerId })),
    }),
  )

/** Escape, or the window losing focus, while a gesture is under way. */
const gestureCancels = (
  readDependencies: ReadGestureDependencies,
): Stream.Stream<Message> =>
  Stream.merge(
    Dom.streamFromEventFilterMapPreventDefault({
      target: document,
      type: 'keydown',
      filterMapEvent: event =>
        event.key === 'Escape' && readDependencies().isUnderWay
          ? Option.some(Message.CancelledGesture())
          : Option.none(),
    }),
    Dom.streamFromEventFilterMap({
      target: window,
      type: 'blur',
      filterMapEvent: () =>
        readDependencies().isUnderWay
          ? Option.some(Message.CancelledGesture())
          : Option.none(),
    }),
  )

const droppedAfterSlotTouch = ['mousedown', 'mouseup', 'click'] as const

/** The mouse events and click the browser sends after a finger's press that started on free space
 *  of the time grid are dropped. Emits nothing.
 *  NOTE: a finger's tap there opens a draft as it lifts, and those events arrive after the touch
 *  ends, aimed at whatever is drawn under the finger by then: the bottom sheet, whose control there
 *  (a repeat choice, say) they would press, taking focus from the title. Nothing on the slot layer
 *  takes a click. The touch's end itself is left alone: cancelling it keeps Android from showing the
 *  keyboard for the title. Every press brings its own pointerdown, which arms this for a finger on
 *  the slot layer and disarms it for anything else, so a touch that ended without a click (a
 *  scroll, a hold) never costs a later mouse its click. Plain listeners on the window, in the
 *  capture phase, so the click is stopped before any control's own handler; a keyboard's click
 *  (`detail` 0) always goes through. A finger's tap on the grid therefore moves no focus: the
 *  location field of an open draft holding changes keeps focus and its place suggestions stay open
 *  (its leave handler does not run), which is harmless: they go with the next press elsewhere. */
export const slotTouchMouseEvents: Stream.Stream<never> =
  Stream.callback<never>(() =>
    Effect.acquireRelease(
      Effect.sync(() => {
        let isAfterSlotTouch = false
        const onPointerDown = (event: PointerEvent) => {
          isAfterSlotTouch =
            event.pointerType === 'touch' &&
            event.target instanceof Element &&
            event.target.matches(`[data-${slotDayAttribute}]`)
        }
        const drop = (event: MouseEvent) => {
          if (!isAfterSlotTouch || event.detail === 0) {
            return
          }
          event.preventDefault()
          event.stopImmediatePropagation()
          if (event.type === 'click') {
            isAfterSlotTouch = false
          }
        }
        window.addEventListener('pointerdown', onPointerDown, {
          capture: true,
        })
        for (const type of droppedAfterSlotTouch) {
          window.addEventListener(type, drop, { capture: true })
        }
        return () => {
          window.removeEventListener('pointerdown', onPointerDown, {
            capture: true,
          })
          for (const type of droppedAfterSlotTouch) {
            window.removeEventListener(type, drop, { capture: true })
          }
        }
      }),
      remove => Effect.sync(remove),
    ),
  )

/** The browser's own touch scrolling and long-press menu, kept away while a finger holds them. Emits
 *  nothing. */
const heldDefaults = (
  readDependencies: ReadGestureDependencies,
): Stream.Stream<never> =>
  Stream.merge(
    Dom.streamFromEventFilterMapPreventDefault({
      target: document,
      type: 'touchmove',
      filterMapEvent: event =>
        readDependencies().isScrollHeld ? Option.some(event) : Option.none(),
    }),
    Dom.streamFromEventFilterMapPreventDefault({
      target: document,
      type: 'contextmenu',
      filterMapEvent: event =>
        readDependencies().isContextMenuHeld
          ? Option.some(event)
          : Option.none(),
    }),
  ).pipe(Stream.drain)

/** The keyboard shortcuts, a desktop extra beside the buttons: listened to while the panel and the
 *  types drawer are closed. The press time is read as the key arrives, for the dev timing log. Ctrl+Z
 *  (Cmd+Z) while a delete can be undone, outside fields, whose own undo it is; Escape while the grid
 *  asks which occurrences of a series a change is for.
 *
 *  Gestures on the grid: while a grid is on screen, every pointer let go or taken over by the browser,
 *  the moves of the pointer a gesture follows (with where on the time grid it is), and Escape or the
 *  window losing focus while a gesture is under way. The listeners stay for as long as a grid is on
 *  screen, so a quick click is not let go before they listen. A finger dragging out a new event or a
 *  lifted one keeps the grid from scrolling, and a finger down keeps the long-press menu away. The
 *  mouse events and click that follow a finger's press on free space are dropped, so they cannot
 *  press the bottom sheet a tap there just opened. While dragging, the grid scrolls near its edges.
 *
 *  The window's width: narrow, medium or wide, as the calendar shows and whenever a resize crosses a
 *  line, so an event opened on a narrow one focuses its bottom sheet, and the types sidebar sits
 *  beside the grid where it fits. */
export const subscriptions = Subscription.make<Model, Message>()(entry => ({
  shortcuts: entry(
    { isListening: Schema.Boolean },
    {
      modelToDependencies: model => ({
        isListening:
          Editor.Panel.guards.Closed(model.editor.panel) &&
          Drawer.guards.Closed(model.drawer),
      }),
      dependenciesToStream: ({ isListening }) =>
        Stream.when(
          Dom.streamFromEventFilterMapPreventDefault({
            target: document,
            type: 'keydown',
            filterMapEvent: event =>
              Option.map(shortcutOf(event), shortcut =>
                Message.PressedShortcut({
                  shortcut,
                  pressedAt: performance.now(),
                }),
              ),
          }),
          Effect.sync(() => isListening),
        ),
    },
  ),

  undoShortcut: entry(
    { isUndoable: Schema.Boolean },
    {
      modelToDependencies: model => ({
        isUndoable: Toast.guards.Deleted(model.toast),
      }),
      dependenciesToStream: ({ isUndoable }) =>
        Stream.when(
          Dom.streamFromEventFilterMapPreventDefault({
            target: document,
            type: 'keydown',
            filterMapEvent: event =>
              (event.ctrlKey || event.metaKey) &&
              !event.altKey &&
              !event.shiftKey &&
              event.key.toLowerCase() === 'z' &&
              !isTypingTarget(event.target)
                ? Option.some(Message.PressedUndoShortcut())
                : Option.none(),
          }),
          Effect.sync(() => isUndoable),
        ),
    },
  ),

  scopeEscape: entry(
    { isAsking: Schema.Boolean },
    {
      modelToDependencies: model => ({
        isAsking: !ScopePrompt.guards.None(model.scopePrompt),
      }),
      dependenciesToStream: ({ isAsking }) =>
        Stream.when(
          Dom.streamFromEventFilterMapPreventDefault({
            target: document,
            type: 'keydown',
            filterMapEvent: event =>
              event.key === 'Escape'
                ? Option.some(Message.PressedScopeEscape())
                : Option.none(),
          }),
          Effect.sync(() => isAsking),
        ),
    },
  ),

  longPress: entry(
    { maybePressedAt: Schema.Option(Schema.Number) },
    {
      modelToDependencies: model => ({
        maybePressedAt: Gesture.guards.Holding(model.gesture)
          ? Option.some(model.gesture.pressedAt)
          : Option.none(),
      }),
      dependenciesToStream: ({ maybePressedAt }) =>
        Option.match(maybePressedAt, {
          onNone: () => Stream.empty,
          onSome: pressedAt =>
            Stream.fromEffect(
              Effect.sleep(Duration.millis(longPressMillis)).pipe(
                Effect.as(Message.ReachedLongPress({ pressedAt })),
              ),
            ),
        }),
    },
  ),

  holdOpen: entry(
    { maybePressedAt: Schema.Option(Schema.Number) },
    {
      modelToDependencies: model => ({
        maybePressedAt: Gesture.guards.Opening(model.gesture)
          ? Option.some(model.gesture.pressedAt)
          : Option.none(),
      }),
      dependenciesToStream: ({ maybePressedAt }) =>
        Option.match(maybePressedAt, {
          onNone: () => Stream.empty,
          onSome: pressedAt =>
            Stream.fromEffect(
              Effect.sleep(Duration.millis(holdOpenMillis)).pipe(
                Effect.as(Message.ReachedHoldOpen({ pressedAt })),
              ),
            ),
        }),
    },
  ),

  gesture: entry(
    {
      isGridShown: Schema.Boolean,
      maybePointerId: Schema.Option(Schema.Number),
      isUnderWay: Schema.Boolean,
      isScrollHeld: Schema.Boolean,
      isContextMenuHeld: Schema.Boolean,
    },
    {
      modelToDependencies: model => ({
        isGridShown: Option.isSome(AsyncData.getData(model.grid)),
        maybePointerId: trackedPointer(model.gesture),
        isUnderWay: !Gesture.guards.Idle(model.gesture),
        isScrollHeld: isFingerDragging(model.gesture),
        isContextMenuHeld: isFingerDown(model.gesture),
      }),
      keepAliveEquivalence: Equivalence.Struct({
        isGridShown: Equivalence.Boolean,
      }),
      dependenciesToStream: ({ isGridShown }, readDependencies) =>
        Stream.when(
          Stream.mergeAll(
            [
              pointerMoves(readDependencies),
              pointerReleases(),
              gestureCancels(readDependencies),
              heldDefaults(readDependencies),
              slotTouchMouseEvents,
            ],
            { concurrency: 'unbounded' },
          ),
          Effect.sync(() => isGridShown),
        ),
    },
  ),

  autoScroll: entry(
    { maybePointer: Schema.Option(ClientPoint) },
    {
      modelToDependencies: model => ({
        maybePointer: draggingPointer(model.gesture),
      }),
      keepAliveEquivalence: Equivalence.mapInput(
        Equivalence.Boolean,
        ({ maybePointer }) => Option.isSome(maybePointer),
      ),
      dependenciesToStream: ({ maybePointer }, readDependencies) =>
        Stream.when(
          Stream.callback<Message>(queue =>
            Effect.acquireRelease(
              Effect.sync(() => {
                const frame = { id: 0 }
                const scrollFrame = () => {
                  Option.match(readDependencies().maybePointer, {
                    onNone: () => {},
                    onSome: ({ x, y }) => {
                      if (scrollNearEdge(y)) {
                        Queue.offerUnsafe(
                          queue,
                          Message.AutoScrolledGrid({
                            maybePoint: locateGridPoint(x, y),
                          }),
                        )
                      }
                    },
                  })
                  frame.id = requestAnimationFrame(scrollFrame)
                }
                frame.id = requestAnimationFrame(scrollFrame)
                return frame
              }),
              frame => Effect.sync(() => cancelAnimationFrame(frame.id)),
            ).pipe(Effect.flatMap(() => Effect.never)),
          ),
          Effect.sync(() => Option.isSome(maybePointer)),
        ),
    },
  ),

  // NOTE: the WebView neither resizes the page for the on-screen keyboard nor reports it in
  // `env(keyboard-inset-height)`; only the visual viewport shrinks, so that is what is measured. A
  // closed panel resets it, so the next one does not open raised by a keyboard long gone.
  keyboardInset: entry(
    { isPanelOpen: Schema.Boolean },
    {
      modelToDependencies: model => ({
        isPanelOpen: Editor.Panel.guards.Open(model.editor.panel),
      }),
      dependenciesToStream: ({ isPanelOpen }) =>
        Option.match(
          Option.filter(
            Option.fromNullishOr(window.visualViewport),
            () => isPanelOpen,
          ),
          {
            onNone: () => Stream.succeed(0),
            onSome: viewport =>
              Stream.concat(
                Stream.sync(() => keyboardInsetOf(viewport)),
                Stream.mergeAll(
                  [
                    Dom.streamFromEvent({
                      target: viewport,
                      type: 'resize',
                      mapEvent: () => keyboardInsetOf(viewport),
                    }),
                    Dom.streamFromEvent({
                      target: viewport,
                      type: 'scroll',
                      mapEvent: () => keyboardInsetOf(viewport),
                    }),
                  ],
                  { concurrency: 'unbounded' },
                ),
              ).pipe(Stream.changes),
          },
        ).pipe(
          Stream.map(keyboardInset =>
            Message.ChangedKeyboardInset({ keyboardInset }),
          ),
        ),
    },
  ),

  screen: Subscription.persistentEntry(
    Stream.zipLatestWith(
      Dom.streamFromMediaQuery({
        query: narrowScreenQuery,
        mapMatches: isNarrow => isNarrow,
      }),
      Dom.streamFromMediaQuery({
        query: wideScreenQuery,
        mapMatches: isWide => isWide,
      }),
      (isNarrow, isWide) =>
        Message.ChangedScreen({
          screen: isNarrow
            ? Screen.Narrow()
            : isWide
              ? Screen.Wide()
              : Screen.Medium(),
        }),
    ),
  ),

  // NOTE: listening takes Back over from the WebView, so only while something is open to put away;
  // otherwise Back goes back in the history, or sends caldr to the background.
  back: entry(
    { isListening: Schema.Boolean },
    {
      modelToDependencies: model => ({
        isListening:
          Drawer.guards.Open(model.drawer) ||
          Editor.Panel.guards.Open(model.editor.panel) ||
          !ScopePrompt.guards.None(model.scopePrompt),
      }),
      dependenciesToStream: ({ isListening }) =>
        Stream.when(
          Stream.map(backPresses, () => Message.PressedBack()),
          Effect.sync(() => isListening),
        ),
    },
  ),
}))

/** The pixels of the window's bottom below the visual viewport: the keyboard's, unless the page has
 *  been panned down to look under it. */
const keyboardInsetOf = (viewport: VisualViewport): number =>
  Math.max(
    0,
    Math.round(
      window.innerHeight -
        viewport.offsetTop -
        viewport.height * viewport.scale,
    ),
  )

/** What another device changed and a new zone, heard on every page, so the calendar is current when
 *  it shows. */
export const documentSubscriptions = Subscription.make<Model, Message>()(
  () => ({
    calendarChanges: Subscription.persistentEntry(
      calendarChanges.pipe(
        Stream.map(() => Message.ChangedCalendarElsewhere()),
      ),
    ),
    zoneChanges: Subscription.persistentEntry(
      zoneChanges.pipe(Stream.map(clock => Message.ChangedZone({ clock }))),
    ),
  }),
)
