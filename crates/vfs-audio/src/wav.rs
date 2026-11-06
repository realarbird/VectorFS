//! A 16-bit PCM WAV writer for offline renders.

use std::io::{self, Write};

/// Writes interleaved samples in [-1, 1] as 16-bit PCM.
pub fn write(mut out: impl Write, samples: &[f32], channels: u16, rate: u32) -> io::Result<()> {
    let bytes = u32::try_from(samples.len() * 2).map_err(|_| io::Error::other("render too long"))?;
    let block = channels * 2;
    out.write_all(b"RIFF")?;
    out.write_all(&(36 + bytes).to_le_bytes())?;
    out.write_all(b"WAVEfmt ")?;
    out.write_all(&16u32.to_le_bytes())?;
    out.write_all(&1u16.to_le_bytes())?;
    out.write_all(&channels.to_le_bytes())?;
    out.write_all(&rate.to_le_bytes())?;
    out.write_all(&(rate * u32::from(block)).to_le_bytes())?;
    out.write_all(&block.to_le_bytes())?;
    out.write_all(&16u16.to_le_bytes())?;
    out.write_all(b"data")?;
    out.write_all(&bytes.to_le_bytes())?;
    for sample in samples {
        let value = (sample.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
        out.write_all(&value.to_le_bytes())?;
    }
    out.flush()
}

#[cfg(test)]
mod tests {
    #[test]
    fn header_matches_the_data() {
        let mut bytes = Vec::new();
        super::write(&mut bytes, &[0.0, 1.0, -1.0, 0.5], 2, 48_000).expect("write");
        assert_eq!(bytes.len(), 44 + 8);
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(bytes[40..44].try_into().expect("size")), 8);
        assert_eq!(i16::from_le_bytes([bytes[46], bytes[47]]), 32_767);
    }
}
