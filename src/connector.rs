// Port of Enc2MusicXML, copyright (C) 2018 Leon Vinken, which builds on enc2ly by
// Felipe E. F. de Castro. GNU General Public License, version 3 or (at your option)
// any later version.

//! Finds the relations Encore leaves implicit: which note a slur or wedge
//! starts and ends on, and which notes are tied.
//!
//! A note is identified by `(measure index, element index)`.

use std::collections::{HashMap, HashSet};

use crate::model::{ElemData, EncFile, Measure, MeasureElem, Note, Ornament, ornament_type};

/// Notes within this many ticks count as simultaneous (see the reader).
pub const CHORD_CLUSTER_THRESHOLD: i32 = 4;

/// `(measure index, element index)`.
pub type ElemId = (usize, usize);

/// Slur, wedge and tie lookups for one file.
pub struct NoteConnector<'a> {
    ef: &'a EncFile,
    slur_starts: HashMap<ElemId, ElemId>,
    slur_stops: HashMap<ElemId, ElemId>,
    wedge_starts: HashMap<ElemId, ElemId>,
    wedge_stops: HashMap<ElemId, ElemId>,
    /// Notes that start a tie, found once for the whole file.
    tie_starts: HashSet<ElemId>,
}

fn as_note(e: &MeasureElem) -> Option<&Note> {
    match &e.data {
        ElemData::Note(n) => Some(n),
        _ => None,
    }
}

fn as_ornament(e: &MeasureElem) -> Option<&Ornament> {
    match &e.data {
        ElemData::Ornament(o) => Some(o),
        _ => None,
    }
}

impl<'a> NoteConnector<'a> {
    /// Scans every slur and wedge start and links it to its notes.
    pub fn new(ef: &'a EncFile) -> Self {
        let mut nc = Self {
            ef,
            slur_starts: HashMap::new(),
            slur_stops: HashMap::new(),
            wedge_starts: HashMap::new(),
            wedge_stops: HashMap::new(),
            tie_starts: HashSet::new(),
        };
        nc.find_tie_starts();
        for (mi, m) in ef.measures.iter().enumerate() {
            for (ei, e) in m.elems.iter().enumerate() {
                let Some(o) = as_ornament(e) else { continue };
                match o.tipo {
                    ornament_type::SLUR_START => nc.init_slur(e, o, (mi, ei)),
                    ornament_type::WEDGE_START => nc.init_wedge(e, o, mi, (mi, ei)),
                    _ => {}
                }
            }
        }
        nc
    }

    fn measure(&self, index: usize) -> Option<&'a Measure> {
        self.ef.measures.get(index)
    }

    /// Slurs link the note closest (by x position) to the start with the
    /// note closest to the end position, in the same staff and voice.
    fn init_slur(&mut self, e: &MeasureElem, o: &Ornament, orn: ElemId) {
        let measure_nr = orn.0;
        let start = self.find_closest_note(e.xoffset, e.voice, e.staff_idx, measure_nr);
        let stop = self.find_closest_note(o.xoffset2, e.voice, e.staff_idx, measure_nr + usize::from(o.al_mezuro));
        if let (Some(start), Some(stop)) = (start, stop)
            && start != stop
            && !self.slur_starts.contains_key(&start)
            && !self.slur_stops.contains_key(&stop)
        {
            self.slur_starts.insert(start, orn);
            self.slur_stops.insert(stop, orn);
        }
    }

    fn init_wedge(&mut self, e: &MeasureElem, o: &Ornament, measure_nr: usize, orn: ElemId) {
        let start = self.find_closest_note(e.xoffset, e.voice, e.staff_idx, measure_nr);
        let stop =
            self.find_last_note_before_xoffset(o.xoffset2, e.voice, e.staff_idx, measure_nr + usize::from(o.al_mezuro));
        if let (Some(start), Some(stop)) = (start, stop)
            && !self.wedge_starts.contains_key(&start)
            && !self.wedge_stops.contains_key(&stop)
        {
            self.wedge_starts.insert(start, orn);
            self.wedge_stops.insert(stop, orn);
        }
    }

    fn notes_of<'s>(
        &'s self,
        measure_nr: usize,
        voice: u8,
        staff: u8,
    ) -> impl Iterator<Item = (usize, &'a MeasureElem)> + 's {
        self.measure(measure_nr)
            .into_iter()
            .flat_map(|m| m.elems.iter().enumerate())
            .filter(move |(_, e)| as_note(e).is_some() && e.voice == voice && e.staff_idx == staff)
    }

    fn find_closest_note(&self, xoffset: u8, voice: u8, staff: u8, measure_nr: usize) -> Option<ElemId> {
        let mut best: Option<(i32, usize)> = None;
        for (ei, e) in self.notes_of(measure_nr, voice, staff) {
            let d = (i32::from(xoffset) - i32::from(e.xoffset)).abs();
            if best.is_none_or(|(min, _)| d < min) {
                best = Some((d, ei));
            }
        }
        best.map(|(_, ei)| (measure_nr, ei))
    }

    fn find_last_note_before_xoffset(&self, xoffset: u8, voice: u8, staff: u8, measure_nr: usize) -> Option<ElemId> {
        self.notes_of(measure_nr, voice, staff)
            .filter(|(_, e)| e.xoffset < xoffset)
            .last()
            .map(|(ei, _)| (measure_nr, ei))
    }

    fn find_last_note(&self, note: &MeasureElem, measure_nr: usize) -> Option<ElemId> {
        self.notes_of(measure_nr, note.voice, note.staff_idx)
            .last()
            .map(|(ei, _)| (measure_nr, ei))
    }

    fn find_previous_note(&self, note: &MeasureElem, measure_nr: usize) -> Option<ElemId> {
        if note.tick == 0 {
            return None;
        }
        self.notes_of(measure_nr, note.voice, note.staff_idx)
            .filter(|(_, e)| e.tick < note.tick)
            .last()
            .map(|(ei, _)| (measure_nr, ei))
    }

    /// A staff text or tempo mark sitting on the same tick, voice and staff.
    pub fn direction(&self, id: ElemId) -> Option<(&'a MeasureElem, &'a Ornament)> {
        // Ornaments are not read correctly from SCO5 files.
        if self.ef.header.magic == "SCO5" {
            return None;
        }
        let note = &self.ef.measures.get(id.0)?.elems[id.1];
        self.measure(id.0)?.elems.iter().find_map(|e| {
            let o = as_ornament(e)?;
            let wanted = o.tipo == ornament_type::STAFF_TEXT || o.tipo == ornament_type::TEMPO;
            (wanted && e.tick == note.tick && e.voice == note.voice && e.staff_idx == note.staff_idx).then_some((e, o))
        })
    }

    /// The slur that starts at this note, if any.
    pub fn slur_start(&self, id: ElemId) -> bool {
        self.slur_starts.contains_key(&id)
    }

    /// True when a slur ends at this note.
    pub fn slur_stop(&self, id: ElemId) -> bool {
        self.slur_stops.contains_key(&id)
    }

    /// The wedge starting at this note: its ornament, if any.
    pub fn wedge_start(&self, id: ElemId) -> Option<&'a Ornament> {
        let (mi, ei) = *self.wedge_starts.get(&id)?;
        as_ornament(&self.ef.measures[mi].elems[ei])
    }

    /// True when a wedge ends at this note.
    pub fn wedge_stop(&self, id: ElemId) -> bool {
        self.wedge_stops.contains_key(&id)
    }

    /// True when an outgoing tie starts at this note. Ties are not linked
    /// to notes: they share the note's staff, voice and (nearly) its tick.
    pub fn tie_start(&self, id: ElemId) -> bool {
        self.tie_starts.contains(&id)
    }

    /// Marks every note that an outgoing tie sits on: same staff and voice,
    /// and a tick no more than a chord-cluster away.
    fn find_tie_starts(&mut self) {
        for (mi, m) in self.ef.measures.iter().enumerate() {
            let ties: Vec<&MeasureElem> = m
                .elems
                .iter()
                .filter(|e| matches!(e.data, ElemData::Tie { is_start: true }))
                .collect();
            if ties.is_empty() {
                continue;
            }
            for (ei, note) in m.elems.iter().enumerate().filter(|(_, e)| as_note(e).is_some()) {
                let on_a_tie = ties.iter().any(|t| {
                    let dt = i32::from(note.tick) - i32::from(t.tick);
                    note.voice == t.voice && note.staff_idx == t.staff_idx && (0..CHORD_CLUSTER_THRESHOLD).contains(&dt)
                });
                if on_a_tie {
                    self.tie_starts.insert((mi, ei));
                }
            }
        }
    }

    /// True when a tie ends at this note: the note before it (or the last
    /// one of the previous measure) starts a tie.
    pub fn tie_stop(&self, id: ElemId) -> bool {
        let note = &self.ef.measures[id.0].elems[id.1];
        let previous = if note.tick > 0 {
            self.find_previous_note(note, id.0)
        } else if id.0 > 0 {
            self.find_last_note(note, id.0 - 1)
        } else {
            None
        };
        previous.is_some_and(|p| self.tie_start(p))
    }
}
