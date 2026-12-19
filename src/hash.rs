#![allow(clippy::inline_always, reason = "Better in this case")]
#![allow(
    clippy::unimplemented,
    clippy::panic,
    reason = "Should throw unimplemented error in this case"
)]

macro_rules! unimplemented_write {
    ($self:ty, $typ:ty) => {
        ::paste::paste! {
            fn [<write_ $typ>](&mut self, i: $typ) {
                panic!(concat!(stringify!($self), " does not implement write_", stringify!($typ), "({})!"), i)
            }
        }
    };
}
/// Uses a magic constant from fxhash, optimised for speed for hashing singular u32 values.
#[repr(transparent)]
#[derive(Default)]
pub struct U32Hasher(pub u32);
impl core::hash::Hasher for U32Hasher {
    // magic constant from fxhash. For a single 32-bit key that's all it needs!
    #[inline(always)]
    fn finish(&self) -> u64 {
        u64::from(self.0).wrapping_mul(0x517c_c1b7_2722_0a95)
    }
    #[inline(always)]
    fn write_u32(&mut self, i: u32) {
        self.0 = i;
    }

    fn write(&mut self, bytes: &[u8]) {
        panic!("U32Hasher does not implement write({bytes:?})!")
    }

    unimplemented_write!(U32Hasher, i128);
    unimplemented_write!(U32Hasher, i16);
    unimplemented_write!(U32Hasher, i32);
    unimplemented_write!(U32Hasher, i64);
    unimplemented_write!(U32Hasher, i8);
    unimplemented_write!(U32Hasher, isize);
    unimplemented_write!(U32Hasher, u128);
    unimplemented_write!(U32Hasher, u64);
    unimplemented_write!(U32Hasher, u8);
    unimplemented_write!(U32Hasher, usize);
}
impl core::hash::BuildHasher for U32Hasher {
    type Hasher = Self;

    #[inline(always)]
    fn build_hasher(&self) -> Self {
        Self(0)
    }
}

/// Uses a magic constant from fxhash, optimised for speed for hashing singular u32 values.
#[repr(transparent)]
#[derive(Default)]
pub struct U64Hasher(pub u64);
impl core::hash::Hasher for U64Hasher {
    #[inline(always)]
    fn finish(&self) -> u64 {
        self.0.wrapping_mul(0xf135_7aea_2e62_a9c5) // another magic constant from fxhash
    }
    #[inline(always)]
    fn write_u64(&mut self, i: u64) {
        self.0 = i;
    }

    fn write(&mut self, bytes: &[u8]) {
        panic!("U32Hasher does not implement write({bytes:?})!")
    }

    unimplemented_write!(U64Hasher, i128);
    unimplemented_write!(U64Hasher, i16);
    unimplemented_write!(U64Hasher, i32);
    unimplemented_write!(U64Hasher, i64);
    unimplemented_write!(U64Hasher, i8);
    unimplemented_write!(U64Hasher, isize);
    unimplemented_write!(U64Hasher, u128);
    unimplemented_write!(U64Hasher, u32);
    unimplemented_write!(U64Hasher, u8);
    unimplemented_write!(U64Hasher, usize);
}
impl core::hash::BuildHasher for U64Hasher {
    type Hasher = Self;

    #[inline(always)]
    fn build_hasher(&self) -> Self {
        Self(0)
    }
}
