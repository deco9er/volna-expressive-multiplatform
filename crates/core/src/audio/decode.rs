//! Декодер трека на symphonia: MP3, AAC и FLAC, в том числе внутри MP4.
//!
//! Декодер rodio не открывает MP4 (паника «Seek errors should not occur during
//! initialization»): поток с перемоткой symphonia открывает, только зная длину файла, а rodio
//! её не передаёт. Lossless Яндекс отдаёт только как `flac-mp4`, поэтому свой декодер. Сэмплы
//! идут в f32 как есть: в 16 битах, как у rodio, lossless в 24 бита терял бы младшие биты ещё до
//! эквалайзера.

use rodio::source::SeekError;
use rodio::Source;
use std::io::{Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use symphonia::core::audio::{Channels, SampleBuffer, SignalSpec};
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::TimeBase;

/// Сколько битых пакетов подряд пропустить, прежде чем считать трек оборвавшимся (как у rodio).
const MAX_DECODE_RETRIES: usize = 3;

/// Поток трека для symphonia. Пока формат открывается, перемотки «нет»: с ней демультиплексор
/// MP4 обходит все атомы до конца файла и ждёт, пока докачается весь трек (FLAC — 30–40 МБ), а
/// без неё читает заголовок до `mdat` и начинает играть. MP3 и AAC без длины файла открываются
/// так же, как у rodio. После открытия перемотка нужна для seek.
struct Input<R> {
    inner: R,
    seekable: Arc<AtomicBool>,
    byte_length: Box<dyn Fn() -> Option<u64> + Send + Sync>,
}

impl<R: Read> Read for Input<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.inner.read(buf)
    }
}

impl<R: Seek> Seek for Input<R> {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.inner.seek(pos)
    }
}

impl<R: Read + Seek + Send + Sync> MediaSource for Input<R> {
    fn is_seekable(&self) -> bool {
        self.seekable.load(Ordering::Relaxed)
    }

    fn byte_len(&self) -> Option<u64> {
        // Hide length during probing to retain startup-before-download for MP4.
        // Once the format reader has opened, seekable FLAC requires the actual
        // byte length (otherwise Symphonia rejects every seek as Unseekable).
        if self.seekable.load(Ordering::Relaxed) { (self.byte_length)() } else { None }
    }
}

pub struct Decoded {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn symphonia::core::codecs::Decoder>,
    track: u32,
    spec: SignalSpec,
    buffer: SampleBuffer<f32>,
    at: usize,
    total: Option<Duration>,
    time_base: Option<TimeBase>,
}

impl Decoded {
    /// Формат определяется по первым байтам, как у rodio.
    pub fn open<R: Read + Seek + Send + Sync + 'static>(mut inner: R) -> Result<Decoded, String> {
        // The generic local-source entry point may inspect its length. Streaming
        // downloads instead pass the nonblocking length callback below.
        let at = inner.stream_position().map_err(|e| e.to_string())?;
        let len = inner.seek(SeekFrom::End(0)).ok();
        inner.seek(SeekFrom::Start(at)).map_err(|e| e.to_string())?;
        Self::open_stream_with_length(inner, false, move || len)
    }

    #[cfg(test)]
    pub(crate) fn open_stream<R: Read + Seek + Send + Sync + 'static>(inner: R, expect_flac: bool) -> Result<Decoded, String> {
        Self::open_stream_with_length(inner, expect_flac, || None)
    }

    /// Open a growing file without seeking during format probing. The callback
    /// supplies Content-Length when known, or the completed size later; it must
    /// never read/seek the media or block on the rest of the download.
    pub(crate) fn open_stream_with_length<R: Read + Seek + Send + Sync + 'static>(
        inner: R, expect_flac: bool, length: impl Fn() -> Option<u64> + Send + Sync + 'static,
    ) -> Result<Decoded, String> {
        let seekable = Arc::new(AtomicBool::new(false));
        let input = Input { inner, seekable: seekable.clone(), byte_length: Box::new(length) };
        let mss = MediaSourceStream::new(Box::new(input), Default::default());
        let opts = FormatOptions { enable_gapless: true, ..Default::default() };
        let probed = symphonia::default::get_probe()
            .format(&Hint::new(), mss, &opts, &MetadataOptions::default())
            .map_err(|e| format!("формат: {e}"))?;
        seekable.store(true, Ordering::Relaxed);
        let format = probed.format;
        let track = format.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL).ok_or("нет звуковой дорожки")?;
        if expect_flac && track.codec_params.codec != symphonia::core::codecs::CODEC_TYPE_FLAC {
            return Err("вместо FLAC получен другой кодек".into());
        }
        let total = track.codec_params.time_base.zip(track.codec_params.n_frames).map(|(base, n)| {
            let t = base.calc_time(n);
            Duration::from_secs(t.seconds) + Duration::from_secs_f64(t.frac)
        });
        let decoder = symphonia::default::get_codecs()
            .make(&track.codec_params, &DecoderOptions::default())
            .map_err(|e| format!("кодек: {e}"))?;
        let time_base = track.codec_params.time_base;
        let track = track.id;
        // Заготовка до первого пакета: у SampleBuffer каналов не может быть ноль.
        let spec = SignalSpec::new(44100, Channels::FRONT_LEFT | Channels::FRONT_RIGHT);
        let mut d = Decoded { format, decoder, track, spec, buffer: SampleBuffer::new(0, spec), at: 0, total, time_base };
        if !d.decode_next() {
            return Err("в треке нет звука".into());
        }
        Ok(d)
    }

    /// Следующий пакет своей дорожки в буфер. `false` — трек кончился или оборвался.
    fn decode_next(&mut self) -> bool {
        let mut errors = 0;
        loop {
            let Ok(packet) = self.format.next_packet() else { return false };
            if packet.track_id() != self.track {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(decoded) => {
                    self.spec = *decoded.spec();
                    if self.buffer.capacity() < decoded.capacity() * self.spec.channels.count() {
                        self.buffer = SampleBuffer::new(decoded.capacity() as u64, self.spec);
                    }
                    self.buffer.copy_interleaved_ref(decoded);
                    self.at = 0;
                    return true;
                }
                Err(Error::DecodeError(_)) if errors < MAX_DECODE_RETRIES => errors += 1,
                Err(_) => return false,
            }
        }
    }
}

impl Iterator for Decoded {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.at >= self.buffer.len() && !self.decode_next() {
            return None;
        }
        let x = *self.buffer.samples().get(self.at)?;
        self.at += 1;
        Some(x)
    }
}

impl Source for Decoded {
    fn current_frame_len(&self) -> Option<usize> {
        Some(self.buffer.len().saturating_sub(self.at).max(1))
    }

    fn channels(&self) -> u16 {
        self.spec.channels.count().max(1) as u16
    }

    fn sample_rate(&self) -> u32 {
        self.spec.rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.total
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        // A request at/past the exact end should position at the last valid
        // frame rather than asking FLAC/MP3 to seek into nonexistent data.
        let frame = Duration::from_secs_f64(1.0 / f64::from(self.sample_rate().max(1)));
        let pos = self.total.map_or(pos, |len| pos.min(len.saturating_sub(frame)));
        let time = pos.as_secs_f64().into();
        let seeked = self
            .format
            .seek(SeekMode::Accurate, SeekTo::Time { time, track_id: Some(self.track) })
            .map_err(|_| SeekError::NotSupported { underlying_source: "decode::Decoded" })?;
        self.decoder.reset();
        // Точно на место, как у rodio: после перехода к ближайшему пакету лишние кадры
        // пропускаются.
        let ticks = seeked.required_ts.saturating_sub(seeked.actual_ts);
        // Container timestamps are not necessarily in units of PCM frames.
        // Avoid floating point conversion/overflow and use the audio timebase.
        let mut skip = self.time_base.filter(|t| t.denom > 0).map_or(ticks, |t| {
            let frames = u128::from(ticks) * u128::from(t.numer) * u128::from(self.sample_rate()) / u128::from(t.denom);
            frames.min(u128::from(u64::MAX)) as u64
        });
        loop {
            if !self.decode_next() {
                self.buffer.clear();
                self.at = 0;
                return Err(SeekError::NotSupported { underlying_source: "decode::Decoded incomplete seek" });
            }
            let frames = (self.buffer.len() / self.channels() as usize) as u64;
            if frames > skip {
                self.at = skip as usize * self.channels() as usize;
                return Ok(());
            }
            skip -= frames;
        }
    }
}

#[cfg(test)]
#[test]
fn declared_flac_requires_a_flac_audio_track() {
    use std::io::Cursor;
    let mp3 = include_bytes!("../../tests/fixtures/silence.mp3");
    let flac = include_bytes!("../../tests/fixtures/native.flac");
    let mp4 = include_bytes!("../../tests/fixtures/flac24.m4a");
    assert!(Decoded::open_stream(Cursor::new(&mp4[..]), true).is_ok());
    assert!(Decoded::open_stream(Cursor::new(&mp3[..]), false).is_ok());
    assert!(Decoded::open_stream(Cursor::new(&flac[..]), true).is_ok());
    assert!(Decoded::open_stream(Cursor::new(&mp3[..]), true).is_err());
}

#[cfg(test)]
#[test]
fn seek_with_stream_length_after_probe_for_mp3_flac_and_mp4() {
    use std::io::Cursor;
    use std::sync::atomic::AtomicU64;
    // Existing codec fixtures are short local synthetic/silence files.
    for (bytes, flac) in [
        (&include_bytes!("../../tests/fixtures/silence.mp3")[..], false),
        (&include_bytes!("../../tests/fixtures/native.flac")[..], true),
        (&include_bytes!("../../tests/fixtures/flac24.m4a")[..], true),
    ] {
        // No length available to the decoder while the stream is opening. A
        // later HTTP length/completed-size update enables accurate seeks.
        let len = Arc::new(AtomicU64::new(0));
        let shared = len.clone();
        let mut d = Decoded::open_stream_with_length(Cursor::new(bytes), flac, move || {
            match shared.load(Ordering::Relaxed) { 0 => None, n => Some(n) }
        }).unwrap();
        len.store(bytes.len() as u64, Ordering::Relaxed);
        assert!(d.by_ref().take(128).count() > 0);
        d.try_seek(Duration::from_millis(95)).unwrap();
        assert!(d.by_ref().take(128).count() > 0);
        d.try_seek(Duration::from_millis(15)).unwrap();
        assert!(d.by_ref().take(128).count() > 0);
    }
}
