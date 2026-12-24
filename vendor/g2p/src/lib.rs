//! Small GF(2^p) arithmetic with the part of the `g2p` 1.x API that `rqrr` uses.
//!
//! The original generates a 64 KB multiplication table per field, which was 128 KB of the app for
//! QR error correction alone. Multiplying bit by bit needs no table, and `pow` skips leading zero
//! bits, so decoding does not get slower.

use std::ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Sub, SubAssign};

pub trait GaloisField:
    Copy
    + Eq
    + Add<Output = Self>
    + AddAssign
    + Sub<Output = Self>
    + SubAssign
    + Mul<Output = Self>
    + MulAssign
    + Div<Output = Self>
    + DivAssign
{
    /// Number of elements in the field.
    const SIZE: usize;
    const ZERO: Self;
    const ONE: Self;
    /// Its powers are all the non-zero elements.
    const GENERATOR: Self;

    fn pow(self, mut p: usize) -> Self {
        let (mut result, mut base) = (Self::ONE, self);
        while p > 0 {
            if p & 1 == 1 {
                result *= base;
            }
            base *= base;
            p >>= 1;
        }
        result
    }
}

/// Carry-less multiplication reduced by `modulus`, a polynomial of degree `bits`.
pub const fn mul_mod(a: u8, b: u8, bits: u32, modulus: u16) -> u8 {
    let (mut a, mut b, mut product) = (a as u16, b, 0_u16);
    while b > 0 {
        if b & 1 == 1 {
            product ^= a;
        }
        a <<= 1;
        if a >> bits == 1 {
            a ^= modulus;
        }
        b >>= 1;
    }
    product as u8
}

/// Define a field of up to 256 elements. The polynomial `x` must generate it, as it does for the
/// two fields used by QR codes.
#[macro_export]
macro_rules! g2p {
    ($name:ident, $bits:literal, modulus: $modulus:literal) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct $name(pub u8);

        impl $crate::GaloisField for $name {
            const SIZE: usize = 1 << $bits;
            const ZERO: Self = Self(0);
            const ONE: Self = Self(1);
            const GENERATOR: Self = Self(2);
        }

        // In these fields adding and subtracting are the same operation.
        #[allow(clippy::suspicious_arithmetic_impl)]
        impl ::std::ops::Add for $name {
            type Output = Self;
            fn add(self, rhs: Self) -> Self {
                Self(self.0 ^ rhs.0)
            }
        }
        #[allow(clippy::suspicious_arithmetic_impl)]
        impl ::std::ops::Sub for $name {
            type Output = Self;
            fn sub(self, rhs: Self) -> Self {
                Self(self.0 ^ rhs.0)
            }
        }
        impl ::std::ops::Mul for $name {
            type Output = Self;
            fn mul(self, rhs: Self) -> Self {
                Self($crate::mul_mod(self.0, rhs.0, $bits, $modulus))
            }
        }
        #[allow(clippy::suspicious_arithmetic_impl)]
        impl ::std::ops::Div for $name {
            type Output = Self;
            fn div(self, rhs: Self) -> Self {
                assert!(rhs.0 != 0, "division by zero");
                self * $crate::GaloisField::pow(rhs, (1 << $bits) - 2)
            }
        }
        impl ::std::ops::AddAssign for $name {
            fn add_assign(&mut self, rhs: Self) {
                *self = *self + rhs;
            }
        }
        impl ::std::ops::SubAssign for $name {
            fn sub_assign(&mut self, rhs: Self) {
                *self = *self - rhs;
            }
        }
        impl ::std::ops::MulAssign for $name {
            fn mul_assign(&mut self, rhs: Self) {
                *self = *self * rhs;
            }
        }
        impl ::std::ops::DivAssign for $name {
            fn div_assign(&mut self, rhs: Self) {
                *self = *self / rhs;
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::GaloisField;

    g2p!(GF16, 4, modulus: 0b1_0011);
    g2p!(GF256, 8, modulus: 0b1_0001_1101);

    /// Schoolbook product followed by polynomial division.
    fn reference(a: u32, b: u32, bits: u32, modulus: u32) -> u8 {
        let mut p = (0..bits)
            .filter(|i| b >> i & 1 == 1)
            .fold(0, |p, i| p ^ (a << i));
        for i in (bits..2 * bits).rev() {
            if p >> i & 1 == 1 {
                p ^= modulus << (i - bits);
            }
        }
        p as u8
    }

    #[test]
    fn every_product_and_quotient_is_right() {
        for a in 0..=255_u8 {
            for b in 0..=255_u8 {
                let p = GF256(a) * GF256(b);
                assert_eq!(p.0, reference(a.into(), b.into(), 8, 0b1_0001_1101));
                if b != 0 {
                    assert_eq!(p / GF256(b), GF256(a));
                }
                if a < 16 && b < 16 {
                    let p = GF16(a) * GF16(b);
                    assert_eq!(p.0, reference(a.into(), b.into(), 4, 0b1_0011));
                }
            }
        }
    }

    #[test]
    fn generators_reach_every_element() {
        let mut seen = [false; 256];
        for i in 0..255 {
            seen[GF256::GENERATOR.pow(i).0 as usize] = true;
        }
        assert_eq!(seen.iter().filter(|s| **s).count(), 255);
        assert_eq!(GF256::GENERATOR.pow(255), GF256::ONE);
        assert_eq!(GF16::GENERATOR.pow(15), GF16::ONE);
        assert!((1..15).all(|i| GF16::GENERATOR.pow(i) != GF16::ONE));
    }
}
