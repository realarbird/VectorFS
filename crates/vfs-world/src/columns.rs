//! The bundled databases' files: columns, so alike values lie together, to be deflated.

use crate::error::WorldError;

/// More than a file can ever need to unpack to: a damaged one can't ask for more.
pub const MOST_BYTES: u64 = 16 << 20;
pub const BAD: WorldError = WorldError::Database("the file is damaged");

#[derive(Default)]
pub struct Out(pub Vec<u8>);

impl Out {
    pub fn count(&mut self, n: usize) {
        self.0.extend(u32::try_from(n).expect("a small table").to_le_bytes());
    }
    pub fn text<'a>(&mut self, lines: impl Iterator<Item = &'a str>) {
        let mut all = String::new();
        for line in lines {
            assert!(!line.contains('\n'), "a line break in {line:?}");
            all.push_str(line);
            all.push('\n');
        }
        self.count(all.len());
        self.0.extend(all.bytes());
    }
    /// Values with their like bytes together, which deflates better.
    pub fn column<const N: usize>(&mut self, values: impl Iterator<Item = [u8; N]> + Clone) {
        for byte in 0..N {
            self.0.extend(values.clone().map(|v| v[byte]));
        }
    }
}

pub struct In<'a>(pub &'a [u8]);

impl<'a> In<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], WorldError> {
        let (taken, rest) = self.0.split_at_checked(n).ok_or(BAD)?;
        self.0 = rest;
        Ok(taken)
    }
    pub fn count(&mut self) -> Result<usize, WorldError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().map_err(|_| BAD)?) as usize)
    }
    pub fn text(&mut self) -> Result<Vec<&'a str>, WorldError> {
        let n = self.count()?;
        let all = std::str::from_utf8(self.take(n)?).map_err(|_| BAD)?;
        if all.is_empty() {
            return Ok(Vec::new());
        }
        Ok(all.strip_suffix('\n').ok_or(BAD)?.split('\n').collect())
    }
    pub fn lines(&mut self, n: usize) -> Result<std::vec::IntoIter<&'a str>, WorldError> {
        let lines = self.text()?;
        if lines.len() == n { Ok(lines.into_iter()) } else { Err(BAD) }
    }
    pub fn column<const N: usize>(&mut self, n: usize) -> Result<Vec<[u8; N]>, WorldError> {
        let bytes = self.take(n.checked_mul(N).ok_or(BAD)?)?;
        Ok((0..n).map(|i| std::array::from_fn(|byte| bytes[byte * n + i])).collect())
    }
    pub fn i32s(&mut self, n: usize) -> Result<Vec<i32>, WorldError> {
        Ok(self.column(n)?.into_iter().map(i32::from_le_bytes).collect())
    }
    pub fn u16s(&mut self, n: usize) -> Result<Vec<u16>, WorldError> {
        Ok(self.column(n)?.into_iter().map(u16::from_le_bytes).collect())
    }
}
