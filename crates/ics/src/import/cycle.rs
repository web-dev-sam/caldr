//! Cycles caldr exported as one series per part, put back together as one event.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use caldr_core::{End, Freq, Repeat, Rule, Zones};
use jiff::Span;

use super::{Built, ImportedEvent, Importer, Who};
use crate::Event as IcsEvent;
use crate::caldr::{CYCLE, SERIES, key_of, on_date, parse_pattern};

/// A part of a cycle caldr exported, read from its `X-CALDR-*` properties.
#[derive(Clone)]
pub(super) struct CycleTag {
    base: String,
    position: u32,
    pattern: Vec<bool>,
}

impl<Z: Zones + ?Sized> Importer<'_, Z> {
    pub(super) fn cycle_tag(&mut self, who: &Who, ev: &IcsEvent) -> Option<CycleTag> {
        let property = |name| ev.caldr.iter().find(|p| p.name == name);
        let (series, cycle) = (property(SERIES)?, property(CYCLE)?);
        let tag = cycle.value.split_once('/').and_then(|(position, pattern)| {
            let position: u32 = position.parse().ok()?;
            let pattern = parse_pattern(pattern)?;
            pattern
                .get(usize::try_from(position).ok()?)
                .copied()?
                .then(|| CycleTag {
                    base: series.value.clone(),
                    position,
                    pattern,
                })
        });
        if tag.is_none() {
            self.note(
                who,
                CYCLE,
                "it is not a pattern caldr wrote; the event was imported as it repeats",
            );
        }
        tag
    }

    /// Puts the parts of each cycle caldr exported back together as one event under the uid they
    /// came from; parts changed elsewhere stay separate series.
    pub(super) fn regroup_cycles(&mut self, built: Vec<Built>) -> Vec<ImportedEvent> {
        let mut bases: Vec<(String, Vec<usize>)> = Vec::new();
        let mut index: HashMap<String, usize> = HashMap::new();
        for (at, part) in built.iter().enumerate() {
            if let Some(tag) = &part.cycle {
                let slot = *index.entry(tag.base.clone()).or_insert_with(|| {
                    bases.push((tag.base.clone(), Vec::new()));
                    bases.len() - 1
                });
                bases[slot].1.push(at);
            }
        }
        let (events, tags): (Vec<_>, Vec<_>) = built
            .into_iter()
            .map(|part| (Some(part.event), part.cycle))
            .unzip();
        let mut events: Vec<Option<ImportedEvent>> = events;
        for (base, parts) in bases {
            let members: Vec<(&CycleTag, &ImportedEvent)> = parts
                .iter()
                .filter_map(|&at| Some((tags[at].as_ref()?, events[at].as_ref()?)))
                .collect();
            if let Some(merged) = merge_cycle(&base, &members) {
                for &at in &parts {
                    events[at] = None;
                }
                events[parts[0]] = Some(merged);
            } else {
                let who = Who {
                    uid: Some(base),
                    summary: members.first().map(|(_, ev)| ev.title.as_str().to_owned()),
                };
                self.note(&who, CYCLE, "its parts were changed outside caldr; each part was imported as a series of its own");
            }
        }
        events.into_iter().flatten().collect()
    }
}

/// The cycle the parts came from, when they are all there and unchanged.
fn merge_cycle(base: &str, members: &[(&CycleTag, &ImportedEvent)]) -> Option<ImportedEvent> {
    let (tag, first) = members.first()?;
    let pattern = &tag.pattern;
    let len = u32::try_from(pattern.len()).ok()?;
    let first_date = key_of(&first.when)
        .date()
        .checked_sub(Span::new().days(tag.position))
        .ok()?;
    let when = on_date(&first.when, first_date);
    let last = match first.end {
        End::Never => None,
        End::Until { date } => Some(date),
        End::Count { .. } => return None,
    };
    let mut overrides = BTreeMap::new();
    let mut positions = BTreeSet::new();
    for (tag, member) in members {
        let Repeat::Rule(rule) = &member.repeat else {
            return None;
        };
        let daily = Rule {
            week_start: rule.week_start,
            ..Rule::every(Freq::Day, len)
        };
        let date = first_date
            .checked_add(Span::new().days(tag.position))
            .ok()?;
        let same = *rule == daily
            && tag.pattern == *pattern
            && positions.insert(tag.position)
            && key_of(&member.when).date() == date
            && on_date(&member.when, first_date) == when
            && member.title == first.title
            && member.location == first.location
            && member.description == first.description
            && member.reminder == first.reminder
            && member.end == first.end;
        if !same {
            return None;
        }
        overrides.extend(member.overrides.clone());
    }
    let expected: BTreeSet<u32> = (0..len)
        .filter(|&position| {
            pattern.get(position as usize) == Some(&true)
                && first_date
                    .checked_add(Span::new().days(position))
                    .is_ok_and(|date| last.is_none_or(|last| date <= last))
        })
        .collect();
    if positions != expected {
        return None;
    }
    let repeat = Repeat::Cycle {
        pattern: pattern.clone(),
    };
    repeat.check(first.end).ok()?;
    Some(ImportedEvent {
        uid: base.to_owned(),
        title: first.title.clone(),
        when,
        repeat,
        end: first.end,
        location: first.location.clone(),
        description: first.description.clone(),
        overrides,
        reminder: first.reminder,
    })
}
