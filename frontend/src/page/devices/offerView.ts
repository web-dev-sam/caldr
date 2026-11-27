import { Option } from 'effect'
import { type Html, type HtmlBuilder } from 'foldkit/html'

import { button } from '@/components/ui/button'

import { type PairingOffer } from '../../backend'
import { stopPairingButtonId } from './command'
import { Message } from './message'
import { countdownText } from './status'

/** The code shown large, to type on another computer, its countdown and Stop; beside it on a wide
 *  window (below it on a narrow one) the QR code with the same pairing, for a phone to scan. */
// NOTE: the QR code is Rust's SVG drawn as an image, so nothing in it runs or joins the page.
export const offerView = (
  offer: PairingOffer,
  maybeNow: Option.Option<number>,
  h: HtmlBuilder<Message>,
): Html =>
  h.div(
    [
      h.Role('group'),
      h.AriaLabel('Pairing code'),
      h.Class(
        'flex flex-col gap-4 rounded-md border border-border p-4 sm:flex-row sm:items-center sm:justify-between',
      ),
    ],
    [
      h.div(
        [h.Class('flex flex-col gap-2')],
        [
          h.p(
            [
              h.Class(
                'text-3xl font-semibold tracking-wider tabular-nums select-all',
              ),
            ],
            [offer.code],
          ),
          h.p(
            [h.Class('text-sm text-muted-foreground tabular-nums')],
            [
              Option.match(maybeNow, {
                onNone: () => 'Open for 5 minutes',
                onSome: now =>
                  `Closes in ${countdownText(offer.closesAt, now)}`,
              }),
            ],
          ),
          button(
            {
              onClick: Message.ClickedStopPairing(),
              variant: 'outline',
              size: 'sm',
              className: 'self-start',
              attributes: [
                h.Id(stopPairingButtonId),
                h.AriaKeyshortcuts('Escape'),
                h.Title('Stop (Esc)'),
              ],
            },
            'Stop',
            h,
          ),
        ],
      ),
      h.img([
        h.Src(
          `data:image/svg+xml;charset=utf-8,${encodeURIComponent(offer.qr)}`,
        ),
        h.Alt('QR code of this pairing, for a phone to scan'),
        h.Class('size-44 self-center rounded-md bg-white p-2 sm:self-auto'),
      ]),
    ],
  )
