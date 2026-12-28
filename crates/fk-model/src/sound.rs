//! Звук игры: `.wav`, `.xwm` и `.fuz`. Здесь только файлы; проигрывание и сжатие — дело программы.
//!
//! `.fuz` — озвучка реплики: `FUZE`, версия 1, размер губ, губы (`.lip`), затем обычный `.xwm`. Проверено на 1 510
//! файлах игры. Сам `.xwm` — RIFF с меткой `XWMA`: `fmt ` (вид 0x161), `dpds` (сколько байт звука готово после каждого
//! куска) и `data`. Голоса: 44 100 Гц, 32 кбит/с, почти всегда один канал.
use anyhow::{bail, ensure, Context, Result};

/// Несжатый звук: 16 бит, каналы вперемежку.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pcm {
    pub rate: u32,
    pub channels: u16,
    pub data: Vec<i16>,
}
impl Pcm {
    pub fn seconds(&self) -> f32 {
        self.data.len() as f32 / (self.rate.max(1) as f32 * self.channels.max(1) as f32)
    }
    pub fn mono(&self) -> Pcm {
        let c = self.channels.max(1) as usize;
        Pcm { rate: self.rate, channels: 1, data: self.data.chunks(c).map(|x| (x.iter().map(|v| *v as i32).sum::<i32>() / x.len() as i32) as i16).collect() }
    }
    /// Наибольшая громкость в каждом из `n` отрезков, от 0 до 1.
    pub fn peaks(&self, n: usize) -> Vec<f32> {
        let step = self.data.len().div_ceil(n.max(1)).max(1);
        self.data.chunks(step).map(|c| c.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0) as f32 / 32768.0).collect()
    }
    /// Тише или громче на столько децибел и быстрее во столько раз (высота меняется вместе со скоростью).
    pub fn shaped(&self, db: f32, speed: f32) -> Pcm {
        let c = self.channels.max(1) as usize;
        let (n, g, speed) = (self.data.len() / c, 10f32.powf(db / 20.0), speed.clamp(0.05, 8.0) as f64);
        let at = |i: usize, k: usize| self.data[i.min(n - 1) * c + k] as f32;
        let data = (0..(n as f64 / speed) as usize).flat_map(|i| {
            let x = i as f64 * speed;
            let (a, t) = (x as usize, x.fract() as f32);
            (0..c).map(move |k| ((at(a, k) * (1.0 - t) + at(a + 1, k) * t) * g).clamp(-32768.0, 32767.0) as i16)
        }).collect();
        Pcm { data, ..*self }
    }
    /// Повторять, пока не наберётся столько секунд.
    pub fn repeated(&self, seconds: f32) -> Pcm {
        let n = (seconds / self.seconds().max(0.05)).ceil().clamp(1.0, 1200.0) as usize;
        Pcm { data: self.data.repeat(n), ..*self }
    }
    /// Убрать тишину по краям, оставив по десятой секунды.
    pub fn trimmed(&self) -> Pcm {
        let c = self.channels.max(1) as usize;
        let loud = |x: &[i16]| x.iter().any(|v| v.unsigned_abs() > 400);
        let frames = self.data.len() / c;
        let (a, b) = (self.data.chunks(c).position(loud), self.data.chunks(c).rposition(loud));
        let (Some(a), Some(b)) = (a, b) else { return self.clone() };
        let pad = self.rate as usize / 10;
        Pcm { data: self.data[a.saturating_sub(pad) * c..(b + pad + 1).min(frames) * c].to_vec(), ..*self }
    }
    pub fn wav(&self) -> Vec<u8> {
        let (n, block) = (self.data.len() * 2, self.channels * 2);
        let mut o = Vec::with_capacity(44 + n);
        o.extend(b"RIFF");
        o.extend((36 + n as u32).to_le_bytes());
        o.extend(b"WAVEfmt ");
        o.extend(16u32.to_le_bytes());
        o.extend(1u16.to_le_bytes());
        o.extend(self.channels.to_le_bytes());
        o.extend(self.rate.to_le_bytes());
        o.extend((self.rate * block as u32).to_le_bytes());
        o.extend(block.to_le_bytes());
        o.extend(16u16.to_le_bytes());
        o.extend(b"data");
        o.extend((n as u32).to_le_bytes());
        self.data.iter().for_each(|v| o.extend(v.to_le_bytes()));
        o
    }
}

/// Как описание звука (SNDR) меняет свой файл при каждом запуске.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cue {
    /// Сдвиг частоты и его разброс, в процентах.
    pub shift: f32,
    pub spread: f32,
    /// На сколько децибел тише и разброс громкости.
    pub quiet: f32,
    pub sway: f32,
}
impl Cue {
    /// Громкость в децибелах и скорость для этого броска; числа `a` и `b` — от 0 до 1. Разброс — в обе стороны.
    pub fn roll(&self, a: f32, b: f32) -> (f32, f32) {
        (-self.quiet + self.sway * (2.0 * a - 1.0), 1.0 + (self.shift + self.spread * (2.0 * b - 1.0)) / 100.0)
    }
}

/// Разобранный RIFF: что внутри и как это читать.
#[derive(Debug, PartialEq)]
pub struct Wave<'a> {
    pub format: u16,
    pub channels: u16,
    pub rate: u32,
    pub bytes_per_second: u32,
    pub block: u16,
    pub bits: u16,
    /// `dpds`: сколько байт несжатого звука накоплено к концу каждого куска.
    pub decoded: Vec<u32>,
    pub data: &'a [u8],
}
pub const XWMA: u16 = 0x161;

fn u16at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

/// Метки времени из раздела `cue ` файла `.wav`, в секундах: их ставят в звуковом редакторе, а игра по ним меняет музыку.
pub fn cues(b: &[u8]) -> Result<Vec<f32>> {
    let rate = riff(b)?.rate as f32;
    let (mut o, mut v) = (12, vec![]);
    while o + 8 <= b.len() {
        let n = u32at(b, o + 4) as usize;
        let d = &b[o + 8..(o + 8).saturating_add(n).min(b.len())];
        // Метка — 24 байта, номер отсчёта лежит последним.
        if &b[o..o + 4] == b"cue " && d.len() >= 4 { v.extend(d[4..].chunks_exact(24).take(u32at(d, 0) as usize).map(|c| u32at(c, 20) as f32 / rate)) }
        o = (o + 8).saturating_add(n).saturating_add(n & 1);
    }
    v.sort_by(f32::total_cmp);
    v.dedup();
    Ok(v)
}
pub fn riff(b: &[u8]) -> Result<Wave<'_>> {
    ensure!(b.len() > 12 && &b[..4] == b"RIFF" && matches!(&b[8..12], b"WAVE" | b"XWMA"), t!("это не .wav и не .xwm"));
    let (mut fmt, mut decoded, mut data) = (None, vec![], None);
    let mut o = 12;
    while o + 8 <= b.len() {
        let n = u32at(b, o + 4) as usize;
        // Запись, прерванная на середине, оставляет в заголовке лишнюю длину: берём то, что есть.
        let d = &b[o + 8..(o + 8).saturating_add(n).min(b.len())];
        match &b[o..o + 4] {
            b"fmt " if d.len() >= 16 => fmt = Some(d),
            b"dpds" => decoded = d.chunks_exact(4).map(|x| u32at(x, 0)).collect(),
            b"data" => data = data.or(Some(d)),
            _ => {}
        }
        o = (o + 8).saturating_add(n).saturating_add(n & 1);
    }
    let f = fmt.context(t!("в файле нет описания звука"))?;
    let mut w = Wave { format: u16at(f, 0), channels: u16at(f, 2), rate: u32at(f, 4), bytes_per_second: u32at(f, 8), block: u16at(f, 12), bits: u16at(f, 14), decoded, data: data.context(t!("в файле нет звука"))? };
    // Расширенное описание: настоящий вид лежит в конце.
    if w.format == 0xFFFE && f.len() >= 26 { w.format = u16at(f, 24) }
    ensure!((1..=8).contains(&w.channels) && (1000..=400_000).contains(&w.rate), tf!("описание звука повреждено: каналов {}, {} Гц", w.channels, w.rate));
    Ok(w)
}

impl Wave<'_> {
    /// Прочитать несжатый звук. Сжатый даёт ошибку с названием вида.
    pub fn pcm(&self) -> Result<Pcm> {
        let d = self.data;
        let f = |x: f64| (x.clamp(-1.0, 1.0) * 32767.0) as i16;
        let mut data: Vec<i16> = match (self.format, self.bits) {
            (1, 8) => d.iter().map(|b| (*b as i16 - 128) << 8).collect(),
            (1, 16) => d.chunks_exact(2).map(|x| i16::from_le_bytes([x[0], x[1]])).collect(),
            (1, 24) => d.chunks_exact(3).map(|x| i16::from_le_bytes([x[1], x[2]])).collect(),
            (1, 32) => d.chunks_exact(4).map(|x| i16::from_le_bytes([x[2], x[3]])).collect(),
            (3, 32) => d.chunks_exact(4).map(|x| f(f32::from_le_bytes(x.try_into().unwrap()) as f64)).collect(),
            (3, 64) => d.chunks_exact(8).map(|x| f(f64::from_le_bytes(x.try_into().unwrap()))).collect(),
            (XWMA, _) => bail!(t!("звук сжат в xWMA")),
            (k, n) => bail!(tf!("вид звука {k:#x}, {n} бит, не поддерживается: сохраните файл как обычный WAV, 16 бит")),
        };
        data.truncate(data.len() / self.channels as usize * self.channels as usize);
        Ok(Pcm { rate: self.rate, channels: self.channels, data })
    }
    pub fn seconds(&self) -> f32 {
        match self.decoded.last() {
            Some(n) => *n as f32 / (self.rate as f32 * self.channels as f32 * 2.0),
            None => self.data.len() as f32 / self.bytes_per_second.max(1) as f32,
        }
    }
}

/// Озвучка реплики: губы и звук. Губ может не быть.
#[derive(Debug, PartialEq)]
pub struct Fuz<'a> {
    pub lip: &'a [u8],
    pub sound: &'a [u8],
}
pub fn fuz(b: &[u8]) -> Result<Fuz<'_>> {
    ensure!(b.len() >= 12 && &b[..4] == b"FUZE", t!("это не .fuz"));
    let n = u32at(b, 8) as usize;
    ensure!(n <= b.len() - 12, t!(".fuz обрезан"));
    Ok(Fuz { lip: &b[12..12 + n], sound: &b[12 + n..] })
}
pub fn make_fuz(lip: &[u8], sound: &[u8]) -> Vec<u8> {
    [&b"FUZE"[..], &1u32.to_le_bytes(), &(lip.len() as u32).to_le_bytes(), lip, sound].concat()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tone() -> Pcm {
        Pcm { rate: 44100, channels: 1, data: (0..44100).map(|i| ((i as f32 * 0.06).sin() * 12000.0) as i16).collect() }
    }
    #[test]
    fn marks_of_a_wav_are_read_in_seconds() {
        let mut b = Pcm { rate: 1000, channels: 1, data: vec![0; 3000] }.wav();
        assert!(cues(&b).unwrap().is_empty());
        let mark = |at: u32| [1u32, at, u32::from_le_bytes(*b"data"), 0, 0, at].map(u32::to_le_bytes).concat();
        b.extend([&b"cue "[..], &52u32.to_le_bytes(), &2u32.to_le_bytes(), &mark(2500), &mark(500)].concat());
        assert_eq!(cues(&b).unwrap(), [0.5, 2.5]);
        assert!(cues(b"RIFF").is_err());
    }
    #[test]
    fn wav_round_trip_and_kinds() {
        let p = tone();
        let b = p.wav();
        let w = riff(&b).unwrap();
        assert_eq!((w.format, w.rate, w.channels, w.bits), (1, 44100, 1, 16));
        assert_eq!(w.pcm().unwrap(), p);
        assert!((p.seconds() - 1.0).abs() < 1e-3);
        // 24 бита и дробные числа дают тот же звук.
        let re = |kind: u16, bits: u16, d: Vec<u8>| { let mut b = p.wav()[..44].to_vec(); b[20..22].copy_from_slice(&kind.to_le_bytes()); b[34..36].copy_from_slice(&bits.to_le_bytes()); b[40..44].copy_from_slice(&(d.len() as u32).to_le_bytes()); b.extend(d); b };
        let b24 = re(1, 24, p.data.iter().flat_map(|v| { let x = v.to_le_bytes(); [0, x[0], x[1]] }).collect());
        assert_eq!(riff(&b24).unwrap().pcm().unwrap().data, p.data);
        let bf = re(3, 32, p.data.iter().flat_map(|v| (*v as f32 / 32767.0).to_le_bytes()).collect());
        assert!(riff(&bf).unwrap().pcm().unwrap().data.iter().zip(&p.data).all(|(a, b)| (a - b).abs() <= 1));
        let e = riff(&re(2, 4, vec![0; 64])).unwrap().pcm().unwrap_err().to_string();
        assert!(e.contains("0x2"), "{e}");
    }
    #[test]
    fn broken_files_do_not_panic() {
        let b = make_fuz(&[1; 40], &tone().wav());
        for n in 0..200 {
            let _ = fuz(&b[..n]).map(|f| riff(f.sound).map(|w| w.pcm()));
        }
        let mut long = tone().wav();
        long[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(riff(&long).unwrap().pcm().unwrap(), tone());
    }
    #[test]
    fn fuz_round_trip() {
        let s = tone().wav();
        let b = make_fuz(b"lips", &s);
        assert_eq!(fuz(&b).unwrap(), Fuz { lip: b"lips", sound: &s });
        assert_eq!(fuz(&make_fuz(&[], &s)).unwrap().lip.len(), 0);
    }
    #[test]
    fn silence_is_trimmed_but_not_the_voice() {
        let t = tone();
        let p = Pcm { data: [vec![0; 44100], t.data.clone(), vec![3; 44100]].concat(), ..t };
        let c = p.trimmed();
        assert!((c.seconds() - 1.2).abs() < 0.02, "{}", c.seconds());
        assert_eq!(Pcm { data: vec![0; 500], ..tone() }.trimmed().data.len(), 500);
    }
    #[test]
    fn a_cue_changes_loudness_and_pitch() {
        let p = Pcm { rate: 1000, channels: 2, data: (0..1000).flat_map(|i| [i as i16 * 10, -(i as i16) * 10]).collect() };
        assert_eq!(p.shaped(0.0, 1.0), p);
        let q = p.shaped(-6.0206, 2.0);
        assert_eq!((q.data.len(), q.data[200], q.data[201]), (1000, 1000, -1000), "вдвое быстрее и вдвое тише");
        assert_eq!(p.shaped(0.0, 0.5).data.len(), 4000);
        assert!((p.repeated(3.5).seconds() - 4.0).abs() < 1e-3);
        let c = Cue { shift: 10.0, spread: 5.0, quiet: 3.0, sway: 2.0 };
        assert_eq!((c.roll(0.5, 0.5), c.roll(0.0, 1.0)), ((-3.0, 1.1), (-5.0, 1.15)));
        assert!(Pcm::default().shaped(1.0, 1.0).data.is_empty());
    }
}
