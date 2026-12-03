//! Dense bitset of received chunks (LSB first).

#[derive(Clone, Debug)]
pub struct Bitmap {
    bytes: Vec<u8>,
    n: u64,
}

impl Bitmap {
    pub fn new(n: u64) -> Self {
        Self {
            bytes: vec![0u8; (n as usize).div_ceil(8)],
            n,
        }
    }

    pub fn from_bytes(bytes: Vec<u8>, n: u64) -> Option<Self> {
        let want = (n as usize).div_ceil(8);
        if bytes.len() > want {
            return None;
        }
        let mut b = bytes;
        b.resize(want, 0);
        Some(Self { bytes: b, n })
    }

    pub fn len(&self) -> u64 {
        self.n
    }

    pub fn is_empty(&self) -> bool {
        self.n == 0
    }

    pub fn get(&self, i: u64) -> bool {
        if i >= self.n {
            return false;
        }
        self.bytes[(i / 8) as usize] & (1 << (i % 8)) != 0
    }

    pub fn set(&mut self, i: u64) {
        if i < self.n {
            self.bytes[(i / 8) as usize] |= 1 << (i % 8);
        }
    }

    pub fn count(&self) -> u64 {
        self.bytes.iter().map(|b| b.count_ones() as u64).sum()
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn to_vec(&self) -> Vec<u8> {
        self.bytes.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let mut b = Bitmap::new(13);
        b.set(0);
        b.set(7);
        b.set(12);
        assert_eq!(b.count(), 3);
        assert!(b.get(0) && b.get(7) && b.get(12));
        assert!(!b.get(1) && !b.get(13));
        let c = Bitmap::from_bytes(b.to_vec(), 13).unwrap();
        assert_eq!(c.count(), 3);
    }
}
