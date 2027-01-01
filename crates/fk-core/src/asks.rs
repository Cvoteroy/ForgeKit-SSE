//! Условия словами туда и обратно: «у игрока есть 300 Gold001 и пройдено 20» ↔ записи CTDA. В CK для этого окно «Condition Item».
//!
//! Условие, текст которого не тронули, остаётся байт в байт прежним: переписываются только изменённые.
use crate::conds::{Speller, PLAYER};
use crate::names::{param_source, target_source, Source};
use crate::plugin::{u16at, u32at, Sub};
use crate::schema::{schema, ParamKind, Ty};
use crate::session::{EOp, Key, Session};
use crate::tree::cond_param_ty;
use anyhow::{bail, ensure, Context, Result};

pub(crate) const GET_ACTOR_VALUE: u16 = 14;
pub(crate) const GET_ITEM_COUNT: u16 = 47;
pub(crate) const GET_STAGE: u16 = 58;
pub(crate) const STAGE_DONE: u16 = 59;
pub(crate) const IN_FACTION: u16 = 71;
pub(crate) const IS_ID: u16 = 72;
pub(crate) const IS_ALIAS: u16 = 566;

#[derive(Clone, Debug, PartialEq)]
pub enum Par {
    Raw(u32),
    Form(Key),
    Word(String),
}
/// Одно условие по частям. Записи — ключами: номера появятся, когда условие ляжет в плагин.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub func: u16,
    /// Сравнение: 0 =, 1 ≠, 2 >, 3 ≥, 4 <, 5 ≤.
    pub cmp: u8,
    /// Связано со следующим через «или».
    pub or: bool,
    /// С чем сравнивают: число или глобальная переменная.
    pub value: std::result::Result<f32, Key>,
    pub par: [Par; 2],
    /// На ком проверяется, номер из списка CK, и сам объект, если выбран «Reference».
    pub run: u32,
    pub on: Option<Key>,
    pub third: i32,
}
impl Asked {
    pub fn new(func: u16, a: Par, b: Par, cmp: u8, value: f32) -> Asked {
        Asked { func, cmp, or: false, value: Ok(value), par: [a, b], run: 0, on: None, third: -1 }
    }
    /// То же о собеседнике. В разговоре это игрок: так записаны навыки и перки в репликах игры.
    pub fn on_player(mut self) -> Asked {
        self.run = 1;
        self
    }
    fn subs(&self, s: &mut Session) -> Result<Vec<Sub>> {
        let mut d = vec![self.cmp << 5 | self.or as u8, 0, 0, 0];
        match self.value {
            Ok(v) => d.extend(v.to_le_bytes()),
            Err(k) => { d[0] |= 4; d.extend(s.local_or_add(k)?.to_le_bytes()) }
        }
        d.extend((self.func as u32).to_le_bytes());
        let mut words = vec![];
        for (i, p) in self.par.iter().enumerate() {
            d.extend(match p {
                Par::Raw(v) => *v,
                Par::Form(k) => s.local_or_add(*k)?,
                Par::Word(t) => { words.push(Sub::new(if i == 0 { b"CIS1" } else { b"CIS2" }, [t.as_bytes(), b"\0"].concat())); 0 }
            }.to_le_bytes());
        }
        d.extend(self.run.to_le_bytes());
        d.extend(match self.on { Some(k) => s.local_or_add(k)?, None => 0 }.to_le_bytes());
        d.extend(self.third.to_le_bytes());
        let mut v = vec![Sub::new(b"CTDA", d)];
        v.extend(words);
        Ok(v)
    }
}
/// Условие записи: что написано и чем записано.
#[derive(Clone, Debug, PartialEq)]
pub struct Term {
    pub text: String,
    pub or: bool,
    /// `CTDA` и имена переменных за ним.
    subs: Vec<Sub>,
}
impl Term {
    fn d(&self) -> &[u8] { &self.subs[0].data }
    /// Говорящий, если условие называет его прямо: NPC или номер алиаса.
    fn speaker(&self, s: &Session, p: u16) -> Option<Who> {
        let d = self.d();
        // Точное «это он», без «или», о самом говорящем.
        if d.len() < 28 || d[0] != 0 || f32::from_le_bytes(d[4..8].try_into().unwrap()) != 1.0 || u32at(d, 20) != 0 { return None }
        match u16at(d, 8) {
            IS_ID => s.global(p, u32at(d, 12)).map(Who::Npc),
            IS_ALIAS => Some(Who::Alias(u32at(d, 12) as i32 as i64)),
            _ => None,
        }
    }
}
/// Кто говорит.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Who {
    Npc(Key),
    Alias(i64),
}
/// Чем станет условие: прежнее по номеру или новое.
#[derive(Clone, Debug, PartialEq)]
pub enum Want {
    Keep(usize, bool),
    New(Asked),
    /// Списано с соседней реплики того же плагина.
    Copy(Term, bool),
}

const SIGNS: [&str; 6] = ["=", "≠", ">", "≥", "<", "≤"];
/// Делит «левая часть, знак, правая часть». Знак ищется вне скобок.
fn split_sign(t: &str) -> Option<(&str, u8, &str)> {
    let mut deep = 0i32;
    for (i, c) in t.char_indices() {
        match c {
            '(' | '«' => deep += 1,
            ')' | '»' => deep -= 1,
            _ if deep > 0 => {}
            _ => {
                let r = &t[i..];
                // Двойные знаки раньше одинарных.
                for (s, n) in [("==", 0), ("!=", 1), ("<>", 1), (">=", 3), ("<=", 5), ("=", 0), ("≠", 1), (">", 2), ("≥", 3), ("<", 4), ("≤", 5)] {
                    if let Some(x) = r.strip_prefix(s) { return Some((t[..i].trim(), n, x.trim())) }
                }
            }
        }
    }
    None
}
/// Делит список условий по «и» и «или» вне скобок. Второе — связан ли кусок со следующим через «или».
pub fn split_terms(t: &str) -> Vec<(String, bool)> {
    let (and, or) = (format!(" {} ", t!("и")), format!(" {} ", t!("или")));
    let (mut out, mut from, mut deep, mut i) = (vec![], 0, 0i32, 0);
    while i < t.len() {
        let r = &t[i..];
        if deep == 0 {
            if let Some((n, o)) = [(&and, false), (&or, true)].into_iter().find(|x| r.starts_with(x.0.as_str())).map(|x| (x.0.len(), x.1)) {
                out.push((t[from..i].trim().to_string(), o));
                i += n;
                from = i;
                continue;
            }
        }
        let c = r.chars().next().unwrap();
        deep += matches!(c, '(' | '«') as i32 - matches!(c, ')' | '»') as i32;
        i += c.len_utf8();
    }
    out.push((t[from..].trim().to_string(), false));
    out.retain(|x| !x.0.is_empty());
    out
}
pub fn join_terms<'a>(v: impl IntoIterator<Item = (&'a str, bool)>) -> String {
    let (mut s, mut or) = (String::new(), None);
    for (t, o) in v {
        if let Some(or) = or { s += &format!(" {} ", if or { t!("или") } else { t!("и") }) }
        s += t;
        or = Some(o);
    }
    s
}
fn num(t: &str) -> Option<f32> {
    t.replace(',', ".").parse::<f32>().ok().filter(|x| x.is_finite())
}
/// Навыки, которые есть у человека на экране; остальные параметры — под именами CK.
fn skill(n: i64) -> Option<&'static str> {
    if (6..=23).contains(&n) { schema().enums.get("Skill")?.name(n) } else { schema().enums.get("ActorValue")?.name(n) }
}
fn skill_no(t: &str) -> Option<i64> {
    let low = t.to_lowercase();
    ["Skill", "ActorValue"].iter().find_map(|e| schema().enums.get(*e)?.items.iter().find(|x| x.0 >= 0 && x.1.to_lowercase() == low).map(|x| x.0))
}

impl Speller<'_> {
    /// Условие короче, чем в CK, если для него есть обычные слова.
    fn plain(&mut self, quest: Option<Key>, p: u16, d: &[u8]) -> Option<String> {
        if d.len() < 28 || d[0] & 0x1E != 0 { return None }
        let (v, func, a, b) = (f32::from_le_bytes(d[4..8].try_into().unwrap()), u16at(d, 8), u32at(d, 12), u32at(d, 16));
        let (cmp, run, on) = ((d[0] >> 5) as usize, u32at(d, 20), u32at(d, 24));
        let sign = SIGNS.get(cmp)?;
        let player = run == 1 || run == 2 && self.global(p, on) == Some(PLAYER);
        let yes = cmp == 0 && v == 1.0;
        let no = cmp == 0 && v == 0.0;
        let own = quest.is_some() && self.global(p, a) == quest;
        let b = self.stages.iter().find(|x| x.0 == b as i64 && !x.1.contains(['«', '»'])).map_or_else(|| b.to_string(), |x| format!("«{}»", x.1));
        match func {
            GET_STAGE if own && run == 0 => Some(tf!("стадия {sign} {v}")),
            STAGE_DONE if own && run == 0 && yes => Some(tf!("пройдено {b}")),
            STAGE_DONE if own && run == 0 && no => Some(tf!("не пройдено {b}")),
            GET_ITEM_COUNT if player && no => Some(tf!("у игрока нет {}", self.edid(p, a)?)),
            GET_ITEM_COUNT if player && cmp == 3 && v == 1.0 => Some(tf!("у игрока есть {}", self.edid(p, a)?)),
            GET_ITEM_COUNT if player && cmp == 3 && v > 1.0 && v.fract() == 0.0 => Some(tf!("у игрока есть {v} {}", self.edid(p, a)?)),
            GET_ACTOR_VALUE if player => Some(tf!("у игрока {} {sign} {v}", skill(a as i32 as i64)?)),
            IN_FACTION if player && yes => Some(tf!("игрок во фракции {}", self.edid(p, a)?)),
            IN_FACTION if player && no => Some(tf!("игрок не во фракции {}", self.edid(p, a)?)),
            _ => None,
        }
    }
    /// Имя записи, по которому её найдут обратно.
    fn edid(&self, p: u16, f: u32) -> Option<String> {
        let k = self.global(p, f)?;
        self.session().row(k).filter(|r| !r.edid.is_empty()).map(|r| r.edid.to_string())
    }
    fn global(&self, p: u16, f: u32) -> Option<Key> {
        self.session().global(p, f).filter(|_| f != 0)
    }
    /// Условия реплики: слова и байты.
    pub fn terms(&mut self, k: Key, quest: Option<Key>) -> (u16, Vec<Term>) {
        let mut raw: Vec<Vec<Sub>> = vec![];
        let Some((p, _)) = self.session().peek(k, &mut |t, d| {
            match &t {
                b"CTDA" => raw.push(vec![Sub::new(b"CTDA", d)]),
                b"CIS1" | b"CIS2" => if let Some(l) = raw.last_mut() { l.push(Sub::new(&t, d)) },
                _ => {}
            }
            true
        }) else { return (0, vec![]) };
        self.plain = true;
        let v = raw.into_iter().map(|subs| {
            let d = &subs[0].data;
            if d.len() < 28 { return Term { text: "?".into(), or: false, subs } }
            let word = |t: &[u8; 4]| subs.iter().find(|x| x.sig == *t).map(|x| crate::strings::decode(crate::plugin::cut(&x.data)));
            let text = self.plain(quest, p, d).unwrap_or_else(|| self.one(k, quest, p, d, [word(b"CIS1"), word(b"CIS2")]).text());
            Term { text, or: d[0] & 1 != 0, subs }
        }).collect();
        (p, v)
    }
}

impl Session {
    /// Кого называют условия и на каком месте стоит это условие. Рядом с «или» говорящий неоднозначен.
    pub(crate) fn speaker_of(&self, p: u16, v: &[Term]) -> Option<(usize, Who)> {
        v.iter().enumerate().filter(|(i, _)| *i == 0 || !v[i - 1].or).find_map(|(i, t)| Some((i, t.speaker(self, p)?)))
    }
    /// Условие из слов. `info` — запись, для которой оно пишется: от неё зависят имена алиасов.
    /// `names` — имена стадий: «пройдено «согласен»» — то же, что «пройдено 10».
    pub fn ask(&self, info: Key, quest: Option<Key>, t: &str, names: &[(i64, String)]) -> Result<Asked> {
        let t = t.trim();
        let low = t.to_lowercase();
        let after = |w: &str| low.starts_with(&w.to_lowercase()).then(|| t.get(w.len()..)).flatten().map(str::trim).filter(|x| !x.is_empty());
        let own = || quest.context(t!("у реплики нет квеста"));
        let stage = |x: &str| {
            let bare = x.trim_matches(['«', '»', '"', '“', '”']).trim();
            x.parse::<u16>().ok().map(|n| n as u32).or_else(|| names.iter().find(|n| n.1.to_lowercase() == bare.to_lowercase()).map(|n| n.0 as u32)).map(Par::Raw).with_context(|| tf!("«{x}» — не номер и не имя стадии"))
        };
        if let Some(x) = after(t!("не пройдено ")) { return Ok(Asked::new(STAGE_DONE, Par::Form(own()?), stage(x)?, 0, 0.0)) }
        if let Some(x) = after(t!("пройдено ")) { return Ok(Asked::new(STAGE_DONE, Par::Form(own()?), stage(x)?, 0, 1.0)) }
        if let Some(x) = after(t!("у игрока нет ")) { return Ok(Asked::new(GET_ITEM_COUNT, Par::Form(self.resolve(x)?), Par::Raw(0), 0, 0.0).on_player()) }
        if let Some(x) = after(t!("у игрока есть ")) {
            let (n, x) = x.split_once(' ').and_then(|(n, x)| Some((num(n)?, x.trim()))).unwrap_or((1.0, x));
            return Ok(Asked::new(GET_ITEM_COUNT, Par::Form(self.resolve(x)?), Par::Raw(0), 3, n).on_player());
        }
        if let Some(x) = after(t!("игрок не во фракции ")) { return Ok(Asked::new(IN_FACTION, Par::Form(self.resolve(x)?), Par::Raw(0), 0, 0.0).on_player()) }
        if let Some(x) = after(t!("игрок во фракции ")) { return Ok(Asked::new(IN_FACTION, Par::Form(self.resolve(x)?), Par::Raw(0), 0, 1.0).on_player()) }
        let (left, cmp, right) = split_sign(t).with_context(|| tf!("«{t}»: нет сравнения. Например: пройдено 20, у игрока есть Gold001, GetStage(MyQuest) ≥ 20"))?;
        let value = match num(right) {
            Some(v) => Ok(v),
            None => { let k = self.resolve(right)?; ensure!(self.sig_of(k) == Some(*b"GLOB"), tf!("«{right}» — не число и не глобальная переменная")); Err(k) }
        };
        let l = left.to_lowercase();
        let mut a = if l == t!("стадия") { Asked::new(GET_STAGE, Par::Form(own()?), Par::Raw(0), cmp, 0.0) }
            else if let Some(n) = l.strip_prefix(t!("у игрока ")).and_then(skill_no) { Asked::new(GET_ACTOR_VALUE, Par::Raw(n as u32), Par::Raw(0), cmp, 0.0).on_player() }
            else { self.ask_raw(info, quest, left, cmp)? };
        a.value = value;
        Ok(a)
    }
    /// «Кто: Функция(параметры)» — как условие показано в окне «Условия» графа.
    fn ask_raw(&self, info: Key, quest: Option<Key>, t: &str, cmp: u8) -> Result<Asked> {
        let at = t.find('(').with_context(|| tf!("«{t}»: ожидалась функция со скобками, например GetDead()"))?;
        let (who, name) = t[..at].rsplit_once(": ").unwrap_or(("", &t[..at]));
        let args = t[at + 1..].strip_suffix(')').with_context(|| tf!("«{t}»: скобка не закрыта"))?;
        let name = name.trim();
        let f = schema().cond_funcs.iter().find(|f| f.name.eq_ignore_ascii_case(name)).with_context(|| tf!("функции условия «{name}» нет"))?;
        let form = |x: &str| -> Result<Key> {
            // Запись без EditorID показана как «[REFR:0100ABCD]».
            let x = x.trim();
            if x.eq_ignore_ascii_case("PlayerRef") && !self.exists(PLAYER) { return Ok(PLAYER) }
            self.resolve(x.strip_suffix(']').and_then(|x| x.rsplit_once(':')).map_or(x, |x| x.1))
        };
        let named = |from: Source, x: &str| self.names_from(from).into_iter().find(|n| n.1.eq_ignore_ascii_case(x) || n.0.to_string() == x).map(|n| n.0);
        let mut a = Asked::new(f.id, Par::Raw(0), Par::Raw(0), cmp, 0.0);
        if !who.trim().is_empty() {
            let who = who.trim();
            if let Some(n) = quest.and_then(|q| named(Source::Aliases(q, None), who)) { (a.run, a.third) = (5, n as i32) }
            else if let Some(r) = schema().enums.get("RunOn").and_then(|e| e.items.iter().find(|x| x.1.eq_ignore_ascii_case(who))) { a.run = r.0 as u32 }
            else { (a.run, a.on) = (2, Some(form(who)?)) }
        }
        let want: Vec<usize> = (0..2).filter(|i| f.words[*i] != "-").collect();
        let given: Vec<&str> = if args.trim().is_empty() { vec![] } else { args.split(", ").map(str::trim).collect() };
        ensure!(given.len() == want.len(), tf!("{}: параметров нужно {}, а дано {}", f.name, want.len(), given.len()));
        let mut first = None;
        for (&i, x) in want.iter().zip(given) {
            if let Some(n) = param_source(f, i, 0, info, quest, first).and_then(|s| named(s, x)) { a.par[i] = Par::Raw(n as i32 as u32); continue }
            // Тип второго параметра у GetVATSValue зависит от первого, поэтому спрашиваем о наполовину готовом условии.
            let mut d = [0u8; 32];
            d[8..10].copy_from_slice(&f.id.to_le_bytes());
            if let Par::Raw(v) = a.par[0] { d[12..16].copy_from_slice(&v.to_le_bytes()) }
            a.par[i] = match cond_param_ty(i as u8 + 1, &d) {
                _ if f.words[i] == "String" => Par::Word(x.into()),
                Some(Ty::Form(_)) if x == "—" => Par::Raw(0),
                Some(Ty::Form(_)) => { let k = form(x)?; if i == 0 { first = Some(k) } Par::Form(k) }
                Some(Ty::F32) => Par::Raw(num(x).with_context(|| tf!("«{x}» — не число"))?.to_bits()),
                Some(Ty::Enum(_, e)) => match e.items.iter().find(|n| n.1.eq_ignore_ascii_case(x)) {
                    Some(n) => Par::Raw(n.0 as i32 as u32),
                    None => Par::Raw(x.parse::<i32>().ok().with_context(|| tf!("{}: значения «{x}» нет", f.name))? as u32),
                },
                _ if matches!(f.params[i], ParamKind::Form) => Par::Form(form(x)?),
                _ => Par::Raw(x.parse::<i32>().ok().with_context(|| tf!("«{x}» — не число"))? as u32),
            };
        }
        if target_source(a.run as i64, info, quest).is_none() { a.third = -1 }
        Ok(a)
    }
    /// Переписать условия реплики: прежние остаются своими байтами.
    pub(crate) fn put_asks(&mut self, k: Key, new: &[Want]) -> Result<()> {
        // Новые мастера сдвигают номера, поэтому сначала переводим всё новое, а уже потом читаем прежнее.
        self.ensure_active(k)?;
        let was = self.local_or_next(k);
        for w in new { if let Want::New(a) = w { a.subs(self)?; } }
        ensure!(was == self.local_or_next(k) || !new.iter().any(|w| matches!(w, Want::Copy(..))), t!("условие соседней реплики не списалось: повторите правку"));
        let had = |s: &Session| -> Result<Vec<Sub>> { s.active.records[&k].subs() };
        let is = |x: &Sub| matches!(&x.sig, b"CTDA" | b"CIS1" | b"CIS2");
        if !had(self)?.iter().any(is) {
            if new.is_empty() { return Ok(()) }
            self.apply_ops(k, &[EOp::Add("Conditions".into())])?;
        }
        let mut subs = had(self)?;
        let at = subs.iter().position(is).context(t!("условия реплики не читаются"))?;
        let mut old: Vec<Vec<Sub>> = vec![];
        for x in subs.iter().filter(|x| is(x)) {
            if x.sig == *b"CTDA" { old.push(vec![x.clone()]) } else if let Some(l) = old.last_mut() { l.push(x.clone()) }
        }
        let mut out = vec![];
        for w in new {
            match w {
                Want::New(a) => out.extend(a.subs(self)?),
                Want::Keep(..) | Want::Copy(..) => {
                    let (mut g, or) = match w { Want::Copy(t, or) => (t.subs.clone(), or), Want::Keep(i, or) => (old.get(*i).cloned().context(t!("условия реплики не читаются"))?, or), _ => unreachable!() };
                    if let Some(b) = g[0].data.first_mut() { *b = *b & !1 | *or as u8 }
                    out.extend(g);
                }
            }
        }
        subs.retain(|x| !is(x));
        subs.splice(at..at, out);
        let r = self.active.records[&k].with_subs(&subs);
        self.put(k, Some(r));
        Ok(())
    }
    /// То же, когда часть условий списана с соседней реплики этого разговора: их байты берутся готовыми.
    pub(crate) fn borrow_asks(&self, info: Key, old: &crate::script_text::Talk, terms: &[Term], extra: &[Term], who: Option<Who>, text: &str, names: &[(i64, String)]) -> Result<Vec<Want>> {
        let mut all = terms.to_vec();
        all.extend(extra.iter().cloned());
        let v = self.plan_asks(info, Some(old.quest), &all, who, text, names)?;
        Ok(v.into_iter().map(|w| match w { Want::Keep(i, or) if i >= terms.len() => Want::Copy(all[i].clone(), or), w => w }).collect())
    }
    /// Условия реплики, какими они станут: `text` — слова без говорящего, `who` — он сам.
    pub(crate) fn plan_asks(&self, info: Key, quest: Option<Key>, terms: &[Term], who: Option<Who>, text: &str, names: &[(i64, String)]) -> Result<Vec<Want>> {
        let mut out = vec![];
        // Говорящий всегда первым: по нему CK и озвучка узнают, чей это голос.
        if let Some(w) = who {
            let p = self.winner(info).unwrap_or(self.active.idx);
            out.push(match self.speaker_of(p, terms) {
                Some((i, x)) if x == w => Want::Keep(i, false),
                _ => Want::New(match w { Who::Npc(k) => Asked::new(IS_ID, Par::Form(k), Par::Raw(0), 0, 1.0), Who::Alias(a) => Asked::new(IS_ALIAS, Par::Raw(a as i32 as u32), Par::Raw(0), 0, 1.0) }),
            });
        }
        let mut used: Vec<usize> = out.iter().filter_map(|w| if let Want::Keep(i, _) = w { Some(*i) } else { None }).collect();
        for (t, or) in split_terms(text) {
            match terms.iter().enumerate().position(|(i, x)| !used.contains(&i) && x.text == t) {
                Some(i) => { used.push(i); out.push(Want::Keep(i, or)) }
                None => { let mut a = self.ask(info, quest, &t, names)?; a.or = or; out.push(Want::New(a)) }
            }
        }
        if let Some(Want::New(a)) = out.last() { if a.or { bail!(t!("после «или» нет условия")) } }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{ActiveSpec, EVal};
    use crate::tree::Val;

    #[test]
    fn words_become_conditions_and_come_back() {
        let t = tempfile::tempdir().unwrap();
        let mut s = Session::load(t.path(), &[], ActiveSpec::New { name: "My.esp".into(), light: false, version: 1.7 }, "russian").unwrap();
        let q = s.create(*b"QUST", "TalkQuest").unwrap();
        s.edit(q, &[EOp::Add("ReferenceAlias".into()), EOp::Set("ReferenceAlias[0].AliasName".into(), EVal::Val(Val::Str("Smith".into())))]).unwrap();
        s.create(*b"MISC", "IronSword").unwrap();
        let far = s.create(*b"QUST", "OtherQuest").unwrap();
        // У стадии чужого квеста есть слова журнала: с запятой и скобкой они разорвали бы условие.
        s.edit(far, &[EOp::Add("Stages".into()), EOp::Set("Stages[0].StageIndex.StageIndex".into(), EVal::Val(Val::Int(20))), EOp::Add("Stages[0].LogEntries".into()), EOp::Set("Stages[0].LogEntries[0].LogEntry".into(), EVal::Val(Val::Str("Да, (но и нет".into())))]).unwrap();
        s.create(*b"FACT", "Guild").unwrap();
        s.create(*b"GLOB", "MyGlobal").unwrap();
        let topic = s.new_topic(q, "TalkTopic", None).unwrap();
        let i = s.ordered_infos(topic)[0];
        // Всё, что показано, читается обратно в те же байты.
        let all = "стадия ≥ 20 и пройдено 20 или не пройдено 30 и у игрока есть IronSword и у игрока есть 3 IronSword и у игрока нет IronSword и у игрока Красноречие ≥ 30 \
            и игрок во фракции Guild и игрок не во фракции Guild и GetInFaction(Guild) = 1 и Smith: GetDead() = 0 и GetIsAliasRef(Smith) ≠ 1 и GetRandomPercent() ≤ 30 и GetGlobalValue(MyGlobal) > MyGlobal и IronSword: GetDisabled() = 0 и GetVMQuestVariable(TalkQuest, ::Var_var) = 1 и PlayerRef: IsSneaking() = 0 и GetStageDone(OtherQuest, 20) = 1";
        let plan = s.plan_asks(i, Some(q), &[], Some(Who::Alias(0)), all, &[]).unwrap();
        s.txn("x".into(), None, |s| s.put_asks(i, &plan)).unwrap();
        let (p, v) = Speller::new(&s).terms(i, Some(q));
        assert_eq!(s.speaker_of(p, &v), Some((0, Who::Alias(0))));
        let text = join_terms(v[1..].iter().map(|x| (x.text.as_str(), x.or)));
        assert_eq!(text, all.split_whitespace().collect::<Vec<_>>().join(" "));
        assert!(s.plan_asks(i, Some(q), &v, Some(Who::Alias(0)), &text, &[]).unwrap().iter().enumerate().all(|(n, w)| matches!(w, Want::Keep(m, _) if *m == n)));
        let was = s.active.records[&i].payload.clone();
        let plan = s.plan_asks(i, Some(q), &v, Some(Who::Alias(0)), &text, &[]).unwrap();
        s.txn("x".into(), None, |s| s.put_asks(i, &plan)).unwrap();
        assert_eq!(s.active.records[&i].payload, was);
        // Убрали одно — остальные целы.
        let less = join_terms(v[2..].iter().map(|x| (x.text.as_str(), x.or)));
        let plan = s.plan_asks(i, Some(q), &v, None, &less, &[]).unwrap();
        s.txn("x".into(), None, |s| s.put_asks(i, &plan)).unwrap();
        assert_eq!(Speller::new(&s).terms(i, Some(q)).1, v[2..]);
        for bad in ["чепуха", "пройдено меч", "у игрока есть НетТакого", "GetDead( = 1", "GetDead(1) = 1", "NoSuchFunc() = 1", "GetStage(TalkQuest) ≥ меч"] {
            assert!(s.ask(i, Some(q), bad, &[]).is_err(), "{bad}");
        }
        assert!(s.plan_asks(i, Some(q), &[], None, "пройдено 20 или ", &[]).is_err());
        // Стадия по имени, даже если в имени есть «и» и скобка.
        let names = [(20, "взял и ушёл (совсем)".to_string())];
        let plan = s.plan_asks(i, Some(q), &[], None, "не пройдено «взял и ушёл (совсем)» и пройдено 20", &names).unwrap();
        s.txn("x".into(), None, |s| s.put_asks(i, &plan)).unwrap();
        let mut sp = Speller::new(&s);
        sp.stages = names.to_vec();
        assert_eq!(sp.terms(i, Some(q)).1.iter().map(|x| x.text.as_str()).collect::<Vec<_>>(), ["не пройдено «взял и ушёл (совсем)»", "пройдено «взял и ушёл (совсем)»"]);
    }
}
