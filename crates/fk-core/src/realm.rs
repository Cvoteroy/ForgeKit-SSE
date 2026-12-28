//! Списки локации (`LCTN`): что в ней стоит. CK ведёт их сам при сохранении, в его окнах их не видно.
//!
//! По ним игра находит босса и его сундук («Location Ref Type»), решает, зачищена ли локация, и подбирает место случайному заданию.
//! Без них объект с типом стоит на месте, но для заданий его нет.
//!
//! Правила сняты с модов, сделанных в CK. Доказано в обе стороны: особые объекты — ровно те, у кого записан тип (`XLRT`); из них
//! отключённые и зависимые от другого объекта повторены ещё в двух списках; у внутренней ячейки вместо координат стоит 32767.
//! Своя локация держит списки `LC…`, а в правке чужой записано только добавленное, `AC…`. **[П]** Ячейки мира и объекты с
//! «Persist Location» — по одному примеру. Списка уникальных NPC (`ACUN`) не ведём: в тех же модах их NPC в него не попали, правило неизвестно.
use crate::plugin::{u32at, Rec, Sub, F_DELETED};
use crate::session::{key_plugin, EOp, EVal, Key, Session};
use crate::world::{CELL, F_DISABLED};
use crate::Sig;
use anyhow::Result;
use std::collections::{BTreeMap, BTreeSet};

/// Где лежит: внутренняя ячейка или мир и квадрат в нём, север первым.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Spot(Key, [i16; 2]);
const INDOORS: [i16; 2] = [i16::MAX; 2];

#[derive(Default, Debug, PartialEq)]
struct Lists {
    /// Постоянная локация: объект и его место.
    persist: BTreeMap<Key, Spot>,
    /// Объект с типом, тип и место.
    special: BTreeMap<Key, (Key, Spot)>,
    /// Из них отключённые.
    off: BTreeSet<Key>,
    /// Из них зависимые: от кого и с какими флагами.
    tied: BTreeMap<Key, (Key, u8)>,
    /// Квадраты миров, у которых эта локация.
    cells: BTreeMap<Key, BTreeSet<[i16; 2]>>,
}
/// Порядок подзаписей в записи локации: у каждого списка — «добавлено», «главный», «убрано».
const ORDER: [&[u8; 4]; 16] = [b"ACPR", b"LCPR", b"RCPR", b"ACUN", b"LCUN", b"RCUN", b"ACSR", b"LCSR", b"RCSR", b"ACEC", b"LCEC", b"RCEC", b"ACID", b"LCID", b"ACEP", b"LCEP"];

impl Session {
    /// Локация и место объекта. У внешнего объекта — локация того квадрата, где он стоит, а если её нет, то всего мира.
    fn whereabouts(&self, r: Key) -> Option<(Option<Key>, Spot)> {
        let p = self.placed(r)?;
        let Some(w) = self.world_of(p.cell) else { return Some((self.form_in(p.cell, b"XLCN"), Spot(p.cell, INDOORS))) };
        let g = [p.spot.pos[0], p.spot.pos[1]].map(|x| (x / CELL).floor() as i32);
        let here = self.grid_cell(w, (g[0], g[1])).and_then(|c| self.form_in(c, b"XLCN"));
        Some((here.or_else(|| self.form_in(w, b"XLCN")), Spot(w, [g[1] as i16, g[0] as i16])))
    }
    /// Что вносит активный плагин, по локациям. `hot` — записи, которые меняли: остальные остаются такими, какими их записал CK.
    fn own_lists(&self, hot: &dyn Fn(Key) -> bool) -> BTreeMap<Key, Lists> {
        let mut out: BTreeMap<Key, Lists> = BTreeMap::new();
        let me = self.active.idx;
        for (k, r) in self.active.records.iter() {
            if r.h.flags & F_DELETED != 0 { continue }
            match &r.h.sig {
                b"REFR" | b"ACHR" => {
                    let Ok(subs) = r.subs() else { continue };
                    let form = |s: &[u8; 4]| subs.iter().find(|x| x.sig == *s && x.data.len() >= 4).map(|x| u32at(&x.data, 0)).filter(|f| *f != 0).and_then(|f| self.global(me, f));
                    let (kind, stay) = (form(b"XLRT"), form(b"XLCN"));
                    if kind.is_none() && stay.is_none() { continue }
                    let Some((at, spot)) = self.whereabouts(*k) else { continue };
                    if ![Some(*k), self.parent(*k).map(|p| p.0), at, stay].into_iter().flatten().any(hot) { continue }
                    if let Some(l) = stay { out.entry(l).or_default().persist.insert(*k, spot); }
                    let (Some(kind), Some(l)) = (kind, at) else { continue };
                    let l = out.entry(l).or_default();
                    l.special.insert(*k, (kind, spot));
                    if r.h.flags & F_DISABLED != 0 { l.off.insert(*k); }
                    let up = subs.iter().find(|x| x.sig == *b"XESP" && x.data.len() >= 5);
                    if let Some((up, f)) = up.and_then(|x| Some((self.global(me, u32at(&x.data, 0))?, x.data[4]))) { l.tied.insert(*k, (up, f)); }
                }
                b"CELL" => {
                    let (Some(l), Some(w), Some((Some(g), _))) = (self.form_in(*k, b"XLCN"), self.world_of(*k), self.cell_at(*k)) else { continue };
                    if !hot(*k) && !hot(l) { continue }
                    // Чужая ячейка, у которой локация была и раньше, уже перечислена в своём плагине.
                    let before = self.versions(*k).into_iter().filter(|p| *p != me).next_back().and_then(|p| {
                        let subs = self.rec(*k, p)?.subs().ok()?;
                        self.global(p, u32at(&subs.iter().find(|x| x.sig == *b"XLCN" && x.data.len() == 4)?.data, 0))
                    });
                    if before != Some(l) { out.entry(l).or_default().cells.entry(w).or_default().insert([g.1 as i16, g.0 as i16]); }
                }
                _ => {}
            }
        }
        out
    }
    /// Объекты, которые эта локация перечисляет в активном плагине.
    fn rows_of(&self, l: Key) -> BTreeSet<Key> {
        self.listed_in(l, &[self.active.idx])
    }
    /// Объекты, которые она перечисляет в других плагинах.
    fn listed_before(&self, l: Key) -> BTreeSet<Key> {
        self.listed_in(l, &self.versions(l).into_iter().filter(|p| *p != self.active.idx).collect::<Vec<_>>())
    }
    fn listed_in(&self, l: Key, plugins: &[u16]) -> BTreeSet<Key> {
        let mut v = BTreeSet::new();
        for p in plugins.iter().copied() {
            let Some(subs) = self.rec(l, p).and_then(|r| r.subs().ok()) else { continue };
            for s in &subs {
                let (wide, at) = match &s.sig { b"ACSR" | b"LCSR" => (16, 4), b"ACPR" | b"LCPR" => (12, 0), _ => continue };
                v.extend(s.data.chunks_exact(wide).filter_map(|c| self.global(p, u32at(c, at))));
            }
        }
        v
    }
    /// Привести списки локаций в порядок: CK делает это при сохранении. Обычно — только там, где что-то меняли, иначе открытый и сразу
    /// сохранённый мод стал бы другим; `all` — у всех. Возвращает, сколько записей изменилось.
    pub fn tend_locations(&mut self, all: bool) -> Result<usize> {
        let me = self.active.idx;
        let handled = if all { None } else { self.handled(bearing) };
        if handled.as_ref().is_some_and(|h| h.is_empty()) { return Ok(0) }
        let hot = |k: Key| handled.as_ref().is_none_or(|h| h.contains(&k));
        let mut all = self.own_lists(&hot);
        // Локация, у которой списки уже есть, проверяется и тогда, когда вносить в неё больше нечего.
        for (k, r) in self.active.records.iter() {
            if r.h.sig == *b"LCTN" { all.entry(*k).or_default(); }
        }
        all.retain(|l, _| self.sig_of(*l) == Some(*b"LCTN"));
        let mut todo = vec![];
        for (l, mut new) in all {
            let old = self.listed_before(l);
            new.special.retain(|k, _| !old.contains(k));
            new.persist.retain(|k, _| !old.contains(k));
            new.off.retain(|k| new.special.contains_key(k));
            new.tied.retain(|k, _| new.special.contains_key(k));
            let has = self.active.records.get(&l).is_some_and(|r| r.subs().is_ok_and(|v| v.iter().any(|s| ORDER.contains(&&s.sig))));
            if has && (hot(l) || self.rows_of(l).into_iter().any(hot)) || new != Lists::default() { todo.push((l, new)) }
        }
        // Тип есть, а локация у самого объекта не записана: CK пишет её рядом.
        let bare: Vec<(Key, Key)> = todo.iter().flat_map(|(l, v)| v.special.keys().map(move |k| (*k, *l))).filter(|(k, _)| key_plugin(*k) == me && self.form_in(*k, b"XLRL").is_none()).collect();
        let stale: Vec<(Key, Lists)> = todo.into_iter().filter(|(l, v)| self.lists_differ(*l, v)).collect();
        if stale.is_empty() && bare.is_empty() { return Ok(0) }
        let n = stale.len();
        self.txn(tf!("Списки локаций ({n})"), None, |s| {
            for (k, l) in bare {
                // Место поля у объектов и у NPC разное: его знает схема.
                s.apply_ops(k, &[EOp::Set("LocationReference".into(), EVal::Form(Some(l)))])?;
            }
            for (l, v) in stale {
                s.ensure_active(l)?;
                let need: BTreeSet<u16> = v.persist.values().map(|x| x.0).chain(v.special.iter().flat_map(|(k, x)| [*k, x.0, x.1 .0])).chain(v.persist.keys().copied()).chain(v.tied.values().map(|x| x.0)).chain(v.cells.keys().copied()).map(key_plugin).collect();
                s.add_masters(&need)?;
                let subs = s.with_lists(l, &v)?;
                let r = s.active.records[&l].clone();
                s.put(l, Some(r.with_subs(&subs)));
            }
            Ok(())
        })?;
        Ok(n)
    }
    /// Изменятся ли списки. Мастера, которых ещё нет, тоже перемена.
    fn lists_differ(&self, l: Key, v: &Lists) -> bool {
        let Some(r) = self.active.records.get(&l) else { return true };
        self.with_lists(l, v).ok().zip(r.subs().ok()).is_none_or(|(a, b)| a != b)
    }
    /// Подзаписи локации с новыми списками. Записи о том, чего в этом плагине нет, остаются как были.
    fn with_lists(&self, l: Key, v: &Lists) -> Result<Vec<Sub>> {
        use anyhow::Context;
        let me = self.active.idx;
        let mut subs = self.active.records[&l].subs()?;
        let own = key_plugin(l) == me;
        let id = |k: Key| -> Result<[u8; 4]> { Ok(self.local(k).context(t!("нет мастера"))?.to_le_bytes()) };
        let spot = |s: &Spot| -> Result<Vec<u8>> { Ok([&id(s.0)?[..], &s.1[0].to_le_bytes(), &s.1[1].to_le_bytes()].concat()) };
        let mut rows: [(&[u8; 4], &[u8; 4], usize, usize, BTreeMap<Key, Vec<u8>>); 4] = [(b"ACPR", b"LCPR", 12, 0, BTreeMap::new()), (b"ACSR", b"LCSR", 16, 4, BTreeMap::new()), (b"ACID", b"LCID", 4, 0, BTreeMap::new()), (b"ACEP", b"LCEP", 12, 0, BTreeMap::new())];
        for (k, s) in &v.persist { rows[0].4.insert(*k, [&id(*k)?[..], &spot(s)?].concat()); }
        for (k, (t, s)) in &v.special { rows[1].4.insert(*k, [&id(*t)?[..], &id(*k)?, &spot(s)?].concat()); }
        for k in &v.off { rows[2].4.insert(*k, id(*k)?.to_vec()); }
        for (k, (up, f)) in &v.tied { rows[3].4.insert(*k, [&id(*k)?[..], &id(*up)?, &[*f, 0, 0, 0]].concat()); }
        for (added, main, wide, at, mut new) in rows {
            let sig: Sig = if own { *main } else { *added };
            let i = subs.iter().position(|s| s.sig == sig);
            let mut data = vec![];
            // Прежний порядок сохраняется: по нему видно, что ничего не изменилось.
            for c in i.map_or(&[][..], |i| &subs[i].data).chunks_exact(wide) {
                let k = self.global(me, u32at(c, at));
                match k.and_then(|k| new.remove(&k)) {
                    Some(row) => data.extend(row),
                    // Объекта в этом плагине нет, или он стоит здесь, но выведен в другой список не нами.
                    None if k.is_none_or(|k| !self.gone_from(k, l, &sig)) => data.extend(c),
                    None => {}
                }
            }
            data.extend(new.into_values().flatten());
            match i {
                Some(i) if data.is_empty() => { subs.remove(i); }
                Some(i) => subs[i].data = data,
                None if data.is_empty() => {}
                None => { let at = place(&subs, &sig); subs.insert(at, Sub::new(&sig, data)) }
            }
        }
        let sig: Sig = if own { *b"LCEC" } else { *b"ACEC" };
        for (w, new) in &v.cells {
            let id = id(*w)?;
            let i = subs.iter().position(|s| s.sig == sig && s.data.len() >= 4 && s.data[..4] == id);
            let mut data = i.map_or(id.to_vec(), |i| subs[i].data.clone());
            for g in new {
                let g = [g[0].to_le_bytes(), g[1].to_le_bytes()].concat();
                if !data[4..].chunks_exact(4).any(|c| c == g) { data.extend(g) }
            }
            match i { Some(i) => subs[i].data = data, None => { let at = place(&subs, &sig); subs.insert(at, Sub::new(&sig, data)) } }
        }
        Ok(subs)
    }
    /// Больше ли объект не относится к этому списку локации: удалён, потерял тип или переехал в другую локацию.
    fn gone_from(&self, k: Key, l: Key, sig: &Sig) -> bool {
        // Свой объект, которого больше нет, удалён совсем; о чужом, не тронутом здесь, судить не нам.
        let Some(r) = self.active.records.get(&k) else { return key_plugin(k) == self.active.idx };
        if r.h.flags & F_DELETED != 0 { return true }
        let Ok(subs) = r.subs() else { return false };
        let has = |s: &[u8; 4]| subs.iter().any(|x| x.sig == *s);
        match &sig[2..] {
            b"PR" => self.form_in(k, b"XLCN") != Some(l),
            _ if !has(b"XLRT") => true,
            b"ID" if r.h.flags & F_DISABLED == 0 => true,
            b"EP" if !has(b"XESP") => true,
            _ => self.whereabouts(k).and_then(|w| w.0).is_some_and(|at| at != l),
        }
    }
}
/// Всё в записи, от чего зависят списки: тип, локация, зависимость, квадрат и состояние. Сама локация важна, только пока она новая.
fn bearing(r: &Rec, global: &dyn Fn(u32) -> Option<Key>) -> Option<(u32, Vec<(Sig, Option<Key>, Vec<u8>)>)> {
    if !matches!(&r.h.sig, b"REFR" | b"ACHR" | b"CELL") { return None }
    let v = r.subs().ok()?.into_iter().filter_map(|s| match &s.sig {
        b"XLRT" | b"XLCN" if s.data.len() >= 4 => Some((s.sig, global(u32at(&s.data, 0)), vec![])),
        b"XESP" if s.data.len() >= 5 => Some((s.sig, global(u32at(&s.data, 0)), vec![s.data[4]])),
        b"DATA" if s.data.len() == 24 => Some((s.sig, None, s.data.chunks_exact(4).take(2).flat_map(|c| ((f32::from_le_bytes(c.try_into().unwrap()) / CELL).floor() as i32).to_le_bytes()).collect())),
        _ => None,
    }).collect();
    Some((r.h.flags & (F_DELETED | F_DISABLED), v))
}
/// Один ли это из списков локации.
pub(crate) fn listed(sig: &Sig) -> bool {
    ORDER.contains(&sig)
}
/// Куда встаёт этот список: списки идут по порядку сразу за EditorID.
fn place(subs: &[Sub], sig: &Sig) -> usize {
    let rank = |s: &Sig| ORDER.iter().position(|o| *o == s);
    let mine = rank(sig);
    let start = subs.iter().position(|s| s.sig == *b"EDID").map_or(0, |i| i + 1);
    subs.iter().rposition(|s| rank(&s.sig).is_some_and(|r| Some(r) <= mine)).map_or(start, |i| i + 1)
}
