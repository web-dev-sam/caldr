// An `update` spreads its concerns' handler records into one `Message.match`, which keeps it exhaustive
// but lets a later record silently replace an earlier one's handler for the same Message. These types
// make that a compile error naming the Message.

type KeysOf<Record> = Record extends object ? keyof Record : never

/** The Messages that two or more of `Records` handle. */
export type HandledTwice<Records extends ReadonlyArray<object>> =
  Records extends readonly [
    infer Head,
    ...infer Tail extends ReadonlyArray<object>,
  ]
    ? (keyof Head & KeysOf<Tail[number]>) | HandledTwice<Tail>
    : never

/** Compiles only when `Messages` is empty. */
export type ExpectNone<Messages extends never> = Messages
