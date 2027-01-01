//! Списки локации (`LCTN`): что в ней стоит. CK ведёт их сам при сохранении, в его окнах их не видно.
//!
//! По ним игра находит босса и его сундук («Location Ref Type»), решает, зачищена ли локация, и подбирает место случайному заданию.
//! Без них объект с типом стоит на месте, но для заданий его нет.
//!
//! Правила прочитаны в коде CK и сверены со списками `Skyrim.esm`: совпали 21 302 строки из 21 303 (одна устарела в самом файле).
//! - Постоянные объекты (`PR`) — у кого записана эта локация (`XLCN`). Уникальные NPC (`UN`) — те из них, у чьей базовой записи флаг «Unique».
//! - Особые (`SR`) — у кого записан тип (`XLRT`): по локации места, где объект стоит.
//! - Из всех них зависимые от другого объекта (`EP`), а если не зависят — отключённые в начале игры (`ID`).
//! - Квадраты миров (`EC`) — у которых эта локация своя, а не общая со всем миром.
//! - Локация `PersistAll` (объект по умолчанию `PLOC`) списков не ведёт вовсе.
//!
//! Своя локация держит списки `LC…`; в правке чужой записано новое и изменившееся, `AC…`, и убранное, `RC…`. CK сравнивает строки вместе
//! с мусором в пустых байтах, поэтому у него в `ACUN` и `ACSR` попадает и то, что не менялось. Мы этого не повторяем.
use crate::plugin::{u32at, Rec, Sub, F_DELETED, F_PERSISTENT};
use crate::session::{key_plugin, EOp, EVal, Key, Session, WORLD_SIGS};
use crate::world::{CELL, F_DISABLED};
use crate::Sig;
use anyhow::Result;
use std::collections::{BTreeMap, BTreeSet};

/// Где лежит: внутренняя ячейка или мир и квадрат в нём, север первым.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Spot(Key, [i16; 2]);
const INDOORS: [i16; 2] = [i16::MAX; 2];
/// Флаг «Unique» в `ACBS`.
const F_UNIQUE: u32 = 0x20;

#[derive(Clone, Default, Debug, PartialEq)]
struct Lists {
    /// Постоянная локация: объект и его место.
    persist: BTreeMap<Key, Spot>,
    /// Уникальный NPC: размещённый, кто он и локация места, где он стоит.
    unique: BTreeMap<Key, (Key, Option<Key>)>,
    /// Объект с типом, тип и место.
    special: BTreeMap<Key, (Key, Spot)>,
    /// Из них отключённые.
    off: BTreeSet<Key>,
    /// Из них зависимые: от кого и наоборот ли.
    tied: BTreeMap<Key, (Key, u8)>,
    /// Квадраты миров, у которых эта локация.
    cells: BTreeSet<Spot>,
    /// Что из чужой локации ушло: постоянные объекты, уникальные NPC (по базовой записи), особые объекты, квадраты.
    gone: [BTreeSet<Key>; 3],
    left: BTreeSet<Spot>,
}
/// Что решает, в какие списки попадёт объект.
#[derive(Default)]
struct Role {
    base: Option<Key>,
    /// Постоянная локация.
    stay: Option<Key>,
    /// Тип и локация места, где объект стоит.
    kind: Option<Key>,
    at: Option<Key>,
    spot: Option<Spot>,
    unique: bool,
    off: bool,
    tied: Option<(Key, u8)>,
}
/// Порядок подзаписей в записи локации: у каждого списка — «добавлено», «главный», «убрано».
const ORDER: [&[u8; 4]; 16] = [b"ACPR", b"LCPR", b"RCPR", b"ACUN", b"LCUN", b"RCUN", b"ACSR", b"LCSR", b"RCSR", b"ACEC", b"LCEC", b"RCEC", b"ACID", b"LCID", b"ACEP", b"LCEP"];

/// Списки по три: «добавлено», «главный», «убрано», длина строки и где в ней объект.
const ROWS: [(&[u8; 4], &[u8; 4], usize, usize); 5] = [(b"ACPR", b"LCPR", 12, 0), (b"ACUN", b"LCUN", 12, 4), (b"ACSR", b"LCSR", 16, 4), (b"ACID", b"LCID", 4, 0), (b"ACEP", b"LCEP", 12, 0)];

fn placed_sig(s: &Sig) -> bool {
    *s != *b"WRLD" && WORLD_SIGS.contains(&s)
}

impl Lists {
    /// Прочитать подзапись: так списки складываются от плагина к плагину.
    fn take(&mut self, s: &Sub, form: &dyn Fn(u32) -> Option<Key>) {
        let (d, id) = (&s.data[..], |c: &[u8], at: usize| form(u32at(c, at)));
        let grid = |c: &[u8]| [i16::from_le_bytes([c[0], c[1]]), i16::from_le_bytes([c[2], c[3]])];
        match &s.sig {
            b"ACPR" | b"LCPR" => self.persist.extend(d.chunks_exact(12).filter_map(|c| Some((id(c, 0)?, Spot(id(c, 4)?, grid(&c[8..])))))),
            b"ACUN" | b"LCUN" => self.unique.extend(d.chunks_exact(12).filter_map(|c| Some((id(c, 4)?, (id(c, 0)?, id(c, 8)))))),
            b"ACSR" | b"LCSR" => self.special.extend(d.chunks_exact(16).filter_map(|c| Some((id(c, 4)?, (id(c, 0)?, Spot(id(c, 8)?, grid(&c[12..]))))))),
            b"RCPR" => d.chunks_exact(4).filter_map(|c| id(c, 0)).for_each(|k| { self.persist.remove(&k); }),
            b"RCSR" => d.chunks_exact(4).filter_map(|c| id(c, 0)).for_each(|k| { self.special.remove(&k); }),
            b"RCUN" => d.chunks_exact(4).filter_map(|c| id(c, 0)).for_each(|n| self.unique.retain(|_, v| v.0 != n)),
            b"ACEC" | b"LCEC" | b"RCEC" if d.len() >= 4 => {
                let Some(w) = id(d, 0) else { return };
                for c in d[4..].chunks_exact(4) { if s.sig[0] == b'R' { self.cells.remove(&Spot(w, grid(c))); } else { self.cells.insert(Spot(w, grid(c))); } }
            }
            _ => {}
        }
    }
}

impl Session {
    /// Локация `PersistAll`: её списков CK не ведёт.
    fn persist_all(&self) -> Option<Key> {
        let code = u32::from_le_bytes(*b"PLOC");
        self.basics().into_iter().find(|b| b.code == code)?.key
    }
    /// Локация и место объекта. У внешнего объекта — локация того квадрата, где он стоит, а если её нет, то всего мира.
    fn whereabouts(&self, r: Key) -> Option<(Option<Key>, Spot)> {
        let p = self.placed(r)?;
        // Ячейки нет среди загруженного: где стоит объект, неизвестно.
        if !self.exists(p.cell) { return None }
        let Some(w) = self.world_of(p.cell) else { return Some((self.form_in(p.cell, b"XLCN"), Spot(p.cell, INDOORS))) };
        let g = [p.spot.pos[0], p.spot.pos[1]].map(|x| (x / CELL).floor() as i32);
        let here = self.grid_cell(w, (g[0], g[1])).and_then(|c| self.form_in(c, b"XLCN"));
        Some((here.or_else(|| self.form_in(w, b"XLCN")), Spot(w, [g[1] as i16, g[0] as i16])))
    }
    fn is_unique(&self, npc: Key) -> bool {
        let mut f = 0;
        self.sig_of(npc) == Some(*b"NPC_") && self.peek(npc, &mut |s, d| { if s == *b"ACBS" && d.len() >= 4 { f = u32at(d, 0) } s != *b"ACBS" }).is_some() && f & F_UNIQUE != 0
    }
    /// Что объект говорит о себе. `None` — неизвестно: его самого или его ячейки среди загруженного нет.
    fn role(&self, k: Key) -> Option<Role> {
        let (mut kind, mut stay, mut up, mut base) = (0, 0, (0, 0), 0);
        let (from, h) = self.peek(k, &mut |s, d| {
            let f = if d.len() >= 4 { u32at(d, 0) } else { 0 };
            match &s { b"XLRT" => kind = f, b"XLCN" => stay = f, b"NAME" => base = f, b"XESP" => up = (f, d.get(4).copied().unwrap_or(0)), _ => {} }
            true
        })?;
        if h.flags & F_DELETED != 0 { return Some(Role::default()) }
        let form = |f: u32| self.global(from, f);
        let (kind, stay, base) = (form(kind), form(stay), form(base));
        if kind.is_none() && stay.is_none() { return Some(Role::default()) }
        let (at, spot) = self.whereabouts(k)?;
        // От флагов зависимости CK оставляет один: «наоборот».
        let tied = form(up.0).map(|u| (u, up.1 & 1));
        let unique = stay.is_some() && h.sig == *b"ACHR" && base.is_some_and(|b| self.is_unique(b));
        Some(Role { base, stay, kind, at, spot: Some(spot), unique, off: tied.is_none() && h.flags & F_DISABLED != 0, tied })
    }
    /// Внешняя ячейка, у которой локация своя, а не общая со всем миром: её место и локация.
    fn outpost(&self, cell: Key) -> Option<(Spot, Option<Key>)> {
        let w = self.world_of(cell)?;
        let (g, h) = self.cell_at(cell)?;
        let g = g.filter(|_| h.flags & F_PERSISTENT == 0)?;
        let l = self.form_in(cell, b"XLCN").filter(|l| h.flags & F_DELETED == 0 && self.form_in(w, b"XLCN") != Some(*l));
        Some((Spot(w, [g.1 as i16, g.0 as i16]), l))
    }
    /// Чужие ячейки, у которых здесь сменилась локация: вместе с ней её меняют и нетронутые объекты внутри.
    fn rehomed(&self, hot: &dyn Fn(Key) -> bool) -> BTreeSet<Key> {
        let me = self.active.idx;
        let mut out = BTreeSet::new();
        let mut squares: BTreeMap<Key, BTreeSet<(i32, i32)>> = BTreeMap::new();
        for (k, r) in self.active.records.iter() {
            if r.h.sig != *b"CELL" || key_plugin(*k) == me || !hot(*k) { continue }
            let before = self.versions(*k).into_iter().rfind(|p| self.active.masters.contains(p)).and_then(|p| {
                let subs = self.rec(*k, p)?.subs().ok()?;
                self.global(p, u32at(&subs.iter().find(|x| x.sig == *b"XLCN" && x.data.len() == 4)?.data, 0))
            });
            if before == self.form_in(*k, b"XLCN") { continue }
            out.extend(self.children(*k));
            if let (Some(w), Some((Some(g), _))) = (self.world_of(*k), self.cell_at(*k)) { squares.entry(w).or_default().insert(g); }
        }
        // Постоянные объекты внешнего мира лежат в общей ячейке, а стоят в этих квадратах.
        for (w, g) in squares {
            let Some(home) = self.home_cell(w) else { continue };
            out.extend(self.children(home).into_iter().filter(|k| self.placed(*k).is_some_and(|p| g.contains(&((p.spot.pos[0] / CELL).floor() as i32, (p.spot.pos[1] / CELL).floor() as i32)))));
        }
        // Объект из плагина, который здесь не мастер, записать нельзя: CK его и не видит.
        out.retain(|k| self.sig_of(*k).is_some_and(|s| placed_sig(&s)) && self.local(*k).is_some());
        out
    }
    /// Списки, какими их оставили мастера: остальных плагинов CK не видит, а чужой список притянул бы лишнего мастера. Свои локации CK иногда хранит в списках «добавлено»: они тоже уже записаны.
    fn lists_before(&self, l: Key) -> Lists {
        let (me, mut v) = (self.active.idx, Lists::default());
        let own = key_plugin(l) == me;
        for p in self.versions(l).into_iter().filter(|p| if *p == me { own } else { self.active.masters.contains(p) }) {
            let Some(subs) = self.rec(l, p).and_then(|r| r.subs().ok()) else { continue };
            subs.iter().filter(|s| !own || s.sig[0] == b'A').for_each(|s| v.take(s, &|f| self.global(p, f)));
        }
        v
    }
    /// Что вносит активный плагин, по локациям. `hot` — записи, которые меняли: остальные остаются такими, какими их записал CK.
    fn own_lists(&self, hot: &dyn Fn(Key) -> bool) -> BTreeMap<Key, Lists> {
        let me = self.active.idx;
        let all = self.persist_all();
        let mut now: BTreeMap<Key, Lists> = BTreeMap::new();
        // Кого смотрели: только о них и можно сказать, что они откуда-то ушли.
        let (mut seen, mut squares) = (BTreeSet::new(), BTreeSet::new());
        let moved = self.rehomed(hot);
        let mine = self.active.records.iter().filter(|(_, r)| placed_sig(&r.h.sig)).map(|x| *x.0);
        for k in mine.chain(moved.iter().copied().filter(|k| !self.active.records.contains_key(k))) {
            let Some(r) = self.role(k) else { continue };
            let near = [Some(k), self.parent(k).map(|p| p.0), r.at, r.stay, r.base, r.spot.map(|s| s.0)];
            if !moved.contains(&k) && !near.into_iter().flatten().any(hot) { continue }
            seen.insert(k);
            let Some(spot) = r.spot else { continue };
            let mut put = |l: Key, f: &dyn Fn(&mut Lists)| {
                if Some(l) == all { return }
                let v = now.entry(l).or_default();
                f(v);
                if r.off { v.off.insert(k); }
                if let Some(t) = r.tied { v.tied.insert(k, t); }
            };
            if let Some(l) = r.stay {
                put(l, &|v| {
                    v.persist.insert(k, spot);
                    if let Some(n) = r.base.filter(|_| r.unique) { v.unique.insert(k, (n, r.at)); }
                });
            }
            if let (Some(kind), Some(l)) = (r.kind, r.at) { put(l, &|v| { v.special.insert(k, (kind, spot)); }); }
        }
        for k in self.active.records.iter().filter(|(_, r)| r.h.sig == *b"CELL").map(|x| x.0) {
            let Some((spot, l)) = self.outpost(*k) else { continue };
            if ![Some(*k), l, Some(spot.0)].into_iter().flatten().any(hot) { continue }
            squares.insert(spot);
            if let Some(l) = l.filter(|l| Some(*l) != all) { now.entry(l).or_default().cells.insert(spot); }
        }
        // Чужие локации смотрим все, раз правили чужое: объект мог уйти из любой.
        let strays = seen.iter().chain(&moved).any(|k| key_plugin(*k) != me) || squares.iter().any(|s| key_plugin(s.0) != me);
        let mut look: BTreeSet<Key> = now.keys().copied().collect();
        if strays { look.extend(self.rows.iter().filter(|r| r.alive && r.sig == *b"LCTN" && self.active.masters.contains(&key_plugin(r.key)) && Some(r.key) != all).map(|r| r.key)); }
        for l in look {
            let old = self.lists_before(l);
            let new = now.entry(l).or_default();
            if key_plugin(l) != me {
                new.gone[0] = old.persist.keys().filter(|k| seen.contains(k) && !new.persist.contains_key(k)).copied().collect();
                new.gone[2] = old.special.keys().filter(|k| seen.contains(k) && !new.special.contains_key(k)).copied().collect();
                // Уникальные убираются по базовой записи: пока здесь стоит хоть один такой, он в списке.
                let away = |k: &Key| seen.contains(k) && !new.unique.contains_key(k);
                let still: BTreeSet<Key> = old.unique.iter().filter(|(k, _)| !away(k)).map(|x| x.1 .0).chain(new.unique.values().map(|v| v.0)).collect();
                new.gone[1] = old.unique.iter().filter(|(k, v)| away(k) && !still.contains(&v.0)).map(|x| x.1 .0).collect();
                new.left = old.cells.iter().filter(|s| squares.contains(s) && !new.cells.contains(s)).copied().collect();
            }
            new.persist.retain(|k, v| old.persist.get(k) != Some(v));
            new.unique.retain(|k, v| old.unique.get(k) != Some(v));
            new.special.retain(|k, v| old.special.get(k) != Some(v));
            new.cells.retain(|s| !old.cells.contains(s));
            let fresh: BTreeSet<Key> = new.persist.keys().chain(new.unique.keys()).chain(new.special.keys()).copied().collect();
            new.off.retain(|k| fresh.contains(k));
            new.tied.retain(|k, _| fresh.contains(k));
        }
        now.retain(|_, v| *v != Lists::default());
        now
    }
    /// Объекты, которые эта локация перечисляет в активном плагине.
    fn rows_of(&self, l: Key) -> BTreeSet<Key> {
        let mut v = Lists::default();
        let Some(subs) = self.active.records.get(&l).and_then(|r| r.subs().ok()) else { return BTreeSet::new() };
        subs.iter().for_each(|s| v.take(s, &|f| self.global(self.active.idx, f)));
        v.persist.into_keys().chain(v.unique.into_keys()).chain(v.special.into_keys()).collect()
    }
    /// Привести списки локаций в порядок: CK делает это при сохранении. Обычно — только там, где что-то меняли, иначе открытый и сразу
    /// сохранённый мод стал бы другим; `all` — у всех. Возвращает, сколько записей изменилось.
    pub fn tend_locations(&mut self, all: bool) -> Result<usize> {
        let me = self.active.idx;
        let handled = if all { None } else { self.handled(bearing) };
        if handled.as_ref().is_some_and(|h| h.is_empty()) { return Ok(0) }
        let hot = |k: Key| handled.as_ref().is_none_or(|h| h.contains(&k));
        let mut todo = self.own_lists(&hot);
        // Локация, у которой списки уже есть, проверяется и тогда, когда вносить в неё больше нечего.
        for (l, r) in self.active.records.iter() {
            if r.h.sig != *b"LCTN" || todo.contains_key(l) || !r.subs().is_ok_and(|v| v.iter().any(|s| listed(&s.sig))) { continue }
            if hot(*l) || self.rows_of(*l).into_iter().any(hot) { todo.insert(*l, Lists::default()); }
        }
        todo.retain(|l, _| self.sig_of(*l) == Some(*b"LCTN"));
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
                s.add_masters(&v.needs())?;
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
        if self.persist_all() == Some(l) {
            subs.retain(|s| !listed(&s.sig));
            return Ok(subs);
        }
        let own = key_plugin(l) == me;
        let id = |k: Key| -> Result<[u8; 4]> { Ok(self.local(k).context(t!("нет мастера"))?.to_le_bytes()) };
        let grid = |s: &Spot| [s.1[0].to_le_bytes(), s.1[1].to_le_bytes()].concat();
        let spot = |s: &Spot| -> Result<Vec<u8>> { Ok([&id(s.0)?[..], &grid(s)].concat()) };
        let mut rows: [BTreeMap<Key, Vec<u8>>; 5] = Default::default();
        for (k, s) in &v.persist { rows[0].insert(*k, [&id(*k)?[..], &spot(s)?].concat()); }
        for (k, (n, at)) in &v.unique { rows[1].insert(*k, [id(*n)?, id(*k)?, at.map_or(Ok([0; 4]), id)?].concat()); }
        for (k, (t, s)) in &v.special { rows[2].insert(*k, [&id(*t)?[..], &id(*k)?, &spot(s)?].concat()); }
        for k in &v.off { rows[3].insert(*k, id(*k)?.to_vec()); }
        for (k, (up, f)) in &v.tied { rows[4].insert(*k, [&id(*k)?[..], &id(*up)?, &[*f, 0, 0, 0]].concat()); }
        for ((added, main, wide, at), mut new) in ROWS.into_iter().zip(rows) {
            let sig: Sig = if own { *main } else { *added };
            let mut data = vec![];
            // Прежний порядок сохраняется: по нему видно, что ничего не изменилось.
            for c in data_of(&subs, &sig).chunks_exact(wide) {
                let k = self.global(me, u32at(c, at));
                match k.and_then(|k| new.remove(&k)) {
                    // Последние три байта зависимости — мусор: ради них строку не меняем.
                    Some(row) => data.extend(if sig[2..] == *b"EP" && c[..9] == row[..9] { c.to_vec() } else { row }),
                    // Объекта в этом плагине нет, или он стоит здесь, но выведен в другой список не нами.
                    None if k.is_none_or(|k| self.belongs(k, l, &sig)) => data.extend(c),
                    None => {}
                }
            }
            data.extend(new.into_values().flatten());
            set_list(&mut subs, &sig, data);
        }
        for (i, sig) in [b"RCPR", b"RCUN", b"RCSR"].into_iter().enumerate().filter(|_| !own) {
            let mut new = v.gone[i].clone();
            let mut data = vec![];
            for c in data_of(&subs, sig).chunks_exact(4) {
                let k = self.global(me, u32at(c, 0));
                // Вернувшееся больше не числится убранным.
                let back = k.is_some_and(|k| match i {
                    0 => self.touched(k) && self.role(k).is_some_and(|r| r.stay == Some(l)),
                    // Уникальный записан базовой записью: ищем, не живёт ли здесь его размещённый.
                    1 => self.active.records.iter().filter(|(_, r)| r.h.sig == *b"ACHR").filter_map(|(k, _)| self.role(*k)).any(|r| r.unique && r.base == Some(k) && r.stay == Some(l)),
                    _ => self.touched(k) && self.role(k).is_some_and(|r| r.kind.is_some() && r.at == Some(l)),
                });
                if let Some(k) = k { new.remove(&k); }
                if !back { data.extend(c) }
            }
            for k in new { data.extend(id(k)?) }
            set_list(&mut subs, sig, data);
        }
        // Квадраты лежат по мирам: на каждый мир своя подзапись. Убранным числится только ушедшее из чужой локации.
        for (sig, new, stays) in [(if own { *b"LCEC" } else { *b"ACEC" }, &v.cells, true), (*b"RCEC", &v.left, false)] {
            if own && !stays { continue }
            let mut new = new.clone();
            for s in subs.iter_mut().filter(|s| s.sig == sig && s.data.len() >= 4) {
                let Some(w) = self.global(me, u32at(&s.data, 0)) else { continue };
                let mut data = s.data[..4].to_vec();
                for c in s.data[4..].chunks_exact(4) {
                    let g = Spot(w, [i16::from_le_bytes([c[0], c[1]]), i16::from_le_bytes([c[2], c[3]])]);
                    let known = self.grid_cell(w, (g.1[1] as i32, g.1[0] as i32)).filter(|k| self.active.records.contains_key(k)).and_then(|k| self.outpost(k));
                    new.remove(&g);
                    if known.is_none_or(|x| (x.1 == Some(l)) == stays) { data.extend(c) }
                }
                let more: Vec<Spot> = new.iter().filter(|x| x.0 == w).copied().collect();
                for g in more { data.extend(grid(&g)); new.remove(&g); }
                s.data = data;
            }
            subs.retain(|s| s.sig != sig || s.data.len() != 4);
            while let Some(w) = new.first().map(|x| x.0) {
                let mut data = id(w)?.to_vec();
                for g in new.iter().filter(|x| x.0 == w) { data.extend(grid(g)) }
                new.retain(|x| x.0 != w);
                let at = place(&subs, &sig);
                subs.insert(at, Sub::new(&sig, data));
            }
        }
        Ok(subs)
    }
    /// Есть ли здесь сам объект, его ячейка или квадрат мира, где он стоит: от них зависит, в какой он локации.
    fn touched(&self, k: Key) -> bool {
        let here = |c: Key| self.active.records.contains_key(&c);
        here(k) || self.parent(k).is_some_and(|c| here(c.0) || self.world_of(c.0).is_some_and(|w| {
            self.placed(k).and_then(|p| self.grid_cell(w, ((p.spot.pos[0] / CELL).floor() as i32, (p.spot.pos[1] / CELL).floor() as i32))).is_some_and(here)
        }))
    }
    /// Место ли объекту в этом списке локации. Удалённый, потерявший тип или переехавший из него уходит.
    fn belongs(&self, k: Key, l: Key, sig: &Sig) -> bool {
        // Свой объект, которого больше нет, удалён совсем; о чужом, не тронутом здесь вместе с ячейкой, судить не нам.
        if !self.active.records.contains_key(&k) {
            if key_plugin(k) == self.active.idx { return false }
            if !self.touched(k) { return true }
        }
        let Some(r) = self.role(k) else { return true };
        let (stays, stands) = (r.stay == Some(l), r.kind.is_some() && r.at == Some(l));
        match &sig[2..] {
            b"PR" => stays,
            b"UN" => stays && (r.unique || r.base.is_some_and(|b| !self.exists(b))),
            b"SR" => stands,
            b"ID" => r.off && (stays || stands),
            _ => r.tied.is_some() && (stays || stands),
        }
    }
}
impl Lists {
    /// Плагины, без которых эти строки не записать.
    fn needs(&self) -> BTreeSet<u16> {
        let mut v: BTreeSet<Key> = self.persist.iter().flat_map(|(k, s)| [*k, s.0]).collect();
        v.extend(self.unique.iter().flat_map(|(k, (n, at))| [Some(*k), Some(*n), *at]).flatten());
        v.extend(self.special.iter().flat_map(|(k, (t, s))| [*k, *t, s.0]));
        v.extend(self.tied.values().map(|x| x.0).chain(self.cells.iter().chain(&self.left).map(|s| s.0)).chain(self.gone.iter().flatten().copied()));
        v.into_iter().map(key_plugin).collect()
    }
}
/// Всё в записи, от чего зависят списки: тип, локация, зависимость, квадрат, флаг NPC и состояние. Сама локация важна, только пока она новая.
#[allow(clippy::type_complexity)]
fn bearing(r: &Rec, global: &dyn Fn(u32) -> Option<Key>) -> Option<(u32, Vec<(Sig, Option<Key>, Vec<u8>)>)> {
    let actor = r.h.sig == *b"ACHR";
    if !matches!(&r.h.sig, b"CELL" | b"WRLD" | b"NPC_") && !placed_sig(&r.h.sig) { return None }
    let v = r.subs().ok()?.into_iter().filter_map(|s| match &s.sig {
        b"XLRT" | b"XLCN" if s.data.len() >= 4 => Some((s.sig, global(u32at(&s.data, 0)), vec![])),
        b"NAME" if actor && s.data.len() >= 4 => Some((s.sig, global(u32at(&s.data, 0)), vec![])),
        b"ACBS" if s.data.len() >= 4 => Some((s.sig, None, vec![(u32at(&s.data, 0) & F_UNIQUE) as u8])),
        b"XESP" if s.data.len() >= 5 => Some((s.sig, global(u32at(&s.data, 0)), vec![s.data[4] & 1])),
        b"DATA" if s.data.len() == 24 => Some((s.sig, None, s.data.chunks_exact(4).take(2).flat_map(|c| ((f32::from_le_bytes(c.try_into().unwrap()) / CELL).floor() as i32).to_le_bytes()).collect())),
        _ => None,
    }).collect();
    Some((r.h.flags & (F_DELETED | F_DISABLED), v))
}
fn data_of(subs: &[Sub], sig: &Sig) -> Vec<u8> {
    subs.iter().find(|s| s.sig == *sig).map_or(vec![], |s| s.data.clone())
}
/// Записать список на своё место; пустого не бывает.
fn set_list(subs: &mut Vec<Sub>, sig: &Sig, data: Vec<u8>) {
    match subs.iter().position(|s| s.sig == *sig) {
        Some(i) if data.is_empty() => drop(subs.remove(i)),
        Some(i) => subs[i].data = data,
        None if data.is_empty() => {}
        None => { let at = place(subs, sig); subs.insert(at, Sub::new(sig, data)) }
    }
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
