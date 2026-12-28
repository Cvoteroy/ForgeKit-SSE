//! Отдельные проходы над готовой сеткой навмеша: окно «Advanced NavMesh Generation» из CK.
//!
//! Названия проходов, их размеры и значения по умолчанию сняты с CK (`…:NavMeshGeneration`). Как именно он выбирает, какой из двух
//! треугольников убрать, неизвестно: порядок здесь наш. Двери, укрытия и переходы к соседям проходы не трогают.
use crate::nav::{side, turn, Draft, Face};
use crate::trim::{self, Slack};
use anyhow::{ensure, Result};
use rustc_hash::{FxHashMap, FxHashSet};

type V3 = [f32; 3];

/// Размеры проходов; по умолчанию — как в CK.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tidy {
    /// Точки ближе этого — одна точка.
    pub weld: f32,
    /// Круче этого, в градусах, не ходят.
    pub slope: f32,
    /// Если над полом ниже этого лежит другой пол, под ним не пройти.
    pub over: f32,
    /// Стороны короче исчезают.
    pub short: f32,
    /// Стороны длиннее режутся пополам.
    pub long: f32,
    /// Ступень: насколько края могут отличаться по высоте и насколько не сходиться сверху.
    pub step: f32,
    pub gap: f32,
}
impl Default for Tidy {
    fn default() -> Tidy {
        Tidy { weld: 2.5, slope: 45.0, over: 128.0, short: 10.0, long: 512.0, step: 25.0, gap: 8.0 }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    Weld,
    Steep,
    Over,
    Short,
    Long,
    Turn,
    Stairs,
}
impl Pass {
    pub const ALL: [Pass; 7] = [Pass::Weld, Pass::Stairs, Pass::Steep, Pass::Over, Pass::Short, Pass::Long, Pass::Turn];
    pub fn title(self) -> &'static str {
        match self {
            Pass::Weld => t!("Слить близкие точки"),
            Pass::Steep => t!("Убрать крутое"),
            Pass::Over => t!("Убрать наложения"),
            Pass::Short => t!("Убрать короткие стороны"),
            Pass::Long => t!("Разрезать длинные стороны"),
            Pass::Turn => t!("Выровнять треугольники"),
            Pass::Stairs => t!("Соединить ступени"),
        }
    }
    pub fn about(self) -> &'static str {
        match self {
            Pass::Weld => t!("Точки ближе этого расстояния становятся одной, пустые треугольники исчезают. В CK — Cleanup"),
            Pass::Steep => t!("Треугольники круче этого угла удаляются. В CK — Remove Unwalkable"),
            Pass::Over => t!("Где один пол лежит над другим ниже этой высоты, остаётся тот, по которому можно пройти. В CK — Remove Overlapping"),
            Pass::Short => t!("Концы стороны короче этого сходятся в одну точку. В CK — Collapse Short Edges"),
            Pass::Long => t!("Сторона длиннее этого делится пополам. В CK — Balance Split Length"),
            Pass::Turn => t!("Поворачивает общие стороны, чтобы треугольники не были узкими. В CK — Simplify Edge Swap и Balance"),
            Pass::Stairs => t!("Края соседних ступеней сходятся посередине: первое число — перепад высоты, второе — зазор сверху. В CK — Connect Stairs"),
        }
    }
}
/// Выполнить проход над сеткой. `only` — трогать лишь эти треугольники. Возвращает, сколько мест изменилось.
pub fn run(d: &mut Draft, pass: Pass, t: &Tidy, s: &Slack, only: Option<&FxHashSet<usize>>) -> Result<usize> {
    let may = |f: usize| only.is_none_or(|o| o.contains(&f));
    let was = d.clone();
    let n = match pass {
        Pass::Weld => weld(d, t.weld, &may),
        Pass::Steep => steep(d, t.slope, &may),
        Pass::Over => over(d, t, &may),
        Pass::Short => short(d, t.short, &may),
        Pass::Long => long(d, t.long, &may)?,
        Pass::Turn => trim::even(d, only, s),
        Pass::Stairs => stairs(d, t, &may)?,
    };
    // Ступени могли разрезать стороны и ни одной не соединить, а удаление заодно выбрасывает ничьи точки.
    if n > 0 { d.drop_covered_links() } else { *d = was }
    Ok(n)
}

fn flat(a: V3, b: V3) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn apart(a: V3, b: V3) -> f32 {
    flat(a, b).hypot(a[2] - b[2])
}
/// К треугольнику привязано то, что с ним пропадёт: дверь, укрытие или переход к соседу.
fn held(f: &Face) -> bool {
    !f.doors.is_empty() || f.cover != 0 || f.out.iter().any(|o| o.is_some())
}

/// Сетка, в которой точки сходятся по одной; пустые треугольники копятся и убираются разом.
struct Net {
    d: Draft,
    around: Vec<Vec<usize>>,
    dead: Vec<bool>,
}
impl Net {
    fn new(d: &Draft) -> Net {
        let mut around = vec![vec![]; d.verts.len()];
        d.faces.iter().enumerate().for_each(|(i, f)| f.v.iter().for_each(|v| around[*v as usize].push(i)));
        Net { d: d.clone(), around, dead: vec![false; d.faces.len()] }
    }
    fn p(&self, v: u16) -> V3 {
        self.d.verts[v as usize]
    }
    fn alive(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.dead.len()).filter(|f| !self.dead[*f])
    }
    /// Сколько треугольников у стороны.
    fn sides(&self, a: u16, b: u16) -> usize {
        self.around[a as usize].iter().filter(|f| self.d.faces[**f].v.contains(&b)).count()
    }
    /// На краю ли точка.
    fn rim(&self, v: u16) -> bool {
        let mut n: FxHashMap<u16, u8> = FxHashMap::default();
        self.around[v as usize].iter().for_each(|f| self.d.faces[*f].v.iter().filter(|x| **x != v).for_each(|x| *n.entry(*x).or_default() += 1));
        n.values().any(|c| *c == 1)
    }
    /// Свести точку `v` в `u`, а ту поставить в `to`. Отказывает, если от этого что-то вывернется, наложится или пропадёт.
    fn join(&mut self, v: u16, u: u16, to: V3) -> bool {
        if v == u { return false }
        let mut near = self.around[v as usize].clone();
        near.extend(self.around[u as usize].iter().filter(|f| !self.around[v as usize].contains(f)));
        let shift = |x: u16| (x == v || x == u) && apart(self.p(x), to) > 0.01;
        let mut new = vec![];
        let mut gone = vec![];
        let mut ways: FxHashSet<(u16, u16)> = FxHashSet::default();
        for f in near {
            let x = &self.d.faces[f];
            // Сторона с переходом совпадает со стороной соседа: сдвинуть её — разорвать связь.
            if (0..3).any(|e| x.out[e].is_some() && (shift(x.v[e]) || shift(x.v[(e + 1) % 3]))) { return false }
            if x.v.contains(&v) && x.v.contains(&u) {
                if held(x) { return false }
                gone.push(f);
                continue;
            }
            let t = x.v.map(|k| if k == v { u } else { k });
            let at = |k: u16| if k == u { to } else { self.p(k) };
            let (was, now) = (self.d.corners(f), t.map(at));
            let now = turn(now[0], now[1], now[2]);
            if now < 2.0 && now < turn(was[0], was[1], was[2]) { return false }
            // Две одинаково направленные стороны — это три треугольника у одной стороны.
            if !(0..3).all(|e| ways.insert((t[e], t[(e + 1) % 3]))) { return false }
            new.push((f, t));
        }
        for f in &gone {
            self.dead[*f] = true;
            for k in self.d.faces[*f].v { self.around[k as usize].retain(|x| x != f) }
        }
        for (f, t) in new {
            if self.d.faces[f].v.contains(&v) { self.around[u as usize].push(f) }
            self.d.faces[f].v = t;
        }
        self.around[v as usize].clear();
        self.d.verts[u as usize] = to;
        true
    }
    fn close(mut self) -> Draft {
        let gone: Vec<usize> = (0..self.dead.len()).filter(|f| self.dead[*f]).collect();
        self.d.remove_faces(&gone);
        self.d
    }
}

/// Пары точек не дальше `r` друг от друга, от ближних к дальним.
fn close_pairs(d: &Draft, r: f32) -> Vec<(f32, u16, u16)> {
    let r = r.max(0.001);
    let tile = |p: V3| p.map(|x| (x / r).floor() as i32);
    let mut at: FxHashMap<[i32; 3], Vec<u16>> = FxHashMap::default();
    d.verts.iter().enumerate().for_each(|(i, p)| at.entry(tile(*p)).or_default().push(i as u16));
    let mut out = vec![];
    for (i, p) in d.verts.iter().enumerate() {
        let c = tile(*p);
        for k in 0..27 {
            let q = [c[0] + k % 3 - 1, c[1] + k / 3 % 3 - 1, c[2] + k / 9 - 1];
            for j in at.get(&q).into_iter().flatten().filter(|j| **j as usize > i) {
                let l = apart(*p, d.verts[*j as usize]);
                if l <= r { out.push((l, i as u16, *j)) }
            }
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    out
}
fn weld(d: &mut Draft, r: f32, may: &dyn Fn(usize) -> bool) -> usize {
    let edge = trim::on_border(d.home());
    let pairs = close_pairs(d, r);
    let mut n = Net::new(d);
    let mut count = 0;
    for (_, a, b) in pairs {
        // Одна из точек могла уже исчезнуть.
        if [a, b].iter().any(|v| n.around[*v as usize].is_empty() || !n.around[*v as usize].iter().all(|f| may(*f))) { continue }
        let (p, q) = (n.p(a), n.p(b));
        if apart(p, q) > r { continue }
        // Точка на границе внешней ячейки остаётся на ней: там её ждёт сосед.
        if !edge(q) && n.join(b, a, p) || !edge(p) && n.join(a, b, q) { count += 1 }
    }
    // Совсем пустые треугольники остаются и после слияния: три точки на одной линии. Если такой соединяет соседей, без него проход порвался бы.
    loop {
        let thin: Vec<usize> = n.alive().filter(|f| may(*f) && !held(&n.d.faces[*f])).filter(|f| { let c = n.d.corners(*f); turn(c[0], c[1], c[2]).abs() < 0.5 }).filter(|f| { let v = n.d.faces[*f].v; (0..3).filter(|e| n.sides(v[*e], v[(e + 1) % 3]) > 1).count() < 2 }).collect();
        if thin.is_empty() { break }
        count += thin.len();
        for f in thin {
            n.dead[f] = true;
            for k in n.d.faces[f].v { n.around[k as usize].retain(|x| *x != f) }
        }
    }
    if count > 0 { *d = n.close() }
    count
}
/// Наклон треугольника в градусах.
pub fn slope(c: [V3; 3]) -> f32 {
    let (u, v): (V3, V3) = (std::array::from_fn(|i| c[1][i] - c[0][i]), std::array::from_fn(|i| c[2][i] - c[0][i]));
    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if l < 1e-6 { 0.0 } else { (n[2].abs() / l).clamp(0.0, 1.0).acos().to_degrees() }
}
fn steep(d: &mut Draft, most: f32, may: &dyn Fn(usize) -> bool) -> usize {
    let gone: Vec<usize> = (0..d.faces.len()).filter(|f| may(*f) && !held(&d.faces[*f]) && slope(d.corners(*f)) > most).collect();
    d.remove_faces(&gone);
    gone.len()
}
/// Общая часть двух треугольников сверху: её площадь и середина.
fn shared(a: [V3; 3], b: [V3; 3]) -> Option<(f32, V3)> {
    let mut p: Vec<[f32; 2]> = a.iter().map(|v| [v[0], v[1]]).collect();
    for e in 0..3 {
        let (s, t) = (b[e], b[(e + 1) % 3]);
        let far = |q: [f32; 2]| turn(s, t, [q[0], q[1], 0.0]);
        let mut n = vec![];
        for i in 0..p.len() {
            let (u, v) = (p[i], p[(i + 1) % p.len()]);
            let (x, y) = (far(u), far(v));
            if x >= 0.0 { n.push(u) }
            if (x > 0.0 && y < 0.0) || (x < 0.0 && y > 0.0) { let k = x / (x - y); n.push([u[0] + (v[0] - u[0]) * k, u[1] + (v[1] - u[1]) * k]) }
        }
        p = n;
        if p.len() < 3 { return None }
    }
    let area = (1..p.len() - 1).map(|i| ((p[i][0] - p[0][0]) * (p[i + 1][1] - p[0][1]) - (p[i][1] - p[0][1]) * (p[i + 1][0] - p[0][0])) / 2.0).sum::<f32>();
    let n = p.len() as f32;
    Some((area, [p.iter().map(|q| q[0]).sum::<f32>() / n, p.iter().map(|q| q[1]).sum::<f32>() / n, 0.0]))
}
fn lift(c: [V3; 3], p: V3) -> f32 {
    let all = turn(c[0], c[1], c[2]);
    ((turn(c[1], c[2], p) * c[0][2]) + (turn(c[2], c[0], p) * c[1][2]) + (turn(c[0], c[1], p) * c[2][2])) / all
}
/// Наложения: пары треугольников и насколько второй выше первого.
pub fn overlaps(d: &Draft, high: f32) -> Vec<(usize, usize, f32)> {
    /// Касание краями — не наложение.
    const LEAST: f32 = 32.0;
    const TILE: f32 = 256.0;
    let tile = |x: f32| (x / TILE).floor() as i32;
    let ends = |c: &[V3; 3], i: usize| (c.iter().map(|p| p[i]).fold(f32::MAX, f32::min), c.iter().map(|p| p[i]).fold(f32::MIN, f32::max));
    let all: Vec<[V3; 3]> = (0..d.faces.len()).map(|f| d.corners(f)).collect();
    let mut at: FxHashMap<(i32, i32), Vec<usize>> = FxHashMap::default();
    let mut out = vec![];
    for (i, c) in all.iter().enumerate() {
        if turn(c[0], c[1], c[2]) < 2.0 { continue }
        let (x, y, z) = (ends(c, 0), ends(c, 1), ends(c, 2));
        let mut seen: FxHashSet<usize> = FxHashSet::default();
        for ty in tile(y.0)..=tile(y.1) {
            for tx in tile(x.0)..=tile(x.1) {
                let v = at.entry((tx, ty)).or_default();
                for j in v.iter().filter(|j| seen.insert(**j)) {
                    let o = &all[*j];
                    if d.faces[i].v.iter().any(|k| d.faces[*j].v.contains(k)) { continue }
                    let w = ends(o, 2);
                    if w.0 > z.1 + high || z.0 > w.1 + high { continue }
                    let Some((area, m)) = shared(*c, *o) else { continue };
                    if area < LEAST { continue }
                    let gap = lift(*c, m) - lift(*o, m);
                    if gap.abs() < high { out.push(if gap >= 0.0 { (*j, i, gap) } else { (i, *j, -gap) }) }
                }
                v.push(i);
            }
        }
    }
    out.sort_by_key(|x| (x.0, x.1));
    out
}
fn over(d: &mut Draft, t: &Tidy, may: &dyn Fn(usize) -> bool) -> usize {
    let mut size = vec![0.0f32; d.faces.len()];
    for p in d.parts() {
        let all: f32 = p.iter().map(|f| crate::grow::area(d, *f)).sum();
        p.into_iter().for_each(|f| size[f] = all);
    }
    let mut gone: FxHashSet<usize> = FxHashSet::default();
    for (low, high, gap) in overlaps(d, t.over) {
        if gone.contains(&low) || gone.contains(&high) { continue }
        // Два слоя одного пола — лишний тот, что из меньшего куска. Иначе верхний пол висит слишком низко над нижним.
        let (first, then) = if gap <= t.step && size[high] < size[low] { (high, low) } else { (low, high) };
        let may = |f: usize| may(f) && !held(&d.faces[f]);
        if may(first) { gone.insert(first); } else if may(then) { gone.insert(then); }
    }
    let gone: Vec<usize> = gone.into_iter().collect();
    d.remove_faces(&gone);
    gone.len()
}
fn short(d: &mut Draft, least: f32, may: &dyn Fn(usize) -> bool) -> usize {
    let edge = trim::on_border(d.home());
    let mut n = Net::new(d);
    let mut count = 0;
    loop {
        let mut all: Vec<(f32, u16, u16)> = n.alive().filter(|f| may(*f)).flat_map(|f| { let v = n.d.faces[f].v; (0..3).map(move |e| side(v[e], v[(e + 1) % 3])) }).map(|(a, b)| (apart(n.p(a), n.p(b)), a, b)).filter(|x| x.0 < least).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
        all.dedup();
        let mut hit = 0;
        for (_, a, b) in all {
            if n.sides(a, b) == 0 || apart(n.p(a), n.p(b)) >= least || !n.around[a as usize].iter().chain(&n.around[b as usize]).all(|f| may(*f)) { continue }
            let (ra, rb) = (n.rim(a), n.rim(b));
            // Перемычка между двумя краями: сойдись её концы, проход закрылся бы.
            if ra && rb && n.sides(a, b) == 2 { continue }
            let (p, q) = (n.p(a), n.p(b));
            // Край остаётся на месте: двигается точка внутри.
            let hold = |r: bool, p: V3| r as u8 + edge(p) as u8;
            let ok = match hold(ra, p).cmp(&hold(rb, q)) {
                std::cmp::Ordering::Greater => n.join(b, a, p),
                std::cmp::Ordering::Less => n.join(a, b, q),
                std::cmp::Ordering::Equal => !edge(p) && n.join(b, a, std::array::from_fn(|i| (p[i] + q[i]) / 2.0)),
            };
            hit += ok as usize;
        }
        count += hit;
        if hit == 0 { break }
    }
    if count > 0 { *d = n.close() }
    count
}
fn long(d: &mut Draft, most: f32, may: &dyn Fn(usize) -> bool) -> Result<usize> {
    let most = most.max(32.0);
    let edge = trim::on_border(d.home());
    let was = d.faces.len();
    // Новые треугольники лежат в конце списка: они части разрешённых.
    let may = |f: usize| f >= was || may(f);
    let mut count = 0;
    loop {
        let mut by: FxHashMap<(u16, u16), Vec<usize>> = FxHashMap::default();
        d.faces.iter().enumerate().for_each(|(i, f)| (0..3).for_each(|e| by.entry(side(f.v[e], f.v[(e + 1) % 3])).or_default().push(i)));
        let size = |a: u16, b: u16| apart(d.verts[a as usize], d.verts[b as usize]);
        // Сторона, за которой другой навмеш, режется только вместе с ним, а от половин почти пустого треугольника не осталось бы ничего.
        let flat = |f: usize| { let c = d.corners(f); turn(c[0], c[1], c[2]) < 4.0 };
        let fixed = |(a, b): (u16, u16)| by[&(a, b)].iter().any(|f| !may(*f) || flat(*f) || { let f = &d.faces[*f]; (0..3).any(|e| f.out[e].is_some() && side(f.v[e], f.v[(e + 1) % 3]) == (a, b)) }) || edge(d.verts[a as usize]) && edge(d.verts[b as usize]);
        // От длинных к коротким. У треугольника с неподвижной стороной две другие вместе не короче неё: режь их хоть без конца, короткими
        // они не станут. Поэтому держится и всё, что короче неподвижной стороны, и дальше — через соседей.
        let mut order: Vec<(f32, u16, u16)> = by.keys().map(|(a, b)| (size(*a, *b), *a, *b)).filter(|x| x.0 > most).collect();
        order.sort_by(|a, b| b.0.total_cmp(&a.0).then((a.1, a.2).cmp(&(b.1, b.2))));
        let rank: FxHashMap<(u16, u16), usize> = order.iter().enumerate().map(|(i, x)| ((x.1, x.2), i)).collect();
        let mut stuck = vec![false; order.len()];
        let mut all = vec![];
        for (i, x) in order.iter().enumerate() {
            let longer: Vec<usize> = by[&(x.1, x.2)].iter().flat_map(|f| { let v = d.faces[*f].v; (0..3).map(move |e| side(v[e], v[(e + 1) % 3])) }).filter_map(|s| rank.get(&s).copied()).filter(|j| *j < i).collect();
            stuck[i] = fixed((x.1, x.2)) || longer.iter().any(|j| stuck[*j]);
            // Режется самая длинная сторона обоих треугольников: так деление заведомо кончается.
            if !stuck[i] && longer.is_empty() { all.push(*x) }
        }
        if all.is_empty() { return Ok(count) }
        // Соседние стороны за один проход не режутся: вторая после первой уже другая.
        let mut busy: FxHashSet<usize> = FxHashSet::default();
        for (_, a, b) in all {
            let f = &by[&(a, b)];
            if f.iter().any(|f| busy.contains(f)) { continue }
            busy.extend(f);
            ensure!(d.faces.len() + 2 < 32_767, t!("в навмеше не может быть больше 32 767 треугольников"));
            d.split(a, b)?;
            count += 1;
        }
    }
}
/// Край навмеша: треугольник, сторона и её концы.
fn open(d: &Draft, may: &dyn Fn(usize) -> bool) -> Vec<(usize, u16, u16)> {
    d.rim().into_iter().filter(|(f, e)| may(*f) && d.faces[*f].out[*e].is_none()).map(|(f, e)| (f, d.faces[f].v[e], d.faces[f].v[(e + 1) % 3])).collect()
}
/// Две стороны ступени: идут навстречу друг другу. Для каждого конца второй — место на первой, если он к ней прилегает.
fn meets(a: V3, b: V3, p: V3, t: &Tidy) -> Option<f32> {
    let l = flat(a, b);
    if l < 1.0 { return None }
    let k = ((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / (l * l);
    let c = k.clamp(0.0, 1.0);
    let q: V3 = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * c);
    (flat(p, q) <= t.gap && (p[2] - q[2]).abs() <= t.step).then_some(k)
}
fn stairs(d: &mut Draft, t: &Tidy, may: &dyn Fn(usize) -> bool) -> Result<usize> {
    let was = d.faces.len();
    let may = |f: usize| f >= was || may(f);
    let edge = trim::on_border(d.home());
    let facing = |a: V3, b: V3, c: V3, e: V3| ((b[0] - a[0]) * (e[0] - c[0]) + (b[1] - a[1]) * (e[1] - c[1])) < -0.7 * flat(a, b) * flat(c, e);
    const TILE: f32 = 256.0;
    let near = |d: &Draft, all: &[(usize, u16, u16)]| -> Vec<(usize, usize)> {
        let mut at: FxHashMap<(i32, i32), Vec<usize>> = FxHashMap::default();
        let mut v = vec![];
        for (i, (_, a, b)) in all.iter().enumerate() {
            let (p, q) = (d.verts[*a as usize], d.verts[*b as usize]);
            let span = |k: usize| ((p[k].min(q[k]) - t.gap) / TILE).floor() as i32..=((p[k].max(q[k]) + t.gap) / TILE).floor() as i32;
            for y in span(1) { for x in span(0) {
                let l = at.entry((x, y)).or_default();
                l.iter().for_each(|j| v.push((*j, i)));
                l.push(i);
            } }
        }
        v.sort_unstable();
        v.dedup();
        v
    };
    // Сначала стороны режутся там, где к ним подходят чужие углы: ступени редко стоят точно друг против друга.
    for _ in 0..64 {
        let all = open(d, &may);
        let mut cuts: Vec<(u16, u16, f32)> = vec![];
        let mut busy: FxHashSet<usize> = FxHashSet::default();
        for (i, j) in near(d, &all) {
            for (i, j) in [(i, j), (j, i)] {
                let ((f, a, b), (g, c, e)) = (all[i], all[j]);
                let p = |v: u16| d.verts[v as usize];
                if f == g || [a, b].iter().any(|v| *v == c || *v == e) || busy.contains(&f) || !facing(p(a), p(b), p(c), p(e)) { continue }
                let l = flat(p(a), p(b));
                // Угол у самого конца стороны сойдётся с ним и так.
                let hit = [c, e].into_iter().filter_map(|v| meets(p(a), p(b), p(v), t)).find(|k| k * l > t.gap.max(4.0) && (1.0 - k) * l > t.gap.max(4.0));
                if let Some(k) = hit { busy.insert(f); cuts.push((a, b, k)) }
            }
        }
        if cuts.is_empty() { break }
        for (a, b, k) in cuts {
            ensure!(d.faces.len() + 2 < 32_767, t!("в навмеше не может быть больше 32 767 треугольников"));
            d.split_at(a, b, k)?;
        }
    }
    let all = open(d, &may);
    let mut n = Net::new(d);
    let mut count = 0;
    let pairs = near(d, &all);
    // Куда ушла точка, если она уже с кем-то сошлась.
    let mut to: Vec<u16> = (0..d.verts.len() as u16).collect();
    for (i, j) in pairs {
        let ((f, a, b), (g, c, e)) = (all[i], all[j]);
        let p = |v: u16| d.verts[v as usize];
        let fits = |u: u16, v: u16| flat(p(u), p(v)) <= t.gap.max(4.0) && (p(u)[2] - p(v)[2]).abs() <= t.step;
        if f == g || !facing(p(a), p(b), p(c), p(e)) || !fits(a, e) || !fits(b, c) { continue }
        let mut hit = false;
        for (u, v) in [(a, e), (b, c)] {
            let (u, v) = (to[u as usize], to[v as usize]);
            if u == v { continue }
            let (x, y) = (n.p(u), n.p(v));
            if edge(x) || edge(y) { continue }
            if n.join(v, u, std::array::from_fn(|k| (x[k] + y[k]) / 2.0)) {
                to.iter_mut().filter(|x| **x == v).for_each(|x| *x = u);
                hit = true;
            }
        }
        count += hit as usize;
    }
    *d = n.close();
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nav::{Home, Out};
    fn mesh(p: &[V3], f: &[[u16; 3]]) -> Draft {
        let mut d = Draft::new(Home::Cell(Some(1)));
        p.iter().for_each(|p| { d.add_vertex(*p).unwrap(); });
        f.iter().for_each(|f| { d.add_face(*f).unwrap(); });
        d
    }
    /// Прямоугольник из двух треугольников: углы от `a` до `b`, высота у западного и восточного края.
    fn plate(d: &mut Draft, a: [f32; 2], b: [f32; 2], z: [f32; 2]) {
        let v = [[a[0], a[1], z[0]], [b[0], a[1], z[1]], [b[0], b[1], z[1]], [a[0], b[1], z[0]]].map(|p| d.add_vertex(p).unwrap());
        d.add_face([v[0], v[1], v[2]]).unwrap();
        d.add_face([v[0], v[2], v[3]]).unwrap();
    }
    fn go(d: &mut Draft, p: Pass) -> usize {
        run(d, p, &Tidy::default(), &Slack::default(), None).unwrap()
    }
    fn sound(d: &Draft) {
        assert!(d.gaps().iter().all(|f| f.kind != crate::navcheck::Kind::Shape && f.kind != crate::navcheck::Kind::Link), "{:?}", d.gaps());
        assert!(d.faces.iter().all(|f| f.v.iter().all(|v| (*v as usize) < d.verts.len())));
    }
    #[test]
    fn defaults_are_those_of_ck() {
        let t = Tidy::default();
        assert_eq!([t.weld, t.slope, t.over, t.short, t.long, t.step, t.gap], [2.5, 45.0, 128.0, 10.0, 512.0, 25.0, 8.0]);
    }
    #[test]
    fn points_side_by_side_become_one_and_plates_join() {
        let mut d = mesh(&[], &[]);
        plate(&mut d, [0.0, 0.0], [100.0, 100.0], [0.0, 0.0]);
        plate(&mut d, [102.0, 0.0], [200.0, 100.0], [1.0, 0.0]);
        assert_eq!((d.parts().len(), go(&mut d, Pass::Weld)), (2, 2));
        assert_eq!((d.parts().len(), d.faces.len(), d.verts.len()), (1, 4, 6));
        sound(&d);
        // Дальше заданного — не трогаем, и второй раз делать нечего.
        assert_eq!(go(&mut d, Pass::Weld), 0);
        plate(&mut d, [204.0, 0.0], [300.0, 100.0], [0.0, 0.0]);
        assert_eq!((go(&mut d, Pass::Weld), d.parts().len()), (0, 2));
    }
    #[test]
    fn a_side_with_a_link_stays_where_its_neighbour_is() {
        let mut d = mesh(&[], &[]);
        plate(&mut d, [0.0, 0.0], [100.0, 100.0], [0.0, 0.0]);
        plate(&mut d, [102.0, 0.0], [200.0, 100.0], [0.0, 0.0]);
        // Обе стороны стыка ведут в другие навмеши: сдвинуть нельзя ни одну.
        let out = Some(Out { kind: 0, mesh: Some(9), tri: 3, own: false });
        for f in &mut d.faces { for e in 0..3 { let x = [f.v[e], f.v[(e + 1) % 3]].map(|v| d.verts[v as usize][0]); if x[0] == x[1] && (x[0] == 100.0 || x[0] == 102.0) { f.out[e] = out } } }
        let was = d.clone();
        assert_eq!(go(&mut d, Pass::Weld), 0);
        assert_eq!(d, was);
    }
    /// Точки на границе внешней ячейки ждёт сосед: к ним сходятся другие, а сами они не двигаются и друг с другом не сливаются.
    #[test]
    fn points_on_the_border_of_a_cell_never_move() {
        let on = |d: &Draft| { let mut v: Vec<i32> = d.verts.iter().filter(|v| v[0] == 4096.0).map(|v| v[1] as i32).collect(); v.sort(); v };
        // Обе точки на границе, в двух единицах друг от друга.
        let mut d = mesh(&[[3900.0, 100.0, 0.0], [4096.0, 100.0, 0.0], [4096.0, 102.0, 0.0], [3900.0, 200.0, 0.0], [4096.0, 200.0, 0.0]], &[[0, 1, 2], [0, 2, 3], [3, 2, 4]]);
        d.home = Home::World(1, (0, 0));
        let was = d.clone();
        assert_eq!(go(&mut d, Pass::Weld), 0);
        assert_eq!(d, was);
        // То же, когда рядом есть что слить: проход записывает сетку, и пропажа видна.
        plate(&mut d, [1000.0, 1000.0], [1100.0, 1100.0], [0.0, 0.0]);
        plate(&mut d, [1102.0, 1000.0], [1200.0, 1100.0], [0.0, 0.0]);
        assert_eq!((go(&mut d, Pass::Weld), on(&d), d.faces.len()), (2, vec![100, 102, 200], 7));
        // На границе только одна: к ней сходится та, что внутри, в каком бы порядке они ни шли.
        for turned in [false, true] {
            let mut p = vec![[4094.5, 100.0, 0.0], [4096.0, 100.0, 0.0]];
            if turned { p.reverse() }
            p.extend([[3900.0, 100.0, 0.0], [3900.0, 200.0, 0.0], [4096.0, 200.0, 0.0]]);
            let (inner, outer) = (turned as u16, !turned as u16);
            let mut d = mesh(&p, &[[2, inner, 3], [inner, 4, 3], [inner, outer, 4]]);
            d.home = Home::World(1, (0, 0));
            assert_eq!((go(&mut d, Pass::Weld), on(&d)), (1, vec![100, 200]), "{turned}");
            assert_eq!((d.faces.len(), d.verts.len()), (2, 4));
            sound(&d);
        }
    }
    /// Проход, который ничего не нашёл, оставляет сетку прежней до последней точки: иначе в плагин попала бы пустая правка.
    #[test]
    fn a_pass_with_nothing_to_do_changes_nothing() {
        for p in Pass::ALL {
            let mut d = mesh(&[], &[]);
            plate(&mut d, [0.0, 0.0], [100.0, 100.0], [0.0, 0.0]);
            // Ничья точка: такие есть в навмешах настоящих модов.
            d.add_vertex([500.0, 500.0, 0.0]).unwrap();
            let was = d.clone();
            assert_eq!((go(&mut d, p), &d), (0, &was), "{p:?}");
        }
    }
    #[test]
    fn steep_faces_go_except_the_one_with_a_door() {
        let mut d = mesh(&[], &[]);
        plate(&mut d, [0.0, 0.0], [100.0, 100.0], [0.0, 90.0]);
        plate(&mut d, [200.0, 0.0], [300.0, 100.0], [0.0, 110.0]);
        assert!((slope(d.corners(0)) - 42.0).abs() < 0.1);
        d.faces[3].doors.push(crate::nav::Door { tri: 3, door: Some(5), crc: 0 });
        assert_eq!((go(&mut d, Pass::Steep), d.faces.len()), (1, 3));
        assert!(d.faces.iter().any(|f| !f.doors.is_empty()));
    }
    #[test]
    fn where_floors_overlap_the_walkable_one_stays() {
        // Помост на высоте 60: под ним не пройти, нижний пол лишний. На высоте 200 — оба на месте.
        for (z, left) in [(60.0, vec![60.0, 60.0]), (200.0, vec![0.0, 0.0, 200.0, 200.0])] {
            let mut d = mesh(&[], &[]);
            plate(&mut d, [0.0, 0.0], [100.0, 100.0], [0.0, 0.0]);
            plate(&mut d, [0.0, 0.0], [100.0, 100.0], [z, z]);
            go(&mut d, Pass::Over);
            let mut h: Vec<f32> = (0..d.faces.len()).map(|f| d.middle(f)[2]).collect();
            h.sort_by(f32::total_cmp);
            assert_eq!(h, left);
        }
        // Два слоя одного пола: остаётся больший кусок, где бы он ни лежал.
        let mut d = mesh(&[], &[]);
        plate(&mut d, [0.0, 0.0], [400.0, 400.0], [0.0, 0.0]);
        plate(&mut d, [100.0, 100.0], [200.0, 200.0], [5.0, 5.0]);
        assert_eq!((go(&mut d, Pass::Over), d.faces.len()), (2, 2));
        assert!(d.verts.iter().all(|v| v[2] == 0.0));
        // Соседи по общей стороне друг друга не накрывают.
        assert_eq!(overlaps(&d, 128.0), vec![]);
    }
    #[test]
    fn short_sides_close_but_a_narrow_bridge_stays() {
        // Узкий клин у края: сторона 5 единиц.
        let mut d = mesh(&[[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 5.0, 0.0], [0.0, 100.0, 0.0]], &[[0, 1, 2], [0, 2, 3]]);
        assert_eq!((go(&mut d, Pass::Short), d.faces.len(), d.verts.len()), (1, 1, 3));
        sound(&d);
        // Проход шириной 5 между двумя полами: его концы сводить нельзя.
        let mut d = mesh(&[[0.0, 0.0, 0.0], [100.0, 50.0, 0.0], [100.0, 55.0, 0.0], [0.0, 100.0, 0.0], [200.0, 0.0, 0.0], [200.0, 100.0, 0.0]], &[[0, 1, 2], [0, 2, 3], [1, 4, 5], [1, 5, 2]]);
        assert_eq!((go(&mut d, Pass::Short), d.parts().len()), (0, 1));
    }
    #[test]
    fn long_sides_are_halved_and_covers_keep_their_sides() {
        let mut d = mesh(&[], &[]);
        plate(&mut d, [0.0, 0.0], [1000.0, 400.0], [0.0, 0.0]);
        // Укрытие у восточной стороны.
        let ends = |d: &Draft, f: &Face, e: usize| [f.v[e], f.v[(e + 1) % 3]].map(|v| d.verts[v as usize]);
        let (f, e) = (0..2).flat_map(|f| (0..3).map(move |e| (f, e))).find(|(f, e)| ends(&d, &d.faces[*f], *e).iter().all(|p| p[0] == 1000.0)).unwrap();
        assert!(crate::cover::set(&mut d.faces[f], e, 9, 1));
        assert!(go(&mut d, Pass::Long) >= 3);
        for f in &d.faces { for e in 0..3 { let [a, b] = ends(&d, f, e); assert!(apart(a, b) <= 512.0) } }
        let area: f32 = (0..d.faces.len()).map(|f| crate::grow::area(&d, f)).sum();
        assert!((area - 400_000.0).abs() < 1.0, "{area}");
        let covers: Vec<_> = d.faces.iter().flat_map(|f| (0..2).map(move |e| (f, e))).filter(|(f, e)| crate::cover::get(f, *e).0 > 0).map(|(f, e)| (ends(&d, f, e).map(|p| p[0]), crate::cover::get(f, e))).collect();
        assert_eq!(covers, [([1000.0, 1000.0], (9, 1))]);
        sound(&d);
    }
    /// Сторону с переходом резать нельзя, а остальные стороны её треугольника короче половины не станут: резать их дальше бесполезно.
    #[test]
    fn a_long_side_that_cannot_be_cut_does_not_cut_forever() {
        let mut d = mesh(&[[0.0, 0.0, 0.0], [2000.0, 0.0, 0.0], [1000.0, 300.0, 0.0]], &[[0, 1, 2]]);
        let f = &mut d.faces[0];
        let e = (0..3).find(|e| [f.v[*e], f.v[(e + 1) % 3]].iter().all(|v| *v < 2)).unwrap();
        f.out[e] = Some(Out { kind: 0, mesh: Some(9), tri: 3, own: false });
        assert_eq!((go(&mut d, Pass::Long), d.faces.len()), (0, 1));
        // То же через соседа: общая сторона держится из-за неподвижной, а сосед — из-за общей.
        let v = d.add_vertex([2200.0, 500.0, 0.0]).unwrap();
        d.add_face([1, v, 2]).unwrap();
        assert!(go(&mut d, Pass::Long) < 4 && d.faces.len() < 8, "{}", d.faces.len());
    }
    /// Пустой треугольник между двумя полами бывает единственным, что их соединяет: в навмешах игры такие есть.
    #[test]
    fn an_empty_face_that_joins_two_floors_stays() {
        let mut d = mesh(&[[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 50.0, 0.0], [100.0, 100.0, 0.0], [0.0, 100.0, 0.0], [200.0, 0.0, 0.0], [200.0, 100.0, 0.0]], &[[0, 1, 3], [0, 3, 4], [1, 5, 2], [2, 5, 6], [2, 6, 3]]);
        d.faces.push(Face { v: [1, 2, 3], ..Default::default() });
        assert_eq!(d.parts().len(), 1);
        go(&mut d, Pass::Weld);
        assert_eq!((d.parts().len(), d.faces.len()), (1, 6));
        // Висящий с краю никому не нужен.
        let mut d = mesh(&[[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 50.0, 0.0], [100.0, 100.0, 0.0]], &[[0, 1, 3]]);
        d.faces.push(Face { v: [1, 2, 3], ..Default::default() });
        assert_eq!((go(&mut d, Pass::Weld), d.faces.len()), (1, 1));
    }
    #[test]
    fn steps_of_a_staircase_become_one_way() {
        // Четыре ступени по 20 вверх; третья шире остальных, поэтому её край режется.
        let mut d = mesh(&[], &[]);
        for (i, w) in [(0, 100.0), (1, 100.0), (2, 160.0), (3, 100.0)] {
            let (x, z) = (i as f32 * 40.0, i as f32 * 20.0);
            plate(&mut d, [x, 0.0], [x + 40.0, w], [z, z]);
        }
        assert_eq!(d.parts().len(), 4);
        assert_eq!(go(&mut d, Pass::Stairs), 3);
        assert_eq!(d.parts().len(), 1);
        sound(&d);
        // Выше ступени — стена, её не соединяют.
        let mut d = mesh(&[], &[]);
        plate(&mut d, [0.0, 0.0], [100.0, 100.0], [0.0, 0.0]);
        plate(&mut d, [100.0, 0.0], [200.0, 100.0], [30.0, 30.0]);
        assert_eq!((go(&mut d, Pass::Stairs), d.parts().len()), (0, 2));
    }
    #[test]
    fn only_the_chosen_faces_change() {
        let mut d = mesh(&[], &[]);
        plate(&mut d, [0.0, 0.0], [100.0, 100.0], [0.0, 200.0]);
        let one: FxHashSet<usize> = [1].into_iter().collect();
        assert_eq!(run(&mut d, Pass::Steep, &Tidy::default(), &Slack::default(), Some(&one)).unwrap(), 1);
        assert_eq!(d.faces.len(), 1);
    }
}
