import { Effect, Option, Schema, Stream } from 'effect'
import { Dom, Subscription } from 'foldkit'

import * as Editor from './editor'
import { Message, type Shortcut } from './message'
import { Drawer, type Model } from './model'

// SUBSCRIPTION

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

/** The keyboard shortcuts, a desktop extra beside the buttons: listened to while the panel and the
 *  types drawer are closed. The press time is read as the key arrives, for the dev timing log. */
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
}))
