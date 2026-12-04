use super::{MAX_AUDIO_SECONDS, StereoFrame};

pub(super) fn decode(data: &[u8], output_rate: u32) -> Result<Vec<StereoFrame>, ()> {
    if data.get(..4) != Some(b"RIFF") || data.get(8..12) != Some(b"WAVE") {
        return Err(());
    }

    let mut offset = 12usize;
    let mut format = None;
    let mut samples = None;
    while offset
        .checked_add(8)
        .filter(|end| *end <= data.len())
        .is_some()
    {
        let id = &data[offset..offset + 4];
        let size = read_u32(&data[offset + 4..offset + 8])? as usize;
        let chunk_start = offset + 8;
        let chunk_end = chunk_start
            .checked_add(size)
            .filter(|end| *end <= data.len())
            .ok_or(())?;
        let chunk = &data[chunk_start..chunk_end];
        if id == b"fmt " {
            if chunk.len() < 16 {
                return Err(());
            }
            format = Some((
                read_u16(&chunk[0..2])?,
                read_u16(&chunk[2..4])?,
                read_u32(&chunk[4..8])?,
                read_u16(&chunk[12..14])?,
                read_u16(&chunk[14..16])?,
            ));
        } else if id == b"data" {
            samples = Some(chunk);
        }
        offset = chunk_end.checked_add(size & 1).ok_or(())?;
    }

    let (encoding, channels, input_rate, block_align, bits) = format.ok_or(())?;
    let data = samples.ok_or(())?;
    if !(1..=8).contains(&channels) || input_rate == 0 || output_rate == 0 {
        return Err(());
    }
    if !matches!((encoding, bits), (1, 8 | 16 | 24 | 32) | (3, 32)) {
        return Err(());
    }
    let bytes_per_sample = usize::from(bits / 8);
    let expected_align = usize::from(channels) * bytes_per_sample;
    if usize::from(block_align) != expected_align || data.len() % expected_align != 0 {
        return Err(());
    }
    let frame_count = data.len() / expected_align;
    if frame_count == 0 || frame_count as f64 / f64::from(input_rate) > MAX_AUDIO_SECONDS as f64 {
        return Err(());
    }

    let mut decoded = Vec::with_capacity(frame_count);
    for frame in data.chunks_exact(expected_align) {
        let mut channels_data = Vec::with_capacity(usize::from(channels));
        for sample in frame.chunks_exact(bytes_per_sample) {
            channels_data.push(decode_sample(sample, encoding, bits)?);
        }
        let left = channels_data[0];
        let right = channels_data.get(1).copied().unwrap_or(left);
        let extra_count = channels_data.len().saturating_sub(2);
        if extra_count == 0 {
            decoded.push([left, right]);
        } else {
            let extra = channels_data[2..].iter().sum::<f32>() / extra_count as f32 * 0.5;
            decoded.push([left * 0.75 + extra, right * 0.75 + extra]);
        }
    }

    resample(&decoded, input_rate, output_rate)
}

fn decode_sample(sample: &[u8], encoding: u16, bits: u16) -> Result<f32, ()> {
    let value = match (encoding, bits) {
        (1, 8) => (f32::from(sample[0]) - 128.0) / 128.0,
        (1, 16) => f32::from(i16::from_le_bytes([sample[0], sample[1]])) / 32_768.0,
        (1, 24) => {
            let raw =
                i32::from(sample[0]) | (i32::from(sample[1]) << 8) | (i32::from(sample[2]) << 16);
            let signed = (raw << 8) >> 8;
            signed as f32 / 8_388_608.0
        }
        (1, 32) => i32::from_le_bytes(sample.try_into().map_err(|_| ())?) as f32 / 2_147_483_648.0,
        (3, 32) => f32::from_le_bytes(sample.try_into().map_err(|_| ())?),
        _ => return Err(()),
    };
    if value.is_finite() {
        Ok(value.clamp(-1.0, 1.0))
    } else {
        Ok(0.0)
    }
}

fn resample(
    input: &[StereoFrame],
    input_rate: u32,
    output_rate: u32,
) -> Result<Vec<StereoFrame>, ()> {
    let output_len = input.len() as f64 * f64::from(output_rate) / f64::from(input_rate);
    let max_output_len = f64::from(output_rate) * MAX_AUDIO_SECONDS as f64;
    if !output_len.is_finite() || output_len > max_output_len || output_len > usize::MAX as f64 {
        return Err(());
    }
    let output_len = output_len.floor() as usize;
    let mut output = Vec::with_capacity(output_len.max(1));
    for index in 0..output_len {
        let position = index as f64 * f64::from(input_rate) / f64::from(output_rate);
        let first = position.floor() as usize;
        let second = (first + 1).min(input.len() - 1);
        let mix = (position - first as f64) as f32;
        output.push([
            input[first][0] + (input[second][0] - input[first][0]) * mix,
            input[first][1] + (input[second][1] - input[first][1]) * mix,
        ]);
    }
    Ok(output)
}

fn read_u16(bytes: &[u8]) -> Result<u16, ()> {
    Ok(u16::from_le_bytes(bytes.try_into().map_err(|_| ())?))
}

fn read_u32(bytes: &[u8]) -> Result<u32, ()> {
    Ok(u32::from_le_bytes(bytes.try_into().map_err(|_| ())?))
}
