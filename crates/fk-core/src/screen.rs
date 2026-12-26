//! Эффект экрана (`IMAD`): дорожки ключей «время — значение», как они складываются и что делают с картинкой.
//!
//! Проверено на всех 225 записях игры, 7 875 дорожек: первый ключ в нуле, ключи по порядку, число ключей каждой дорожки повторено в `DNAM`.
//! Время — доля длительности от 0 до 1; дальше единицы ключи бывают только у неподвижных эффектов (31 дорожка у 11 записей).
//! Предположение: между ключами значение меняется прямо, итог — «своё × множитель + добавка». Вид размытия и двоения похож, но не взят из игры.
use crate::plugin::{u32at, Sub};
use crate::session::{Key, Session};
use crate::sky::Grade;
use anyhow::{ensure, Context, Result};
use rayon::prelude::*;

/// Дорожка: подзапись, место счётчика в `DNAM` (в словах), обычное значение и цвет ли это.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lane {
    pub sig: [u8; 4],
    word: usize,
    pub rest: f32,
    pub color: bool,
}
impl Lane {
    /// Место счётчика ключей в `DNAM`, в словах по четыре байта.
    pub fn word(&self) -> usize {
        self.word
    }
}
const fn lane(sig: &[u8; 4], word: usize) -> Lane {
    Lane { sig: *sig, word, rest: 0.0, color: false }
}
/// Пара «множитель и добавка» с этим номером.
const fn pair(n: u8) -> [Lane; 2] {
    [Lane { sig: [n, b'I', b'A', b'D'], word: 2 + 2 * n as usize, rest: 1.0, color: false }, Lane { sig: [n + 0x40, b'I', b'A', b'D'], word: 3 + 2 * n as usize, rest: 0.0, color: false }]
}
pub const FADE: usize = 0;
pub const TINT: usize = 1;
pub const BLUR: usize = 2;
pub const DOUBLE: usize = 3;
pub const RADIAL: usize = 4;
pub const FOCUS: usize = 9;
pub const MOTION: usize = 12;
/// Первая пара: насыщенность, яркость, контраст, дальше свечение и свет.
pub const PAIRS: usize = 13;
/// Номера пар в том порядке, в котором их удобно показывать.
const NUMBERS: [u8; 11] = [0x11, 0x12, 0x13, 0, 1, 2, 3, 4, 5, 6, 7];
pub const LANES: usize = PAIRS + 22;
pub fn lanes() -> [Lane; LANES] {
    let mut v = [lane(b"BNAM", 45); LANES];
    let head = [
        Lane { color: true, ..lane(b"NAM3", 59) }, Lane { color: true, ..lane(b"TNAM", 44) }, lane(b"BNAM", 45), lane(b"VNAM", 46),
        lane(b"RNAM", 47), lane(b"SNAM", 48), lane(b"UNAM", 49), lane(b"NAM1", 57), lane(b"NAM2", 58),
        lane(b"WNAM", 53), lane(b"XNAM", 54), lane(b"YNAM", 55), lane(b"NAM4", 60),
    ];
    v[..PAIRS].copy_from_slice(&head);
    for (i, n) in NUMBERS.iter().enumerate() { v[PAIRS + i * 2..PAIRS + i * 2 + 2].copy_from_slice(&pair(*n)) }
    v
}
/// Название дорожки.
pub fn title(i: usize) -> String {
    let one = [
        t!("Затемнение"), t!("Окраска"), t!("Размытие"), t!("Двоение"),
        t!("Радиальное размытие: сила"), t!("Радиальное размытие: нарастание"), t!("Радиальное размытие: начало"), t!("Радиальное размытие: спад"), t!("Радиальное размытие: начало спада"),
        t!("Резкость: сила"), t!("Резкость: расстояние"), t!("Резкость: глубина"), t!("Размытие в движении"),
    ];
    if i < PAIRS { return one[i].into() }
    let two = [
        t!("Насыщенность"), t!("Яркость"), t!("Контраст"), t!("Привыкание глаз: скорость"), t!("Свечение: радиус"), t!("Свечение: порог"), t!("Свечение: сила"),
        t!("Наименьшая яркость"), t!("Наибольшая яркость"), t!("Свет солнца"), t!("Свет неба"),
    ];
    format!("{} {}", two[(i - PAIRS) / 2], if (i - PAIRS).is_multiple_of(2) { "×" } else { "+" })
}
/// Ключ: доля длительности и значение; у простых дорожек занято первое число.
pub type Stop = (f32, [f32; 4]);

#[derive(Clone, Debug, PartialEq)]
pub struct Show {
    /// Меняется со временем. Без этого игра держит эффект, пока его не снимут.
    pub moves: bool,
    /// Секунды.
    pub long: f32,
    pub lanes: Vec<Vec<Stop>>,
    /// Середина радиального размытия в долях кадра.
    pub middle: [f32; 2],
}
/// Что эффект делает с кадром в этот миг.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    pub fade: [f32; 4],
    pub tint: [f32; 4],
    pub blur: f32,
    pub double: f32,
    /// Сила, нарастание, начало, спад, начало спада.
    pub radial: [f32; 5],
    pub focus: [f32; 3],
    pub motion: f32,
    /// Множитель и добавка: насыщенность, яркость, контраст.
    pub grade: [[f32; 2]; 3],
}
/// Значение дорожки в этот миг: между ключами — по прямой, за краями — крайнее.
pub fn at(v: &[Stop], t: f32) -> Option<[f32; 4]> {
    let i = v.iter().take_while(|s| s.0 <= t).count();
    if i == 0 { return v.first().map(|s| s.1) }
    let a = v[i - 1];
    let Some(b) = v.get(i) else { return Some(a.1) };
    let k = (t - a.0) / (b.0 - a.0).max(1e-6);
    Some(std::array::from_fn(|c| a.1[c] + (b.1[c] - a.1[c]) * k))
}
impl Show {
    /// Состояние в долю длительности `t`.
    pub fn at(&self, t: f32) -> Moment {
        let all = lanes();
        let t = if self.moves { t } else { 0.0 };
        let get = |i: usize| at(&self.lanes[i], t).unwrap_or([all[i].rest; 4]);
        let one = |i: usize| get(i)[0];
        let color = |i: usize| if self.lanes[i].is_empty() { [0.0; 4] } else { get(i) };
        Moment {
            fade: color(FADE), tint: color(TINT), blur: one(BLUR), double: one(DOUBLE),
            radial: std::array::from_fn(|i| one(RADIAL + i)), focus: std::array::from_fn(|i| one(FOCUS + i)), motion: one(MOTION),
            grade: std::array::from_fn(|i| [one(PAIRS + i * 2), one(PAIRS + i * 2 + 1)]),
        }
    }
}
fn read(l: &Lane, d: &[u8]) -> Vec<Stop> {
    let f = |o: usize| f32::from_bits(u32at(d, o));
    let n = if l.color { 20 } else { 8 };
    (0..d.len() / n).map(|i| (f(i * n), if l.color { std::array::from_fn(|c| f(i * n + 4 + c * 4)) } else { [f(i * n + 4), 0.0, 0.0, 0.0] })).collect()
}
fn write(l: &Lane, v: &[Stop]) -> Vec<u8> {
    v.iter().flat_map(|(t, x)| [&[*t], &x[..if l.color { 4 } else { 1 }]].concat()).flat_map(f32::to_le_bytes).collect()
}
/// Пустой эффект на секунду: у каждой дорожки по ключу в начале и в конце, как их пишет CK.
pub(crate) fn blank(subs: &mut [Sub]) {
    let all = lanes();
    let neutral = |l: &Lane| write(l, &[(0.0, [l.rest; 4]), (1.0, [l.rest; 4])]);
    for s in subs.iter_mut() {
        if let Some(l) = all.iter().find(|l| l.sig == s.sig) { s.data = neutral(l) }
        // Неиспользуемые пары CK тоже заполняет.
        else if &s.sig[1..] == b"IAD" { s.data = neutral(&pair(s.sig[0] & 0x3F)[(s.sig[0] >= 0x40) as usize]) }
    }
    if let Some(d) = subs.iter_mut().find(|s| s.sig == *b"DNAM").filter(|d| d.data.len() >= 244) {
        let mut set = |w: usize, b: [u8; 4]| d.data[w * 4..w * 4 + 4].copy_from_slice(&b);
        set(0, 1u32.to_le_bytes());
        set(1, 1f32.to_le_bytes());
        for w in (2..50).chain([53, 54, 55, 57, 58, 59, 60]) { set(w, 2u32.to_le_bytes()) }
        for w in [51, 52] { set(w, 0.5f32.to_le_bytes()) }
    }
}
impl Session {
    pub fn show(&self, k: Key) -> Option<Show> {
        let all = lanes();
        let mut v = Show { moves: false, long: 0.0, lanes: vec![vec![]; LANES], middle: [0.5; 2] };
        let (_, h) = self.peek(k, &mut |s, d| {
            if s == *b"DNAM" && d.len() >= 8 {
                (v.moves, v.long) = (d[0] != 0, f32::from_bits(u32at(d, 4)));
                if d.len() >= 212 { v.middle = [204, 208].map(|o| f32::from_bits(u32at(d, o))) }
            } else if let Some(i) = all.iter().position(|l| l.sig == s) { v.lanes[i] = read(&all[i], d) }
            true
        })?;
        (h.sig == *b"IMAD").then_some(v)
    }
    /// Записать ключи дорожки; счётчик в `DNAM` правится вместе с ними.
    pub fn set_lane(&mut self, k: Key, i: usize, stops: &[Stop]) -> Result<()> {
        let l = *lanes().get(i).context(t!("такой дорожки нет"))?;
        ensure!(self.sig_of(k) == Some(*b"IMAD"), t!("это не эффект экрана"));
        ensure!(!stops.is_empty(), t!("у дорожки должен остаться хотя бы один ключ"));
        // У неподвижного эффекта время ничего не значит, и у 11 таких записей игры есть ключи дальше конца: они остаются как были.
        let moves = self.show(k).is_none_or(|v| v.moves);
        ensure!(stops.iter().all(|(t, x)| t.is_finite() && *t >= 0.0 && (*t <= 1.0 || !moves) && x.iter().all(|x| x.is_finite())), t!("время ключа — от начала до конца эффекта, значение — конечное число"));
        let mut v = stops.to_vec();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        ensure!(v.windows(2).all(|w| w[0].0 < w[1].0), t!("два ключа стоят в одно время"));
        self.txn(format!("{}: {}", self.describe(k), title(i)), Some(format!("{k}:lane{i}")), |s| {
            let r = s.ensure_active(k)?;
            let mut subs = r.subs()?;
            let d = subs.iter_mut().find(|x| x.sig == *b"DNAM").filter(|d| d.data.len() >= l.word * 4 + 4).context(t!("запись короче обычной: счётчика этой дорожки в ней нет"))?;
            d.data[l.word * 4..l.word * 4 + 4].copy_from_slice(&(v.len() as u32).to_le_bytes());
            let t = subs.iter_mut().find(|x| x.sig == l.sig).context(t!("этой дорожки в записи нет"))?;
            t.data = write(&l, &v);
            s.put(k, Some(r.with_subs(&subs)));
            Ok(())
        })
    }
}
type Pix = [f32; 3];
/// Среднее по окну в 2n+1 точек вдоль строк; край повторяется.
fn box_rows(v: &mut [Pix], w: usize, n: usize) {
    v.par_chunks_mut(w).for_each(|row| {
        let src = row.to_vec();
        let at = |i: isize| src[i.clamp(0, w as isize - 1) as usize];
        let mut sum: Pix = [0.0; 3];
        for i in -(n as isize)..=n as isize { let p = at(i); for c in 0..3 { sum[c] += p[c] } }
        let k = 1.0 / (2 * n + 1) as f32;
        for (x, p) in row.iter_mut().enumerate() {
            *p = sum.map(|s| s * k);
            let (a, b) = (at(x as isize - n as isize), at(x as isize + n as isize + 1));
            for c in 0..3 { sum[c] += b[c] - a[c] }
        }
    });
}
fn turned(v: &[Pix], w: usize, h: usize) -> Vec<Pix> {
    let mut o = vec![[0.0; 3]; v.len()];
    o.par_chunks_mut(h).enumerate().for_each(|(x, col)| for (y, p) in col.iter_mut().enumerate() { *p = v[y * w + x] });
    o
}
/// Показать эффект на готовой картинке (RGBA): размытие, двоение, цвет, окраска, затемнение.
pub fn paint(px: &mut [u8], w: usize, h: usize, m: &Moment, base: &Grade, middle: [f32; 2]) {
    if w == 0 || h == 0 || px.len() < w * h * 4 { return }
    let mut v: Vec<Pix> = px[..w * h * 4].chunks_exact(4).map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]).collect();
    // Радиус задан в точках кадра высотой около 720; на маленькой картинке он меньше.
    let r = (m.blur * h as f32 / 720.0 * 2.0).clamp(0.0, 40.0);
    if r > 0.3 {
        // Два прохода по строкам и столбцам на глаз не отличить от гауссова размытия.
        let n = r.ceil() as usize;
        for _ in 0..2 {
            box_rows(&mut v, w, n);
            let mut t = turned(&v, w, h);
            box_rows(&mut t, h, n);
            v = turned(&t, h, w);
        }
    }
    let get = |s: &[Pix], x: f32, y: f32| s[(y.round().clamp(0.0, h as f32 - 1.0) as usize) * w + x.round().clamp(0.0, w as f32 - 1.0) as usize];
    let each = |v: &mut Vec<Pix>, f: &(dyn Fn(&[Pix], f32, f32) -> Pix + Sync)| {
        let src = v.clone();
        v.par_chunks_mut(w).enumerate().for_each(|(y, row)| for (x, p) in row.iter_mut().enumerate() { *p = f(&src, x as f32, y as f32) });
    };
    if m.double.abs() > 0.001 {
        let d = (m.double * w as f32 * 0.05).round();
        each(&mut v, &|s, x, y| { let (a, b) = (get(s, x - d, y), get(s, x + d, y)); std::array::from_fn(|i| (a[i] + b[i]) / 2.0) });
    }
    if m.radial[0].abs() > 0.001 {
        let mid = [middle[0] * w as f32, middle[1] * h as f32];
        let far = (w as f32).hypot(h as f32) / 2.0;
        let [power, up, start, down, end] = m.radial;
        each(&mut v, &|s, x, y| {
            let d = [x - mid[0], y - mid[1]];
            let q = d[0].hypot(d[1]) / far;
            let ramp = |from: f32, long: f32| ((q - from) / long.max(1e-3)).clamp(0.0, 1.0);
            let k = power * ramp(start, up) * if end > 0.0 { 1.0 - ramp(end, down) } else { 1.0 } * 0.15;
            let mut sum: Pix = [0.0; 3];
            for i in 0..9 { let z = 1.0 - k * i as f32 / 8.0; let p = get(s, mid[0] + d[0] * z, mid[1] + d[1] * z); for c in 0..3 { sum[c] += p[c] / 9.0 } }
            sum
        });
    }
    // Тот же порядок, что в шейдере окна мира: насыщенность, окраска, яркость, контраст.
    let [sat, bright, contrast]: [f32; 3] = std::array::from_fn(|i| [base.saturation, base.brightness, base.contrast][i] * m.grade[i][0] + m.grade[i][1]);
    px.par_chunks_mut(4).zip(v.par_iter()).for_each(|(p, t)| {
        let t = t.map(|c| c / 255.0);
        let l = t[0] * 0.2125 + t[1] * 0.7154 + t[2] * 0.0721;
        for i in 0..3 {
            let mut c = l + (t[i] - l) * sat;
            c += (l * base.tint[1 + i] - c) * base.tint[0];
            c += (l * m.tint[i] - c) * m.tint[3].clamp(0.0, 1.0);
            c = (0.5 + (c * bright - 0.5) * contrast).clamp(0.0, 1.0);
            p[i] = ((c + (m.fade[i] - c) * m.fade[3].clamp(0.0, 1.0)) * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::ActiveSpec;

    fn setup() -> (tempfile::TempDir, Session, Key) {
        let t = tempfile::tempdir().unwrap();
        let mut s = Session::load(t.path(), &[], ActiveSpec::New { name: "My.esp".into(), light: false, version: 1.7 }, "english").unwrap();
        let k = s.create(*b"IMAD", "MyEffect").unwrap();
        (t, s, k)
    }
    #[test]
    fn a_new_effect_changes_nothing_and_counts_agree() {
        let (_t, mut s, k) = setup();
        let v = s.show(k).unwrap();
        assert!(v.moves && v.long == 1.0 && v.lanes.iter().all(|l| l.len() == 2 && l[0].0 == 0.0 && l[1].0 == 1.0));
        let m = v.at(0.5);
        assert_eq!((m.fade[3], m.tint[3], m.blur, m.grade), (0.0, 0.0, 0.0, [[1.0, 0.0]; 3]));
        // У каждой дорожки свой счётчик и своя подзапись.
        let mut seen = lanes().map(|l| (l.word, l.sig)).to_vec();
        seen.sort_unstable();
        seen.dedup_by_key(|x| x.0);
        assert_eq!(seen.len(), LANES);
        let mut px: Vec<u8> = (0..16 * 9 * 4).map(|i| (i * 7 % 256) as u8).collect();
        let was = px.clone();
        paint(&mut px, 16, 9, &m, &Grade::default(), [0.5; 2]);
        assert_eq!(px, was);
        // Счётчики стоят там, где их ищет схема.
        s.set_lane(k, PAIRS, &[(0.0, [1.0; 4]), (0.25, [0.5; 4]), (1.0, [0.0; 4])]).unwrap();
        s.set_lane(k, FADE, &[(0.0, [0.0; 4]), (0.5, [1.0, 0.5, 0.0, 1.0]), (0.75, [0.0; 4]), (1.0, [0.0; 4])]).unwrap();
        assert_eq!((s.int_at(k, "Data.Cinematic.Saturation.MultCount"), s.int_at(k, "Data.FadeColor"), s.int_at(k, "Data.BlurRadius")), (Some(3), Some(4), Some(2)));
    }
    #[test]
    fn keys_are_sorted_checked_and_undone() {
        let (_t, mut s, k) = setup();
        s.set_lane(k, BLUR, &[(1.0, [4.0; 4]), (0.0, [0.0; 4])]).unwrap();
        let v = s.show(k).unwrap();
        assert_eq!((v.at(0.0).blur, v.at(0.25).blur, v.at(1.0).blur, v.at(7.0).blur), (0.0, 1.0, 4.0, 4.0));
        for bad in [vec![], vec![(0.0, [0.0; 4]), (0.0, [1.0; 4])], vec![(1.5, [0.0; 4])], vec![(0.0, [f32::NAN; 4])]] { assert!(s.set_lane(k, BLUR, &bad).is_err()) }
        assert!(s.set_lane(k, 999, &[(0.0, [0.0; 4])]).is_err());
        s.undo();
        assert_eq!(s.show(k).unwrap().at(1.0).blur, 0.0);
        // Неподвижный эффект держит первый ключ.
        let still = Show { moves: false, ..v };
        assert_eq!(still.at(1.0).blur, 0.0);
        // У 11 неподвижных эффектов игры остались ключи дальше конца: правка первого не должна из-за них срываться.
        let tail = [(0.0, [2.0; 4]), (1.0, [1.0; 4]), (7.5, [1.0; 4])];
        assert!(s.set_lane(k, BLUR, &tail).is_err(), "меняющийся эффект дальше конца не идёт");
        s.edit(k, &[crate::session::EOp::Set("Data.Animatable".into(), crate::session::EVal::Val(crate::tree::Val::Int(0)))]).unwrap();
        s.set_lane(k, BLUR, &tail).unwrap();
        assert_eq!(s.show(k).unwrap().lanes[BLUR].iter().map(|x| x.0).collect::<Vec<_>>(), [0.0, 1.0, 7.5]);
        assert!(s.set_lane(k, BLUR, &[(-0.5, [0.0; 4])]).is_err());
    }
    #[test]
    fn the_picture_follows_the_effect() {
        let (w, h) = (32usize, 18usize);
        let src: Vec<u8> = (0..w * h).flat_map(|i| if i % w < w / 2 { [200, 40, 40, 255] } else { [40, 40, 200, 255] }).collect();
        let calm = Show { moves: true, long: 1.0, lanes: vec![vec![]; LANES], middle: [0.5; 2] }.at(0.0);
        let run = |m: Moment| { let mut p = src.clone(); paint(&mut p, w, h, &m, &Grade::default(), [0.5; 2]); p };
        // Чёрное затемнение целиком.
        assert!(run(Moment { fade: [0.0, 0.0, 0.0, 1.0], ..calm }).chunks_exact(4).all(|p| p[..3] == [0, 0, 0] && p[3] == 255));
        // Без насыщенности остаётся серое.
        assert!(run(Moment { grade: [[0.0, 0.0], [1.0, 0.0], [1.0, 0.0]], ..calm }).chunks_exact(4).all(|p| p[0] == p[1] && p[1] == p[2]));
        // Размытие смешивает границу, но не даль от неё.
        let b = run(Moment { blur: 20.0, ..calm });
        assert!(b[(w / 2) * 4] > 60 && b[(w / 2) * 4] < 180 && b[0] == 200, "{:?}", &b[(w / 2) * 4..][..4]);
        // Двоение даёт две границы.
        let d = run(Moment { double: 2.0, ..calm });
        assert_eq!((d[(w / 2 - 2) * 4], d[(w / 2 + 2) * 4], d[4]), (120, 120, 200));
        assert_ne!(run(Moment { radial: [5.0, 0.1, 0.0, 0.0, 0.0], ..calm }), src);
    }
}
