/// Minimal deterministic generator (Marsaglia xorshift32), so the core needs no `rand`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct XorShift32(u32);

impl XorShift32 {
    const FALLBACK_SEED: u32 = 0x9E37_79B9;

    /// Zero is the one state xorshift can never leave, so it maps to a fixed constant.
    #[must_use]
    pub(super) const fn new(seed: u32) -> Self {
        Self(if seed == 0 { Self::FALLBACK_SEED } else { seed })
    }

    pub(super) const fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    pub(super) const fn next_u16(&mut self) -> u16 {
        (self.next() >> 16) as u16
    }

    pub(super) const fn percent(&mut self, chance: u32) -> bool {
        (self.next_u16() as u32) % 100 < chance
    }

    /// Uniform integer in `min..=max`.
    pub(super) const fn range(&mut self, min: u16, max: u16) -> u16 {
        min + self.next_u16() % (max - min + 1)
    }
}
