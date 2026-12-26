//! Созвездие навыка: перки на сетке и линии между ними. Лежит в записи `AVIF` группами подзаписей, по одной на узел.
//!
//! Известно из описания формата и заголовков движка: линия (`CNAM`) хранит номер узла (`INAM`), а не его место в списке;
//! первый узел без перка — корень, от него линии идут к начальным перкам. Место корня игра не показывает: в 13 из 20 её деревьев
//! в клетке корня мусор, а сдвиг у всех ноль. Поэтому и мы его не читаем как место, но храним как есть.
//! Предположение: место узла — клетка сетки плюс сдвиг в клетках, вверх — рост ряда. Сдвиг бывает больше клетки: в игре до 3,16.
use crate::plugin::{u32at, Sub};
use crate::session::{EOp, EVal, Key, Session};
use crate::tree::Val;
use anyhow::{ensure, Context, Result};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq)]
pub struct Star {
    pub index: u32,
    /// `None` — корень.
    pub perk: Option<Key>,
    /// Подзапись `FNAM`: по её названию в xEdit — нужен ли перк-родитель. В деревьях игры у всех 199 перков здесь 1, а у корня — 0, 1 или мусор.
    pub need: u32,
    pub grid: [u32; 2],
    pub shift: [f32; 2],
    pub skill: Option<Key>,
    /// Номера узлов, к которым идут линии.
    pub links: Vec<u32>,
    /// Подзаписи, которых мы не знаем: возвращаются на место без изменений.
    pub extra: Vec<Sub>,
}
impl Star {
    fn new(index: u32, perk: Option<Key>) -> Star {
        Star { index, perk, need: 1, grid: [0; 2], shift: [0.0; 2], skill: None, links: vec![], extra: vec![] }
    }
    /// Место в клетках сетки.
    pub fn at(&self) -> [f32; 2] {
        std::array::from_fn(|i| self.grid[i] as f32 + self.shift[i])
    }
    /// Поставить в это место. Левее и ниже нуля сетки нет, поэтому там остаётся только сдвиг.
    pub fn put(&mut self, at: [f32; 2]) {
        for i in 0..2 {
            let g = at[i].round().max(0.0);
            (self.grid[i], self.shift[i]) = (g as u32, ((at[i] - g) * 1000.0).round() / 1000.0);
        }
    }
}
/// Замечание о дереве: к какому узлу и что не так.
#[derive(Clone, Debug, PartialEq)]
pub struct Flaw {
    pub index: Option<u32>,
    pub text: String,
    /// Игра с таким, скорее всего, не справится; остальное — подсказки.
    pub bad: bool,
}
/// Навык или другой параметр персонажа.
#[derive(Clone, Debug, PartialEq)]
pub struct Skill {
    pub key: Key,
    pub edid: String,
    pub name: String,
    /// Сколько узлов в дереве, вместе с корнем.
    pub stars: usize,
}

pub fn find(v: &[Star], index: u32) -> Option<&Star> {
    v.iter().find(|s| s.index == index)
}
/// Дойдёт ли от одного узла до другого по линиям.
pub fn leads(v: &[Star], from: u32, to: u32) -> bool {
    let (mut seen, mut next) = (HashSet::new(), vec![from]);
    while let Some(i) = next.pop() {
        if i == to { return true }
        if seen.insert(i) { next.extend(find(v, i).into_iter().flat_map(|s| &s.links)) }
    }
    false
}
/// Добавить перк; пустое дерево получает корень. Возвращает номер узла.
pub fn add(v: &mut Vec<Star>, perk: Key, at: [f32; 2], skill: Key) -> Result<u32> {
    ensure!(!v.iter().any(|s| s.perk == Some(perk)), t!("этот перк уже есть в дереве"));
    if v.is_empty() {
        v.push(Star { skill: Some(skill), ..Star::new(0, None) });
    }
    let i = v.iter().map(|s| s.index).max().unwrap() + 1;
    let mut s = Star { skill: Some(skill), ..Star::new(i, Some(perk)) };
    s.put(at);
    // Ни с чем не соединённый перк получить нельзя: первый сразу крепится к корню.
    if v.len() == 1 {
        v[0].links.push(i);
    }
    v.push(s);
    Ok(i)
}
/// Убрать узел вместе с линиями к нему.
pub fn drop(v: &mut Vec<Star>, index: u32) -> Result<()> {
    let i = v.iter().position(|s| s.index == index).context(t!("такого узла нет"))?;
    ensure!(i > 0 || v.len() == 1, t!("корень убирается последним"));
    v.remove(i);
    v.iter_mut().for_each(|s| s.links.retain(|l| *l != index));
    Ok(())
}
/// Провести линию или убрать её.
pub fn link(v: &mut [Star], from: u32, to: u32, on: bool) -> Result<()> {
    ensure!(find(v, to).is_some(), t!("такого узла нет"));
    if on {
        ensure!(v.first().is_some_and(|r| r.index != to), t!("к корню линии не ведут"));
        ensure!(!leads(v, to, from), t!("получится кольцо: от этого перка уже есть путь обратно"));
    }
    let s = v.iter_mut().find(|s| s.index == from).context(t!("такого узла нет"))?;
    s.links.retain(|l| *l != to);
    if on { s.links.push(to) }
    Ok(())
}

impl Session {
    /// Все навыки и параметры; те, у которых есть дерево, — первыми.
    pub fn skills(&self) -> Vec<Skill> {
        let mut v: Vec<Skill> = self.rows.iter().filter(|r| r.alive && r.sig == *b"AVIF").map(|r| {
            let mut n = 0;
            self.peek(r.key, &mut |s, _| { n += (s == *b"PNAM") as usize; true });
            Skill { key: r.key, edid: r.edid.to_string(), name: r.name.to_string(), stars: n }
        }).collect();
        v.sort_by_cached_key(|s| (s.stars == 0, if s.name.is_empty() { s.edid.to_lowercase() } else { s.name.to_lowercase() }));
        v
    }
    /// Дерево перков навыка. Ошибка — запись устроена не так, как мы знаем, и править её нельзя.
    pub fn stars(&self, skill: Key) -> Result<Vec<Star>> {
        let plugin = *self.versions(skill).last().context(t!("записи нет"))?;
        let subs = self.rec(skill, plugin).context(t!("записи нет"))?.subs()?;
        let form = |f: u32| -> Result<Option<Key>> { if f == 0 { return Ok(None) } self.global(plugin, f).map(Some).with_context(|| tf!("{f:08X}: такой записи в мастерах нет")) };
        let mut v: Vec<Star> = vec![];
        for s in subs.into_iter().skip_while(|s| s.sig != *b"PNAM") {
            let n = || -> Result<u32> { ensure!(s.data.len() == 4, tf!("{}: другая длина", crate::sig_str(s.sig))); Ok(u32at(&s.data, 0)) };
            if s.sig == *b"PNAM" {
                v.push(Star::new(u32::MAX, form(n()?)?));
                continue;
            }
            let x = v.last_mut().unwrap();
            match &s.sig {
                b"FNAM" => x.need = n()?,
                b"XNAM" => x.grid[0] = n()?,
                b"YNAM" => x.grid[1] = n()?,
                b"HNAM" => x.shift[0] = f32::from_bits(n()?),
                b"VNAM" => x.shift[1] = f32::from_bits(n()?),
                b"SNAM" => x.skill = form(n()?)?,
                b"CNAM" => x.links.push(n()?),
                b"INAM" => x.index = n()?,
                _ => x.extra.push(s),
            }
        }
        ensure!(v.iter().all(|s| s.index != u32::MAX), t!("у узла нет номера"));
        Ok(v)
    }
    /// Записать дерево целиком одной отменой.
    pub fn set_stars(&mut self, skill: Key, label: &str, v: &[Star]) -> Result<()> {
        ensure!(self.sig_of(skill) == Some(*b"AVIF"), t!("это не навык"));
        ensure!(v.iter().map(|s| s.index).collect::<HashSet<_>>().len() == v.len(), t!("номера узлов повторяются"));
        ensure!(v.iter().all(|s| s.shift.iter().all(|x| x.is_finite())), t!("значение должно быть конечным числом"));
        // Нынешнее дерево должно читаться: иначе мы бы затёрли то, чего не понимаем.
        self.stars(skill)?;
        self.txn(format!("{}: {label}", self.describe(skill)), None, |s| {
            // Сначала мастера: от них зависят номера во всей записи.
            for k in v.iter().flat_map(|x| [x.perk, x.skill]).flatten() { s.local_or_add(k)?; }
            let r = s.ensure_active(skill)?;
            let mut subs = r.subs()?;
            let at = subs.iter().position(|x| x.sig == *b"PNAM").unwrap_or(subs.len());
            subs.truncate(at);
            for x in v {
                let id = |k: Option<Key>| k.map_or(0, |k| s.local(k).unwrap());
                let mut put = |sig: &[u8; 4], n: u32| subs.push(Sub::new(sig, n.to_le_bytes().to_vec()));
                put(b"PNAM", id(x.perk));
                put(b"FNAM", x.need);
                put(b"XNAM", x.grid[0]);
                put(b"YNAM", x.grid[1]);
                put(b"HNAM", x.shift[0].to_bits());
                put(b"VNAM", x.shift[1].to_bits());
                put(b"SNAM", id(x.skill));
                x.links.iter().for_each(|l| put(b"CNAM", *l));
                put(b"INAM", x.index);
                subs.extend(x.extra.iter().cloned());
            }
            s.put(skill, Some(r.with_subs(&subs)));
            Ok(())
        })
    }
    /// Ранги перка по порядку, начиная с него самого.
    pub fn ranks(&self, perk: Key) -> Vec<Key> {
        let mut v = vec![perk];
        while let Some(k) = self.form_of(*v.last().unwrap(), "Next").filter(|k| !v.contains(k)) { v.push(k) }
        v
    }
    /// Что перк требует сам: уровень навыка и другие перки.
    pub fn perk_needs(&self, perk: Key) -> Vec<Need> {
        let mut v = vec![];
        let plugin = self.peek(perk, &mut |s, d| {
            // Условия самого перка идут до его действий.
            if s == *b"PRKE" { return false }
            if s == *b"CTDA" && d.len() >= 16 { v.push((d[0], f32::from_bits(u32at(d, 4)), u16::from_le_bytes([d[8], d[9]]), u32at(d, 12))) }
            true
        }).map(|x| x.0);
        let Some(plugin) = plugin else { return vec![] };
        v.into_iter().filter_map(|(op, value, func, param)| Some(match func {
            // GetActorValue и GetBaseActorValue «не меньше».
            // Бит 4 — сравнение с глобальной переменной, её значение здесь неизвестно.
            14 | 277 if op >> 5 == 3 && op & 4 == 0 => Need::Level(param, value),
            448 if op >> 5 == 0 && op & 4 == 0 && value == 1.0 => Need::Perk(self.global(plugin, param)?),
            _ => return None,
        })).collect()
    }
    /// Дописать перку условие «есть этот перк».
    pub fn require_perk(&mut self, perk: Key, need: Key) -> Result<()> {
        if self.perk_needs(perk).contains(&Need::Perk(need)) { return Ok(()) }
        let i = { let mut n = 0; self.peek(perk, &mut |s, _| { if s == *b"PRKE" { return false } n += (s == *b"CTDA") as usize; true }); n };
        let at = |f: &str| format!("Conditions[{i}].Condition.{f}");
        let int = |x: i64| EVal::Val(Val::Int(x));
        self.txn(tf!("{}: условие", self.describe(perk)), None, |s| s.apply_ops(perk, &[
            EOp::Add("Conditions".into()), EOp::Set(at("Function"), int(448)), EOp::Set(at("Value"), EVal::Val(Val::F32(1.0))), EOp::Set(at("Param1"), EVal::Form(Some(need))),
        ]))
    }
    /// Что не так с деревом.
    pub fn star_flaws(&self, v: &[Star]) -> Vec<Flaw> {
        let mut out = vec![];
        let mut say = |index: Option<u32>, bad: bool, text: String| out.push(Flaw { index, bad, text });
        let Some(root) = v.first() else { return out };
        let name = |s: &Star| s.perk.map_or(t!("корень").to_string(), |k| self.row(k).map_or(String::new(), |r| if r.name.is_empty() { r.edid.to_string() } else { r.name.to_string() }));
        if root.perk.is_some() { say(Some(root.index), true, t!("Первый узел — не корень: у корня перка нет").into()) }
        let (mut by, mut seat): (HashMap<Key, u32>, HashMap<[u32; 2], u32>) = Default::default();
        // Какой перк какому предшествует: в дереве стоит только первый ранг.
        let ranks: HashMap<Key, Vec<Key>> = v.iter().filter_map(|s| Some((s.perk?, self.ranks(s.perk?)))).collect();
        for s in v {
            let n = name(s);
            for l in &s.links {
                if find(v, *l).is_none() { say(Some(s.index), true, tf!("{n}: линия ведёт к узлу {l}, которого нет")) }
            }
            if s.index == root.index { continue }
            let Some(p) = s.perk else { say(Some(s.index), true, tf!("Узел {}: перк не указан", s.index)); continue };
            if by.insert(p, s.index).is_some() { say(Some(s.index), true, tf!("{n}: стоит в дереве дважды")) }
            if seat.insert(s.at().map(|x| (x * 20.0).round() as i32 as u32), s.index).is_some() { say(Some(s.index), false, tf!("{n}: стоит на том же месте, что и другой")) }
            if let Some(q) = ranks.iter().find(|(q, r)| **q != p && r.contains(&p)).map(|x| *x.0) { say(Some(s.index), false, tf!("{n}: это следующий ранг перка {}, отдельно он не нужен", self.describe(q))) }
            if !leads(v, root.index, s.index) { say(Some(s.index), true, tf!("{n}: до него нет пути от корня")) }
            // Линия только рисуется: получить перк мешают его собственные условия.
            let up: Vec<Key> = v.iter().filter(|u| u.links.contains(&s.index)).filter_map(|u| u.perk).collect();
            let needs = self.perk_needs(p);
            if !up.is_empty() && !up.iter().any(|u| needs.contains(&Need::Perk(*u)) || ranks.get(u).is_some_and(|r| r.iter().any(|r| needs.contains(&Need::Perk(*r))))) {
                say(Some(s.index), false, tf!("{n}: линия есть, а в условиях перка предыдущий не требуется"));
            }
        }
        for s in v {
            if s.links.iter().any(|l| leads(v, *l, s.index)) { say(Some(s.index), true, tf!("{}: линии замыкаются в кольцо", name(s))); break }
        }
        out
    }
}
/// Требование из условий перка.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Need {
    /// Параметр по номеру и сколько его нужно.
    Level(u32, f32),
    Perk(Key),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::ActiveSpec;

    fn setup() -> (tempfile::TempDir, Session, Key, [Key; 3]) {
        let t = tempfile::tempdir().unwrap();
        let mut s = Session::load(t.path(), &[], ActiveSpec::New { name: "My.esp".into(), light: false, version: 1.7 }, "english").unwrap();
        let skill = s.create(*b"AVIF", "MySkill").unwrap();
        let perks = ["First", "Second", "Third"].map(|n| s.create(*b"PERK", n).unwrap());
        (t, s, skill, perks)
    }
    #[test]
    fn a_tree_is_built_written_and_read_back() {
        let (_t, mut s, skill, p) = setup();
        let mut v = s.stars(skill).unwrap();
        assert!(v.is_empty());
        let a = add(&mut v, p[0], [2.0, 0.0], skill).unwrap();
        let b = add(&mut v, p[1], [1.25, 1.1], skill).unwrap();
        let c = add(&mut v, p[2], [3.0, 2.0], skill).unwrap();
        assert!(add(&mut v, p[0], [0.0; 2], skill).is_err(), "дважды один перк не ставится");
        link(&mut v, a, b, true).unwrap();
        link(&mut v, b, c, true).unwrap();
        assert!(link(&mut v, c, a, true).is_err() && link(&mut v, a, a, true).is_err() && link(&mut v, a, 0, true).is_err() && link(&mut v, a, 99, true).is_err());
        s.set_stars(skill, "дерево", &v).unwrap();
        let back = s.stars(skill).unwrap();
        assert_eq!(back, v);
        assert_eq!((back[0].links.clone(), back[2].grid, back[2].shift), (vec![a], [1, 1], [0.25, 0.1]));
        // Схема читает то же самое: запись устроена как в файлах игры.
        assert_eq!((s.form_of(skill, "PerkTree[1].Perk"), s.int_at(skill, "PerkTree[2].Index")), (Some(p[0]), Some(b as i64)));
        // Убрали средний: линии к нему исчезли, номера остальных прежние.
        drop(&mut v, b).unwrap();
        assert!(drop(&mut v, 0).is_err());
        assert_eq!((v.len(), v[1].links.len(), v[2].index), (3, 0, c));
        s.set_stars(skill, "убрать", &v).unwrap();
        s.undo();
        assert_eq!(s.stars(skill).unwrap(), back);
    }
    #[test]
    fn flaws_are_found() {
        let (_t, mut s, skill, p) = setup();
        let mut v = vec![];
        let a = add(&mut v, p[0], [0.0, 0.0], skill).unwrap();
        let b = add(&mut v, p[1], [0.0, 0.0], skill).unwrap();
        let kinds = |s: &Session, v: &[Star]| s.star_flaws(v).iter().map(|f| (f.index, f.bad)).collect::<Vec<_>>();
        assert_eq!(kinds(&s, &v), [(Some(b), false), (Some(b), true)], "на том же месте и без пути от корня");
        v[2].put([1.0, 1.0]);
        link(&mut v, a, b, true).unwrap();
        assert_eq!(kinds(&s, &v), [(Some(b), false)], "условия перка о линии не знают");
        // Условие «есть первый перк» снимает замечание.
        s.require_perk(p[1], p[0]).unwrap();
        s.require_perk(p[1], p[0]).unwrap();
        assert_eq!(s.form_of(p[1], "Conditions[0].Condition.Param1"), Some(p[0]));
        assert_eq!((s.perk_needs(p[1]), kinds(&s, &v)), (vec![Need::Perk(p[0])], vec![]));
        // Второй ранг первого перка отдельно не нужен.
        s.edit(p[0], &[EOp::Set("Next".into(), EVal::Form(Some(p[1])))]).unwrap();
        assert_eq!((s.ranks(p[0]), kinds(&s, &v)), (vec![p[0], p[1]], vec![(Some(b), false)]));
        v[2].links = vec![a, 77];
        assert!(s.star_flaws(&v).iter().filter(|f| f.bad).count() == 2, "{:?}", s.star_flaws(&v));
    }
}
