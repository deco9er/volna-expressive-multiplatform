//! Tiny deterministic transforms on decoded in-memory input. No I/O or retained PCM.

/// Sample at most 16×16 tile centers. A small histogram picks a representative
/// opaque color deterministically; ignore washed-out borders and transparent art.
/// Four color levels per channel; averaged RGB comes from the winning bin.
pub fn cover_tint(bytes: &[u8], width: u32, height: u32) -> Option<[u8; 3]> {
    let (w,h) = (width as usize, height as usize);
    if w == 0 || h == 0 || w.checked_mul(h)?.checked_mul(4)? != bytes.len() { return None; }
    let (nx, ny) = (w.min(16), h.min(16));
    let mut bins = [[0u32; 4]; 64]; // count and RGB sums
    for iy in 0..ny {
        let y = ((2*iy as u64 + 1) * h as u64 / (2*ny as u64)) as usize;
        for ix in 0..nx {
            let x = ((2*ix as u64 + 1) * w as u64 / (2*nx as u64)) as usize;
            let p = &bytes[4*(y*w + x)..][..4];
            let (r,g,b) = (p[0],p[1],p[2]);
            let (max,min) = (r.max(g).max(b),r.min(g).min(b));
            if p[3] < 192 || max - min < 20 || max < 36 || min > 228 { continue; }
            let k = ((r as usize >> 6) << 4) | ((g as usize >> 6) << 2) | (b as usize >> 6);
            let e = &mut bins[k];
            e[0] += 1; e[1] += r as u32; e[2] += g as u32; e[3] += b as u32;
        }
    }
    let e = bins.iter().max_by_key(|e| e[0])?;
    if e[0] == 0 { None } else { Some(std::array::from_fn(|i| (e[i+1]/e[0]) as u8)) }
}

/// Visual loudness of a short recent mixer tail, not FFT, BPM or beat tracking.
/// Called from the UI; the audio callback does not allocate or run this math.
#[derive(Default)]
pub struct LevelMeter {
    seen: u32,
    level: f32,
}
impl LevelMeter {
    /// Start from the current write marker: never animate stale audio on resume.
    pub fn reset(&mut self, writes: u32) { self.seen = writes; self.level = 0.0; }
    pub fn poll(&mut self, writes: u32, samples: &[f32]) -> f32 {
        if self.seen == writes || samples.is_empty() { self.level = 0.0; return 0.0; }
        self.seen = writes;
        let energy: f32 = samples.iter().map(|&s| {
            let s = if s.is_finite() { s.clamp(-1.0,1.0) } else { 0.0 };
            s*s
        }).sum();
        let rms = (energy / samples.len() as f32).sqrt();
        let target = ((rms - 0.012).max(0.0) * 2.2).min(1.0);
        let speed = if target > self.level { 0.62 } else { 0.29 };
        self.level += speed * (target - self.level);
        if self.level < 0.003 { self.level = 0.0; }
        self.level
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn rejects_bad_images() {
        for (p,w,h) in [(&[][..],0,0),(&[][..],1,1),(&[0u8;7][..],2,1),(&[0u8;4][..],u32::MAX,u32::MAX)] {
            assert_eq!(cover_tint(p,w,h),None);
        }
    }
    #[test] fn ignores_neutral_and_transparent() {
        for a in [[255,0,0,0],[255,0,0,191],[250,250,250,255],[2,18,3,255],[85,87,83,255]] {
            assert_eq!(cover_tint(&a,1,1),None);
        }
    }
    #[test] fn area_majority_and_mean() {
        let b = [[255,255,255,255],[200,39,70,255],[201,35,78,255],[4,200,30,255]].concat();
        assert_eq!(cover_tint(&b,4,1),Some([200,37,74]));
    }
    #[test] fn bounding_and_determinism() {
        let p = [160,65,112,255].repeat(1023*17);
        assert_eq!(cover_tint(&p,1023,17),Some([160,65,112]));
        assert_eq!(cover_tint(&[190,30,30,255],1,1),Some([190,30,30]));
    }
    #[test] fn digital_tone_and_silence() {
        let mut m = LevelMeter::default();
        let tone: [f32;32] = std::array::from_fn(|i| (std::f32::consts::TAU*i as f32/8.0).sin()*0.5);
        assert_eq!(m.poll(1,&[0.0;32]),0.0);
        let r = m.poll(2,&tone); assert!(r > 0.4 && r < 0.6);
        let r2 = m.poll(3,&tone); assert!(r2 > r);
        assert!(m.poll(4,&[0.0;32]) < r2);
        for w in 5..35 { m.poll(w,&[0.0;32]); } assert_eq!(m.level,0.0);
    }
    #[test] fn stale_snapshot_pause_wrap_and_invalid_pcm() {
        let mut m=LevelMeter::default();
        m.reset(u32::MAX); assert_eq!(m.poll(u32::MAX,&[1.0;32]),0.0);
        assert!(m.poll(0,&[f32::MAX;32]) > 0.0); assert_eq!(m.poll(0,&[1.0;32]),0.0);
        for s in [&[][..], &[f32::INFINITY,f32::NAN][..], &[0.001f32;32][..]] {
            m.reset(1); assert_eq!(m.poll(2,s),0.0);
        }
    }
}

/// Compare short peaks with their own moving floors. A snare or clap can
/// trigger a pulse even when there is no low-frequency content.
#[derive(Default)]
pub struct CoverPulse { bass: f32, wide: f32, pulse: f32 }
impl CoverPulse {
    fn onset(floor: &mut f32, sample: f32) -> f32 {
        let v = if sample.is_finite() { sample.clamp(0.0,1.0) } else { 0.0 };
        let rise = ((v - *floor * 1.04 - 0.002) / (*floor * 0.56 + 0.018)).clamp(0.0, 1.0);
        *floor += (v - *floor) * 0.20;
        rise
    }
    pub fn sample(&mut self, bass: f32, wide: f32) -> f32 {
        let attack = Self::onset(&mut self.bass, bass).max(Self::onset(&mut self.wide, wide));
        self.pulse = attack.max(self.pulse * 0.69);
        if self.pulse < 0.01 { self.pulse = 0.0; }
        self.pulse
    }
}
#[test]
fn cover_handles_bass_treble_and_silence() {
    let mut p = CoverPulse::default();
    assert_eq!(p.sample(0.0,0.0),0.0);
    assert_eq!(p.sample(0.9,0.0),1.0);
    for _ in 0..40 { p.sample(0.24,0.035); }
    assert_eq!(p.sample(0.24,0.035),0.0);
    assert!(p.sample(0.24,0.07)>0.7);
    for _ in 0..16 { p.sample(0.0,0.0); }
    assert_eq!(p.sample(f32::NAN,f32::INFINITY),0.0);
}
#[test]
fn quiet_percussion_still_drives_bounded_pulses() {
    let mut p = CoverPulse::default();
    for _ in 0..12 {
        let hit = p.sample(0.0,0.026);
        assert!(hit > 0.6 && hit <= 1.0);
        for _ in 0..11 { assert!(p.sample(0.0,0.004) < hit); }
    }
}
