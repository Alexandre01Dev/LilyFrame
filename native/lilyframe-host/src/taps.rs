//! The sums of a blur, thirty-two pixels at once: each pixel's own additions one after the other in the order they are
//! written in, in single precision and never fused, so that a sum is bit for bit the one a plain loop gives.
//!
//! (FrogLight is built for its size: no loop of it is made parallel by the compiler. A shadow's blur took 2.6 ns a kernel
//! tap so, five frames of a screen of 120 Hz for the shadows of one.)

#[cfg(target_arch = "aarch64")]
mod four {
    use std::arch::aarch64::*;
    pub use std::arch::aarch64::float32x4_t as Four;

    #[inline(always)]
    pub unsafe fn load(p: *const f32) -> Four {
        unsafe { vld1q_f32(p) }
    }
    #[inline(always)]
    pub unsafe fn store(p: *mut f32, v: Four) {
        unsafe { vst1q_f32(p, v) }
    }
    #[inline(always)]
    pub fn all(v: f32) -> Four {
        unsafe { vdupq_n_f32(v) }
    }
    /// `sum + a * b`, rounded twice.
    #[inline(always)]
    pub fn add_product(sum: Four, a: Four, b: Four) -> Four {
        unsafe { vaddq_f32(sum, vmulq_f32(a, b)) }
    }
}

#[cfg(target_arch = "x86_64")]
mod four {
    use std::arch::x86_64::*;
    pub use std::arch::x86_64::__m128 as Four;

    #[inline(always)]
    pub unsafe fn load(p: *const f32) -> Four {
        unsafe { _mm_loadu_ps(p) }
    }
    #[inline(always)]
    pub unsafe fn store(p: *mut f32, v: Four) {
        unsafe { _mm_storeu_ps(p, v) }
    }
    #[inline(always)]
    pub fn all(v: f32) -> Four {
        // (SSE is in every x86-64.)
        unsafe { _mm_set1_ps(v) }
    }
    #[inline(always)]
    pub fn add_product(sum: Four, a: Four, b: Four) -> Four {
        unsafe { _mm_add_ps(sum, _mm_mul_ps(a, b)) }
    }
}

#[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
mod four {
    pub type Four = [f32; 4];

    #[inline(always)]
    pub unsafe fn load(p: *const f32) -> Four {
        unsafe { p.cast::<Four>().read_unaligned() }
    }
    #[inline(always)]
    pub unsafe fn store(p: *mut f32, v: Four) {
        unsafe { p.cast::<Four>().write_unaligned(v) }
    }
    #[inline(always)]
    pub fn all(v: f32) -> Four {
        [v; 4]
    }
    #[inline(always)]
    pub fn add_product(sum: Four, a: Four, b: Four) -> Four {
        [sum[0] + a[0] * b[0], sum[1] + a[1] * b[1], sum[2] + a[2] * b[2], sum[3] + a[3] * b[3]]
    }
}

/// Each `out[x]`: the sum, from 0, of `values[starts[j] + x] * kernel[j]` for each j in turn.
pub fn weighted(out: &mut [f32], values: &[f32], starts: &[usize], kernel: &[f32]) {
    use four::{add_product, all, load, store};
    let n = out.len();
    assert!(starts.len() == kernel.len() && starts.iter().all(|&s| s.checked_add(n).is_some_and(|end| end <= values.len())));
    let mut x = 0;
    // One block of `$lanes` pixels: its sums stay in registers through the whole kernel.
    macro_rules! block {
        ($lanes:literal: $($sum:ident $at:literal),*) => {
            while x + $lanes <= n {
                $(let mut $sum = all(0.0);)*
                for (&start, &k) in starts.iter().zip(kernel) {
                    let k = all(k);
                    // SAFETY: start + n is within `values` (checked above), and x + $lanes within n.
                    unsafe {
                        let p = values.as_ptr().add(start + x);
                        $($sum = add_product($sum, load(p.add($at)), k);)*
                    }
                }
                // SAFETY: x + $lanes is within `out`.
                unsafe {
                    let p = out.as_mut_ptr().add(x);
                    $(store(p.add($at), $sum);)*
                }
                x += $lanes;
            }
        };
    }
    block!(32: a 0, b 4, c 8, d 12, e 16, f 20, g 24, h 28);
    block!(4: a 0);
    for x in x..n {
        out[x] = starts.iter().zip(kernel).fold(0.0, |sum, (&start, &k)| sum + values[start + x] * k);
    }
}

#[cfg(test)]
mod tests {
    /// Numbers of every size, always the same.
    fn numbers(count: usize, mut seed: u32) -> Vec<f32> {
        (0..count)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as f32 / (1u32 << (seed % 29)) as f32
            })
            .collect()
    }

    #[test]
    fn a_sum_is_the_plain_loops_bit_for_bit() {
        let values = numbers(4096, 7);
        for (n, taps) in [(0, 3), (1, 1), (3, 9), (4, 9), (31, 21), (32, 1), (77, 61), (203, 121)] {
            let kernel = numbers(taps, 11 + n as u32);
            let starts: Vec<usize> = (0..taps).map(|j| (j * 37) % (4096 - n)).collect();
            let mut out = vec![f32::NAN; n];
            super::weighted(&mut out, &values, &starts, &kernel);
            for x in 0..n {
                let mut sum = 0f32;
                for j in 0..taps {
                    sum += values[starts[j] + x] * kernel[j];
                }
                assert_eq!(out[x].to_bits(), sum.to_bits(), "{x} of {n}, {taps} taps");
            }
        }
    }

    #[test]
    #[should_panic]
    fn a_line_past_the_values_is_refused() {
        super::weighted(&mut [0.0; 4], &[0.0; 10], &[7], &[1.0]);
    }
}
