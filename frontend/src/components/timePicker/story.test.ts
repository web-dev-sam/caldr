import {
  Command,
  expectNoOutMessage,
  expectOutMessage,
  given,
  message,
  model,
  story,
} from 'foldkit/story'
import { describe, expect, test } from 'vitest'

import { FocusField, ScrollColumn } from './command'
import { Message, OutMessage } from './message'
import { type Dial, Model, idle } from './model'
import { update } from './update'

const clock: Dial = { kind: 'clock', grain: 10 }
const quarters: Dial = { kind: 'clock', grain: 15 }
const length: Dial = { kind: 'length', grain: 10 }

const picking = (dial: Dial, hour: number, minute: number) =>
  Model.Picking({ fieldId: 'start', dial, hour, minute })

const scrolled = [ScrollColumn, Message.CompletedScrollColumn()] as const

describe('update', () => {
  test('a tap on a field opens its columns on what it holds, the minutes rounded down, and scrolls them there', () => {
    story(
      update,
      given(idle),
      message(
        Message.TappedField({ fieldId: 'start', dial: quarters, text: '9:20' }),
      ),
      model(model => expect(model).toEqual(picking(quarters, 9, 15))),
      Command.expectExact(
        ScrollColumn({
          fieldId: 'start',
          column: 'hour',
          index: 9,
          isSmooth: false,
        }),
        ScrollColumn({
          fieldId: 'start',
          column: 'minute',
          index: 1,
          isSmooth: false,
        }),
      ),
      expectNoOutMessage(),
      Command.resolveAll(scrolled, scrolled),
    )
  })

  test('a length opens on its hours and minutes, a day or more on the last hour', () => {
    story(
      update,
      given(idle),
      message(
        Message.TappedField({ fieldId: 'start', dial: length, text: '90' }),
      ),
      model(model => expect(model).toEqual(picking(length, 1, 30))),
      Command.resolveAll(scrolled, scrolled),
    )
    story(
      update,
      given(idle),
      message(
        Message.TappedField({ fieldId: 'start', dial: length, text: '1500' }),
      ),
      model(model => expect(model).toEqual(picking(length, 23, 0))),
      Command.resolveAll(scrolled, scrolled),
    )
  })

  test('a column coming to rest on a new row gives the field its text; resting where it was gives nothing', () => {
    story(
      update,
      given(picking(clock, 9, 0)),
      message(Message.SettledColumn({ column: 'minute', index: 3 })),
      expectOutMessage(
        OutMessage.PickedTime({ fieldId: 'start', text: '09:30' }),
      ),
      Command.expectNone(),
    )
    story(
      update,
      given(picking(length, 1, 30)),
      message(Message.SettledColumn({ column: 'hour', index: 2 })),
      expectOutMessage(
        OutMessage.PickedTime({ fieldId: 'start', text: '150' }),
      ),
    )
    story(
      update,
      given(picking(clock, 9, 0)),
      message(Message.SettledColumn({ column: 'hour', index: 9 })),
      expectNoOutMessage(),
    )
  })

  test('a tapped row sets the field even where the column stands, and glides there', () => {
    story(
      update,
      given(picking(clock, 9, 0)),
      message(Message.ClickedOption({ column: 'minute', index: 0 })),
      expectOutMessage(
        OutMessage.PickedTime({ fieldId: 'start', text: '09:00' }),
      ),
      Command.expectExact(
        ScrollColumn({
          fieldId: 'start',
          column: 'minute',
          index: 0,
          isSmooth: true,
        }),
      ),
      Command.resolveAll(scrolled),
    )
  })

  test('"Type" swaps the columns for the keyboard, and a tap on the typed field keeps it', () => {
    story(
      update,
      given(picking(clock, 9, 0)),
      message(Message.ClickedType()),
      model(model => expect(model).toEqual(Model.Typing({ fieldId: 'start' }))),
      Command.expectExact(FocusField({ fieldId: 'start' })),
      Command.resolve(FocusField, Message.CompletedFocusField()),
      message(
        Message.TappedField({ fieldId: 'start', dial: clock, text: '09:00' }),
      ),
      model(model => expect(model).toEqual(Model.Typing({ fieldId: 'start' }))),
    )
  })
})
