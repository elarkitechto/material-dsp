#[path = "chord_catalog.rs"]
mod chord_catalog;

use chord_catalog::PATTERNS;

pub(super) struct ChordPattern {
    pub name: &'static str,
    pub mask: u16,
    pub inversions: bool,
    pub root_offset: u8,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Chord {
    pub root: u8,
    pub bass: u8,
    pub name: &'static str,
    pub interval: bool,
    non_chord_bass: bool,
}

impl Chord {
    pub fn bass_position(&self, notes: &[u8]) -> &'static str {
        if self.non_chord_bass {
            return "Non-chord bass";
        }
        let interval = (self.bass + 12 - self.root) % 12;
        let has = |degree| {
            notes
                .iter()
                .any(|note| (note % 12 + 12 - self.root) % 12 == degree)
        };
        // Inversions are determined by structural degrees, not by the
        // bass note's index in a sorted list that includes extensions.
        let third = [4, 3].into_iter().find(|&degree| has(degree));
        let fifth = if has(7) {
            Some(7)
        } else if third.is_some() && has(6) {
            Some(6)
        } else if third == Some(4) && has(8) {
            Some(8)
        } else {
            None
        };
        let seventh = [10, 11]
            .into_iter()
            .find(|&degree| has(degree))
            .or_else(|| (third == Some(3) && fifth == Some(6) && has(9)).then_some(9));
        match interval {
            0 => "Root position",
            n if Some(n) == third => "First inversion",
            n if Some(n) == fifth => "Second inversion",
            n if Some(n) == seventh => "Third inversion",
            1..=2 => "9th in bass",
            5..=6 => "11th in bass",
            8..=9 => "13th in bass",
            _ => "Non-chord degree in bass",
        }
    }

    pub fn label(&self) -> String {
        self.label_with_root(chord_root(self.root, self.name), None)
    }

    pub fn enharmonic_label(&self) -> Option<String> {
        if self.interval {
            return None;
        }
        let root = chord_root(self.root, self.name);
        let alternate = alternate_root(root)?;
        let bass = (self.root != self.bass).then(|| {
            respell_bass(
                self.bass,
                note_spelling(self.root, self.bass, root),
                root,
                alternate,
            )
        });
        Some(self.label_with_root(alternate, bass.as_deref()))
    }

    fn label_with_root(&self, root: &'static str, bass: Option<&str>) -> String {
        if self.interval {
            format!("{root} {}", self.name)
        } else if self.root != self.bass {
            let bass = bass
                .unwrap_or_else(|| note_spelling(self.root, self.bass, root).trim_end_matches('n'));
            format!("{root}{}/{bass}", self.name)
        } else {
            format!("{root}{}", self.name)
        }
    }
}

// Chordie 0x40979a initializes this table. 0x40e867 indexes by the
// A-based root class and relative semitone, with the relative-major
// row used for its sharp spellings of C#, F# and G#.
const SPELLINGS: [[&str; 12]; 12] = [
    [
        "A", "Bb", "B", "Cn", "C#", "D", "D#", "E", "Fn", "F#", "Gn", "G#",
    ],
    [
        "Bb", "Bn", "C", "C#", "D", "Eb", "En", "F", "Gb", "G", "Ab", "A",
    ],
    [
        "B", "Cn", "C#", "Dn", "D#", "E", "Fn", "F#", "Gn", "G#", "An", "A#",
    ],
    [
        "C", "Db", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
    ],
    [
        "Db", "Dn", "Eb", "En", "F", "Gb", "Gn", "Ab", "An", "Bb", "Bn", "C",
    ],
    [
        "D", "Eb", "E", "Fn", "F#", "G", "G#", "A", "Bb", "B", "Cn", "C#",
    ],
    [
        "Eb", "En", "F", "F#", "G", "Ab", "An", "Bb", "Bn", "C", "Db", "D",
    ],
    [
        "E", "Fn", "F#", "Gn", "G#", "A", "Bb", "B", "Cn", "C#", "Dn", "D#",
    ],
    [
        "F", "Gb", "G", "Ab", "A", "Bb", "Bn", "C", "Db", "D", "Eb", "E",
    ],
    [
        "Gb", "Gn", "Ab", "An", "Bb", "Cb", "Cn", "Db", "Dn", "Eb", "En", "F",
    ],
    [
        "G", "Ab", "A", "Bb", "B", "C", "C#", "D", "Eb", "E", "Fn", "F#",
    ],
    [
        "Ab", "An", "Bb", "Bn", "C", "Db", "Dn", "Eb", "En", "F", "Gb", "G",
    ],
];

fn chord_root(root: u8, name: &str) -> &'static str {
    if name == "min" {
        match root {
            1 => return "C#",
            6 => return "F#",
            8 => return "G#",
            _ => {}
        }
    }
    SPELLINGS[usize::from((root + 3) % 12)][0]
}

fn alternate_root(root: &str) -> Option<&'static str> {
    Some(match root {
        "Db" => "C#",
        "C#" => "Db",
        "Eb" => "D#",
        "D#" => "Eb",
        "Gb" => "F#",
        "F#" => "Gb",
        "Ab" => "G#",
        "G#" => "Ab",
        "Bb" => "A#",
        "A#" => "Bb",
        _ => return None,
    })
}

fn respell_bass(pitch: u8, bass: &str, root: &str, alternate: &str) -> String {
    const LETTERS: [char; 7] = ['C', 'D', 'E', 'F', 'G', 'A', 'B'];
    const PITCHES: [i16; 7] = [0, 2, 4, 5, 7, 9, 11];
    let letter = |name: &str| {
        LETTERS
            .iter()
            .position(|&letter| name.starts_with(letter))
            .unwrap()
    };
    let index = (letter(bass) + letter(alternate) + 7 - letter(root)) % 7;
    let accidental = (i16::from(pitch) - PITCHES[index] + 6).rem_euclid(12) - 6;
    let mut label = LETTERS[index].to_string();
    for _ in 0..accidental.unsigned_abs() {
        label.push(if accidental < 0 { 'b' } else { '#' });
    }
    label
}

fn note_spelling(root: u8, note: u8, root_spelling: &'static str) -> &'static str {
    let pitch = note % 12;
    if pitch == root {
        return root_spelling;
    }
    let offset = if matches!(root_spelling, "C#" | "F#" | "G#") {
        3
    } else {
        0
    };
    let row = usize::from((root + 3 + offset) % 12);
    let column = usize::from((pitch + 12 - root - offset) % 12);
    SPELLINGS[row][column]
}

pub fn identify(notes: &[u8]) -> Option<Chord> {
    chord_readings(notes).next()
}

pub fn chord_readings(notes: &[u8]) -> impl Iterator<Item = Chord> {
    let bass_readings = std::iter::once_with(|| registral_readings(notes))
        .flatten()
        .filter_map(|reading| match reading {
            RegistralReading::Bass(chord) => Some(chord),
            RegistralReading::Stacked(_) => None,
        });
    exact_readings(notes).chain(bass_readings)
}

fn exact_readings(notes: &[u8]) -> impl Iterator<Item = Chord> {
    let lowest = notes.iter().copied().min().unwrap_or(0);
    let bass = lowest % 12;
    let classes = notes.iter().fold(0u16, |mask, &note| {
        mask | 1 << ((note % 12 + 12 - bass) % 12)
    });
    let offsets = move || (0..12).filter(move |&step| classes & (1 << step) != 0);
    let octave = (classes == 1 && notes.iter().any(|&note| note != lowest)).then_some(Chord {
        root: bass,
        bass,
        name: PATTERNS[12].name,
        interval: true,
        non_chord_bass: false,
    });

    // Chordie's 0x40ea30 tries the bass first and then the occupied pitch
    // classes from low to high. Preserve that order while retaining aliases.
    octave
        .into_iter()
        .chain(offsets().enumerate().flat_map(move |(rotation, step)| {
            let mask = ((classes >> step) | (classes << (12 - step))) & 0xfff;
            PATTERNS
                .iter()
                .enumerate()
                .filter_map(move |(index, pattern)| {
                    if pattern.mask != mask || (rotation != 0 && !pattern.inversions) {
                        return None;
                    }
                    let offset = if rotation == 0 {
                        offsets().nth(usize::from(pattern.root_offset))?
                    } else {
                        step
                    };
                    Some(Chord {
                        root: (bass + offset) % 12,
                        bass,
                        name: pattern.name,
                        interval: index <= 12,
                        non_chord_bass: false,
                    })
                })
        }))
}

#[derive(Debug, PartialEq, Eq)]
pub struct StackedChord {
    pub upper: Chord,
    pub lower: Chord,
}

impl StackedChord {
    pub fn label(&self) -> String {
        self.label_with_roots(
            chord_root(self.upper.root, self.upper.name),
            chord_root(self.lower.root, self.lower.name),
        )
    }

    pub fn enharmonic_label(&self) -> Option<String> {
        let upper = chord_root(self.upper.root, self.upper.name);
        let lower = chord_root(self.lower.root, self.lower.name);
        let alternate_upper = alternate_root(upper);
        let alternate_lower = alternate_root(lower);
        (alternate_upper.is_some() || alternate_lower.is_some()).then(|| {
            self.label_with_roots(
                alternate_upper.unwrap_or(upper),
                alternate_lower.unwrap_or(lower),
            )
        })
    }

    fn label_with_roots(&self, upper: &str, lower: &str) -> String {
        fn component(chord: &Chord, root: &str) -> String {
            let quality = chord.name.strip_suffix("(no3)").unwrap_or(chord.name);
            let quality = quality.strip_prefix("Dom").unwrap_or(quality);
            if let Some(degree) = quality
                .strip_prefix("Maj")
                .filter(|s| s.starts_with(|c: char| c.is_ascii_digit()))
            {
                format!("{root} Maj {degree}")
            } else if quality.is_empty() {
                root.to_owned()
            } else {
                format!("{root} {quality}")
            }
        }
        format!(
            "{} / {}",
            component(&self.upper, upper),
            component(&self.lower, lower)
        )
    }
}

enum RegistralReading {
    Bass(Chord),
    Stacked(StackedChord),
}

// Chordie 0x410802 walks downward through absolute pitches. It analyzes
// the upper suffix and the remaining lower prefix independently with 0x40ea30.
// The upper group must have at least three notes and span at most 16 semitones.
// Keep octave doublings in the register scan and reduce classes inside each match.
fn registral_readings(notes: &[u8]) -> Vec<RegistralReading> {
    let mut pitches = notes.to_vec();
    pitches.sort_unstable();
    pitches.dedup();
    if pitches.len() < 4 {
        return Vec::new();
    }
    let highest = pitches[pitches.len() - 1];
    let mut readings = Vec::new();
    for split in (1..=pitches.len() - 3).rev() {
        let (lower_notes, upper_notes) = pitches.split_at(split);
        if highest - upper_notes[0] >= 17 {
            break;
        }
        let Some(mut upper) = exact_readings(upper_notes).find(|chord| !chord.interval) else {
            continue;
        };
        let bass = lower_notes[0] % 12;
        if lower_notes.iter().all(|note| note % 12 == bass) {
            // An octave-only prefix still supplies one bass spelling in Player.
            upper.non_chord_bass = upper_notes.iter().all(|note| note % 12 != bass);
            upper.bass = bass;
            readings.push(RegistralReading::Bass(upper));
        } else if let Some(lower) = exact_readings(lower_notes).find(|chord| !chord.interval) {
            readings.push(RegistralReading::Stacked(StackedChord { upper, lower }));
        }
    }
    readings
}

pub fn stacked_chords(notes: &[u8]) -> Vec<StackedChord> {
    let mut candidates = Vec::<StackedChord>::new();
    for reading in registral_readings(notes) {
        let RegistralReading::Stacked(chord) = reading else {
            continue;
        };
        if !candidates.iter().any(|other| {
            other.upper.root == chord.upper.root
                && other.upper.name == chord.upper.name
                && other.lower.root == chord.lower.root
                && other.lower.name == chord.lower.name
        }) {
            candidates.push(chord);
        }
    }
    // With only two display lines, give the reading supported directly by
    // the played bass priority over a lower chord that needs another slash.
    // Stable sorting preserves the top-down order within each group.
    candidates.sort_by_key(|chord| chord.lower.root != chord.lower.bass);
    candidates
}

#[cfg(test)]
pub fn stacked_chord(notes: &[u8]) -> Option<StackedChord> {
    stacked_chords(notes).into_iter().next()
}

#[derive(Debug, PartialEq, Eq)]
pub struct StaffNote {
    pub midi: u8,
    pub bass: bool,
    /// Diatonic step above the staff's bottom line, counting spaces and lines.
    pub step: i16,
    /// -1 for flat, 0 for unmarked, 1 for sharp, 2 for natural.
    pub accidental: i8,
    pub head_column: u8,
    pub accidental_column: usize,
}

fn place_noteheads(staff: &mut [StaffNote]) {
    for bass in [false, true] {
        let mut order = (0..staff.len())
            .filter(|&index| staff[index].bass == bass)
            .collect::<Vec<_>>();
        order.sort_unstable_by_key(|&index| (staff[index].step, staff[index].midi));

        // Notes on the same or neighboring steps cannot share a column.
        // Scanning in staff order alternates ordinary seconds and opens a
        // third column only where clustered altered unisons require one.
        let mut last_steps = Vec::<i16>::new();
        for (position, &index) in order.iter().enumerate() {
            let step = staff[index].step;
            let column = last_steps
                .iter()
                .position(|&last| step - last >= 2)
                .unwrap_or(last_steps.len());
            if column == last_steps.len() {
                last_steps.push(step);
            } else {
                last_steps[column] = step;
            }
            staff[index].head_column = column as u8;
            let shares_step = [position.checked_sub(1), Some(position + 1)]
                .into_iter()
                .flatten()
                .any(|neighbor| {
                    order
                        .get(neighbor)
                        .is_some_and(|&other| staff[other].step == step)
                });
            if shares_step && staff[index].accidental == 0 {
                staff[index].accidental = 2;
            }
        }
    }
}

pub fn staff_notes(notes: &[u8]) -> Vec<StaffNote> {
    let mut notes = notes.to_vec();
    notes.sort_unstable();
    notes.dedup();
    let Some(&bass_note) = notes.first() else {
        return Vec::new();
    };
    let chord = identify(&notes);
    let root = chord.as_ref().map_or(bass_note % 12, |chord| chord.root);
    let root_spelling = chord_root(root, chord.map_or("", |chord| chord.name));

    let mut spellings: Vec<_> = notes
        .iter()
        .map(|&midi| note_spelling(root, midi, root_spelling))
        .collect();
    // Chordie's staff pass at 0x40ffa2 handles adjacent semitones after the
    // chord-relative spelling table. Flat forms go above their lower neighbor;
    // a lower black key takes its sharp form just below the upper natural.
    for i in 1..notes.len() {
        if notes[i] - notes[i - 1] != 1 {
            continue;
        }
        match notes[i] % 12 {
            1 => spellings[i] = "Db",
            3 => spellings[i] = "Eb",
            6 => spellings[i] = "Gb",
            8 => spellings[i] = "Ab",
            10 => spellings[i] = "Bb",
            2 => spellings[i - 1] = "C#",
            4 => spellings[i - 1] = "D#",
            7 => spellings[i - 1] = "F#",
            9 => spellings[i - 1] = "G#",
            11 => spellings[i - 1] = "A#",
            _ => {}
        }
    }
    let mut staff: Vec<StaffNote> = Vec::with_capacity(notes.len());
    for (midi, spelling) in notes.into_iter().zip(spellings) {
        let spelling = spelling.as_bytes();
        let (letter, base_pitch) = match spelling[0] {
            b'C' => (0, 0),
            b'D' => (1, 2),
            b'E' => (2, 4),
            b'F' => (3, 5),
            b'G' => (4, 7),
            b'A' => (5, 9),
            b'B' => (6, 11),
            _ => unreachable!("Invalid note letter in Chordie spelling table"),
        };
        let (accidental, alter) = match spelling.get(1) {
            Some(b'b') => (-1, -1),
            Some(b'#') => (1, 1),
            Some(b'n') => (2, 0),
            _ => (0, 0),
        };
        let octave = (i16::from(midi) - base_pitch - alter).div_euclid(12);
        let degree = octave * 7 + letter;
        let bass = midi < 60;
        let bottom = if bass { 3 * 7 + 4 } else { 5 * 7 + 2 };
        let step = degree - bottom;
        staff.push(StaffNote {
            midi,
            bass,
            step,
            accidental,
            head_column: 0,
            accidental_column: 0,
        });
    }
    place_noteheads(&mut staff);
    // The reference assigns columns from the outer pitches inward (0x410378).
    for bass in [false, true] {
        let mut indices = staff
            .iter()
            .enumerate()
            .filter(|(_, note)| note.bass == bass && note.accidental != 0)
            .map(|(index, _)| index)
            .collect::<std::collections::VecDeque<_>>();
        let mut columns: Vec<Vec<i16>> = Vec::new();
        while !indices.is_empty() {
            for index in [indices.pop_back(), indices.pop_front()]
                .into_iter()
                .flatten()
            {
                let step = staff[index].step;
                let column = columns
                    .iter()
                    .position(|occupied| occupied.iter().all(|other| (other - step).abs() >= 5))
                    .unwrap_or(columns.len());
                if column == columns.len() {
                    columns.push(Vec::new());
                }
                columns[column].push(step);
                staff[index].accidental_column = column;
            }
        }
    }
    staff
}

#[derive(Debug)]
pub struct PianoKey {
    pub midi: u8,
    pub black: bool,
    pub left: f32,
    pub width: f32,
    pub height: f32,
}

/// Full A0-C8 keyboard in normalized coordinates. The black-key proportions
/// were measured in Synthesia 10.8 Free Play. Both views can use these same
/// rectangles for the keys and their note lanes.
pub fn piano_keys() -> Vec<PianoKey> {
    const WHITE_KEYS: f32 = 52.0;
    const BLACK_WIDTH: f32 = 0.64;
    const BLACK_HEIGHT: f32 = 0.66;

    let mut white = 0.0;
    (21..=108)
        .map(|midi| {
            let black = matches!(midi % 12, 1 | 3 | 6 | 8 | 10);
            let (left, width, height) = if black {
                let shift = match midi % 12 {
                    1 => -0.10,
                    3 => 0.075,
                    6 => -0.16,
                    8 => -0.01,
                    10 => 0.14,
                    _ => 0.0,
                };
                (white - BLACK_WIDTH * 0.5 + shift, BLACK_WIDTH, BLACK_HEIGHT)
            } else {
                let left = white;
                white += 1.0;
                (left, 1.0, 1.0)
            };
            PianoKey {
                midi,
                black,
                left: left / WHITE_KEYS,
                width: width / WHITE_KEYS,
                height,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upper_voicing_is_recognized_over_single_and_doubled_basses() {
        for transpose in 0..12 {
            for (top, root, quality) in [(57, 11, "min7b5"), (56, 11, "dim7"), (55, 7, "7")] {
                let notes = [30, 42, 47, 50, 53, top].map(|note| note + transpose);
                for voicing in [&notes[1..], &notes[..]] {
                    let chord = chord_readings(voicing)
                        .find(|chord| {
                            chord.root == (root + transpose) % 12
                                && chord.bass == (6 + transpose) % 12
                                && chord.name == quality
                        })
                        .unwrap_or_else(|| panic!("missing voicing {voicing:?} for {quality}"));
                    if quality == "min7b5" {
                        assert_eq!(chord.bass_position(voicing), "Non-chord bass");
                        if transpose == 0 {
                            assert_eq!(chord.label(), "Bmin7b5/F#");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn detects_extensions_inversions_and_octave_doubling() {
        assert_eq!(identify(&[36, 43, 48, 52]).unwrap().label(), "C");
        assert_eq!(identify(&[64, 67, 71, 72]).unwrap().label(), "CMaj7/E");
        assert_eq!(
            identify(&[60, 65, 67, 70, 73]).unwrap().label(),
            "C7sus4(b9)"
        );
        assert_eq!(identify(&[48, 60, 72]).unwrap().label(), "C Octave");
    }

    #[test]
    fn extended_minor_with_ninth_in_bass_has_a_stacked_reading() {
        let pitches = [40, 47, 50, 53, 57, 60, 64];
        let chord = identify(&pitches).unwrap();
        assert_eq!(chord.label(), "Dmin9(13)/E");
        assert_eq!(chord.bass_position(&pitches), "9th in bass");
        assert_eq!(
            stacked_chord(&pitches)
                .map(|chord| chord.label())
                .as_deref(),
            Some("F Maj 7 / E 7")
        );
        let inversion = [64, 67, 71, 72];
        assert_eq!(
            identify(&inversion).unwrap().bass_position(&inversion),
            "First inversion"
        );
    }

    #[test]
    fn stacked_chord_and_bass_degree_survive_all_twelve_transpositions() {
        let voicing = [40, 47, 50, 53, 57, 60, 64];
        for offset in 0..12 {
            let pitches = voicing.map(|note| note + offset);
            let primary = identify(&pitches).unwrap();
            assert_eq!(primary.root, (2 + offset) % 12);
            assert_eq!(primary.bass_position(&pitches), "9th in bass");
            let alternate = stacked_chord(&pitches).unwrap();
            assert_eq!(alternate.upper.root, (5 + offset) % 12);
            assert_eq!(alternate.upper.name, "Maj7");
            assert_eq!(alternate.lower.root, (4 + offset) % 12);
            assert_eq!(alternate.lower.name, "Dom7(no3)");
        }

        let extended = [64, 67, 71, 72, 74];
        assert_eq!(
            identify(&extended).unwrap().bass_position(&extended),
            "First inversion"
        );
        assert!(stacked_chord(&[60, 64, 67, 69]).is_none());
    }

    #[test]
    fn shared_root_and_octave_doubling_keep_distinct_layers() {
        let voicing = [48, 55, 58, 60, 64, 67, 71];
        for offset in 0..12 {
            let notes = voicing.map(|note| note + offset);
            assert!(identify(&notes).is_none());
            let candidates = stacked_chords(&notes);
            assert_eq!(candidates[0].upper.root, (4 + offset) % 12);
            assert_eq!(candidates[0].upper.name, "min");
            assert_eq!(candidates[0].lower.root, offset % 12);
            assert_eq!(candidates[0].lower.name, "Dom7(no3)");
            assert_eq!(candidates[1].upper.root, offset % 12);
            assert_eq!(candidates[1].upper.name, "Maj7");
            assert_eq!(candidates[1].lower.root, offset % 12);
            assert_eq!(candidates[1].lower.name, "Dom7(no3)");
        }
        let candidates = stacked_chords(&voicing);
        assert_eq!(candidates[0].label(), "E min / C 7");
        assert_eq!(candidates[1].label(), "C Maj 7 / C 7");
    }

    #[test]
    fn enharmonic_spelling_preserves_the_chord_and_inversion() {
        let chord = identify(&[53, 56, 61]).unwrap();
        assert_eq!(chord.label(), "Db/F");
        assert_eq!(chord.enharmonic_label().as_deref(), Some("C#/E#"));
        let chord = identify(&[56, 61, 64]).unwrap();
        assert_eq!(chord.label(), "C#min/G#");
        assert_eq!(chord.enharmonic_label().as_deref(), Some("Dbmin/Ab"));
        assert!(
            identify(&[60, 64, 67])
                .unwrap()
                .enharmonic_label()
                .is_none()
        );
    }

    #[test]
    fn sixth_chord_and_relative_minor_share_the_same_notes() {
        let notes = [60, 64, 67, 69];
        let mut readings = chord_readings(&notes);
        let first = readings.next().unwrap();
        assert_eq!(first.root, 0);
        assert!(readings.any(|candidate| candidate.label() == "Amin7/C"));
    }

    #[test]
    fn keyboard_covers_all_88_keys_with_shared_lane_coordinates() {
        let keys = piano_keys();
        assert_eq!(keys.len(), 88);
        assert_eq!(keys.iter().filter(|key| !key.black).count(), 52);
        assert_eq!(keys[0].left, 0.0);
        assert_eq!(keys[87].left + keys[87].width, 1.0);
        assert!(keys[1].black);
    }

    #[test]
    fn dyads_include_a_root_and_respell_adjacent_notes() {
        assert_eq!(identify(&[60, 66]).unwrap().label(), "C Tritone");
        assert_eq!(identify(&[61, 68]).unwrap().label(), "Db Perfect 5th");
        let upper_flat = staff_notes(&[60, 61]);
        assert_eq!(upper_flat[1].accidental, -1);
        assert_ne!(upper_flat[0].step, upper_flat[1].step);
        let lower_sharp = staff_notes(&[63, 64]);
        assert_eq!(lower_sharp[0].accidental, 1);
        assert_ne!(lower_sharp[0].step, lower_sharp[1].step);
    }

    #[test]
    fn dense_seconds_and_altered_unisons_get_distinct_notehead_columns() {
        let make = |midi, step, accidental| StaffNote {
            midi,
            bass: false,
            step,
            accidental,
            head_column: 0,
            accidental_column: 0,
        };
        // MIDI order can differ from staff order when chord spellings change.
        let mut cluster = [
            make(60, 0, 0),
            make(61, 1, -1),
            make(62, 0, 1),
            make(63, 2, -1),
        ];
        place_noteheads(&mut cluster);
        assert_eq!(
            cluster.each_ref().map(|note| note.head_column),
            [0, 2, 1, 0]
        );
        assert_eq!(cluster[0].accidental, 2);

        let chord = staff_notes(&(60..=72).collect::<Vec<_>>());
        for (i, left) in chord.iter().enumerate() {
            for right in &chord[i + 1..] {
                if left.bass == right.bass && (left.step - right.step).abs() <= 1 {
                    assert_ne!(left.head_column, right.head_column);
                }
            }
        }
        assert_eq!(staff_notes(&[60, 60]).len(), 1);
    }

    #[test]
    fn positions_middle_c_and_accidental_collisions() {
        let staff = staff_notes(&[54, 56]);
        assert!(staff[0].bass);
        assert_eq!(staff[0].accidental, -1);
        assert_ne!(staff[0].accidental_column, staff[1].accidental_column);
        let c_major = staff_notes(&[60, 64, 67]);
        assert_eq!(c_major[0].step, -2);
        assert_eq!(c_major[1].step, 0);
        let sharp_minor = [54, 57, 61];
        assert_eq!(identify(&sharp_minor).unwrap().label(), "F#min");
        assert_eq!(staff_notes(&sharp_minor)[0].accidental, 1);
    }
}
