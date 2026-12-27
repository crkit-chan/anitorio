//! Wrappers around different check types.
//!
//! A `Check` simply computes the checksum for a block and keeps track of the number of
//! bytes that went into that checksum.
//!
//! The [`flate2::Crc`] implementation is used for Crc32 with a thin wrapper, and for
//! the Adler Check the `ader32*` family of functions from zlib is wrapped.
//!
//! Additionally, there is a passthrough check to allow for compressions types that
//! can bypass this check.
#[cfg(feature = "any_zlib")]
use adler2::Adler32 as Adler32Hasher;
#[cfg(feature = "deflate")]
use flate2::Crc;

pub trait Check {
    /// Current checksum
    fn sum(&self) -> u32;

    /// Amount input to the check
    fn amount(&self) -> u64;

    /// Create a new [`Check`] Object
    fn new() -> Self
    where Self: Sized;

    /// Update the [`Check`] object with more bytes.
    fn update(&mut self, bytes: &[u8]);

    /// Combine two like [`Check`] objects.
    fn combine(&mut self, other: &Self)
    where Self: Sized;
}

/// LibDeflates impl of CRC, this does not implement `combine`
#[cfg(feature = "libdeflate")]
pub struct LibDeflateCrc {
    crc:    libdeflater::Crc,
    amount: u64,
}

#[cfg(feature = "libdeflate")]
impl Check for LibDeflateCrc {
    #[inline]
    fn sum(&self) -> u32 {
        self.crc.sum()
    }

    #[inline]
    fn amount(&self) -> u64 {
        self.amount
    }

    #[inline]
    fn new() -> Self
    where Self: Sized {
        Self { crc: libdeflater::Crc::new(), amount: 0 }
    }

    #[inline]
    fn update(&mut self, bytes: &[u8]) {
        self.amount += bytes.len() as u32;
        self.crc.update(bytes);
    }

    /// Not needed for or implemented for libdeflate.
    ///
    /// Calling this is an error.
    fn combine(&mut self, _other: &Self)
    where Self: Sized {
        unimplemented!()
    }
}

/// The Adler-32 check implementation.
#[cfg(feature = "any_zlib")]
pub struct Adler32 {
    sum:    u32,
    amount: u64,
}

#[cfg(feature = "any_zlib")]
impl Check for Adler32 {
    #[inline]
    fn sum(&self) -> u32 {
        self.sum
    }

    #[inline]
    fn amount(&self) -> u64 {
        self.amount
    }

    #[inline]
    fn new() -> Self {
        Self { sum: Adler32Hasher::new().checksum(), amount: 0 }
    }

    #[inline]
    fn update(&mut self, bytes: &[u8]) {
        self.amount += bytes.len() as u64;

        let mut checksum = Adler32Hasher::from_checksum(self.sum);
        checksum.write_slice(bytes);
        self.sum = checksum.checksum();
    }

    #[inline]
    fn combine(&mut self, other: &Self) {
        const MOD: u64 = 65_521;

        let a1 = u64::from(self.sum & 0xFFFF);
        let b1 = u64::from(self.sum >> 16);
        let a2 = u64::from(other.sum & 0xFFFF);
        let b2 = u64::from(other.sum >> 16);

        let len2 = u64::from(other.amount) % MOD;

        let a = (a1 + a2 + MOD - 1) % MOD;
        let b = (b1 + b2 + len2 * (a1 + MOD - 1)) % MOD;

        self.sum = ((b as u32) << 16) | (a as u32);
        self.amount += other.amount;
    }
}

/// The crc32 check implementation for Gzip
#[cfg(feature = "deflate")]
pub struct Crc32 {
    crc: Crc,
}

#[cfg(feature = "deflate")]
impl Check for Crc32 {
    #[inline]
    fn sum(&self) -> u32 {
        self.crc.sum()
    }

    #[inline]
    fn amount(&self) -> u64 {
        self.crc.amount().into()
    }

    #[inline]
    fn new() -> Self {
        let crc = flate2::Crc::new();
        Self { crc }
    }

    #[inline]
    fn update(&mut self, bytes: &[u8]) {
        self.crc.update(bytes);
    }

    #[inline]
    fn combine(&mut self, other: &Self) {
        self.crc.combine(&other.crc);
    }
}

/// A passthrough check object that performs no calculations and no-ops all calls.
pub struct PassThroughCheck {}

#[allow(unused)]
impl Check for PassThroughCheck {
    #[inline]
    fn sum(&self) -> u32 {
        0
    }

    #[inline]
    fn amount(&self) -> u64 {
        0
    }

    #[inline]
    fn new() -> Self
    where Self: Sized {
        Self {}
    }

    #[inline]
    fn update(&mut self, bytes: &[u8]) {}

    #[inline]
    fn combine(&mut self, other: &Self)
    where Self: Sized {
    }
}
