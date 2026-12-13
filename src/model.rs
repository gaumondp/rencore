// Port of Enc2MusicXML, copyright (C) 2018 Leon Vinken, which builds on enc2ly by
// Felipe E. F. de Castro. GNU General Public License, version 3 or (at your option)
// any later version.

//! In-memory model of an Encore file, as read by [`crate::parse`].
//!
//! Field names follow the original Enc2MusicXML tool so the two can be
//! compared. Offsets in comments are bytes from the start of the element.

/// The "SCOW" / "SCO5" header block.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Header {
    /// "SCOW" or "SCO5"; empty when the file has no Encore header.
    pub magic: String,
    /// The first four bytes, when they are not an Encore header.
    pub unknown_magic: String,
    pub format_magic: u8,
    pub version: u16,
    pub unknown1: u16,
    pub fixed1: u16,
    pub line_count: i16,
    pub page_count: i16,
    pub instrument_count: i8,
    pub staff_per_system: i8,
    pub measure_count: i16,
}

impl Header {
    /// Format 0xC2 (older than the Encore 5 layout).
    pub fn is_old_format(&self) -> bool {
        self.format_magic == 0xC2
    }

    /// Format 0xA6 (oldest supported layout).
    pub fn is_very_old_format(&self) -> bool {
        self.format_magic == 0xA6
    }
}

/// Size of the characters in the strings of an instrument or title block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharSize {
    OneByte,
    TwoBytes,
}

/// A "TKnn" instrument (part) block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instrument {
    pub offset: u32,
    pub name: String,
    pub staves: i32,
    pub show_staff: bool,
    /// 1-indexed General MIDI program, 0 when not set.
    pub midi_program: i32,
}

impl Default for Instrument {
    fn default() -> Self {
        Self {
            offset: 0,
            name: String::new(),
            staves: 0,
            show_staff: true,
            midi_program: 0,
        }
    }
}

impl Instrument {
    /// One or two bytes per character, from the size of the block.
    pub fn char_size(&self) -> CharSize {
        if self.offset > 250 {
            CharSize::TwoBytes
        } else {
            CharSize::OneByte
        }
    }
}

/// Kind of staff.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaffType {
    Melody,
    Tab,
    Rhythm,
    /// Value not known to the original tool.
    Other(u8),
}

impl StaffType {
    pub(crate) fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Melody,
            1 => Self::Tab,
            2 => Self::Rhythm,
            other => Self::Other(other),
        }
    }
}

/// One staff in a system ("LINE") block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineStaff {
    /// Raw clef code (-1 other, 0 G, 1 F, 2 C3, 3 C4, 4 G+8, 5 G-8, 6 F-8, 7 percussion, 8 tab).
    pub clef: i8,
    pub key: u8,
    pub page_idx: u8,
    pub show_staff: bool,
    pub staff_type: StaffType,
    pub instr_staff_idx: u8,
}

impl LineStaff {
    /// Index of the instrument this staff belongs to.
    pub fn instrument_index(&self) -> usize {
        (self.instr_staff_idx & 0x3F) as usize
    }

    /// Index of the staff within its instrument.
    pub fn staff_index(&self) -> usize {
        (self.instr_staff_idx >> 6) as usize
    }
}

/// A "LINE" (system) block.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line {
    pub offset: u32,
    pub start: u16,
    pub measure_count: u8,
    pub staves: Vec<LineStaff>,
}

/// Fields shared by every measure element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeasureElem {
    pub tick: u16,
    /// Element type nibble (see [`ElemKind`]).
    pub type_code: u8,
    pub voice: u8,
    pub size: u8,
    pub staff_idx: u8,
    pub xoffset: u8,
    /// Duration computed from tick differences, -1 when not computed.
    pub real_duration: i16,
    /// True for the spanner ends REncore adds after reading.
    pub synthetic: bool,
    pub data: ElemData,
}

/// Element type, from the high nibble of the type/voice byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ElemKind {
    None,
    Clef,
    KeyChange,
    Tie,
    Beam,
    Ornament,
    Lyric,
    Chord,
    Rest,
    Note,
    Unknown,
}

/// Type-specific data of a measure element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ElemData {
    Clef,
    KeyChange { tipo: u8 },
    Tie { is_start: bool },
    Beam,
    Ornament(Ornament),
    Lyric,
    Chord(Chord),
    Rest(Rest),
    Note(Note),
    Unknown,
}

impl ElemData {
    /// The kind of element this data belongs to.
    pub fn kind(&self) -> ElemKind {
        match self {
            Self::Clef => ElemKind::Clef,
            Self::KeyChange { .. } => ElemKind::KeyChange,
            Self::Tie { .. } => ElemKind::Tie,
            Self::Beam => ElemKind::Beam,
            Self::Ornament(_) => ElemKind::Ornament,
            Self::Lyric => ElemKind::Lyric,
            Self::Chord(_) => ElemKind::Chord,
            Self::Rest(_) => ElemKind::Rest,
            Self::Note(_) => ElemKind::Note,
            Self::Unknown => ElemKind::Unknown,
        }
    }
}

/// Ornament or spanner (slur, wedge, tempo, text...).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ornament {
    /// Raw ornament type code.
    pub tipo: u8,
    pub al_mezuro: u8,
    pub xoffset2: u8,
    pub speguleco: u8,
    pub noto: u8,
    pub tempo: u8,
    pub tind: u8,
}

/// Ornament type codes the converter understands.
pub mod ornament_type {
    pub const WEDGE_START: u8 = 0x1D;
    pub const STAFF_TEXT: u8 = 0x1E;
    pub const SLUR_START: u8 = 0x21;
    pub const TEMPO: u8 = 0x32;
    pub const SLUR_STOP: u8 = 0x41;
    pub const WEDGE_STOP: u8 = 0x4D;
}

/// A chord symbol.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Chord {
    pub toniko: u8,
    pub tipo: u8,
    pub radiko: u8,
    pub baso: u8,
    pub text: String,
}

/// A rest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rest {
    pub face_value: u8,
    pub tuplet: u8,
    pub dot_control: u8,
}

impl Rest {
    /// Actual notes of the tuplet (high nibble).
    pub fn actual_notes(&self) -> u8 {
        self.tuplet >> 4
    }

    /// Normal notes of the tuplet (low nibble).
    pub fn normal_notes(&self) -> u8 {
        self.tuplet & 0x0F
    }
}

/// A note.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Note {
    pub face_value: u8,
    pub grace1: u8,
    pub grace2: u8,
    pub position: i8,
    pub tuplet: u8,
    pub dot_control: u8,
    pub semitone_pitch: u8,
    pub playback_dur_ticks: u16,
    pub velocity: u8,
    pub options: u8,
    pub alteration_glyph: u8,
    pub articulation_up: u8,
    pub articulation_down: u8,
}

/// Kind of grace note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraceType {
    Normal,
    Acciaccatura,
    Appoggiatura,
}

impl Note {
    /// Actual notes of the tuplet (high nibble).
    pub fn actual_notes(&self) -> u8 {
        self.tuplet >> 4
    }

    /// Normal notes of the tuplet (low nibble).
    pub fn normal_notes(&self) -> u8 {
        self.tuplet & 0x0F
    }

    /// Grace note kind, decoded the way enc2ly does.
    pub fn grace_type(&self) -> GraceType {
        let g1 = self.grace1 & 0x30;
        let g2 = self.grace2 & 0x05;
        if g1 == 0x20 && g2 == 0x04 {
            GraceType::Acciaccatura
        } else if g1 > 0x10 && g2 != 0x01 {
            GraceType::Appoggiatura
        } else {
            GraceType::Normal
        }
    }
}

/// A "MEAS" block.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Measure {
    pub varsize: u32,
    pub bpm: u16,
    pub time_sig_glyph: u8,
    pub beat_ticks: u16,
    pub dur_ticks: u16,
    pub time_sig_num: u8,
    pub time_sig_den: u8,
    pub bar_type_start: u8,
    pub bar_type_end: u8,
    pub repeat_alternative: u8,
    /// Jump sign: the second least significant byte is the sign code.
    pub coda: u32,
    pub elems: Vec<MeasureElem>,
}

impl Measure {
    /// Repeat/jump sign code (segno, coda, D.C....), 0 when none.
    pub fn repeat(&self) -> u8 {
        ((self.coda >> 8) & 0xFF) as u8
    }
}

/// A "TEXT" block.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Text {
    pub varsize: u32,
    pub texts: Vec<String>,
}

/// A "TITL" block.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Title {
    pub varsize: u32,
    pub title: String,
    pub subtitle: Vec<String>,
    pub instruction: Vec<String>,
    pub author: Vec<String>,
    pub header: Vec<String>,
    pub footer: Vec<String>,
    pub copyright: Vec<String>,
}

/// A whole Encore file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EncFile {
    pub header: Header,
    pub instruments: Vec<Instrument>,
    pub lines: Vec<Line>,
    pub measures: Vec<Measure>,
    pub text: Text,
    pub title: Title,
    /// Number of "none" elements read and dropped (they are not kept).
    pub none_elems: usize,
}
