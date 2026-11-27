/** Numbering for requests whose answers can arrive out of order: grid loads, previews, place searches,
 *  saves and drops. A Model keeps the latest number handed out; each request carries its own number
 *  and its answer brings it back, so the answer to the latest request is told apart from one overtaken
 *  since and, as numbers never repeat, an answer finds the record of its own request by its number. */

/** The latest number before any request. */
export const none = 0

/** The number for a new request. Kept as the latest, it makes every answer still on its way stale;
 *  kept with no request sent, it only does that. */
export const next = (latest: number): number => latest + 1

/** Whether the answer numbered `request` answers the latest request. */
export const isLatest = (latest: number, request: number): boolean =>
  request === latest
