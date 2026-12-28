//! Реверберация помещения для пробы на слух: «Test» и «Play» окна Reverb Settings в CK.
//!
//! Числа записи REVB — обычные параметры I3DL2: время угасания, отражения, поздний хвост и их задержки. Алгоритм свой, а не
//! тот, что в игре: на слух похоже, до бита — нет. Набор готовых помещений — общеизвестные I3DL2-наборы, сверены с заголовком
//! `FAudioFX.h` из FAudio (лицензия zlib).
use crate::sound::Pcm;

/// Помещение в единицах записи REVB, приведённых к секундам, герцам и децибелам.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    /// За сколько секунд хвост стихает на 60 дБ и во сколько раз быстрее или медленнее стихает верх.
    pub decay: f32,
    pub high: f32,
    /// Частота, на которой заданы громкость и угасание верха.
    pub hf: f32,
    pub room: f32,
    pub room_hf: f32,
    pub early: f32,
    pub early_at: f32,
    pub late: f32,
    pub late_at: f32,
    /// От 0 до 1.
    pub diffusion: f32,
    pub density: f32,
}
/// Готовое помещение в числах записи: `DecayTimeMs`, `HFReferenceHz`, `RoomFilter`, `RoomHFFilter`, `Reflections`, `ReverbAmp`,
/// `DecayHFRatio` (в сотых), `ReflectDelay`, `ReverbDelay`, `Diffusion`, `Density`.
pub type Preset = (&'static str, [i64; 11]);
/// Имя, громкость верха, угасание, доля верха, отражения и их задержка, хвост и его задержка, рассеяние, плотность.
/// Громкости — в сотых децибела, задержки — в миллисекундах; общая громкость у всех −1000, опорная частота 5000.
type Raw = (&'static str, i32, f32, f32, i32, i32, i32, i32, i32, i32);
const RAW: [Raw; 29] = [
    ("Generic", -100, 1.49, 0.83, -2602, 7, 200, 11, 100, 100), ("Padded Cell", -6000, 0.17, 0.10, -1204, 1, 207, 2, 100, 100), ("Room", -454, 0.40, 0.83, -1646, 2, 53, 3, 100, 100),
    ("Bathroom", -1200, 1.49, 0.54, -370, 7, 1030, 11, 100, 60), ("Living Room", -6000, 0.50, 0.10, -1376, 3, -1104, 4, 100, 100), ("Stone Room", -300, 2.31, 0.64, -711, 12, 83, 17, 100, 100),
    ("Auditorium", -476, 4.32, 0.59, -789, 20, -289, 30, 100, 100), ("Concert Hall", -500, 3.92, 0.70, -1230, 20, -2, 29, 100, 100), ("Cave", 0, 2.91, 1.30, -602, 15, -302, 22, 100, 100),
    ("Arena", -698, 7.24, 0.33, -1166, 20, 16, 30, 100, 100), ("Hangar", -1000, 10.05, 0.23, -602, 20, 198, 30, 100, 100), ("Carpeted Hallway", -4000, 0.30, 0.10, -1831, 2, -1630, 30, 100, 100),
    ("Hallway", -300, 1.49, 0.59, -1219, 7, 441, 11, 100, 100), ("Stone Corridor", -237, 2.70, 0.79, -1214, 13, 395, 20, 100, 100), ("Alley", -270, 1.49, 0.86, -1204, 7, -4, 11, 100, 100),
    ("Forest", -3300, 1.49, 0.54, -2560, 162, -613, 88, 79, 100), ("City", -800, 1.49, 0.67, -2273, 7, -2217, 11, 50, 100), ("Mountains", -2500, 1.49, 0.21, -2780, 300, -2014, 100, 27, 100),
    ("Quarry", -1000, 1.49, 0.83, -10000, 61, 500, 25, 100, 100), ("Plain", -2000, 1.49, 0.50, -2466, 179, -2514, 100, 21, 100), ("Parking Lot", 0, 1.65, 1.50, -1363, 8, -1153, 12, 100, 100),
    ("Sewer Pipe", -1000, 2.81, 0.14, 429, 14, 648, 21, 80, 60), ("Underwater", -4000, 1.49, 0.10, -449, 7, 1700, 11, 100, 100), ("Small Room", -600, 1.10, 0.83, -400, 5, 500, 10, 100, 100),
    ("Medium Room", -600, 1.30, 0.83, -1000, 10, -200, 20, 100, 100), ("Large Room", -600, 1.50, 0.83, -1600, 20, -1000, 40, 100, 100), ("Medium Hall", -600, 1.80, 0.70, -1300, 15, -800, 30, 100, 100),
    ("Large Hall", -600, 1.80, 0.70, -2000, 30, -1400, 60, 100, 100), ("Plate", -200, 1.30, 0.90, 0, 2, 0, 10, 100, 75),
];
pub fn presets() -> Vec<Preset> {
    // В записи громкости — целые децибелы в одном байте со знаком, задержки — в байте.
    let db = |v: i32| (v as f32 / 100.0).round().clamp(-128.0, 127.0) as i64;
    RAW.iter().map(|p| (p.0, [(p.2 * 1000.0).round() as i64, 5000, -10, db(p.1), db(p.4), db(p.6), (p.3 * 100.0).round() as i64, p.5.min(255) as i64, p.7 as i64, p.8 as i64, p.9 as i64])).collect()
}

fn gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}
/// Фильтр первого порядка, у которого на частоте `f` усиление `g`, а внизу единица; возвращает долю прошлого значения.
fn pole(g: f32, f: f32, rate: f32) -> f32 {
    let g2 = (g * g).clamp(1e-8, 0.999_999);
    let c = (std::f32::consts::TAU * f / rate).min(3.1).cos();
    // |H|² = (1−a)² / (1 − 2a·cos + a²) = g², решаем относительно a.
    let (a, b) = (1.0 - g2, 1.0 - g2 * c);
    ((b - (b * b - a * a).max(0.0).sqrt()) / a).clamp(0.0, 0.999)
}

/// Поздний хвост: восемь линий задержки, связанных матрицей Хаусхолдера, с затуханием по частоте.
struct Tail {
    lines: Vec<(Vec<f32>, usize, f32, f32, f32)>,
    spread: Vec<(Vec<f32>, usize)>,
    mix: f32,
}
impl Tail {
    fn new(r: &Room, rate: f32) -> Tail {
        // Взаимно простые длины не дают хвосту звенеть одной нотой. Чем меньше плотность, тем реже отзвуки.
        const LEN: [f32; 8] = [0.0297, 0.0371, 0.0411, 0.0437, 0.0533, 0.0617, 0.0683, 0.0797];
        let size = 1.6 - 0.6 * r.density.clamp(0.0, 1.0);
        let high = (r.decay * r.high).clamp(0.02, 20.0);
        let lines = LEN.iter().map(|l| {
            let n = ((l * size * rate) as usize | 1).max(3);
            let t = n as f32 / rate;
            let low = gain(-60.0 * t / r.decay.max(0.02));
            // Верх стихает не медленнее низа: иначе фильтр усиливал бы его без конца.
            (vec![0.0; n], 0, low, pole((gain(-60.0 * t / high) / low).min(0.9999), r.hf, rate), 0.0)
        }).collect();
        let spread = [0.0051, 0.0077, 0.0113].iter().map(|l| (vec![0.0; ((l * rate) as usize | 1).max(3)], 0)).collect();
        Tail { lines, spread, mix: 0.65 * r.diffusion.clamp(0.0, 1.0) }
    }
    fn step(&mut self, x: f32) -> (f32, f32) {
        let mut x = x;
        for (b, i) in &mut self.spread {
            let old = b[*i];
            let v = x + old * self.mix;
            b[*i] = v;
            x = old - v * self.mix;
            *i = (*i + 1) % b.len();
        }
        let mut out = [0.0f32; 8];
        for (o, (b, i, low, a, z)) in out.iter_mut().zip(&mut self.lines) {
            *z = b[*i] * (1.0 - *a) + *z * *a;
            *o = *z * *low;
        }
        let sum: f32 = out.iter().sum::<f32>() / 4.0;
        let (mut l, mut r) = (0.0, 0.0);
        for (n, (o, (b, i, ..))) in out.iter().zip(&mut self.lines).enumerate() {
            b[*i] = x + o - sum;
            *i = (*i + 1) % b.len();
            if n % 2 == 0 { l += o } else { r += o }
        }
        (l, r)
    }
}

/// Звук в этом помещении: сам звук, ранние отражения и хвост. На выходе два канала, и длина с запасом на хвост.
pub fn echo(p: &Pcm, r: &Room) -> Pcm {
    let c = p.channels.max(1) as usize;
    let rate = p.rate.max(8000) as f32;
    let dry = p.data.len() / c;
    let more = (rate * (r.decay.clamp(0.0, 20.0) + r.early_at + r.late_at)) as usize;
    let mono: Vec<f32> = p.data.chunks(c).map(|f| f.iter().map(|v| *v as f32 / 32768.0).sum::<f32>() / f.len() as f32).collect();
    let (room, a) = (gain(r.room), pole(gain(r.room_hf.min(0.0)), r.hf, rate));
    // Вход помещения: общая громкость и приглушённый верх.
    let mut z = 0.0;
    let sent: Vec<f32> = mono.iter().map(|v| { z = v * (1.0 - a) + z * a; z * room }).collect();
    // Громкость хвоста задана как его полная энергия, поэтому меряем отклик на один щелчок.
    let power = {
        let mut t = Tail::new(r, rate);
        let n = (rate * r.decay.clamp(0.05, 20.0)) as usize;
        (0..n).map(|i| { let (l, x) = t.step((i == 0) as u8 as f32); (l * l + x * x) / 2.0 }).sum::<f32>()
    };
    let late = gain(r.late) / power.max(1e-9).sqrt();
    let mut tail = Tail::new(r, rate);
    // Отражения: шесть отзвуков, расходящихся от первой задержки к началу хвоста.
    const TAPS: [(f32, f32, f32); 6] = [(0.0, 0.62, 0.1), (0.17, -0.45, 0.8), (0.35, 0.40, 0.2), (0.52, -0.33, 0.9), (0.71, 0.28, 0.35), (0.9, -0.24, 0.65)];
    let early = gain(r.early);
    let span = r.late_at.max(0.004);
    let taps = TAPS.map(|(t, g, side)| (((r.early_at + t * span) * rate) as usize, g * early * (1.0f32 - side).sqrt(), g * early * side.sqrt()));
    let wait = ((r.early_at + r.late_at) * rate) as usize;
    let at = |i: usize, d: usize| i.checked_sub(d).and_then(|j| sent.get(j)).copied().unwrap_or(0.0);
    let total = dry + more;
    let mut out = Vec::with_capacity(total * 2);
    let put = |v: f32| (v * 32767.0).clamp(-32768.0, 32767.0) as i16;
    for i in 0..total {
        let (mut l, mut x) = tail.step(at(i, wait));
        (l, x) = (l * late, x * late);
        for (d, gl, gr) in &taps { let v = at(i, *d); l += v * gl; x += v * gr; }
        let (dl, dr) = if i < dry { (p.data[i * c] as f32 / 32768.0, p.data[i * c + (c > 1) as usize] as f32 / 32768.0) } else { (0.0, 0.0) };
        out.extend([put(dl + l), put(dr + x)]);
    }
    Pcm { rate: p.rate, channels: 2, data: out }
}
/// Короткий щелчок: по нему слышнее всего, что это за помещение.
pub fn click() -> Pcm {
    let rate = 44_100u32;
    let data = (0..rate / 50).map(|i| { let t = i as f32 / rate as f32; ((t * 1800.0 * std::f32::consts::TAU).sin() * (-t * 420.0).exp() * 26_000.0) as i16 }).collect();
    Pcm { rate, channels: 1, data }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn room(decay: f32, high: f32) -> Room {
        Room { decay, high, hf: 5000.0, room: -10.0, room_hf: -3.0, early: -7.0, early_at: 0.012, late: 0.0, late_at: 0.017, diffusion: 1.0, density: 1.0 }
    }
    /// Энергия отрезка в децибелах.
    fn level(v: &[f32]) -> f32 {
        10.0 * (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).max(1e-12).log10()
    }
    /// Хвост действительно стихает на 60 дБ за заданное время, а верх — быстрее во столько раз, во сколько задано.
    #[test]
    fn the_tail_dies_as_long_as_the_record_says() {
        let rate = 44_100.0;
        for (decay, high) in [(0.8, 0.5), (1.5, 0.83), (4.0, 0.6)] {
            let mut t = Tail::new(&room(decay, high), rate);
            let v: Vec<f32> = (0..(rate * decay) as usize).map(|i| t.step((i == 0) as u8 as f32).0).collect();
            // Низ и верх берём простым фильтром; наклон меряем между двумя окнами.
            let w = (rate * decay * 0.1) as usize;
            let slope = |v: &[f32]| { let (a, b) = (v.len() / 5, v.len() * 3 / 5); (level(&v[a..a + w]) - level(&v[b..b + w])) / ((b - a) as f32 / rate) };
            let mut z = 0.0;
            let low: Vec<f32> = v.iter().map(|x| { z += (x - z) * 0.03; z }).collect();
            let got = 60.0 / slope(&low);
            assert!((got / decay - 1.0).abs() < 0.15, "время угасания {got:.2} вместо {decay}");
            // Полоса около 5 кГц: резонатор.
            let (c, r) = ((std::f32::consts::TAU * 5000.0 / rate).cos(), 0.985f32);
            let (mut p, mut q) = (0.0, 0.0);
            let top: Vec<f32> = v.iter().map(|x| { let y = x + 2.0 * r * c * p - r * r * q; (p, q) = (y, p); y }).collect();
            let got = 60.0 / slope(&top[..(top.len() as f32 * high.max(0.6)) as usize]);
            assert!((got / (decay * high) - 1.0).abs() < 0.25, "верх стихает за {got:.2} вместо {:.2}", decay * high);
        }
    }
    #[test]
    fn a_room_adds_reflections_after_their_delay_and_keeps_the_sound() {
        let p = click();
        let r = room(1.5, 0.8);
        let e = echo(&p, &r);
        assert_eq!((e.channels, e.rate), (2, p.rate));
        assert!((e.seconds() - p.seconds() - 1.5 - 0.029).abs() < 0.01);
        let first = (0.012 * p.rate as f32) as usize;
        assert!((0..first - 1).all(|i| (e.data[i * 2] - p.data[i]).abs() <= 1), "до первого отражения звук не меняется");
        let tail = |e: &Pcm| e.data[e.data.len() / 3..].iter().map(|v| (*v as f64).powi(2)).sum::<f64>();
        assert!(tail(&e) > 0.0);
        // Громкость хвоста в записи поднята на 6 дБ — энергия выросла вчетверо.
        let loud = echo(&p, &Room { late: 6.0, ..r });
        assert!((tail(&loud) / tail(&e) / 3.98 - 1.0).abs() < 0.1, "{}", tail(&loud) / tail(&e));
        // Отражения выключены, хвост тоже: остаётся сам звук.
        let dead = echo(&p, &Room { early: -128.0, late: -128.0, ..r });
        assert!(dead.data.chunks(2).take(p.data.len()).zip(&p.data).all(|(a, b)| (a[0] - b).abs() <= 1) && tail(&dead) == 0.0);
        assert!(echo(&Pcm::default(), &r).data.iter().all(|v| *v == 0));
    }
    #[test]
    fn every_preset_fits_the_record_and_stays_in_bounds() {
        let v = presets();
        assert_eq!((v.len(), v[1]), (29, ("Padded Cell", [170, 5000, -10, -60, -12, 2, 10, 1, 2, 100, 100])));
        for (n, p) in v {
            assert!((0..=65535).contains(&p[0]) && p[2..6].iter().all(|x| (-128..=127).contains(x)) && p[6..].iter().all(|x| (0..=255).contains(x)), "{n}");
        }
    }
}
