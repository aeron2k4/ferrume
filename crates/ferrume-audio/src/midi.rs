use std::collections::HashMap;

use super::{MAX_AUDIO_SECONDS, StereoFrame};

#[derive(Clone, Copy)]
enum EventKind {
    Tempo(u32),
    NoteOn {
        channel: u8,
        pitch: u8,
        velocity: u8,
    },
    NoteOff {
        channel: u8,
        pitch: u8,
    },
}

struct TimedEvent {
    tick: u64,
    order: usize,
    kind: EventKind,
}

struct Note {
    pitch: u8,
    velocity: u8,
    start: f64,
    end: f64,
}

pub(super) fn decode(data: &[u8], sample_rate: u32) -> Result<Vec<StereoFrame>, ()> {
    if data.get(..4) != Some(b"MThd") || data.len() < 14 {
        return Err(());
    }
    let header_len = read_u32(&data[4..8])? as usize;
    let header_end = 8usize
        .checked_add(header_len)
        .filter(|end| *end <= data.len())
        .ok_or(())?;
    if header_len < 6 {
        return Err(());
    }
    let format = read_u16(&data[8..10])?;
    let track_count = read_u16(&data[10..12])?;
    let division = read_u16(&data[12..14])?;
    if format > 1 || track_count == 0 || division == 0 || division & 0x8000 != 0 {
        return Err(());
    }

    let mut cursor = header_end;
    let mut events = Vec::new();
    let mut order = 0usize;
    for _ in 0..track_count {
        if data.get(cursor..cursor + 4) != Some(b"MTrk") {
            return Err(());
        }
        let track_len = read_u32(data.get(cursor + 4..cursor + 8).ok_or(())?)? as usize;
        cursor = cursor.checked_add(8).ok_or(())?;
        let track_end = cursor
            .checked_add(track_len)
            .filter(|end| *end <= data.len())
            .ok_or(())?;
        parse_track(&data[cursor..track_end], &mut events, &mut order)?;
        cursor = track_end;
    }
    if events.is_empty() {
        return Ok(Vec::new());
    }
    events.sort_by_key(|event| (event.tick, event.order));
    let notes = build_notes(&events, division)?;
    synthesize(&notes, sample_rate)
}

fn parse_track(track: &[u8], events: &mut Vec<TimedEvent>, order: &mut usize) -> Result<(), ()> {
    let mut cursor = 0usize;
    let mut tick = 0u64;
    let mut running_status = None;
    while cursor < track.len() {
        tick = tick
            .checked_add(u64::from(read_vlq(track, &mut cursor)?))
            .ok_or(())?;
        let first = *track.get(cursor).ok_or(())?;
        let status = if first & 0x80 != 0 {
            cursor += 1;
            if first < 0xf0 {
                running_status = Some(first);
            } else {
                running_status = None;
            }
            first
        } else {
            running_status.ok_or(())?
        };

        if status == 0xff {
            let meta_type = *track.get(cursor).ok_or(())?;
            cursor += 1;
            let length = read_vlq(track, &mut cursor)? as usize;
            let end = cursor
                .checked_add(length)
                .filter(|end| *end <= track.len())
                .ok_or(())?;
            if meta_type == 0x51 && length == 3 {
                let tempo = (u32::from(track[cursor]) << 16)
                    | (u32::from(track[cursor + 1]) << 8)
                    | u32::from(track[cursor + 2]);
                if tempo > 0 {
                    events.push(TimedEvent {
                        tick,
                        order: *order,
                        kind: EventKind::Tempo(tempo),
                    });
                    *order += 1;
                }
            }
            cursor = end;
            continue;
        }
        if status == 0xf0 || status == 0xf7 {
            let length = read_vlq(track, &mut cursor)? as usize;
            cursor = cursor
                .checked_add(length)
                .filter(|end| *end <= track.len())
                .ok_or(())?;
            continue;
        }

        let command = status & 0xf0;
        let channel = status & 0x0f;
        let first_data = *track.get(cursor).ok_or(())?;
        if first_data & 0x80 != 0 {
            return Err(());
        }
        cursor += 1;
        let second_data = if matches!(command, 0xc0 | 0xd0) {
            0
        } else {
            let byte = *track.get(cursor).ok_or(())?;
            if byte & 0x80 != 0 {
                return Err(());
            }
            cursor += 1;
            byte
        };

        let kind = match command {
            0x80 => Some(EventKind::NoteOff {
                channel,
                pitch: first_data,
            }),
            0x90 if second_data == 0 => Some(EventKind::NoteOff {
                channel,
                pitch: first_data,
            }),
            0x90 => Some(EventKind::NoteOn {
                channel,
                pitch: first_data,
                velocity: second_data,
            }),
            0xa0 | 0xb0 | 0xc0 | 0xd0 | 0xe0 => None,
            _ => return Err(()),
        };
        if let Some(kind) = kind {
            events.push(TimedEvent {
                tick,
                order: *order,
                kind,
            });
            *order += 1;
        }
    }
    Ok(())
}

fn build_notes(events: &[TimedEvent], division: u16) -> Result<Vec<Note>, ()> {
    let mut tempo = 500_000u32;
    let mut last_tick = 0u64;
    let mut seconds = 0.0f64;
    let mut active = HashMap::<(u8, u8), Vec<(f64, u8)>>::new();
    let mut notes = Vec::new();

    for event in events {
        seconds += (event.tick - last_tick) as f64 * f64::from(tempo)
            / (f64::from(division) * 1_000_000.0);
        last_tick = event.tick;
        match event.kind {
            EventKind::Tempo(value) => tempo = value,
            EventKind::NoteOn {
                channel,
                pitch,
                velocity,
            } => active
                .entry((channel, pitch))
                .or_default()
                .push((seconds, velocity)),
            EventKind::NoteOff { channel, pitch } => {
                if let Some(starts) = active.get_mut(&(channel, pitch))
                    && let Some((start, velocity)) = starts.pop()
                {
                    notes.push(Note {
                        pitch,
                        velocity,
                        start,
                        end: seconds.max(start + 0.01),
                    });
                }
            }
        }
    }
    for ((_, pitch), starts) in active {
        for (start, velocity) in starts {
            notes.push(Note {
                pitch,
                velocity,
                start,
                end: start + 0.5,
            });
        }
    }
    if notes.len() > 256 {
        return Err(());
    }
    Ok(notes)
}

fn synthesize(notes: &[Note], sample_rate: u32) -> Result<Vec<StereoFrame>, ()> {
    if sample_rate == 0 {
        return Err(());
    }
    let release = 0.12;
    let duration = notes
        .iter()
        .map(|note| note.end + release)
        .fold(0.0f64, f64::max);
    if duration <= 0.0 || duration > MAX_AUDIO_SECONDS as f64 {
        return Err(());
    }
    let frame_count = (duration * f64::from(sample_rate)).ceil() as usize;
    let mut output = vec![[0.0; 2]; frame_count];
    for note in notes {
        let start = (note.start * f64::from(sample_rate)) as usize;
        let end = ((note.end + release) * f64::from(sample_rate)).ceil() as usize;
        let frequency = 440.0 * 2.0f64.powf((f64::from(note.pitch) - 69.0) / 12.0);
        let amplitude = f64::from(note.velocity) / 127.0 * 0.18;
        for (index, frame) in output
            .iter_mut()
            .enumerate()
            .take(end.min(frame_count))
            .skip(start)
        {
            let elapsed = index as f64 / f64::from(sample_rate) - note.start;
            let envelope = if elapsed < 0.01 {
                elapsed / 0.01
            } else if index as f64 / f64::from(sample_rate) > note.end {
                ((note.end + release - index as f64 / f64::from(sample_rate)) / release).max(0.0)
            } else {
                1.0
            };
            let phase = std::f64::consts::TAU * frequency * elapsed.max(0.0);
            let sample = ((phase.sin() + 0.2 * (phase * 2.0).sin()) * amplitude * envelope) as f32;
            frame[0] += sample;
            frame[1] += sample;
        }
    }
    Ok(output)
}

fn read_vlq(data: &[u8], cursor: &mut usize) -> Result<u32, ()> {
    let mut value = 0u32;
    for _ in 0..4 {
        let byte = *data.get(*cursor).ok_or(())?;
        *cursor += 1;
        value = (value << 7) | u32::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(())
}

fn read_u16(bytes: &[u8]) -> Result<u16, ()> {
    Ok(u16::from_be_bytes(bytes.try_into().map_err(|_| ())?))
}

fn read_u32(bytes: &[u8]) -> Result<u32, ()> {
    Ok(u32::from_be_bytes(bytes.try_into().map_err(|_| ())?))
}
