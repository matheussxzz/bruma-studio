use crate::dsp::sample_lanczos_stereo;
use anyhow::{ensure, Result};

pub(crate) struct LoopPlan {
    pub total: u64,
    pub cut: u64,
    pub tail: u64,
    pub overlap: u64,
}

impl LoopPlan {
    pub fn new(total: u64, sample_rate: u32, seconds: u32) -> Self {
        let requested = u64::from(seconds) * u64::from(sample_rate);
        let splice = u64::from(sample_rate) * 2;
        let tail = if requested + splice <= total { requested } else { (total / 3).max(1) };
        let overlap = splice.min(tail / 8).max(1);
        Self { total, cut: total - tail, tail, overlap }
    }

    pub fn output_frame_for_source(&self, frame: u64) -> u64 {
        if frame >= self.cut {
            ((frame - self.cut) as f64 * (self.tail + self.overlap) as f64 / self.tail as f64).round() as u64
        } else {
            frame + self.tail
        }
    }

    pub fn render(
        &self, start: u64, frames: usize, ceiling: f64,
        mut tail: impl FnMut(u64, usize) -> Result<Vec<[f32; 2]>>,
        mut head: impl FnMut(u64, usize) -> Result<Vec<[f32; 2]>>,
    ) -> Result<Vec<[f32; 2]>> {
        let end = start + frames as u64;
        ensure!(end <= self.total, "Trecho do loop fora da duração.");
        if frames == 0 { return Ok(Vec::new()); }
        let mut result = vec![[0.0; 2]; frames];
        let tail_end = self.tail + self.overlap;
        if start < tail_end {
            let ratio = self.tail as f64 / tail_end as f64;
            let last = end.min(tail_end) - 1;
            let source = self.cut + (start as f64 * ratio).floor() as u64;
            let a = source.saturating_sub(5);
            let b = (self.cut + (last as f64 * ratio).floor() as u64 + 7).min(self.total);
            let audio = tail(a, (b - a) as usize)?;
            ensure!(audio.len() == (b - a) as usize, "A cauda do loop terminou antes do previsto.");
            for frame in start..=last {
                let pos = self.cut as f64 - a as f64 + frame as f64 * ratio;
                result[(frame - start) as usize] = sample_lanczos_stereo(&audio, pos).map(|x| x as f32);
            }
        }
        let first_head = start.max(self.tail);
        if first_head < end {
            let audio = head(first_head - self.tail, (end - first_head) as usize)?;
            ensure!(audio.len() == (end - first_head) as usize, "O início do loop terminou antes do previsto.");
            for (index, input) in audio.into_iter().enumerate() {
                let frame = first_head + index as u64;
                let out = &mut result[(frame - start) as usize];
                if frame < tail_end {
                    let phase = ((frame - self.tail) as f64 / self.overlap as f64) * std::f64::consts::FRAC_PI_2;
                    let (incoming, outgoing) = phase.sin_cos();
                    let mixed = [out[0] as f64 * outgoing + input[0] as f64 * incoming,
                        out[1] as f64 * outgoing + input[1] as f64 * incoming];
                    let gain = ceiling / ceiling.max(mixed[0].abs()).max(mixed[1].abs());
                    *out = mixed.map(|sample| (sample * gain) as f32);
                } else {
                    *out = input;
                }
            }
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_tail_and_wraps_to_the_next_original_sample_with_exact_length() -> Result<()> {
        let plan = LoopPlan::new(600_000, 1000, 180);
        let src = |start: u64, count| Ok((start..start + count as u64)
            .map(|n| [n as f32 / 1_000_000.0; 2]).collect());
        let first = plan.render(0, 1, 1.0, src, src)?[0][0];
        let last = plan.render(plan.total - 1, 1, 1.0, src, src)?[0][0];
        assert!((first - 0.42).abs() < 1e-6);
        assert!((first - last - 0.000001).abs() < 1e-7);
        let splice = plan.render(179_000, 5_000, 1.0, src, src)?;
        let parts = [plan.render(179_000, 2_500, 1.0, src, src)?, plan.render(181_500, 2_500, 1.0, src, src)?].concat();
        assert_eq!(splice, parts);
        Ok(())
    }
}
