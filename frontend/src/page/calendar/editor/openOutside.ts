import { Option } from 'effect'
import { type Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import { type Cases, type PanelReturn, type UpdateReturn } from './cases'
import { OpenLink, OpenPlace } from './command'
import { type Message } from './message'
import { type Model, type Open, type OpenRefusal } from './model'
import { whenOpen } from './panel'

const refuseOpen = (model: Model, refusal: OpenRefusal): PanelReturn =>
  whenOpen(model, open => ({
    model: modifyFields(model, {
      panel: () =>
        modifyFields(open, { maybeOpenRefusal: () => Option.some(refusal) }),
    }),
  }))

/** Asks the system to open something, a refusal shown for an earlier one gone. */
const openOutside = (
  model: Model,
  command: (
    open: Open,
  ) => NonNullable<Update.Return<Model, Message>['commands']>,
): UpdateReturn =>
  whenOpen(model, open => ({
    model: modifyFields(model, {
      panel: () =>
        modifyFields(open, { maybeOpenRefusal: () => Option.none() }),
    }),
    commands: command(open),
  }))

/** The place in the system's maps and the description's links in the browser or mail app. */
export const openOutsideCases = (model: Model) =>
  ({
    ClickedOpenPlace: () =>
      openOutside(model, open => [
        OpenPlace({
          place: Option.match(open.fields.maybeLatLon, {
            onNone: () => ({ label: open.fields.location }),
            onSome: latLon => ({ label: open.fields.location, latLon }),
          }),
        }),
      ]),
    SucceededOpenPlace: () => ({ model }),
    FailedOpenPlace: ({ reason }) => refuseOpen(model, { of: 'place', reason }),
    ClickedLink: ({ url }) => openOutside(model, () => [OpenLink({ url })]),
    SucceededOpenLink: () => ({ model }),
    FailedOpenLink: ({ reason }) => refuseOpen(model, { of: 'link', reason }),
  }) satisfies Partial<Cases>
