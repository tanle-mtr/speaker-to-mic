/// Linearly resample interleaved stereo f32 samples from `input.len()` to `n_out` samples.
/// Used to absorb clock drift between the WASAPI loopback capture and the VB-Cable render
/// endpoint without dropping whole blocks (ratio is clamped to ±1.5% by the caller).
pub fn linear_resample(input: &[f32], n_out: usize) -> Vec<f32> {
    let n_in = input.len();
    if n_in == 0 || n_out == 0 || n_out == n_in {
        return input.to_vec();
    }
    if n_in == 1 {
        return vec![input[0]; n_out];
    }
    let mut out = Vec::with_capacity(n_out);
    let last = n_in - 1;
    for i in 0..n_out {
        // Map output index onto the input index range.
        let pos = (i as f64) * (last as f64) / ((n_out - 1) as f64);
        let i0 = pos.floor() as usize;
        let i1 = (i0 + 1).min(last);
        let w = (pos - i0 as f64) as f32;
        out.push(input[i0] * (1.0 - w) + input[i1] * w);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_length_is_identity() {
        let src = [0.1, 0.2, -0.3, 0.4];
        assert_eq!(linear_resample(&src, 4), src);
    }

    #[test]
    fn empty_input() {
        assert!(linear_resample(&[], 8).is_empty());
    }

    #[test]
    fn stretch_and_compress_keep_endpoints() {
        let src = [0.0, 0.5, 1.0, 0.5];
        let stretched = linear_resample(&src, 7);
        assert_eq!(stretched.len(), 7);
        assert!((stretched[0] - src[0]).abs() < 1e-6);
        assert!((stretched[6] - src[3]).abs() < 1e-6);
        assert!((stretched[3] - 0.75).abs() < 1e-5);

        let compressed = linear_resample(&src, 3);
        assert_eq!(compressed.len(), 3);
        assert!((compressed[0] - src[0]).abs() < 1e-6);
        assert!((compressed[2] - src[3]).abs() < 1e-6);
    }
}
