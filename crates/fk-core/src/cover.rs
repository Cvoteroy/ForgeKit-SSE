//! Укрытия: вдоль каких сторон навмеша стоит стена и насколько она высока.
//!
//! Что значат биты, взято из навмешей игры: высота стены, делённая на 16 (от 4 до 15); 2 — обрыв; два следующих бита —
//! из-за какого края можно выглянуть. Место есть только для двух сторон треугольника.
use crate::nav::{Draft, Face};
use rustc_hash::FxHashMap;

type V3 = [f32; 3];
/// Укрытие нашла программа. По этому биту CK отличает найденное от поставленного руками («Clear Generated Cover»): в игре он стоит
/// у 548 818 треугольников с укрытием из 572 540.
pub const FOUND: u16 = 0x4000;
/// Ниже этого за стеной не спрятаться.
pub const LEAST: u16 = 4;
pub const LEDGE: u16 = 2;
/// Можно выглянуть за конец стороны и за её начало. Если стоять лицом к стене, конец слева, начало справа:
/// в определениях xEdit это биты «Left» и «Right».
pub const PAST_END: u16 = 1;
pub const PAST_START: u16 = 2;

/// Высота и бока укрытия у стороны; у третьей стороны места в записи нет.
pub fn get(f: &Face, e: usize) -> (u16, u16) {
    if e > 1 { (0, 0) } else { let b = f.cover >> (e * 6); (b & 0xF, b >> 4 & 3) }
}
fn put(f: &mut Face, e: usize, high: u16, sides: u16) {
    let at = e as u32 * 6;
    let b = if high > 0 { high.min(15) | (sides & 3) << 4 } else { 0 };
    f.cover = f.cover & !(0x3F << at) | b << at;
    if f.cover & 0xFFF == 0 { f.cover = 0 }
}
/// Поставлено ли укрытие треугольника руками.
pub fn by_hand(f: &Face) -> bool {
    f.cover & 0xFFF != 0 && f.cover & FOUND == 0
}
/// Поставить укрытие руками. Сторону, для которой нет места, ставит на место свободной. `false` — заняты обе.
pub fn set(f: &mut Face, e: usize, high: u16, sides: u16) -> bool {
    let ok = lay(f, e, high, sides);
    if ok { f.cover &= !FOUND }
    ok
}
/// Записать укрытие; пометку [`FOUND`] ставит тот, кто зовёт.
fn lay(f: &mut Face, e: usize, high: u16, sides: u16) -> bool {
    if e < 2 {
        put(f, e, high, sides);
        return true;
    }
    if high == 0 {
        return true;
    }
    let [a, b] = [get(f, 0), get(f, 1)];
    if a.0 > 0 && b.0 > 0 {
        return false;
    }
    f.cover = 0;
    if b.0 == 0 {
        // Третья сторона становится первой, первая — второй.
        f.v.rotate_right(1);
        f.out.rotate_right(1);
        put(f, 1, a.0, a.1);
        put(f, 0, high, sides);
    } else {
        f.v.rotate_left(1);
        f.out.rotate_left(1);
        put(f, 0, b.0, b.1);
        put(f, 1, high, sides);
    }
    true
}

/// Что считать укрытием. Размеры и порядок замера — из кода CK («Find Cover Edges»), сверены с укрытиями игры.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    /// Стена не дальше этого от края навмеша.
    pub reach: f32,
    /// Насколько отступить от края внутрь: навмеш местами заходит за стену.
    pub back: f32,
    /// Стороны короче не проверяются.
    pub short: f32,
    /// Сторона меряется по частям не длиннее этой. Столько же места у края полной стены, из-за которого выглядывают.
    pub part: f32,
    /// На сколько градусов край должен повернуть вокруг стены, чтобы из-за неё можно было выглянуть.
    pub corner: f32,
    /// Резать сторону там, где высота стены меняется, и отделять у полной стены места, откуда выглядывают.
    pub cut: bool,
}
impl Default for Rules {
    fn default() -> Rules {
        Rules { reach: 96.0, back: 48.0, short: 48.0, part: 128.0, corner: 50.0, cut: true }
    }
}
/// Луч: откуда, куда и не дальше чего. Возвращает расстояние до преграды.
pub type Probe<'a> = dyn Fn(V3, V3, f32) -> Option<f32> + Sync + 'a;

/// Что вдоль стороны от `a` к `b`, когда навмеш слева от неё, по равным частям: высота стены от 4 до 15, [`LEDGE`] или 0.
/// Короткая сторона частей не имеет.
pub fn measure(p: &Probe, a: V3, b: V3, r: &Rules) -> Vec<u16> {
    let way: V3 = std::array::from_fn(|i| b[i] - a[i]);
    let (long, flat) = (way.iter().map(|x| x * x).sum::<f32>().sqrt(), way[0].hypot(way[1]));
    if long < r.short || flat < 1e-3 { return vec![] }
    let out = [way[1] / flat, -way[0] / flat];
    let n = (long / r.part).ceil().max(1.0) as usize;
    let hits = |from: V3, to: V3| {
        let d: V3 = std::array::from_fn(|i| to[i] - from[i]);
        let far = d.iter().map(|x| x * x).sum::<f32>().sqrt();
        p(from, d.map(|x| x / far), far)
    };
    // Три места на каждую часть; в каждом стена меряется снизу вверх через 8 единиц, начиная с 24.
    let look = |k: f32| -> u16 {
        let at = |side: f32, z: f32| -> V3 { [a[0] + way[0] * k + out[0] * side, a[1] + way[1] * k + out[1] * side, a[2] + way[2] * k + z] };
        // Выше потолка мерить нечего: луч ушёл бы в пустоту за моделью.
        let roof = hits(at(-r.back, 16.0), at(-r.back, 256.0)).map_or(15, |x| (((x + 16.0) / 16.0) as u16).min(15));
        let wall = |z: f32| hits(at(-r.back, z), at(r.reach, z)).is_some();
        let mut h = 1;
        while h < roof && wall(8.0 + 16.0 * h as f32) && wall(16.0 + 16.0 * h as f32) { h += 1 }
        // Стена до потолка закрывает целиком, какой бы низкой ни была.
        if h == roof && roof > 8 { return 15 }
        if h >= LEAST { return h }
        // Обрыв: вперёд на 512 и вниз на 384 нет ни земли, ни стен.
        if h < 2 && hits(at(-r.back, 96.0), at(512.0 - r.back, 96.0 - 384.0)).is_none() { LEDGE } else { 0 }
    };
    let mut parts: Vec<(u16, u16)> = (0..n).map(|i| {
        let v = [1.0, 3.0, 5.0].map(|j| look((i as f32 + j / 6.0) / n as f32));
        (*v.iter().min().unwrap(), *v.iter().max().unwrap())
    }).collect();
    // Часть пониже дотягивается до соседней, если хоть в одном её месте стена такая же высокая.
    for i in 1..n {
        let (x, y) = (parts[i - 1], parts[i]);
        if x.0 < y.0 { parts[i - 1].0 = x.1.min(y.0) } else if y.0 < x.0 { parts[i].0 = y.1.min(x.0) }
    }
    parts.into_iter().map(|x| x.0).collect()
}
/// За какие концы стороны можно выглянуть, судя по тому, куда поворачивает край навмеша: «Compute Side Cover».
/// `None` — сторона не на краю.
pub fn sides(d: &Draft, f: usize, e: usize, r: &Rules) -> Option<u16> {
    let rim = d.rim();
    let v = d.faces.get(f)?.v;
    let (a, b) = (v[e], v[(e + 1) % 3]);
    let ends = |x: &(usize, usize)| { let v = d.faces[x.0].v; (v[x.1], v[(x.1 + 1) % 3]) };
    rim.iter().any(|x| ends(x) == (a, b)).then(|| {
        let next = rim.iter().map(ends).find(|x| x.0 == b).map(|x| x.1);
        let last = rim.iter().map(ends).find(|x| x.1 == a).map(|x| x.0);
        let way = |a: u16, b: u16| { let (p, q) = (d.verts[a as usize], d.verts[b as usize]); [q[0] - p[0], q[1] - p[1]] };
        let end = next.is_some_and(|n| around(way(a, b), way(b, n), r));
        let start = last.is_some_and(|n| around(way(n, a), way(a, b), r));
        (if end { PAST_END } else { 0 }) | (if start { PAST_START } else { 0 })
    })
}
/// Край поворачивает направо — навмеш обходит стену, и за ней можно встать боком.
fn around(u: [f32; 2], v: [f32; 2], r: &Rules) -> bool {
    (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]).to_degrees() <= -r.corner
}
/// Записать треугольнику такие укрытия: концы стороны, высота, бока. `found` — нашла ли их программа.
pub fn put_all(f: &mut Face, all: &[(u16, u16, u16, u16)], found: bool) {
    f.cover = 0;
    for (a, b, high, sides) in all.iter().copied() {
        // Предыдущее укрытие могло повернуть треугольник: номер стороны ищется каждый раз.
        if let Some(e) = (0..3).find(|e| (f.v[*e], f.v[(e + 1) % 3]) == (a, b)) { lay(f, e, high, sides); }
    }
    if found && f.cover != 0 { f.cover |= FOUND }
}
/// Найти укрытия и обрывы по всему краю навмеша. Прежние найденные заменяются, поставленные руками остаются. Возвращает, сколько сторон стало тем и другим.
pub fn find(d: &mut Draft, p: &Probe, r: &Rules) -> (usize, usize) {
    let mut rim: Vec<(usize, u16, u16)> = vec![];
    // Какая сторона края приходит в точку и какая уходит из неё.
    let (mut from, mut to) = (FxHashMap::default(), FxHashMap::default());
    for (f, e) in d.rim().into_iter().filter(|(f, e)| d.faces[*f].out[*e].is_none()) {
        let v = &d.faces[f].v;
        let (a, b) = (v[e], v[(e + 1) % 3]);
        rim.push((f, a, b));
        from.insert(a, b);
        to.insert(b, a);
    }
    let way = |a: u16, b: u16| { let (p, q) = (d.verts[a as usize], d.verts[b as usize]); [q[0] - p[0], q[1] - p[1]] };
    // Сторона, её длина и части: где кончается, высота, бока.
    let mut all: Vec<(u16, u16, f32, Vec<(f32, u16, u16)>)> = vec![];
    for &(_, a, b) in rim.iter().filter(|x| !by_hand(&d.faces[x.0])) {
        let (p0, p1) = (d.verts[a as usize], d.verts[b as usize]);
        let long = (0..3).map(|i| (p1[i] - p0[i]).powi(2)).sum::<f32>().sqrt();
        let v = measure(p, p0, p1, r);
        let n = v.len();
        let mut parts: Vec<(f32, u16, u16)> = vec![];
        for (i, h) in v.iter().copied().enumerate() {
            match parts.last_mut() { Some(x) if x.1 == h => x.0 = (i + 1) as f32 / n as f32, _ => parts.push(((i + 1) as f32 / n as f32, h, 0)) }
        }
        if parts.is_empty() { continue }
        if !r.cut { parts = vec![(1.0, v.iter().copied().min().unwrap(), 0)] }
        let here = way(a, b);
        let start = to.get(&a).is_some_and(|n| around(way(*n, a), here, r));
        let end = from.get(&b).is_some_and(|n| around(here, way(b, *n), r));
        // Полная стена закрывает везде, а выглядывают только у её края: это место отделяется.
        if r.cut && parts.len() == 1 && parts[0].1 == 15 && long > r.part * (start as u8 + end as u8) as f32 + 32.0 {
            let k = r.part / long;
            parts = [start.then_some(k), end.then_some(1.0 - k), Some(1.0)].into_iter().flatten().map(|x| (x, 15, 0)).collect();
        }
        if start { parts[0].2 |= PAST_START }
        if end { parts.last_mut().unwrap().2 |= PAST_END }
        all.push((a, b, long, parts));
    }
    // Места два: сначала стены, потом обрывы, и те и другие — от длинных к коротким.
    let mut got: Vec<(bool, f32, u16, u16, u16, u16)> = vec![];
    for (a, b, long, parts) in all {
        let (mut last, mut done) = (a, 0.0);
        let n = parts.len();
        for (i, (k, high, sides)) in parts.into_iter().enumerate() {
            let next = if i + 1 == n { b } else { match d.split_at(last, b, (k - done) / (1.0 - done)) { Ok(v) => v, Err(_) => break } };
            got.push((high == LEDGE, long * (k - done), last, next, high, sides));
            (last, done) = (next, k);
        }
    }
    got.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
    let spot: FxHashMap<(u16, u16), usize> = d.rim().into_iter().map(|(f, e)| { let v = &d.faces[f].v; ((v[e], v[(e + 1) % 3]), f) }).collect();
    let side = |x: &Face, a: u16, b: u16| (0..3).find(|e| (x.v[*e], x.v[(e + 1) % 3]) == (a, b));
    for (f, a, b) in rim {
        let x = &mut d.faces[spot.get(&(a, b)).copied().unwrap_or(f)];
        if !by_hand(x) { if let Some(e) = side(x, a, b).filter(|e| *e < 2) { put(x, e, 0, 0) } }
    }
    for (_, _, a, b, ..) in &got { if let Some(x) = spot.get(&(*a, *b)).map(|f| &mut d.faces[*f]) { if let Some(e) = side(x, *a, *b).filter(|e| *e < 2) { put(x, e, 0, 0) } } }
    let mut n = (0, 0);
    for (ledge, _, a, b, high, sides) in got.into_iter().filter(|x| x.4 > 0) {
        let Some(x) = spot.get(&(a, b)).map(|f| &mut d.faces[*f]) else { continue };
        // После поворота треугольника номер стороны другой.
        let Some(e) = side(x, a, b) else { continue };
        if lay(x, e, high, sides) { if ledge { n.1 += 1 } else { n.0 += 1 } }
        if x.cover != 0 { x.cover |= FOUND }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nav::{Home, Link, Out};
    fn square() -> Draft {
        let mut d = Draft::new(Home::Cell(Some(1)));
        for p in [[0.0, 0.0], [200.0, 0.0], [200.0, 200.0], [0.0, 200.0]] { d.add_vertex([p[0], p[1], 0.0]).unwrap(); }
        d.add_face([0, 1, 2]).unwrap();
        d.add_face([0, 2, 3]).unwrap();
        d
    }
    /// Ровный пол и стена x = 210 высотой `h`, стоящая только при y от `lo` до `hi`.
    fn wall(h: f32, lo: f32, hi: f32) -> impl Fn(V3, V3, f32) -> Option<f32> {
        move |o, d, far| {
            let k = (210.0 - o[0]) / d[0];
            let (y, z) = (o[1] + d[1] * k, o[2] + d[2] * k);
            let floor = (d[2] < 0.0).then(|| -o[2] / d[2]).filter(|k| *k < far);
            floor.or((d[0].abs() > 1e-3 && k > 0.0 && k < far && z < h && y > lo && y < hi).then_some(k))
        }
    }
    #[test]
    fn height_is_measured_along_the_wall() {
        for (h, want) in [(50.0, 0), (66.0, 4), (95.0, 5), (130.0, 8), (900.0, 15)] {
            let mut d = square();
            assert_eq!(find(&mut d, &wall(h, -500.0, 500.0), &Rules::default()), ((want > 0) as usize, 0), "{h}");
            // Сторона 1–2 первого треугольника — единственная у стены; навмеш за её концы не заходит.
            assert_eq!(get(&d.faces[0], 1), (want, 0));
            assert_eq!(d.faces[0].cover & FOUND != 0, want > 0);
            assert_eq!(d.faces[1].cover, 0);
        }
        let mut d = square();
        find(&mut d, &wall(900.0, -500.0, 500.0), &Rules::default());
        // Стена стоит только у второй половины стороны: сторона режется там, где стена начинается, как в CK.
        assert_eq!(find(&mut d, &wall(900.0, 100.0, 500.0), &Rules::default()), (1, 0));
        assert_eq!((d.faces.len(), d.verts.len(), d.verts[4]), (3, 5, [200.0, 100.0, 0.0]));
        let high = |d: &Draft, a: u16, b: u16| d.faces.iter().find_map(|f| (0..3).find(|e| (f.v[*e], f.v[(e + 1) % 3]) == (a, b)).map(|e| get(f, e).0)).unwrap();
        assert_eq!((high(&d, 1, 4), high(&d, 4, 2)), (0, 15), "прежнее укрытие у первой половины убрано");
        // Стена торчит на треть части: такая часть укрытием не считается, но дотягивается до соседней полной.
        let mut d = square();
        assert_eq!(find(&mut d, &wall(900.0, 60.0, 500.0), &Rules::default()), (1, 0));
        assert_eq!((d.faces.len(), high(&d, 1, 2)), (2, 15));
        // Стена кончается у потолка: выше него мерить нечего, укрытие полное.
        let low = wall(170.0, -500.0, 500.0);
        let roof = |o: V3, v: V3, far: f32| if v[2] > 0.9 { Some(170.0 - o[2]).filter(|x| *x > 0.0 && *x < far) } else { low(o, v, far) };
        find(&mut d, &roof, &Rules::default());
        assert_eq!(get(&d.faces[0], 1).0, 15);
    }
    /// Навмеш буквой «Г» огибает угол стены: выглянуть можно только из-за угла.
    #[test]
    fn sides_come_from_the_shape_of_the_navmesh() {
        let mut d = Draft::new(Home::Cell(Some(1)));
        for p in [[0.0, 0.0], [200.0, 0.0], [200.0, 200.0], [0.0, 400.0], [400.0, 200.0], [400.0, 400.0]] { d.add_vertex([p[0], p[1], 0.0]).unwrap(); }
        for f in [[0, 1, 2], [0, 2, 3], [2, 5, 3], [2, 4, 5]] { d.add_face(f).unwrap(); }
        // Стена x = 210 вдоль стороны 1–2 и стена y = 190 вдоль стороны 2–4.
        let hit = |o: V3, v: V3, far: f32| if v[2] != 0.0 { (v[2] < 0.0).then_some(1.0) } else if o[1] < 190.0 && v[0] > 0.9 { Some(210.0 - o[0]).filter(|x| *x > 0.0 && *x < far) } else if o[0] > 210.0 && v[1] < -0.9 { Some(o[1] - 190.0).filter(|x| *x > 0.0 && *x < far) } else { None };
        // У полной стены выглядывают только с края: место у угла, 128 единиц, отделено от остальной стороны.
        assert_eq!(find(&mut d, &hit, &Rules::default()), (4, 0));
        let side = |a: u16, b: u16| d.faces.iter().find_map(|f| (0..3).find(|e| (f.v[*e], f.v[(e + 1) % 3]) == (a, b)).map(|e| get(f, e))).unwrap();
        assert_eq!((d.verts[6], d.verts[7]), ([200.0, 72.0, 0.0], [328.0, 200.0, 0.0]));
        assert_eq!((side(1, 6), side(6, 2), side(2, 7), side(7, 4)), ((15, 0), (15, PAST_END), (15, PAST_START), (15, 0)));
    }
    #[test]
    fn a_ledge_is_a_side_with_nothing_below() {
        // Пол кончается на x = 200, дальше дно на глубине `deep`.
        let pit = |deep: f32| move |o: V3, v: V3, far: f32| {
            if v[2] >= 0.0 { return None }
            let k = -o[2] / v[2];
            let k = if o[0] + v[0] * k <= 200.5 || v[0] < 0.5 { k } else { (o[2] + deep) / -v[2] };
            (k < far).then_some(k)
        };
        let mut d = square();
        assert_eq!(find(&mut d, &pit(200.0), &Rules::default()), (0, 0));
        assert_eq!(find(&mut d, &pit(300.0), &Rules::default()), (0, 1));
        assert_eq!((get(&d.faces[0], 1).0, d.faces[0].cover & FOUND != 0, d.faces[1].cover), (LEDGE, true, 0));
        // Стена у самого обрыва важнее.
        let (rail, hole) = (wall(900.0, -500.0, 500.0), pit(300.0));
        assert_eq!(find(&mut d, &|o, v, far| if v[2] < 0.0 { hole(o, v, far) } else { rail(o, v, far) }, &Rules::default()), (1, 0));
        assert_eq!(get(&d.faces[0], 1).0, 15);
    }
    /// Поставленное руками поиск не меняет и не помечает: иначе «Убрать найденные» стёрло бы чужую работу.
    #[test]
    fn covers_made_by_hand_survive_the_search() {
        let mut d = square();
        assert!(set(&mut d.faces[0], 1, 5, 3) && by_hand(&d.faces[0]));
        assert_eq!(find(&mut d, &wall(900.0, -500.0, 500.0), &Rules::default()), (0, 0));
        assert_eq!((get(&d.faces[0], 1), by_hand(&d.faces[0])), ((5, 3), true));
        // Найденное, которое потом поправили руками, — уже не найденное.
        let mut d = square();
        find(&mut d, &wall(900.0, -500.0, 500.0), &Rules::default());
        assert!(!by_hand(&d.faces[0]) && set(&mut d.faces[0], 1, 8, 0) && by_hand(&d.faces[0]));
    }
    /// «Compute Side Cover»: бока одной стороны выходят те же, что при поиске по всему краю.
    #[test]
    fn sides_of_one_edge_follow_the_rim() {
        // Пол буквой Г: внутренний угол у точки 3, край там обходит стену.
        let mut d = Draft::new(Home::Cell(Some(1)));
        for p in [[0.0, 0.0], [400.0, 0.0], [400.0, 200.0], [200.0, 200.0], [200.0, 400.0], [0.0, 400.0]] { d.add_vertex([p[0], p[1], 0.0]).unwrap(); }
        for f in [[0, 1, 2], [0, 2, 3], [0, 3, 5], [3, 4, 5]] { d.add_face(f).unwrap(); }
        let r = Rules::default();
        let at = |a: u16, b: u16| (0..d.faces.len()).flat_map(|f| (0..3).map(move |e| (f, e))).find(|(f, e)| (d.faces[*f].v[*e], d.faces[*f].v[(e + 1) % 3]) == (a, b)).unwrap();
        // Сторона 2→3 кончается внутренним углом, 3→4 с него начинается; у наружных углов выглядывать не за что.
        for (a, b, want) in [(2, 3, PAST_END), (3, 4, PAST_START), (0, 1, 0), (4, 5, 0)] { let (f, e) = at(a, b); assert_eq!(sides(&d, f, e, &r), Some(want), "{a}→{b}"); }
        // Общая сторона двух треугольников — не край.
        let (f, e) = at(2, 0);
        assert_eq!(sides(&d, f, e, &r), None);
    }
    #[test]
    fn the_third_side_moves_to_a_free_place_with_its_link() {
        let mut d = square();
        let out = Some(Out { kind: 1, mesh: Some(9), tri: 3, own: false });
        d.faces[1].out[1] = out;
        let ends = |f: &Face, e: usize| (f.v[e], f.v[(e + 1) % 3]);
        let f = &mut d.faces[1];
        let (third, second) = (ends(f, 2), ends(f, 1));
        assert!(set(f, 1, 9, 1) && set(f, 2, 7, 2));
        let find = |f: &Face, x| (0..3).find(|e| ends(f, *e) == x).unwrap();
        assert_eq!((get(f, find(f, third)), get(f, find(f, second)), f.out[find(f, second)]), ((7, 2), (9, 1), out));
        let e = (0..3).find(|e| *e == 2).unwrap();
        assert!(!set(f, e, 5, 0), "для третьей места нет");
        let (n, _) = d.finish(7);
        assert_eq!((n.cover.clone(), n.links.clone()), (vec![1], vec![Link { kind: 1, mesh: Some(9), tri: 3 }]));
    }
}
