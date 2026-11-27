import { Array, String, pipe } from 'effect'

/** A web or email address in a description: as written, and the link that opens it. */
export type Link = Readonly<{ text: string; url: string }>

const addressPattern =
  /\bhttps?:\/\/[^\s<>"]+|\bmailto:[^\s<>"]+|[\w.+-]+@[\w-]+(?:\.[\w-]+)+/giu

const closingPunctuation = '.,;:!?\'")]}'

/** An address without the punctuation of the sentence around it: "(see https://a.org/x)." ends at
 *  `x`, while a closing bracket the address opened stays (`…/wiki/Foo_(bar)`). */
const withoutTrailingPunctuation = (text: string): string => {
  const last = text.slice(-1)
  const isOwnBracket =
    last === ')' && text.split('(').length >= text.split(')').length
  return last !== '' && closingPunctuation.includes(last) && !isOwnBracket
    ? withoutTrailingPunctuation(text.slice(0, -1))
    : text
}

/** The web and email addresses in `text`, in order, each once. A bare email address opens as
 *  `mailto:`. Only `http`, `https` and `mailto` are found: Rust opens nothing else. */
export const linksIn = (text: string): ReadonlyArray<Link> =>
  pipe(
    Array.fromIterable(text.matchAll(addressPattern)),
    Array.map(([match]) => withoutTrailingPunctuation(match)),
    Array.filter(String.isNonEmpty),
    Array.map(address => ({
      text: address,
      url: /^(?:https?|mailto):/iu.test(address)
        ? address
        : `mailto:${address}`,
    })),
    Array.dedupeWith((left, right) => left.url === right.url),
  )
