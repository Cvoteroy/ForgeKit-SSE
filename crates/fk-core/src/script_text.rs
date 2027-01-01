//! Разговор текстом ↔ записи: ветка, темы и реплики одним листом, как в сценарии. В CK это «Dialogue Views» и по окну на каждую реплику.
//!
//! ```text
//! > Что случилось?
//!     Хальдор: Украли прямо из кузни! Поможешь?
//!     > Я найду его.  → согласен
//!     > Сколько заплатишь?
//!         [если у игрока Красноречие ≥ 30] Хальдор: Триста, не больше.  → назад
//! ```
//! Текст нигде не хранится: он строится из записей. Правка сравнивает строки со старыми и меняет только то, что изменилось, поэтому
//! номера реплик и озвучка остаются прежними, а нетронутое — байт в байт.
use crate::asks::{join_terms, Who};
use crate::conds::Speller;
use crate::deeds::{Deed, Shelf, Step};
use crate::fragments::Slot;
use crate::session::{key_plugin, EOp, EVal, Key, Session};
use crate::tree::{find, Val};
use anyhow::{bail, ensure, Context, Result};
use rustc_hash::{FxHashMap, FxHashSet};

/// Ошибка в тексте: номер строки от нуля и что не так.
#[derive(Clone, Debug, PartialEq)]
pub struct Fault {
    pub line: usize,
    pub text: String,
}
/// Чему в плагине отвечает строка.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bind {
    pub topic: Option<Key>,
    pub info: Option<Key>,
    /// Который ответ реплики.
    pub at: Option<usize>,
}
/// Разговор, показанный текстом.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Talk {
    pub quest: Key,
    pub root: Key,
    pub text: String,
    /// По одной на строку.
    pub binds: Vec<Bind>,
    /// Кто говорит в этом тексте и под каким именем.
    pub who: Vec<(String, Option<Who>)>,
    labels: Vec<(String, Key)>,
    /// Имена стадий, с которыми текст написан.
    names: Vec<(i64, String)>,
    /// Код этих реплик виден, но без исходника его не изменить.
    pub locked: FxHashSet<Key>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Goal {
    Stage(i64),
    /// Стадия по имени со схемы; незнакомое имя — новая стадия.
    Named(String),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Next {
    Topic(usize),
    Label(String),
    /// Те же варианты, что были перед этой фразой.
    Back,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Say {
    pub line: usize,
    /// Эмоция и сила, если она названа.
    pub mood: Option<(i64, i64)>,
    pub text: String,
}
/// Одна реплика: что отвечают на фразу игрока.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reply {
    pub line: usize,
    pub cond: String,
    pub prompt: String,
    pub once: bool,
    pub random: bool,
    pub shared: bool,
    pub who: Option<String>,
    pub says: Vec<Say>,
    pub next: Vec<Next>,
    pub goals: Vec<Goal>,
    pub end: bool,
}
/// Фраза игрока и ответы на неё.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ask {
    /// `None` — разговор начинает NPC, и строки с «>» нет.
    pub line: Option<usize>,
    pub text: String,
    pub label: Option<String>,
    pub replies: Vec<Reply>,
    /// Реплика, после которой стоит эта фраза.
    pub up: Option<(usize, usize)>,
}
/// Чем кончилась правка.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Written {
    pub added: usize,
    pub removed: usize,
    /// Новые стадии, которые потребовались строкам «→ имя».
    pub stages: Vec<(i64, String)>,
}
const STEP: usize = 4;
/// Реплика по умолчанию говорится с такой силой эмоции: столько ставит CK.
const FORCE: i64 = 50;

pub fn moods() -> [&'static str; 8] {
    [t!("спокойно"), t!("злость"), t!("отвращение"), t!("страх"), t!("грусть"), t!("радость"), t!("удивление"), t!("недоумение")]
}

// ───── текст → дерево ─────

fn esc(t: &str) -> String {
    t.replace('\\', "\\\\").replace('\r', "\\r").replace('\n', "\\n").replace('→', "\\→").replace("->", "\\->").replace('#', "\\#").replace('[', "\\[").replace(']', "\\]")
}
/// Речь NPC: решётки и скобки в ней ничего не значат.
fn esc_say(t: &str) -> String {
    t.replace('\\', "\\\\").replace('\r', "\\r").replace('\n', "\\n").replace('→', "\\→").replace("->", "\\->")
}
fn unesc(t: &str) -> String {
    let (mut o, mut c) = (String::with_capacity(t.len()), t.chars());
    while let Some(x) = c.next() {
        if x != '\\' { o.push(x); continue }
        match c.next() { Some('n') => o.push('\n'), Some('r') => o.push('\r'), Some(y) => o.push(y), None => o.push('\\') }
    }
    o
}
/// Места, где стоит `pat`, кроме закрытых обратной чертой.
fn bare(t: &str, pat: &[&str]) -> Option<(usize, usize)> {
    let mut skip = false;
    for (i, c) in t.char_indices() {
        if skip { skip = false; continue }
        if c == '\\' { skip = true; continue }
        if let Some(p) = pat.iter().find(|p| t[i..].starts_with(**p)) { return Some((i, p.len())) }
    }
    None
}
const ARROWS: [&str; 2] = ["→", "->"];
/// Текст до первой стрелки и то, что после каждой.
fn arrows(t: &str) -> (&str, Vec<&str>) {
    let Some((i, n)) = bare(t, &ARROWS) else { return (t.trim(), vec![]) };
    let (head, mut rest, mut v) = (t[..i].trim(), &t[i + n..], vec![]);
    while let Some((i, n)) = bare(rest, &ARROWS) { v.push(rest[..i].trim()); rest = &rest[i + n..]; }
    v.push(rest.trim());
    (head, v)
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Row {
    Blank,
    Ask,
    Go,
    Say,
}
/// Какая это строка: по ней её и красят.
pub fn row(t: &str) -> Row {
    let t = t.trim_start();
    if t.trim().is_empty() { Row::Blank } else if t.starts_with('>') { Row::Ask } else if ARROWS.iter().any(|a| t.starts_with(a)) { Row::Go } else { Row::Say }
}
/// Где в строке начинается первая стрелка, в байтах.
pub fn first_arrow(t: &str) -> Option<usize> {
    bare(t, &ARROWS).map(|x| x.0)
}
/// Кто говорит в этой строке.
pub fn speaker_in(l: &str) -> Option<String> {
    if row(l) != Row::Say { return None }
    let (head, _) = arrows(l.trim());
    let mut t = head.strip_prefix('*').unwrap_or(head).trim();
    while t.starts_with('[') {
        let mut deep = 0;
        let end = t.char_indices().find(|(_, c)| { match c { '[' => deep += 1, ']' => deep -= 1, _ => {} } deep == 0 })?.0;
        t = t[end + 1..].trim();
    }
    voice(t).0.filter(|w| !w.is_empty())
}
fn indent(t: &str) -> i32 {
    let mut n = 0;
    for c in t.chars() { match c { ' ' => n += 1, '\t' => n = (n / STEP as i32 + 1) * STEP as i32, _ => break } }
    n
}
/// Имя, настроение и слова из «Имя (злость 70): слова».
fn voice(t: &str) -> (Option<String>, Option<(i64, i64)>, &str) {
    let Some(i) = t.find(':') else { return (None, None, t) };
    let (mut who, text) = (t[..i].trim(), t[i + 1..].trim());
    let mut mood = None;
    if let Some((n, m)) = who.strip_suffix(')').and_then(|w| w.rsplit_once('(')) {
        let (word, force) = match m.trim().rsplit_once(' ') { Some((w, f)) if f.parse::<i64>().is_ok() => (w.trim(), f.parse().unwrap()), _ => (m.trim(), FORCE) };
        if let Some(k) = moods().iter().position(|x| x.eq_ignore_ascii_case(word) || x.to_lowercase() == word.to_lowercase()) { (who, mood) = (n.trim(), Some((k as i64, force))) }
    }
    (Some(who.to_string()), mood, text)
}

/// Прочитать лист. Дерево есть всегда, даже если нашлись ошибки: проверка идёт по мере набора.
pub fn parse(text: &str) -> (Vec<Ask>, Vec<Fault>) {
    let (mut asks, mut bad): (Vec<Ask>, Vec<Fault>) = (vec![], vec![]);
    // Открытые фразы игрока: отступ и номер.
    let mut open: Vec<(i32, usize)> = vec![];
    let mut last_who: Option<String> = None;
    for (line, raw) in text.lines().enumerate() {
        let mut fault = |t: String| bad.push(Fault { line, text: t });
        let (kind, deep, t) = (row(raw), indent(raw), raw.trim());
        if kind == Row::Blank { continue }
        while open.last().is_some_and(|o| o.0 >= deep) { open.pop(); }
        let (head, go) = arrows(if kind == Row::Ask { t[1..].trim() } else { t });
        if kind == Row::Ask {
            // Метка — последнее слово с решёткой.
            let (mut words, mut label) = (head, None);
            let mut from = 0;
            while let Some((i, _)) = bare(&head[from..], &["#"]) {
                let at = from + i;
                if (at == 0 || head[..at].ends_with(' ')) && !head[at + 1..].contains(' ') && at + 1 < head.len() { (words, label) = (head[..at].trim(), Some(head[at + 1..].to_string())); }
                from = at + 1;
            }
            let me = asks.len();
            let mut up = open.last().map(|o| o.1);
            if up.is_none() && me > 0 {
                fault(t!("у разговора одно начало. Сдвиньте строку вправо, под ответ NPC, или создайте для неё новый разговор").into());
                up = Some(0);
            }
            let up = up.map(|a| { let r = reply(&mut asks[a], None); asks[a].replies[r].next.push(Next::Topic(me)); (a, r) });
            asks.push(Ask { line: Some(line), text: unesc(words), label, replies: vec![], up });
            open.push((deep, me));
            if !go.is_empty() { let r = reply(&mut asks[me], None); aim(&mut asks[me].replies[r], &go, &mut fault) }
            continue;
        }
        let me = match open.last() {
            Some(o) => o.1,
            None if asks.is_empty() => { asks.push(Ask::default()); open.push((-1, 0)); 0 }
            None if asks[0].line.is_none() => { open.push((-1, 0)); 0 }
            None => { fault(t!("строка ни к чему не относится: сдвиньте её вправо, под фразу игрока").into()); continue }
        };
        if kind == Row::Go { let r = reply(&mut asks[me], Some(line)); aim(&mut asks[me].replies[r], &go, &mut fault); continue }
        let (star, mut rest) = match head.strip_prefix('*') { Some(x) => (true, x.trim()), None => (false, head) };
        let mut tags = Reply { line, ..Default::default() };
        let mut any = false;
        while rest.starts_with('[') {
            let mut deep = 0;
            let mut skip = false;
            let Some(end) = rest.char_indices().find(|(_, c)| {
                if std::mem::take(&mut skip) { return false }
                match c { '\\' => skip = true, '[' => deep += 1, ']' => deep -= 1, _ => {} }
                deep == 0
            }).map(|x| x.0) else { fault(t!("скобка «[» не закрыта").into()); break };
            let tag = rest[1..end].trim();
            let low = tag.to_lowercase();
            let after = |w: &str| low.starts_with(w).then(|| tag.get(w.len()..)).flatten().map(|x| x.trim().to_string());
            if let Some(c) = after(t!("если ")) { tags.cond = c }
            else if let Some(p) = after(t!("фраза:")) { tags.prompt = unesc(&p) }
            else if low == t!("один раз") { tags.once = true }
            else if low == t!("случайно") { tags.random = true }
            else if low == t!("общая") { tags.shared = true }
            else if low != t!("код") { fault(tf!("пометка «[{tag}]» не распознана. Бывают: если …, фраза: …, один раз, случайно")) }
            any = true;
            rest = rest[end + 1..].trim();
        }
        let fresh = star || asks[me].replies.is_empty();
        if fresh { asks[me].replies.push(tags.clone()); }
        let r = asks[me].replies.last_mut().unwrap();
        if !fresh {
            if !r.next.is_empty() { fault(t!("эта строка стоит после вариантов ответа. Поставьте её выше или начните новый вариант со «*»").into()); }
            if any {
                // Ответ, у которого до сих пор была только стрелка, пометки ещё принимает.
                if r.says.is_empty() && r.cond.is_empty() { (r.cond, r.prompt, r.once, r.random) = (tags.cond, tags.prompt, tags.once, tags.random) }
                else { fault(t!("пометки в скобках ставятся в первой строке ответа").into()) }
            }
        }
        if !rest.is_empty() {
            let (who, mood, words) = voice(rest);
            let who = who.or_else(|| r.who.clone()).or_else(|| last_who.clone());
            match (&r.who, &who) {
                (_, None) => fault(t!("кто это говорит? Начните строку с «Имя:»").into()),
                (Some(a), Some(b)) if !a.eq_ignore_ascii_case(b) => fault(tf!("на одну фразу отвечает кто-то один: {a} или {b}. Начните новый вариант со «*»")),
                _ => {}
            }
            r.says.push(Say { line, mood, text: unesc(words) });
            r.who = r.who.take().or_else(|| who.clone());
            last_who = who;
        }
        if !go.is_empty() { aim(r, &go, &mut fault) }
    }
    (asks, bad)
}
/// Последняя реплика фразы; если её нет — молчаливая.
fn reply(a: &mut Ask, line: Option<usize>) -> usize {
    if a.replies.is_empty() { a.replies.push(Reply { line: a.line.or(line).unwrap_or(0), ..Default::default() }) }
    a.replies.len() - 1
}
fn aim(r: &mut Reply, go: &[&str], fault: &mut dyn FnMut(String)) {
    for g in go {
        let low = g.to_lowercase();
        if g.is_empty() { fault(t!("куда ведёт стрелка? Например: → стадия 20, → назад, → конец").into()) }
        else if low == t!("назад") { r.next.push(Next::Back) }
        else if low == t!("конец") { r.end = true }
        else if let Some(l) = g.strip_prefix('#') { r.next.push(Next::Label(l.trim().into())) }
        else if let Some(n) = low.strip_prefix(t!("стадия ")) { match n.trim().parse::<u16>() { Ok(n) => r.goals.push(Goal::Stage(n as i64)), Err(_) => fault(tf!("«{n}» — не номер стадии")) } }
        else { r.goals.push(Goal::Named(g.to_string())) }
    }
}

// ───── записи → текст ─────

struct Pen<'a> {
    s: &'a Session,
    shelf: &'a Shelf<'a>,
    names: &'a [(i64, String)],
    sp: Speller<'a>,
    out: Talk,
    lines: Vec<String>,
    seen: FxHashSet<Key>,
    /// Темы, на которые ссылаются меткой.
    marked: FxHashSet<Key>,
}
/// Реплика, готовая лечь в текст.
struct Drawn {
    info: Key,
    tags: String,
    says: Vec<String>,
    links: Vec<Key>,
    go: String,
}
impl Pen<'_> {
    fn label(&mut self, t: Key) -> String {
        let n = self.s.row(t).map(|r| r.edid.to_string()).filter(|e| !e.is_empty()).unwrap_or_else(|| self.s.form_id(t));
        if !self.out.labels.iter().any(|x| x.1 == t) { self.out.labels.push((n.clone(), t)) }
        n
    }
    fn who(&mut self, w: Option<Who>) -> String {
        if let Some(x) = self.out.who.iter().find(|x| x.1 == w) { return x.0.clone() }
        let taken = |n: &str, v: &[(String, Option<Who>)]| v.iter().any(|x| x.0.to_lowercase() == n.to_lowercase());
        let n = match w {
            None => t!("Любой").to_string(),
            Some(w) => self.s.voice_names(self.out.quest, w).into_iter().find(|n| !taken(n, &self.out.who)).unwrap_or_else(|| match w { Who::Alias(a) => tf!("Алиас {a}"), Who::Npc(k) => self.s.form_id(k) }),
        };
        self.out.who.push((n.clone(), w));
        n
    }
    fn draw(&mut self, info: Key, up: Option<&[Key]>) -> Drawn {
        let q = self.out.quest;
        let mut d = Drawn { info, tags: String::new(), says: vec![], links: self.s.forms_at(info, "LinkTo"), go: String::new() };
        let (p, terms) = self.sp.terms(info, Some(q));
        let speaker = self.s.speaker_of(p, &terms);
        let mut tag = |t: String| { d.tags += &format!("[{t}] ") };
        let prompt = self.s.text_at(info, "Prompt");
        if !prompt.is_empty() { tag(tf!("фраза: {}", esc(&prompt))) }
        let flags = self.s.int_at(info, "Data2.ResponseFlags").unwrap_or(0);
        if flags & 4 != 0 { tag(t!("один раз").into()) }
        if flags & 2 != 0 { tag(t!("случайно").into()) }
        let rest: Vec<(&str, bool)> = terms.iter().enumerate().filter(|(i, _)| speaker.is_none_or(|s| s.0 != *i)).map(|(_, t)| (t.text.as_str(), t.or)).collect();
        if !rest.is_empty() { tag(tf!("если {}", join_terms(rest))) }
        let shared = self.s.form_of(info, "SharedInfo");
        let mut said = self.s.lines(info);
        if let (Some(k), true) = (shared, said.is_empty()) { said = self.s.lines(k); tag(t!("общая").into()) }
        // Куда ведёт код реплики.
        let mut goals: Vec<i64> = vec![];
        let mut extra = false;
        for e in self.s.fragments(info).unwrap_or_default() {
            let (v, can) = self.s.deeds(info, q, &e, self.shelf);
            if !can { self.out.locked.insert(info); }
            extra |= v.is_empty() && !can;
            for s in v { match s.deed { Deed::Stage(n) => goals.push(n), _ => extra = true } }
        }
        if extra { tag(t!("код").into()) }
        goals.dedup();
        // Один пустой ответ — это молчание: у реплик игры без слов стоит именно он.
        if !(said.len() == 1 && said[0].text.trim().is_empty() && shared.is_none()) {
            let who = if said.is_empty() { String::new() } else { self.who(speaker.map(|s| s.1)) };
            for l in &said {
                let mood = if l.emotion == 0 { String::new() } else { let m = moods().get(l.emotion as usize).copied().unwrap_or("?"); if l.force == FORCE { format!(" ({m})") } else { format!(" ({m} {})", l.force) } };
                d.says.push(format!("{who}{mood}: {}", esc_say(&l.text)).trim().to_string());
            }
        }
        for n in goals {
            let known = self.names.iter().find(|x| x.0 == n).filter(|x| Goal::Named(x.1.clone()) == goal_of(&x.1));
            d.go += &match known { Some(x) => format!("  → {}", x.1), None => tf!("  → стадия {n}") };
        }
        if !d.links.is_empty() && up == Some(&d.links[..]) { d.go += &format!("  → {}", t!("назад")); d.links.clear() }
        if flags & 1 != 0 { d.go += &format!("  → {}", t!("конец")) }
        d
    }
    fn put(&mut self, deep: usize, t: String, b: Bind) {
        self.lines.push(format!("{}{}", " ".repeat(STEP * deep), t.trim()));
        self.out.binds.push(b);
    }
    /// Тема, которой здесь не место: начало другого разговора или чужой квест.
    fn apart(&self, t: Key) -> bool {
        t != self.out.root && (self.s.quest_of(t) != Some(self.out.quest) || self.s.form_of(t, "Branch").is_some_and(|b| self.s.form_of(b, "StartingTopic") == Some(t)))
    }
    fn topic(&mut self, t: Key, deep: usize, up: Option<&[Key]>) {
        self.seen.insert(t);
        let all: Vec<Drawn> = self.s.ordered_infos(t).into_iter().map(|i| self.draw(i, up)).collect();
        let prompt = self.s.text_at(t, "Name");
        let mute = all.len() == 1 && all[0].tags.is_empty() && all[0].says.is_empty();
        let head = up.is_some() || !prompt.is_empty() || mute || all.is_empty();
        if head {
            let mark = if self.marked.contains(&t) { format!("  #{}", self.label(t)) } else { String::new() };
            let go = if mute { all[0].go.clone() } else { String::new() };
            self.put(deep, format!("> {}{mark}{go}", esc(&prompt)), Bind { topic: Some(t), info: mute.then(|| all[0].info), at: None });
        }
        let (deep, many) = (deep + head as usize, all.len() > 1);
        for d in all {
            if !mute {
                let star = if many { "* " } else { "" };
                let b = Bind { topic: None, info: Some(d.info), at: None };
                if d.says.is_empty() { self.put(deep, format!("{star}{}{}", d.tags, d.go), b) }
                let n = d.says.len();
                for (i, s) in d.says.iter().enumerate() {
                    let (a, z) = (if i == 0 { format!("{star}{}", d.tags) } else { String::new() }, if i + 1 == n { d.go.as_str() } else { "" });
                    self.put(deep, format!("{a}{s}{z}"), Bind { at: Some(i), ..b });
                }
            }
            let down = deep + many as usize;
            for &l in &d.links {
                if self.seen.contains(&l) || self.apart(l) {
                    self.marked.insert(l);
                    let n = self.label(l);
                    self.put(down, format!("→ #{n}"), Bind::default());
                } else { self.topic(l, down, Some(&d.links)) }
            }
        }
    }
}
fn goal_of(name: &str) -> Goal {
    let mut r = Reply::default();
    let mut bad = false;
    if name.trim() == name && bare(name, &ARROWS).is_none() && !name.contains(['\\', '\n']) { aim(&mut r, &[name], &mut |_| bad = true) }
    if bad || r.end || !r.next.is_empty() { return Goal::Stage(0) }
    r.goals.pop().unwrap_or(Goal::Stage(0))
}

// ───── старые строки ↔ новые ─────

fn near(a: &str, b: &str) -> f32 {
    let pairs = |t: &str| { let c: Vec<char> = t.to_lowercase().chars().collect(); c.windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>() };
    let (x, mut y) = (pairs(a), pairs(b));
    let all = x.len() + y.len();
    if all == 0 { return 0.0 }
    let hit = x.iter().filter(|p| y.iter().position(|q| q == *p).map(|i| y.swap_remove(i)).is_some()).count();
    2.0 * hit as f32 / all as f32
}
/// Для каждой новой строки — старая, которой она была. Порядок сохраняется, а перенесённое целиком узнаётся по тексту.
pub fn align(old: &[&str], new: &[&str]) -> Vec<Option<usize>> {
    // Звёздочка появляется и исчезает вместе с соседним вариантом, строка от этого другой не становится.
    let norm = |t: &&'_ str| -> String { let t = t.trim(); t.strip_prefix('*').unwrap_or(t).trim().to_string() };
    let (a, b): (Vec<String>, Vec<String>) = (old.iter().map(norm).collect(), new.iter().map(norm).collect());
    let (a, b): (Vec<&str>, Vec<&str>) = (a.iter().map(|t| t.as_str()).collect(), b.iter().map(|t| t.as_str()).collect());
    let mut out = vec![None; b.len()];
    let head = a.iter().zip(&b).take_while(|x| x.0 == x.1).count();
    let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|x| x.0 == x.1).count();
    for i in 0..head { out[i] = Some(i) }
    for i in 0..tail { out[b.len() - 1 - i] = Some(a.len() - 1 - i) }
    let (x, y) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    // shortcut: вставленный целиком лист длиннее двух тысяч строк сопоставляется только по точному тексту, иначе таблица займёт гигабайты
    if !x.is_empty() && !y.is_empty() && x.len() * y.len() <= 4_000_000 {
        let w = y.len() + 1;
        let score = |i: usize, j: usize| if x[i] == y[j] { if x[i].is_empty() { 0.1 } else { 100.0 } } else if row(x[i]) == row(y[j]) && row(x[i]) != Row::Go { 1.0 + 30.0 * near(x[i], y[j]) } else { f32::NEG_INFINITY };
        let mut best = vec![0f32; w * (x.len() + 1)];
        for i in (0..x.len()).rev() { for j in (0..y.len()).rev() { best[i * w + j] = (score(i, j) + best[(i + 1) * w + j + 1]).max(best[(i + 1) * w + j]).max(best[i * w + j + 1]) } }
        let (mut i, mut j) = (0, 0);
        while i < x.len() && j < y.len() {
            let now = best[i * w + j];
            if now == best[(i + 1) * w + j] { i += 1 } else if now == best[i * w + j + 1] { j += 1 } else { out[head + j] = Some(head + i); (i, j) = (i + 1, j + 1) }
        }
    }
    let mut free: FxHashMap<&str, Vec<usize>> = FxHashMap::default();
    let used: FxHashSet<usize> = out.iter().flatten().copied().collect();
    for i in (0..a.len()).rev().filter(|i| !used.contains(i) && !a[*i].is_empty()) { free.entry(a[i]).or_default().push(i) }
    for j in 0..b.len() {
        // Точное совпадение важнее похожего соседа: строку перенесли, а не переписали.
        if out[j].is_none_or(|i| a[i] != b[j]) { if let Some(i) = free.get_mut(b[j]).and_then(Vec::pop) { out[j] = Some(i) } }
    }
    out
}

fn set(p: impl Into<String>, v: i64) -> EOp {
    EOp::Set(p.into(), EVal::Val(Val::Int(v)))
}
fn word(p: impl Into<String>, v: &str) -> EOp {
    EOp::Set(p.into(), EVal::Val(Val::Str(v.into())))
}

impl Session {
    /// Кто ведёт этот разговор: первый, кого называют условия его реплик.
    pub fn talk_speaker(&self, quest: Key, root: Key) -> Option<Who> {
        let mut sp = Speller::new(self);
        self.talk_infos(root).into_iter().find_map(|(_, i)| { let (p, t) = sp.terms(i, Some(quest)); self.speaker_of(p, &t).map(|x| x.1) })
    }
    /// Начала разговоров квеста: начальные темы веток, затем темы, до которых по связям не дойти.
    pub fn talk_roots(&self, parts: &crate::quest::Parts) -> Vec<(Key, Option<Key>)> {
        let mut out: Vec<(Key, Option<Key>)> = parts.branches.iter().filter_map(|&b| Some((self.form_of(b, "StartingTopic")?, Some(b)))).collect();
        let mut seen: FxHashSet<Key> = out.iter().map(|x| x.0).collect();
        let all: FxHashSet<Key> = parts.topics.iter().copied().collect();
        let links: FxHashMap<Key, Vec<Key>> = parts.topics.iter().map(|&t| (t, self.ordered_infos(t).into_iter().flat_map(|i| self.forms_at(i, "LinkTo")).filter(|k| all.contains(k)).collect())).collect();
        let into: FxHashSet<Key> = links.iter().flat_map(|(t, l)| l.iter().filter(move |x| *x != t)).copied().collect();
        let spread = |seen: &mut FxHashSet<Key>, from: Vec<Key>| { let mut q = from; while let Some(k) = q.pop() { for &n in links.get(&k).into_iter().flatten() { if seen.insert(n) { q.push(n) } } } };
        spread(&mut seen, out.iter().map(|x| x.0).collect());
        // Сначала темы без входящих связей, потом замкнутые круги.
        for ring in [false, true] {
            for &t in &parts.topics {
                if !seen.contains(&t) && (ring || !into.contains(&t)) { seen.insert(t); out.push((t, None)); spread(&mut seen, vec![t]) }
            }
        }
        out
    }
    /// Разговор от темы `root` текстом. `names` — имена стадий.
    pub fn talk_text(&self, quest: Key, root: Key, names: &[(i64, String)], shelf: &Shelf) -> Talk {
        let mut pen = Pen { s: self, shelf, names, sp: self.speller(names), out: Talk { quest, root, names: names.to_vec(), ..Default::default() }, lines: vec![], seen: Default::default(), marked: Default::default() };
        // Первый проход узнаёт, на какие темы ссылаются меткой: сама метка стоит раньше ссылки.
        pen.topic(root, 0, None);
        if !pen.marked.is_empty() {
            (pen.lines, pen.out.binds, pen.seen) = (vec![], vec![], Default::default());
            pen.topic(root, 0, None);
        }
        pen.out.text = pen.lines.join("\n");
        pen.out
    }
    fn speller(&self, names: &[(i64, String)]) -> Speller<'_> {
        let mut sp = Speller::new(self);
        sp.stages = names.to_vec();
        sp
    }
    /// Как назвать говорящего в тексте, от лучшего к запасному: имя человека, EditorID, имя алиаса. Имя со знаками разметки не годится.
    pub(crate) fn voice_names(&self, q: Key, w: Who) -> Vec<String> {
        let fine = |n: &String| !n.trim().is_empty() && n.trim() == n && !n.contains([':', '(', '[', '>', '*', '→', '\\', '\n']) && !n.starts_with("->") && n.to_lowercase() != t!("Любой").to_lowercase();
        let own = |k: Key| self.row(k).map_or(vec![], |r| vec![r.name.to_string(), r.edid.to_string()]);
        match w {
            Who::Npc(k) => own(k),
            Who::Alias(a) => self.role_of(q, a).map_or(vec![], |k| if self.sig_of(k) == Some(*b"NPC_") { own(k) } else { self.placed(k).and_then(|p| p.base).map_or(vec![], own) }).into_iter().chain(self.aliases(q).into_iter().find(|x| x.0 == a).map(|x| x.1)).collect(),
        }.into_iter().filter(fine).collect()
    }
    fn speaker(&self, old: &Talk, name: &str) -> Result<Option<Who>> {
        let low = name.to_lowercase();
        if low == t!("Любой").to_lowercase() { return Ok(None) }
        if let Some(x) = old.who.iter().find(|x| x.0.to_lowercase() == low) { return Ok(x.1) }
        if let Some(a) = self.aliases(old.quest).into_iter().find(|a| !a.2 && a.1.to_lowercase() == low) { return Ok(Some(Who::Alias(a.0))) }
        if let Some(r) = self.rows.iter().find(|r| r.alive && r.sig == *b"NPC_" && r.edid.eq_ignore_ascii_case(name)) { return Ok(Some(Who::Npc(r.key))) }
        let v: Vec<Key> = self.rows.iter().filter(|r| r.alive && r.sig == *b"NPC_" && r.name.to_lowercase() == low).map(|r| r.key).collect();
        match v[..] {
            [k] => Ok(Some(Who::Npc(k))),
            [] => bail!(tf!("говорящего «{name}» нет. Напишите имя NPC или его EditorID")),
            _ => bail!(tf!("NPC с именем «{name}» несколько: напишите EditorID")),
        }
    }
    /// Что мешает записать этот текст. Пусто — можно.
    pub fn check_talk(&self, old: &Talk, new: &str) -> Vec<Fault> {
        let (asks, mut bad) = parse(new);
        let same: FxHashSet<&str> = old.text.lines().map(str::trim).collect();
        let lines: Vec<&str> = new.lines().map(str::trim).collect();
        // Имя из «→ имя» станет стадией вместе с этой правкой: в условиях его уже можно назвать.
        let mut names = old.names.clone();
        for g in asks.iter().flat_map(|a| &a.replies).flat_map(|r| &r.goals) { if let Goal::Named(n) = g { names.push((0, n.clone())) } }
        let labels: Vec<&String> = asks.iter().filter_map(|a| a.label.as_ref()).collect();
        for a in &asks {
            if let Some(l) = &a.label { if labels.iter().filter(|x| x.eq_ignore_ascii_case(l)).count() > 1 { bad.push(Fault { line: a.line.unwrap_or(0), text: tf!("метка «#{l}» стоит дважды") }) } }
            for r in &a.replies {
                // Прежняя строка верна уже потому, что получена из записи.
                let kept = lines.get(r.line).is_some_and(|l| same.contains(l));
                if !kept {
                    if let Some(Err(e)) = r.who.as_ref().map(|w| self.speaker(old, w)) { bad.push(Fault { line: r.says.first().map_or(r.line, |s| s.line), text: format!("{e:#}") }) }
                    if !r.cond.is_empty() { if let Err(e) = self.plan_asks(old.root, Some(old.quest), &self.known_terms(old, &r.cond), None, &r.cond, &names) { bad.push(Fault { line: r.line, text: format!("{e:#}") }) } }
                }
                for n in &r.next {
                    match n {
                        Next::Label(l) if self.label_key(old, &asks, l).is_none() => bad.push(Fault { line: r.says.last().map_or(r.line, |s| s.line), text: tf!("метки «#{l}» нет: поставьте её в конце фразы игрока или укажите EditorID темы") }),
                        Next::Back if a.up.is_none() => bad.push(Fault { line: r.says.last().map_or(r.line, |s| s.line), text: t!("назад идти некуда: это начало разговора").into() }),
                        _ => {}
                    }
                }
            }
        }
        bad.sort_by_key(|f| f.line);
        bad.dedup();
        bad
    }
    /// Условия, которые уже есть в разговоре: их текст принимается, даже если такое условие не набрать руками.
    fn known_terms(&self, old: &Talk, cond: &str) -> Vec<crate::asks::Term> {
        let mut sp = self.speller(&old.names);
        let want: FxHashSet<String> = crate::asks::split_terms(cond).into_iter().map(|x| x.0).collect();
        let mut infos: Vec<Key> = old.binds.iter().filter_map(|b| b.info).collect();
        infos.dedup();
        // Байты годятся только из своего плагина: в чужом другая нумерация.
        infos.into_iter().map(|i| sp.terms(i, Some(old.quest))).filter(|x| x.0 == self.active.idx).flat_map(|x| x.1).filter(|t| want.contains(&t.text)).collect()
    }
    fn label_key(&self, old: &Talk, asks: &[Ask], l: &str) -> Option<std::result::Result<usize, Key>> {
        if let Some(i) = asks.iter().position(|a| a.label.as_ref().is_some_and(|x| x.eq_ignore_ascii_case(l))) { return Some(Ok(i)) }
        old.labels.iter().find(|x| x.0.eq_ignore_ascii_case(l)).map(|x| x.1).or_else(|| self.resolve(l).ok().filter(|k| self.sig_of(*k) == Some(*b"DIAL"))).map(Err)
    }

    /// Записать изменённый разговор. `old` — то, что показывали, `new` — то, что стало.
    pub fn set_talk(&mut self, old: &Talk, new: &str, names: &[(i64, String)], shelf: &mut Shelf) -> Result<Written> {
        self.txn(tf!("Разговор {}", self.topic_title(old.root)), None, |s| s.put_talk(old, new, names, shelf))
    }
    pub(crate) fn put_talk(&mut self, old: &Talk, new: &str, names: &[(i64, String)], shelf: &mut Shelf) -> Result<Written> {
        if let Some(f) = self.check_talk(old, new).first() { bail!(tf!("строка {}: {}", f.line + 1, f.text)) }
        let (was, _) = parse(&old.text);
        let (mut asks, _) = parse(new);
        ensure!(!asks.is_empty(), t!("разговор пуст. Чтобы убрать его совсем, удалите ветку"));
        let from = align(&old.text.lines().collect::<Vec<_>>(), &new.lines().collect::<Vec<_>>());
        let bind = |line: usize| from.get(line).copied().flatten().map(|i| old.binds[i]).unwrap_or_default();
        // Прежние фразы и реплики по записям.
        let was_topic: FxHashMap<Key, &Ask> = was.iter().filter_map(|a| Some((a.line.map_or(Some(old.root), |l| old.binds[l].topic)?, a))).collect();
        let was_info: FxHashMap<Key, &Reply> = was.iter().flat_map(|a| &a.replies).filter_map(|r| Some((old.binds[r.line].info?, r))).collect();
        let mut done = Written::default();

        // Кто есть кто: фраза — тема, ответ — реплика.
        let mut taken: FxHashSet<Key> = [old.root].into_iter().collect();
        let mut topics: Vec<Option<Key>> = asks.iter().enumerate().map(|(i, a)| if i == 0 { Some(old.root) } else { bind(a.line?).topic.filter(|k| taken.insert(*k)) }).collect();
        // У фразы без ответов реплика всё равно есть: без неё игра фразу не покажет.
        for a in &mut asks { if a.replies.is_empty() { reply(a, None); } }
        let mut infos: Vec<Vec<Option<Key>>> = vec![];
        for a in &asks {
            infos.push(a.replies.iter().map(|r| std::iter::once(r.line).chain(r.says.iter().map(|s| s.line)).filter_map(|l| bind(l).info).find(|k| taken.insert(*k))).collect());
        }
        for (i, a) in asks.iter().enumerate() {
            for (j, _) in a.replies.iter().enumerate() {
                if infos[i][j].is_some() { continue }
                // Фраза была без слов, а теперь с ними, или наоборот: реплика та же.
                let spare = topics[i].and_then(|t| was_topic.get(&t)).filter(|w| w.replies.len() == 1 || a.replies.len() == 1 && a.replies[0].says.is_empty()).and_then(|w| old.binds[w.replies.first()?.line].info)
                    .or_else(|| topics[i].filter(|t| was_topic.get(t).is_some_and(|w| w.replies.is_empty())).and_then(|t| self.ordered_infos(t).first().copied()));
                infos[i][j] = spare.filter(|k| taken.insert(*k));
            }
        }

        // Новые стадии по именам.
        let mut known: Vec<(i64, String)> = names.to_vec();
        for g in asks.iter().flat_map(|a| &a.replies).flat_map(|r| &r.goals) {
            if let Goal::Named(n) = g {
                if !known.iter().any(|x| x.1.to_lowercase() == n.to_lowercase()) {
                    let at = self.new_stage_in(old.quest)?;
                    known.push((at, n.clone()));
                    done.stages.push((at, n.clone()));
                }
            }
        }
        let number = |g: &Goal, v: &[(i64, String)]| match g { Goal::Stage(n) => *n, Goal::Named(n) => v.iter().find(|x| x.1.to_lowercase() == n.to_lowercase()).map_or(0, |x| x.0) };

        // Темы и реплики, которых не было.
        let branch = self.form_of(old.root, "Branch");
        let base = branch.unwrap_or(old.quest);
        let base = self.edid_now(base);
        let mut fresh: Vec<String> = vec![];
        for i in 0..asks.len() {
            if topics[i].is_some() { continue }
            let fits = |s: &Session, n: &str| s.check_edid(n).is_ok() && !s.edid_taken(n) && !fresh.iter().any(|f| f.eq_ignore_ascii_case(n));
            let own = asks[i].label.clone().filter(|l| fits(self, l));
            let name = own.unwrap_or_else(|| (1..).map(|n| format!("{base}Topic{n:02}")).find(|n| fits(self, n)).unwrap());
            let t = self.create_in(*b"DIAL", &name, None)?;
            fresh.push(name);
            let mut ops = vec![EOp::Add("Name".into()), word("Name", &asks[i].text), EOp::Set("Quest".into(), EVal::Form(Some(old.quest)))];
            if let Some(b) = branch { ops.push(EOp::Set("Branch".into(), EVal::Form(Some(b)))) }
            self.apply_ops(t, &ops)?;
            topics[i] = Some(t);
            done.added += 1;
        }
        let topics: Vec<Key> = topics.into_iter().flatten().collect();
        let mut born: FxHashSet<Key> = Default::default();
        for i in 0..asks.len() {
            for j in 0..infos[i].len() {
                let k = match infos[i][j] {
                    Some(k) => { if self.parent(k).is_some_and(|p| p.0 != topics[i]) { self.rehome(k, topics[i])? } k }
                    None => { let k = self.create_info_in(topics[i])?; born.insert(k); done.added += 1; k }
                };
                infos[i][j] = Some(k);
            }
        }
        let infos: Vec<Vec<Key>> = infos.into_iter().map(|v| v.into_iter().flatten().collect()).collect();

        // Связи: прежние сравниваются со связями записи, а не со словами — «назад» и метка могут значить то же самое.
        let mut links: Vec<Vec<Vec<Key>>> = asks.iter().map(|a| vec![vec![]; a.replies.len()]).collect();
        for i in 0..asks.len() {
            for j in 0..asks[i].replies.len() {
                let mut v = vec![];
                for n in &asks[i].replies[j].next {
                    match n {
                        Next::Topic(t) => v.push(topics[*t]),
                        Next::Label(l) => v.push(match self.label_key(old, &asks, l).context(t!("тема не найдена"))? { Ok(t) => topics[t], Err(k) => k }),
                        // Фразы стоят в тексте раньше своих ответов, поэтому список уже собран.
                        Next::Back => if let Some((a, r)) = asks[i].up { v.extend(links[a][r].iter().copied()) },
                    }
                }
                let mut seen = FxHashSet::default();
                v.retain(|k| seen.insert(*k));
                links[i][j] = v;
            }
        }
        // «Назад» внутри самого списка ссылается на варианты, которые идут позже него: дособираем.
        for i in 0..asks.len() { for j in 0..asks[i].replies.len() {
            if asks[i].replies[j].next == [Next::Back] { if let Some((a, r)) = asks[i].up { links[i][j] = links[a][r].clone() } }
        } }

        for (i, a) in asks.iter().enumerate() {
            let t = topics[i];
            if let Some(w) = was_topic.get(&t) { if w.text != a.text && (a.line.is_some() || w.line.is_some()) { self.apply_ops(t, &[word("Name", &a.text)])? } }
            else if a.label.is_none() && i == 0 && !a.text.is_empty() { self.apply_ops(t, &[word("Name", &a.text)])? }
            for (j, r) in a.replies.iter().enumerate() {
                let k = infos[i][j];
                let w = was_info.get(&k).copied();
                self.put_reply(old, k, w, r, born.contains(&k), &|l| bind(l), &known)?;
                if self.forms_at(k, "LinkTo") != links[i][j] { self.put_links(k, &links[i][j])? }
                let goals: Vec<i64> = r.goals.iter().map(|g| number(g, &known)).collect();
                let had: Vec<i64> = w.map_or(vec![], |w| w.goals.iter().map(|g| number(g, names)).collect());
                if goals != had { self.put_goals(old.quest, k, &had, &goals, shelf)? }
            }
        }
        // Чего в новом тексте нет.
        let gone: Vec<Key> = was_info.keys().copied().filter(|k| !taken.contains(k)).collect();
        for k in &gone { ensure!(key_plugin(*k) == self.active.idx, tf!("{}: реплику чужого плагина из разговора не убрать", self.describe_nested(*k))) }
        let lost: Vec<Key> = was_topic.keys().copied().filter(|k| !taken.contains(k) && key_plugin(*k) == self.active.idx).collect();
        // Тема, на которую ведут из другого разговора, остаётся.
        let (dead, held): (Vec<Key>, Vec<Key>) = lost.into_iter().partition(|t| self.active_refs(*t).into_iter().all(|k| gone.contains(&k)));
        let gone: Vec<Key> = gone.into_iter().filter(|k| !self.parent(*k).is_some_and(|p| held.contains(&p.0))).chain(dead).collect();
        if !gone.is_empty() { done.removed = gone.len(); self.remove_in(&gone)?; }
        for (i, v) in infos.iter().enumerate() { self.put_order(topics[i], v)? }
        Ok(done)
    }

    #[allow(clippy::too_many_arguments)]
    fn put_reply(&mut self, old: &Talk, k: Key, was: Option<&Reply>, r: &Reply, born: bool, bind: &dyn Fn(usize) -> Bind, names: &[(i64, String)]) -> Result<()> {
        let blank = Reply::default();
        let w = was.unwrap_or(&blank);
        let at = |line: usize, e: anyhow::Error| e.context(tf!("строка {}", line + 1));
        if w.shared {
            let same = |a: &[Say], b: &[Say]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a.mood, &a.text) == (b.mood, &b.text));
            ensure!(same(&w.says, &r.says), tf!("строка {}: этот ответ общий для нескольких реплик, правьте его в записи общей реплики", r.line + 1));
        }
        // Молчаливой реплике говорящий не нужен, но прежнего не отнимаем.
        let who = if r.who.is_none() && r.says.is_empty() { w.who.clone() } else { r.who.clone() };
        if born || w.cond != r.cond || w.who != who {
            let (p, terms) = self.speller(&old.names).terms(k, Some(old.quest));
            let speaker = match &who { Some(n) => self.speaker(old, n).map_err(|e| at(r.line, e))?, None => self.speaker_of(p, &terms).map(|x| x.1) };
            let mut plan = self.plan_asks(k, Some(old.quest), &terms, speaker, &r.cond, names);
            if plan.is_err() {
                // Условие скопировали из соседней строки: берём его байтами оттуда.
                let extra = self.known_terms(old, &r.cond);
                plan = self.borrow_asks(k, old, &terms, &extra, speaker, &r.cond, names);
            }
            let plan = plan.map_err(|e| at(r.line, e))?;
            self.put_asks(k, &plan)?;
        }
        if w.prompt != r.prompt { self.apply_ops(k, &[if r.prompt.is_empty() { EOp::Remove("Prompt".into()) } else { word("Prompt", &r.prompt) }])? }
        let mask = |r: &Reply| r.end as i64 | (r.random as i64) << 1 | (r.once as i64) << 2;
        if mask(w) != mask(r) {
            let now = self.int_at(k, "Data2.ResponseFlags");
            let mut ops = if now.is_none() { vec![EOp::Add("Data2".into())] } else { vec![] };
            ops.push(set("Data2.ResponseFlags", now.unwrap_or(0) & !7 | mask(r)));
            self.apply_ops(k, &ops)?;
        }
        if !w.shared && (born || w.says.iter().map(|s| (s.mood, &s.text)).ne(r.says.iter().map(|s| (s.mood, &s.text)))) { self.put_says(k, w, r, bind)? }
        Ok(())
    }
    /// Ответы реплики. Номер ответа — его имя в озвучке: прежние номера не меняются, новый берётся следующим, как в CK.
    fn put_says(&mut self, k: Key, w: &Reply, r: &Reply, bind: &dyn Fn(usize) -> Bind) -> Result<()> {
        let have = self.lines(k);
        let mut free: Vec<bool> = vec![true; have.len()];
        let mut from: Vec<Option<usize>> = r.says.iter().map(|s| { let b = bind(s.line); b.at.filter(|i| b.info == Some(k) && *i < free.len() && std::mem::take(&mut free[*i])) }).collect();
        // Молчание — это один пустой ответ: первые слова занимают его.
        if w.says.is_empty() && have.len() == 1 && from.iter().all(Option::is_none) { if let Some(x) = from.first_mut() { *x = Some(0); free[0] = false } }
        if r.says.is_empty() {
            let mut ops: Vec<EOp> = (1..have.len()).rev().map(|i| EOp::Remove(format!("Responses[{i}]"))).collect();
            if !have.is_empty() { ops.push(word("Responses[0].ResponseText", "")) }
            return self.apply_ops(k, &ops);
        }
        let mut next = have.iter().map(|l| l.number).max().unwrap_or(0) + 1;
        let mut now: Vec<Option<usize>> = (0..have.len()).map(Some).collect();
        for i in (0..have.len()).rev().filter(|i| free[*i]) { self.apply_ops(k, &[EOp::Remove(format!("Responses[{i}]"))])?; now.remove(i); }
        for (to, (s, src)) in r.says.iter().zip(&from).enumerate() {
            let at = match src.and_then(|i| now.iter().position(|x| *x == Some(i))) {
                Some(a) => a,
                None => {
                    let n = now.len();
                    let f = |x: &str| format!("Responses[{n}].{x}");
                    self.apply_ops(k, &[EOp::Add("Responses".into()), EOp::Add(f("ResponseText")), EOp::Add(f("ScriptNotes")), EOp::Add(f("Edits")), set(f("ResponseData.ResponseNumber"), next), set(f("ResponseData.EmotionValue"), FORCE)])?;
                    next += 1;
                    now.push(None);
                    n
                }
            };
            if at != to { self.apply_ops(k, &[EOp::Move(format!("Responses[{at}]"), to)])?; let x = now.remove(at); now.insert(to, x); }
            let was = src.and_then(|i| w.says.get(i));
            let mut ops = vec![];
            if was.is_none_or(|w| w.text != s.text) { ops.push(word(format!("Responses[{to}].ResponseText"), &s.text)) }
            if was.map_or(s.mood.is_some(), |w| w.mood != s.mood) {
                let (kind, force) = s.mood.unwrap_or((0, FORCE));
                ops.extend([set(format!("Responses[{to}].ResponseData.EmotionType"), kind), set(format!("Responses[{to}].ResponseData.EmotionValue"), force)]);
            }
            if !ops.is_empty() { self.apply_ops(k, &ops)? }
        }
        Ok(())
    }
    pub(crate) fn put_links(&mut self, k: Key, to: &[Key]) -> Result<()> {
        let n = find(&self.decode_winner(k)?.1.nodes, "LinkTo").map_or(0, |n| n.children.len());
        let mut ops: Vec<EOp> = (to.len()..n).rev().map(|i| EOp::Remove(format!("LinkTo[{i}]"))).collect();
        for (i, t) in to.iter().enumerate() {
            if i >= n { ops.push(EOp::Add("LinkTo".into())) }
            ops.push(EOp::Set(format!("LinkTo[{i}]"), EVal::Form(Some(*t))));
        }
        self.apply_ops(k, &ops)
    }
    /// Переходы на стадии в коде реплики: лишние уходят, новые встают в конец реплики, остальной код цел.
    pub(crate) fn put_goals(&mut self, quest: Key, k: Key, had: &[i64], want: &[i64], shelf: &mut Shelf) -> Result<()> {
        let gone: Vec<i64> = had.iter().copied().filter(|n| !want.contains(n)).collect();
        let new: Vec<i64> = want.iter().copied().filter(|n| !had.contains(n)).collect();
        if !gone.is_empty() {
            for e in self.fragments(k)? {
                self.weave_deeds(k, quest, e.slot, shelf, &|v| v.retain(|s| !matches!(s.deed, Deed::Stage(n) if gone.contains(&n))))?;
            }
        }
        if !new.is_empty() { self.weave_deeds(k, quest, Slot::End, shelf, &|v| v.extend(new.iter().map(|n| Step::new(Deed::Stage(*n)))))? }
        Ok(())
    }
    fn put_order(&mut self, topic: Key, want: &[Key]) -> Result<()> {
        for i in 0..want.len() {
            if self.ordered_infos(topic).get(i) == Some(&want[i]) { continue }
            self.seat_info(want[i], i.checked_sub(1).map(|i| want[i]))?;
        }
        ensure!(self.ordered_infos(topic) == want, t!("порядок задать не удалось: часть реплик принадлежит разным плагинам"));
        Ok(())
    }
    /// Новая стадия с одной пустой записью журнала. Номер — следующий десяток.
    pub(crate) fn new_stage_in(&mut self, q: Key) -> Result<i64> {
        let have: Vec<i64> = self.stage_names(q).into_iter().map(|x| x.0).collect();
        let n = have.iter().max().map_or(10, |m| (m / 10 + 1) * 10);
        ensure!(n <= u16::MAX as i64, t!("номера стадий кончились"));
        let i = have.len();
        self.apply_ops(q, &[EOp::Add("Stages".into()), set(format!("Stages[{i}].StageIndex.StageIndex"), n), EOp::Add(format!("Stages[{i}].LogEntries"))])?;
        Ok(n)
    }
}
