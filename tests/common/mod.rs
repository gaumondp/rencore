//! Builds small Encore files in memory, so the converter can be tested without
//! any real score.

#![allow(dead_code)] // each test crate uses a different part of these helpers

/// A note or a rest in a measure.
pub enum Element {
    /// A note: face value (1 whole, 2 half, 3 quarter, 4 eighth, 5 sixteenth),
    /// MIDI pitch, accidental glyph (0 none, 1 sharp, 2 flat).
    Note { face: u8, pitch: u8, glyph: u8 },
    /// A rest of that face value.
    Rest { face: u8 },
}

/// An element at a tick, in a voice.
pub struct Placed {
    pub tick: u16,
    pub voice: u8,
    pub element: Element,
}

impl Placed {
    pub fn note(tick: u16, face: u8, pitch: u8) -> Self {
        Self {
            tick,
            voice: 0,
            element: Element::Note { face, pitch, glyph: 0 },
        }
    }

    pub fn rest(tick: u16, face: u8) -> Self {
        Self {
            tick,
            voice: 0,
            element: Element::Rest { face },
        }
    }

    pub fn in_voice(mut self, voice: u8) -> Self {
        self.voice = voice;
        self
    }

    pub fn with_glyph(mut self, glyph: u8) -> Self {
        if let Element::Note { glyph: g, .. } = &mut self.element {
            *g = glyph;
        }
        self
    }

    /// The bytes of the element, in the Encore 5 layout.
    fn bytes(&self) -> Vec<u8> {
        let (type_code, size) = match self.element {
            Element::Note { .. } => (9u8, 28usize),
            Element::Rest { .. } => (8u8, 16usize),
        };
        let mut b = vec![0u8; size];
        b[0..2].copy_from_slice(&self.tick.to_le_bytes());
        b[2] = (type_code << 4) | self.voice;
        b[3] = size as u8;
        b[4] = 0; // staff
        b[10] = (self.tick / 4) as u8; // x position
        match self.element {
            Element::Note { face, pitch, glyph } => {
                b[5] = face;
                b[15] = pitch;
                b[19] = 64; // velocity
                b[21] = glyph;
            }
            Element::Rest { face } => b[5] = face,
        }
        b
    }
}

/// A measure: time signature and its elements.
pub struct Bar {
    pub beats: u8,
    pub beat_type: u8,
    /// Length in ticks (240 per quarter note).
    pub ticks: u16,
    pub elements: Vec<Placed>,
}

/// An Encore 5 file with one part and the given measures.
pub fn encore_file(bars: &[Bar]) -> Vec<u8> {
    let mut file = vec![0u8; 0xC2];
    file[..4].copy_from_slice(b"SCOW");
    file[4] = 0xC4;
    file[0x32] = 1; // one instrument
    file[0x33] = 1; // one staff per system
    file[0x34..0x36].copy_from_slice(&(bars.len() as i16).to_le_bytes());
    for bar in bars {
        let mut body = vec![0u8; 0x36];
        body[0..2].copy_from_slice(&120u16.to_le_bytes());
        body[4..6].copy_from_slice(&240u16.to_le_bytes());
        body[6..8].copy_from_slice(&bar.ticks.to_le_bytes());
        body[8] = bar.beats;
        body[9] = bar.beat_type;
        for placed in &bar.elements {
            body.extend(placed.bytes());
        }
        body.extend_from_slice(&0xFFFFu16.to_le_bytes());
        // The size does not count the 0x36 bytes of the measure header.
        let size = (body.len() - 0x36) as u32;
        file.extend_from_slice(b"MEAS");
        file.extend_from_slice(&size.to_le_bytes());
        file.extend(body);
    }
    file
}
