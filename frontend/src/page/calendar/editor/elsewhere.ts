import { Equal } from 'effect'
import { type Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import { type Occurrence } from '../../../backend'
import { isSameOccurrence } from '../series'
import { FocusPanelControl, saveButtonId } from './command'
import { edit } from './fields'
import { type Message } from './message'
import { type Fields, type Model, Panel, Saving, Target } from './model'
import { fieldsOf } from './open'

/** Another device changed the saved occurrence open in the panel to `occurrence`, wherever it is
 *  now. The panel takes it as what it opened with; a field edited here keeps the edit, every other
 *  field follows (the date of a moved event too), as after a drag. A save then sends only the edits,
 *  so it keeps the other device's changes. An occurrence back unchanged after a delete (undone
 *  there) is no longer said to be deleted. A "which occurrences?" asked about the old values goes,
 *  and focus with it to Save. */
export const followElsewhere = (
  model: Model,
  occurrence: Occurrence,
  homeZone: string,
): Update.Return<Model, Message> => {
  const { panel } = model
  if (
    !Panel.guards.Open(panel) ||
    !Target.guards.Existing(panel.target) ||
    !isSameOccurrence(panel.target.occurrence, occurrence)
  ) {
    return { model }
  }
  const { original } = panel.target
  const fresh = fieldsOf(occurrence, homeZone)
  const isChanged = !Equal.equals(original, fresh)
  const retargeted = modifyFields(model, {
    panel: () =>
      modifyFields(panel, {
        target: () => Target.Existing({ occurrence, original: fresh }),
        elsewhere: elsewhere =>
          isChanged
            ? 'changed'
            : elsewhere === 'deleted'
              ? 'unchanged'
              : elsewhere,
      }),
  })
  if (!isChanged) {
    return { model: retargeted }
  }
  const follow =
    <Key extends keyof Fields>(key: Key) =>
    (value: Fields[Key]): Fields[Key] =>
      Equal.equals(value, original[key]) ? fresh[key] : value
  const followed = edit(retargeted, {
    title: follow('title'),
    maybeTypeId: follow('maybeTypeId'),
    kind: follow('kind'),
    date: follow('date'),
    time: follow('time'),
    duration: follow('duration'),
    days: follow('days'),
    zone: follow('zone'),
    location: follow('location'),
    maybeLatLon: follow('maybeLatLon'),
    description: follow('description'),
    completable: follow('completable'),
    repeat: follow('repeat'),
    reminder: follow('reminder'),
    maybeSeriesStart: follow('maybeSeriesStart'),
  })
  return Saving.guards.Choosing(panel.saving)
    ? {
        model: followed.model,
        commands: [
          ...(followed.commands ?? []),
          FocusPanelControl({ elementId: saveButtonId }),
        ],
      }
    : followed
}

/** Another device deleted the saved occurrence open in the panel (the event, or this occurrence of
 *  its series). The panel stays as it is, edits and all, and says so. */
export const deletedElsewhere = (model: Model): Model => {
  const { panel } = model
  return Panel.guards.Open(panel) && Target.guards.Existing(panel.target)
    ? modifyFields(model, {
        panel: () => modifyFields(panel, { elsewhere: () => 'deleted' }),
      })
    : model
}
