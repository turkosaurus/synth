use anyhow::Context;

use super::bake::bake_instrument;
use super::{field, Error};
use crate::spec::{Diagnostic, Event, Instrument, Report, Sequence};

/// One resolved step. The struct is the schema: field names come from here,
/// and `deny_unknown_fields` turns a misspelling in a scene into a named
/// error rather than a silent rest.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    #[serde(default)]
    note: Option<u8>,
    #[serde(default)]
    off: bool,
    instrument: Option<String>,
    duration: f64,
    /// defaulted in `sequence.lua`, so every resolved step carries one
    velocity: u8,
}

/// Everything the scene's `play` bakes into: every sequence's instruments
/// in one list, and their events on one clock.
#[derive(Default)]
pub(super) struct Played {
    pub(super) instruments: Vec<Instrument>,
    pub(super) reports: Vec<(String, Report)>,
    pub(super) events: Vec<(u64, Event)>,
    pub(super) sequences: Vec<Sequence>,
    /// samples until the last step of the longest sequence ends
    pub(super) steps_end: u64,
}

impl Played {
    /// Samples until every note has finished its release.
    pub(super) fn total_samples(&self, sample_rate: u32) -> u64 {
        let tail = self
            .instruments
            .iter()
            .map(|v| v.release().samples(f64::from(sample_rate)) as u64)
            .max()
            .unwrap_or(0);
        self.steps_end + tail
    }

    /// Adds one sequence of the scene's `play`, started at sample 0 with
    /// every other.
    pub(super) fn sequence(
        &mut self,
        lua: &mlua::Lua,
        table: &mlua::Table,
        bpm: f64,
        sample_rate: u32,
    ) -> anyhow::Result<()> {
        super::schema::SEQUENCE.check(table, None)?;
        let specs: mlua::Table = table.get(field::INSTRUMENTS)?;
        let steps: mlua::Table = table.get(field::STEPS)?;
        for (i, step) in steps.sequence_values::<mlua::Table>().enumerate() {
            super::schema::STEP.check(&step?, Some(&format!("step {}", i + 1)))?;
        }
        // checked positive by schema::SEQUENCE
        let division: f64 = table.get(field::DIVISION)?;
        // one step, in samples. `duration` is measured in steps, not beats,
        // so the grid and the gate length share a unit.
        let step_len = sample_rate as f64 * 60.0 / bpm / division;

        // bake each instrument exactly once; steps reference them by index
        let mut reports = Vec::new();
        let mut index = std::collections::HashMap::new();
        for pair in specs.pairs::<String, mlua::Table>() {
            let (name, spec) = pair?;
            let at = super::structure::made_at(&spec)?;
            // converted per entry rather than by pairs(),
            // so a bad spec is reported under its instrument name
            let (instrument, mut report) = lua
                .unpack(mlua::Value::Table(spec))
                .map_err(Error::from)
                .and_then(|spec| bake_instrument(spec, sample_rate))
                .with_context(|| format!("instrument `{name}`"))?;
            locate(&mut report.diagnostics, at);
            index.insert(name.clone(), self.instruments.len());
            self.instruments.push(instrument);
            reports.push((name, report));
        }
        reports.sort_by(|a, b| a.0.cmp(&b.0));
        self.reports.extend(reports);

        // deserialized once, then walked three times: the struct replaces a
        // dozen get("...") calls and validates every field name
        let value = mlua::Value::Table(steps);
        let parsed: Vec<Step> =
            mlua::LuaSerdeExt::from_value(lua, value).map_err(|source| Error::Convert {
                what: "sequence steps",
                source,
            })?;

        let starts: Vec<(usize, u64)> = parsed
            .iter()
            .enumerate()
            .filter(|(_, step)| step.note.is_some())
            .map(|(i, _)| (i, (step_len * i as f64) as u64))
            .collect();

        let events = &mut self.events;
        for (position, &(i, start)) in starts.iter().enumerate() {
            let step = &parsed[i];
            let note = step.note.expect("filtered to steps with notes");
            let name = step
                .instrument
                .as_deref()
                .ok_or(Error::NoInstrument { step: i + 1 })?;
            let instrument = *index.get(name).ok_or_else(|| Error::UndefinedInstrument {
                step: i + 1,
                name: name.to_string(),
            })?;

            events.push((
                start,
                Event::NoteOn {
                    instrument,
                    note,
                    velocity: step.velocity,
                },
            ));

            let ends = start + (step_len * step.duration) as u64;

            // A retrigger of the same pitch on the same instrument takes this
            // note's voice, so an Off landing after it would release the new
            // note. Any other later note leaves this Off correct: it either
            // releases a voice still sounding or names one already stolen.
            let retrigger = starts[position + 1..]
                .iter()
                .find(|&&(j, _)| {
                    parsed[j].note == Some(note) && parsed[j].instrument.as_deref() == Some(name)
                })
                .map(|&(_, at)| at);
            if retrigger.is_none_or(|next| ends < next) {
                events.push((ends, Event::NoteOff { instrument, note }));
            }
        }

        // A rest silences its instrument: every voice releases, like MIDI All
        // Notes Off. With no instrument in effect nothing can be sounding.
        for (i, step) in parsed.iter().enumerate().filter(|(_, step)| step.off) {
            let Some(name) = step.instrument.as_deref() else {
                continue;
            };
            let instrument = *index.get(name).ok_or_else(|| Error::UndefinedInstrument {
                step: i + 1,
                name: name.to_string(),
            })?;
            events.push((
                (step_len * i as f64) as u64,
                Event::AllNotesOff { instrument },
            ));
        }

        // stable, so events at one sample keep the order each sequence gave
        events.sort_by_key(|(at, _)| *at);
        self.steps_end = self.steps_end.max((step_len * parsed.len() as f64) as u64);
        self.sequences.push(Sequence {
            division: division as f32,
            step_ms: (step_len * 1000.0 / sample_rate as f64) as f32,
            steps: parsed.len(),
            patterns: table.get(field::PATTERNS).unwrap_or(0),
            chain: table.get(field::CHAIN).unwrap_or(0),
            loops: table.get(field::LOOP).unwrap_or(1),
        });
        Ok(())
    }
}

/// Gives every diagnostic without a place the line that built its value.
pub(super) fn locate(diagnostics: &mut [Diagnostic], at: Option<String>) {
    for diagnostic in diagnostics {
        diagnostic.at = diagnostic.at.take().or_else(|| at.clone());
    }
}
