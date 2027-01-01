//! Квест схемой: узлы и верёвочки, построенные из записей. В CK то же самое разложено по стадиям, алиасам, реплике и скриптам.
//!
//! У игры нет сигнала, который ходит по схеме, зато у квеста можно отметить много стадий. Поэтому «узел пройден» — это «стадия
//! пройдена», а верёвочка — одно из трёх: условие `GetStageDone`, свойство готового скрипта игры или `SetStage` в коде.
//! Своего у схемы ничего нет: квест открывается в CK и работает без ForgeKit.
use crate::asks::{Asked, Par, Want, Who, GET_STAGE, STAGE_DONE};
use crate::conds::Speller;
use crate::deeds::{Deed, Shelf, Step};
use crate::fragments::Slot;
use crate::quest::Parts;
use crate::session::{key_plugin, EOp, EVal, Key, Refs, Session};
use crate::tree::{child_path, find, Node as Field, Val};
use anyhow::{bail, ensure, Context, Result};
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::BTreeSet;

/// Место на схеме. По нему узел узнают после правки и в файле расположения.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Spot {
    Start,
    Stage(i64),
    /// Разговор: его первая тема.
    Talk(Key),
    /// Скрипт на алиасе ждёт события: номер алиаса и имя скрипта.
    Wait(i64, String),
    Scene(Key),
    /// Остальное, что меняет стадии: скрипт самого квеста, предмет или триггер в мире, пакет ИИ.
    Other(Key, String),
}
/// Чего ждёт узел «Ждать». Номера — как у готового скрипта игры `defaultsetStageAliasScript`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Used,
    Dead,
    Hit,
    Entered,
    Equipped,
    Fight,
    Near,
    Taken,
    Given,
    Opened,
    Read,
    Down,
}
impl Cause {
    pub const ALL: [Cause; 12] = [Cause::Taken, Cause::Given, Cause::Used, Cause::Read, Cause::Dead, Cause::Entered, Cause::Hit, Cause::Equipped, Cause::Opened, Cause::Fight, Cause::Near, Cause::Down];
    pub fn no(self) -> i64 {
        use Cause::*;
        match self { Used => 0, Dead => 1, Hit => 2, Entered => 3, Equipped => 4, Fight => 5, Near => 6, Taken => 7, Given => 8, Opened => 9, Read => 10, Down => 11 }
    }
    pub fn title(self) -> &'static str {
        use Cause::*;
        match self {
            Used => t!("Игрок использовал"), Dead => t!("Убит"), Hit => t!("Игрок ударил"), Entered => t!("Игрок вошёл в триггер"), Equipped => t!("Игрок надел"), Fight => t!("Вступил в бой с игроком"),
            Near => t!("Ячейка загружена"), Taken => t!("Игрок взял"), Given => t!("Игрок отдал или выложил"), Opened => t!("Открыто"), Read => t!("Игрок прочёл"), Down => t!("Упал на колено"),
        }
    }
}
const WAITER: &str = "defaultsetStageAliasScript";
/// Готовые скрипты игры с одним событием: на схеме это тоже «Ждать».
const READY: [(&str, Cause); 10] = [
    ("defaultsetstageonplayeracquire", Cause::Taken), ("defaultsetstageonplayeracquireitem", Cause::Taken), ("defaultsetstageondeathrefalias", Cause::Dead), ("defaultaliasondeathscript", Cause::Dead), ("defaultsetstageondeath", Cause::Dead),
    ("defaultsetstageactrefaliasscript", Cause::Used), ("defaultsetstageonclosebook", Cause::Read), ("defaultonreadsetqueststage", Cause::Read), ("defaultsetstageonhitaliasscript", Cause::Hit), ("defaultsetstagetrigscript", Cause::Entered),
];

/// Что можно поставить на схему.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum New {
    Step,
    Fork,
    /// Успех или провал.
    End(bool),
    Talk,
    Wait(Cause),
    Scene,
}

/// Запасные скрипты игры на случай, когда общий на этом персонаже уже занят. Взяты те, что проверяют `GetStageDone`, как и общий:
/// остальные смотрят на последнюю стадию и сбились бы, когда ветви идут одновременно.
type Waiter = (&'static str, &'static str, &'static str, Option<&'static str>);
const SPARE: [(Cause, Waiter); 4] = [
    (Cause::Taken, ("defaultSetStageOnPlayerAcquire", "StageToSet", "preReqStage", None)), (Cause::Dead, ("defaultSetStageOnDeathRefAlias", "StageToSet", "preReqStage", Some("myQST"))),
    (Cause::Used, ("defaultSetStageActRefAliasScript", "stage", "prereqStageOPT", Some("myQuest"))), (Cause::Hit, ("defaultsetStageOnHitAliasScript", "stage", "prereqStageOPT", None)),
];

#[derive(Clone, Debug, PartialEq)]
pub enum How {
    /// Стадия, с которой квест начинается.
    First,
    /// Код стадии: который по счёту шаг и какая ветвь развилки (0 — без условия, 1 — да, 2 — нет).
    Goes(usize, u8),
    /// Условие на первые реплики разговора. Без стадии — разговор доступен всегда.
    Opens,
    /// Реплика ставит стадию.
    Says(Key),
    /// Стадия начинает сцену.
    Begins(usize),
    /// Код сцены или пакета.
    Ends(Key),
    /// Готовый скрипт ждёт, пока эта стадия не пройдена.
    After,
    /// Скрипт ставит стадию.
    Then,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Wire {
    pub from: Spot,
    pub to: Spot,
    pub how: How,
    /// Что стоит на верёвочке: слова игрока или условие.
    pub label: String,
}
/// Выход разговора: ответ, на котором разговор кончается или меняет квест.
#[derive(Clone, Debug, PartialEq)]
pub struct Exit {
    pub info: Key,
    pub text: String,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    pub spot: Option<Spot>,
    /// Кто или что: NPC, предмет, сцена, скрипт.
    pub title: String,
    pub log: String,
    pub steps: Vec<Step>,
    /// Код виден, но без исходника его не изменить.
    pub locked: bool,
    /// Квест кончается здесь: успехом или провалом.
    pub end: Option<bool>,
    pub cause: Option<Cause>,
    pub exits: Vec<Exit>,
    /// Место стадии в списке записи.
    pub at: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Start,
    Talk,
    Wait,
    Fork,
    Step,
    Scene,
    Code,
    End,
    AsIs,
}
impl Node {
    pub fn spot(&self) -> &Spot {
        self.spot.as_ref().unwrap_or(&Spot::Start)
    }
    pub fn kind(&self) -> Kind {
        match self.spot() {
            Spot::Start => Kind::Start,
            Spot::Talk(_) => Kind::Talk,
            Spot::Wait(..) => if self.cause.is_some() { Kind::Wait } else { Kind::AsIs },
            Spot::Scene(_) => Kind::Scene,
            Spot::Other(..) => Kind::AsIs,
            Spot::Stage(_) if self.end.is_some() => Kind::End,
            Spot::Stage(_) => match &self.steps[..] {
                [s] if matches!(s.deed, Deed::Fork(..)) => Kind::Fork,
                v if !v.is_empty() && v.iter().all(|s| matches!(s.deed, Deed::Code(_))) => Kind::Code,
                _ => Kind::Step,
            },
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plot {
    pub nodes: Vec<Node>,
    pub wires: Vec<Wire>,
    /// Цели: номер и текст.
    pub goals: Vec<(i64, String)>,
    /// Темы вне веток: приветствия, реплики сцен и боя. На схему не ложатся.
    pub loose: usize,
}
impl Plot {
    pub fn node(&self, s: &Spot) -> Option<&Node> {
        self.nodes.iter().find(|n| n.spot() == s)
    }
}
/// Замечание к узлу.
#[derive(Clone, Debug, PartialEq)]
pub struct Trouble {
    pub spot: Spot,
    pub text: String,
    /// Стадия, после которой разговор стоит закрыть: это программа умеет сама.
    pub close: Option<i64>,
}

fn whole(n: &Field, k: &str) -> Option<i64> {
    match find(&n.children, k)?.val()? { Val::Int(i) => Some(*i), _ => None }
}
/// Число в свойстве скрипта по одному из имён.
fn number(script: &Field, names: &[&str]) -> Option<(String, i64)> {
    script.children.iter().find(|p| names.iter().any(|n| p.label.eq_ignore_ascii_case(n))).and_then(|p| match p.val() { Some(Val::Int(i)) => Some((p.label.to_string(), *i)), _ => None })
}
const TO: [&str; 5] = ["stage", "StageToSet", "StageToSetOnDeath", "myStage", "resultStage1"];
const AFTER: [&str; 5] = ["prereqStageOPT", "preReqStage", "PrerequisiteStage", "MinStageToCheck", "prereqStage1"];

fn set(p: impl Into<String>, v: i64) -> EOp {
    EOp::Set(p.into(), EVal::Val(Val::Int(v)))
}
fn word(p: impl Into<String>, v: &str) -> EOp {
    EOp::Set(p.into(), EVal::Val(Val::Str(v.into())))
}
/// Что говорят свойства скрипта: какого события он ждёт, после какой стадии и какую ставит.
fn told_by(s: &Field) -> (Option<Cause>, Option<i64>, Option<i64>) {
    let low = s.label.to_lowercase();
    let general = low == WAITER.to_lowercase() || low == "defaultsetstagerefscript" || low == "defaultsetstageactorrefscript";
    // Свойство, которого нет, — значение из самого скрипта: событие 0.
    let cause = if general { let n = number(s, &["TriggerType"]).map_or(0, |x| x.1); Cause::ALL.into_iter().find(|c| c.no() == n) } else { READY.iter().find(|r| r.0 == low).map(|r| r.1) };
    (cause, number(s, &AFTER).map(|x| x.1), number(s, &TO).map(|x| x.1))
}
/// Скрипт на алиасе: номер алиаса, путь в записи и сам узел.
type Hung<'a> = (i64, String, &'a Field);
fn hung(nodes: &[Field]) -> Vec<Hung<'_>> {
    let mut out = vec![];
    for top in nodes.iter().filter(|n| n.key == "Scripts") {
        for (i, a) in top.children.iter().enumerate().filter(|x| x.1.key == "AliasScripts") {
            let at = child_path("Scripts", top, i, a);
            let Some(id) = whole(a, "Alias") else { continue };
            for (j, l) in a.children.iter().enumerate().filter(|x| x.1.key == "Scripts") {
                let list = child_path(&at, a, j, l);
                for (n, s) in l.children.iter().enumerate().filter(|x| x.1.key == "Script") { out.push((id, child_path(&list, l, n, s), s)) }
            }
        }
    }
    out
}

impl Session {
    /// Реплики разговора: от первой темы по связям, не заходя в начала других веток.
    pub fn talk_infos(&self, root: Key) -> Vec<(Key, Key)> {
        let (quest, mut seen, mut queue, mut out) = (self.quest_of(root), FxHashSet::from_iter([root]), std::collections::VecDeque::from([root]), vec![]);
        while let Some(t) = queue.pop_front() {
            for i in self.ordered_infos(t) {
                out.push((t, i));
                for n in self.forms_at(i, "LinkTo") {
                    let apart = self.quest_of(n) != quest || self.form_of(n, "Branch").is_some_and(|b| self.form_of(b, "StartingTopic") == Some(n));
                    if !apart && seen.insert(n) { queue.push_back(n) }
                }
            }
        }
        out
    }
    fn who_name(&self, q: Key, w: Who) -> String {
        self.voice_names(q, w).into_iter().next().unwrap_or_else(|| match w { Who::Npc(k) => self.form_id(k), Who::Alias(a) => tf!("Алиас {a}") })
    }
    /// Кто или что стоит за алиасом, если это названо прямо: NPC, объект мира или создаваемый предмет.
    pub fn role_of(&self, q: Key, alias: i64) -> Option<Key> {
        let (p, d) = self.decode_winner(q).ok()?;
        let a = find(&d.nodes, "ReferenceAlias")?.children.iter().find(|a| whole(a, "AliasID") == Some(alias))?;
        ["Actor", "Reference", "Object"].iter().find_map(|f| match find(&a.children, f).and_then(|n| n.val()) { Some(Val::Form(x)) if *x != 0 => self.global(p, *x), _ => None })
    }
    /// У кого или в чём лежит создаваемый предмет: номер роли.
    pub fn role_place(&self, q: Key, alias: i64) -> Option<i64> {
        let at = self.alias_at(q, alias).ok()?;
        self.form_of(q, &format!("{at}.Object"))?;
        self.int_at(q, &format!("{at}.Alias3.Alias"))
    }
    /// Имя роли для человека: как зовут NPC или предмет, а не как назван алиас. Пусто — ещё не выбрано.
    pub fn role_title(&self, q: Key, alias: i64) -> String {
        let named = |k: Key| self.row(k).map(|r| if r.name.is_empty() { r.edid.to_string() } else { r.name.to_string() }).filter(|n| !n.is_empty());
        if let Some(k) = self.role_of(q, alias) {
            let own = self.placed(k).map(|p| (p.base, p.edid.to_string()));
            return match own { Some((base, edid)) => base.and_then(named).or(Some(edid).filter(|e| !e.is_empty())), None => named(k) }.unwrap_or_else(|| self.describe_nested(k));
        }
        let (_, d) = match self.decode_winner(q) { Ok(x) => x, Err(_) => return String::new() };
        let bare = find(&d.nodes, "ReferenceAlias").is_some_and(|l| l.children.iter().any(|a| whole(a, "AliasID") == Some(alias) && crate::alias::fill_of(a, false) == crate::alias::Fill::Empty));
        if bare { String::new() } else { self.aliases(q).into_iter().find(|x| x.0 == alias).map(|x| x.1).unwrap_or_default() }
    }
    /// Все, кто уже есть в квесте: номер роли и имя.
    pub fn roles(&self, q: Key) -> Vec<(i64, String)> {
        self.aliases(q).into_iter().filter(|a| !a.2).map(|a| (a.0, self.role_title(q, a.0))).filter(|a| !a.1.is_empty()).collect()
    }
    /// Стадии, после которых разговор открывается: из условий его первых реплик.
    fn opened_by(&self, q: Key, root: Key) -> BTreeSet<i64> {
        let mut out = BTreeSet::new();
        for i in self.ordered_infos(root) {
            let Ok((p, d)) = self.decode_winner(i) else { continue };
            for c in find(&d.nodes, "Conditions").map(|n| n.children.as_slice()).unwrap_or_default() {
                let c = c.children.iter().find(|x| x.key == "Condition").unwrap_or(c);
                let form = matches!(find(&c.children, "Param1").and_then(|n| n.val()), Some(Val::Form(f)) if self.global(p, *f) == Some(q));
                let (Some(f), Some(op), true) = (whole(c, "Function"), whole(c, "Op"), form) else { continue };
                let v = match find(&c.children, "Value").and_then(|n| n.val()) { Some(Val::F32(v)) => *v, _ => continue };
                match f as u16 {
                    STAGE_DONE if op >> 5 == 0 && v == 1.0 => { out.extend(whole(c, "Param2")); }
                    GET_STAGE if matches!(op >> 5, 0 | 3) && v > 0.0 => { out.insert(v as i64); }
                    _ => {}
                }
            }
        }
        out
    }

    /// Построить схему квеста. `names` — имена стадий из файла расположения.
    pub fn plot(&self, q: Key, parts: &Parts, refs: Option<&Refs>, names: &[(i64, String)], shelf: &Shelf) -> Plot {
        let Ok((_, d)) = self.decode_winner(q) else { return Plot::default() };
        let mut p = Plot { nodes: vec![Node { spot: Some(Spot::Start), title: t!("Начало").into(), ..Default::default() }], ..Default::default() };
        let text = |n: &Field, k: &str| find(&n.children, k).and_then(|x| x.val()).and_then(crate::quest::text).unwrap_or_default();
        p.goals = find(&d.nodes, "Objectives").map(|n| n.children.as_slice()).unwrap_or_default().iter().filter_map(|n| Some((whole(n, "ObjectiveIndex")?, text(n, "DisplayText")))).collect();

        // Свойства скрипта фрагментов: какая сцена стоит за именем в коде.
        let form_of_prop = |k: Key, script: &str, name: &str| -> Option<Key> {
            let (p, d) = self.decode_winner(k).ok()?;
            let s = d.nodes.iter().filter(|n| n.key == "Scripts").flat_map(|n| &n.children).find(|n| n.key == "Script" && n.label.eq_ignore_ascii_case(script))?;
            match find(&s.children.iter().find(|x| x.label.eq_ignore_ascii_case(name))?.children, "Form")?.val()? { Val::Form(f) => self.global(p, *f), _ => None }
        };

        // Стадии и их код.
        let frags = self.fragments(q).unwrap_or_default();
        for (at, n) in find(&d.nodes, "Stages").map(|n| n.children.as_slice()).unwrap_or_default().iter().enumerate() {
            let Some(num) = whole(n, "StageIndex.StageIndex") else { continue };
            let me = Spot::Stage(num);
            let logs = find(&n.children, "LogEntries").map(|l| l.children.as_slice()).unwrap_or_default();
            let end = logs.iter().filter_map(|l| whole(l, "StageFlags")).find_map(|f| if f & 1 != 0 { Some(true) } else if f & 2 != 0 { Some(false) } else { None });
            let mut node = Node { spot: Some(me.clone()), title: names.iter().find(|x| x.0 == num).map_or(String::new(), |x| x.1.clone()), log: logs.iter().map(|l| text(l, "LogEntry")).find(|t| !t.is_empty()).unwrap_or_default(), end, at, ..Default::default() };
            for e in frags.iter().filter(|e| matches!(e.slot, Slot::Stage(s, _) if s as i64 == num)) {
                let (v, can) = self.deeds(q, q, e, shelf);
                node.locked |= !can;
                for s in v {
                    let i = node.steps.len();
                    match &s.deed {
                        Deed::Stage(n) => p.wires.push(Wire { from: me.clone(), to: Spot::Stage(*n), how: How::Goes(i, 0), label: String::new() }),
                        Deed::Fork(t, a, b) => {
                            if *a >= 0 { p.wires.push(Wire { from: me.clone(), to: Spot::Stage(*a), how: How::Goes(i, 1), label: tf!("да: {t}") }) }
                            if let Some(b) = b.filter(|b| *b >= 0) { p.wires.push(Wire { from: me.clone(), to: Spot::Stage(b), how: How::Goes(i, 2), label: t!("иначе").into() }) }
                        }
                        Deed::Begin(x) => if let Some(k) = form_of_prop(q, &e.script, x).filter(|k| parts.scenes.contains(k)) { p.wires.push(Wire { from: me.clone(), to: Spot::Scene(k), how: How::Begins(i), label: String::new() }) },
                        _ => {}
                    }
                    node.steps.push(s);
                }
            }
            if whole(n, "StageIndex.Flags").unwrap_or(0) & 2 != 0 { p.wires.push(Wire { from: Spot::Start, to: me, how: How::First, label: String::new() }) }
            p.nodes.push(node);
        }

        // Разговоры. Код реплик читается один раз: он же нужен сценам.
        let goals = |i: Key| -> (Vec<i64>, bool) {
            let (mut v, mut open) = (vec![], true);
            for e in self.fragments(i).unwrap_or_default() { let (s, can) = self.deeds(i, q, &e, shelf); open &= can; v.extend(s.iter().flat_map(|s| s.deed.stages())); }
            v.dedup();
            (v, open)
        };
        for (root, branch) in self.talk_roots(parts) {
            let all = self.talk_infos(root);
            let hits: Vec<(Key, Key, Vec<i64>, bool)> = all.iter().map(|&(t, i)| { let (v, open) = goals(i); (t, i, v, open) }).collect();
            if branch.is_none() && hits.iter().all(|h| h.2.is_empty()) { p.loose += 1; continue }
            let me = Spot::Talk(root);
            let mut sp = Speller::new(self);
            let who = all.iter().find_map(|&(_, i)| { let (p, t) = sp.terms(i, Some(q)); self.speaker_of(p, &t).map(|x| x.1) });
            let say = |t: Key, i: Key| { let own = self.text_at(i, "Prompt"); if own.is_empty() { self.text_at(t, "Name") } else { own } };
            let mut node = Node { spot: Some(me.clone()), title: who.map_or_else(|| self.topic_title(root), |w| self.who_name(q, w)), log: self.text_at(root, "Name"), locked: hits.iter().any(|h| !h.3), ..Default::default() };
            for (t, i, to, _) in &hits {
                // Выход — ответ, после которого выбирать больше нечего, или тот, что меняет квест.
                if to.is_empty() && !self.forms_at(*i, "LinkTo").is_empty() { continue }
                let words = say(*t, *i);
                let words = if words.is_empty() { self.lines(*i).first().map_or(String::new(), |l| l.text.clone()) } else { words };
                for n in to { p.wires.push(Wire { from: me.clone(), to: Spot::Stage(*n), how: How::Says(*i), label: words.clone() }) }
                node.exits.push(Exit { info: *i, text: words });
            }
            let by = self.opened_by(q, root);
            if by.is_empty() { p.wires.push(Wire { from: Spot::Start, to: me.clone(), how: How::Opens, label: String::new() }) }
            for n in by { p.wires.push(Wire { from: Spot::Stage(n), to: me.clone(), how: How::Opens, label: String::new() }) }
            p.nodes.push(node);
        }

        // Сцены: их код и код их реплик.
        for &s in &parts.scenes {
            let me = Spot::Scene(s);
            let mut locked = false;
            let mut to: Vec<i64> = vec![];
            for e in self.fragments(s).unwrap_or_default() { let (v, can) = self.deeds(s, q, &e, shelf); locked |= !can; to.extend(v.iter().flat_map(|x| x.deed.stages())) }
            if let Ok((pl, sd)) = self.decode_winner(s) {
                for a in find(&sd.nodes, "Actions").map(|n| n.children.as_slice()).unwrap_or_default() {
                    if let Some(Val::Form(f)) = find(&a.children, "Topic").and_then(|n| n.val()) { if let Some(t) = self.global(pl, *f).filter(|_| *f != 0) { for i in self.ordered_infos(t) { to.extend(goals(i).0) } } }
                }
            }
            to.sort_unstable();
            to.dedup();
            for n in to { p.wires.push(Wire { from: me.clone(), to: Spot::Stage(n), how: How::Ends(s), label: String::new() }) }
            // Флаг «начинать вместе с квестом».
            if self.int_at(s, "Flags").unwrap_or(0) & 1 != 0 { p.wires.push(Wire { from: Spot::Start, to: me.clone(), how: How::Begins(0), label: String::new() }) }
            p.nodes.push(Node { spot: Some(me), title: self.row(s).map_or(String::new(), |r| r.edid.to_string()), locked, ..Default::default() });
        }

        // Скрипты на алиасах.
        let aliases = self.aliases(q);
        for (id, _, s) in hung(&d.nodes) {
            let me = Spot::Wait(id, s.label.to_string());
            // Пустую роль, которой занимается чужой скрипт, называет её алиас.
            let title = Some(self.role_title(q, id)).filter(|t| !t.is_empty()).or_else(|| (!s.label.eq_ignore_ascii_case(WAITER)).then(|| aliases.iter().find(|a| a.0 == id).map(|a| a.1.clone())).flatten()).unwrap_or_else(|| t!("не выбрано").into());
            self.waiting(&mut p, me, title, s, shelf);
        }
        // Скрипты самого квеста, пакетов и предметов мира, которые называют этот квест.
        for n in d.nodes.iter().filter(|n| n.key == "Scripts").flat_map(|n| &n.children).filter(|n| n.key == "Script" && !frags.iter().any(|f| f.script.eq_ignore_ascii_case(&n.label))) {
            self.waiting(&mut p, Spot::Other(q, n.label.to_string()), n.label.to_string(), n, shelf);
        }
        for &k in &parts.packages {
            let to: BTreeSet<i64> = goals(k).0.into_iter().collect();
            if to.is_empty() { continue }
            let me = Spot::Other(k, String::new());
            for n in to { p.wires.push(Wire { from: me.clone(), to: Spot::Stage(n), how: How::Ends(k), label: String::new() }) }
            p.nodes.push(Node { spot: Some(me), title: self.row(k).map_or(String::new(), |r| r.edid.to_string()), ..Default::default() });
        }
        let mut far: Vec<Key> = refs.into_iter().flat_map(|r| r.of(q)).map(|x| x.1).chain(self.active_refs(q)).filter(|k| *k != q && self.quest_of(*k).is_none()).collect();
        far.sort_unstable();
        far.dedup();
        for k in far {
            let Ok((pl, fd)) = self.decode_winner(k) else { continue };
            for s in fd.nodes.iter().filter(|n| n.key == "Scripts").flat_map(|n| &n.children).filter(|n| n.key == "Script") {
                let ours = s.children.iter().any(|x| matches!(find(&x.children, "Form").and_then(|n| n.val()), Some(Val::Form(f)) if self.global(pl, *f) == Some(q)) && whole(x, "Alias").is_none_or(|a| a < 0));
                if !ours || number(s, &TO).is_none() { continue }
                let name = self.placed(k).map(|x| x.edid.to_string()).or_else(|| self.row(k).map(|r| r.edid.to_string())).filter(|n| !n.is_empty()).unwrap_or_else(|| self.describe(k));
                self.waiting(&mut p, Spot::Other(k, s.label.to_string()), name, s, shelf);
            }
        }
        // Один скрипт на алиасе дважды и стадия с тем же номером — это одно место.
        let mut seen = FxHashSet::default();
        p.nodes.retain(|n| seen.insert(n.spot().clone()));
        p
    }
    /// Узел из скрипта: готовый скрипт игры узнаётся по свойствам, чужой — по вызовам `SetStage` в собранном коде.
    fn waiting(&self, p: &mut Plot, me: Spot, title: String, s: &Field, shelf: &Shelf) {
        let (cause, _, to) = told_by(s);
        let mut out: BTreeSet<i64> = to.into_iter().filter(|n| *n > 0).collect();
        if out.is_empty() && cause.is_none() { out = shelf.sets(&s.label) }
        if out.is_empty() && cause.is_none() { return }
        match number(s, &AFTER).map(|x| x.1).filter(|n| *n > 0) {
            Some(n) => p.wires.push(Wire { from: Spot::Stage(n), to: me.clone(), how: How::After, label: String::new() }),
            None => p.wires.push(Wire { from: Spot::Start, to: me.clone(), how: How::After, label: String::new() }),
        }
        for n in out { p.wires.push(Wire { from: me.clone(), to: Spot::Stage(n), how: How::Then, label: String::new() }) }
        p.nodes.push(Node { spot: Some(me), title, cause, ..Default::default() });
    }

    /// Что на схеме не так: тупики, недостижимое, пустые места.
    pub fn troubles(&self, q: Key, p: &Plot) -> Vec<Trouble> {
        let mut out = vec![];
        let mut say = |spot: &Spot, text: String| out.push(Trouble { spot: spot.clone(), text, close: None });
        let have: FxHashSet<&Spot> = p.nodes.iter().map(|n| n.spot()).collect();
        let mut reach: FxHashSet<&Spot> = FxHashSet::from_iter([&Spot::Start]);
        loop {
            let n = reach.len();
            for w in &p.wires { if reach.contains(&w.from) { reach.insert(&w.to); } }
            if reach.len() == n { break }
        }
        let empty: FxHashSet<i64> = {
            let d = self.decode_winner(q).map(|x| x.1.nodes).unwrap_or_default();
            let mut v = FxHashSet::default();
            for (list, loc) in [("ReferenceAlias", false), ("LocationAlias", true)] {
                for a in find(&d, list).map(|n| n.children.as_slice()).unwrap_or_default() { if crate::alias::fill_of(a, loc) == crate::alias::Fill::Empty { v.extend(whole(a, "AliasID")) } }
            }
            v
        };
        for n in &p.nodes {
            let me = n.spot();
            let outs: Vec<&Wire> = p.wires.iter().filter(|w| w.from == *me).collect();
            for w in outs.iter().filter(|w| !have.contains(&w.to)) { if let Spot::Stage(x) = w.to { say(me, tf!("ведёт на стадию {x}, которой в квесте нет")) } }
            if !reach.contains(me) { say(me, t!("сюда ничто не ведёт").into()) }
            match n.kind() {
                Kind::Fork => if let Some(Deed::Fork(_, a, b)) = n.steps.first().map(|s| &s.deed) { if *a < 0 || b.is_some_and(|b| b < 0) { say(me, t!("у развилки не подключён выход").into()) } },
                Kind::Step | Kind::Code if outs.is_empty() && !n.locked => say(me, t!("дальше ничего не происходит: потяните верёвочку к следующему узлу").into()),
                Kind::Wait if outs.is_empty() => say(me, t!("не указано, что случится потом").into()),
                Kind::Talk if n.exits.is_empty() && !n.locked => say(me, t!("в разговоре нет ни одного ответа").into()),
                _ => {}
            }
            if let Spot::Wait(a, _) = me { if empty.contains(a) { say(me, t!("выберите, кто или что это").into()) } }
        }
        if !p.nodes.iter().any(|n| n.end.is_some()) && p.nodes.len() > 1 { say(&Spot::Start, t!("у квеста нет конца: добавьте узел «Конец»").into()) }
        // Показанная цель должна когда-нибудь закрыться.
        let deeds = || p.nodes.iter().flat_map(|n| n.steps.iter().map(move |s| (n, &s.deed)));
        if !deeds().any(|d| *d.1 == Deed::AllDone) && !p.nodes.iter().any(|n| n.locked) {
            for (n, d) in deeds() { if let Deed::Show(g) = d { if !deeds().any(|x| matches!(x.1, Deed::Done(y) | Deed::Fail(y) if y == g)) { say(n.spot(), tf!("цель {g} показана, но нигде не отмечается выполненной")) } } }
        }
        for (n, d) in deeds() { if let Deed::Show(g) | Deed::Done(g) | Deed::Fail(g) = d { if !p.goals.iter().any(|x| x.0 == *g) { say(n.spot(), tf!("цели {g} в квесте нет")) } } }
        // Разговор, который останется после своего исхода.
        for n in &p.nodes {
            let Spot::Talk(root) = n.spot() else { continue };
            for w in p.wires.iter().filter(|w| w.from == *n.spot()) {
                let Spot::Stage(x) = w.to else { continue };
                if !self.closed_at(q, *root, x) { out.push(Trouble { spot: n.spot().clone(), text: tf!("разговор останется и после исхода «{}»", crate::plot::brief(&w.label)), close: Some(x) }) }
            }
        }
        out.sort_by(|a, b| (&a.spot, &a.text).cmp(&(&b.spot, &b.text)));
        out.dedup();
        out
    }
    /// Не прозвучат ли первые реплики разговора, когда стадия `x` пройдена.
    fn closed_at(&self, q: Key, root: Key, x: i64) -> bool {
        self.ordered_infos(root).into_iter().all(|i| self.blocked_at(i, q, x).is_some())
    }

    // ───── правка ─────

    /// Условия первых реплик разговора: после каких стадий он открыт и после каких закрыт.
    fn put_gate(&mut self, q: Key, root: Key, open: &BTreeSet<i64>, shut: &[(i64, bool)]) -> Result<()> {
        for i in self.ordered_infos(root) {
            let (p, terms) = Speller::new(self).terms(i, Some(q));
            let who = self.speaker_of(p, &terms).map(|x| x.0);
            let done = |n: i64| tf!("пройдено {}", n);
            let not = |n: i64| tf!("не пройдено {}", n);
            let mut v: Vec<Want> = who.map(|w| Want::Keep(w, false)).into_iter().collect();
            let ask = |n: i64, yes: bool, or: bool| { let mut a = Asked::new(STAGE_DONE, Par::Form(q), Par::Raw(n as u32), 0, yes as i32 as f32); a.or = or; Want::New(a) };
            let find = |t: String| terms.iter().position(|x| x.text == t);
            // Открывающие стадии: достаточно любой.
            for (k, n) in open.iter().enumerate() {
                let or = k + 1 < open.len();
                v.push(match find(done(*n)) { Some(i) => Want::Keep(i, or), None => ask(*n, true, or) });
            }
            for (k, t) in terms.iter().enumerate().filter(|(k, _)| Some(*k) != who) {
                let stage = t.text.strip_prefix(t!("пройдено ")).and_then(|x| x.parse::<i64>().ok());
                // Прежнее условие «открыто после стадии» заменено новым списком. «Стадия ≥ 20» — то же самое другими словами.
                if stage.is_some() || t.text.starts_with(t!("стадия")) && (t.text.contains('≥') || t.text.contains('=')) { continue }
                if shut.iter().any(|(n, on)| !on && t.text == not(*n)) { continue }
                v.push(Want::Keep(k, t.or));
            }
            for (n, _) in shut.iter().filter(|x| x.1) { if find(not(*n)).is_none() { v.push(ask(*n, false, false)) } }
            // Последнее условие ни с чем через «или» не связано.
            match v.last_mut() { Some(Want::Keep(_, or)) => *or = false, Some(Want::New(a)) => a.or = false, _ => {} }
            self.put_asks(i, &v)?;
        }
        Ok(())
    }
    /// Закрыть разговор после стадии.
    pub fn close_talk(&mut self, q: Key, root: Key, stage: i64) -> Result<()> {
        self.txn(tf!("{}: закрыть после стадии {stage}", self.topic_title(root)), None, |s| { let open = s.opened_by(q, root); s.put_gate(q, root, &open, &[(stage, true)]) })
    }
    fn stage_at(&self, q: Key, n: i64) -> Result<usize> {
        let (_, d) = self.decode_winner(q)?;
        find(&d.nodes, "Stages").and_then(|l| l.children.iter().position(|x| whole(x, "StageIndex.StageIndex") == Some(n))).with_context(|| tf!("стадии {n} в квесте нет"))
    }
    fn hook(&self, q: Key, alias: i64, script: &str) -> Result<(String, Vec<String>)> {
        let (_, d) = self.decode_winner(q)?;
        hung(&d.nodes).into_iter().find(|h| h.0 == alias && h.2.label.eq_ignore_ascii_case(script)).map(|h| (h.1, h.2.children.iter().map(|c| c.label.to_string()).collect())).context(t!("скрипт не найден"))
    }
    /// Число в свойстве скрипта алиаса; свойство появляется, если его не было.
    fn put_hook(&mut self, q: Key, alias: i64, script: &str, name: &str, v: i64) -> Result<()> {
        let (path, have) = self.hook(q, alias, script)?;
        let at = match have.iter().position(|x| x.eq_ignore_ascii_case(name)) {
            Some(i) => i,
            None => { self.apply_ops(q, &[EOp::AddProp(path.clone(), name.into(), 3)])?; have.len() }
        };
        let leaf = {
            let (_, d) = self.decode_winner(q)?;
            let n = find(&d.nodes, &path).context(t!("скрипт не найден"))?;
            let p = n.children.get(at).filter(|p| matches!(p.val(), Some(Val::Int(_)))).context(t!("свойство не найдено"))?;
            child_path(&path, n, at, p)
        };
        self.apply_ops(q, &[set(leaf, v)])
    }
    /// Соединить два узла. У разговора `info` — ответ, из которого тянут; у развилки `side` — выход «да» (1) или «нет» (2).
    pub fn wire(&mut self, q: Key, from: &Spot, to: &Spot, info: Option<Key>, side: u8, shelf: &mut Shelf) -> Result<()> {
        self.txn(tf!("{}: соединить узлы", self.describe(q)), None, |s| s.wire_in(q, from, to, info, side, shelf))
    }
    pub(crate) fn wire_in(&mut self, q: Key, from: &Spot, to: &Spot, info: Option<Key>, side: u8, shelf: &mut Shelf) -> Result<()> {
        self.wire_raw(q, from, to, info, side, shelf)?;
        // Цель, показанная на этой стадии без маркера, получает его: теперь известно, к кому или к чему идти.
        if let Spot::Stage(n) = from { self.aim_marks(q, *n, None, to, shelf)? }
        Ok(())
    }
    fn wire_raw(&mut self, q: Key, from: &Spot, to: &Spot, info: Option<Key>, side: u8, shelf: &mut Shelf) -> Result<()> {
        match (from, to) {
            (Spot::Start, Spot::Stage(n)) => {
                let n = self.stage_at(q, *n)?;
                let (_, d) = self.decode_winner(q)?;
                let flags: Vec<i64> = find(&d.nodes, "Stages").map(|l| l.children.iter().map(|x| whole(x, "StageIndex.Flags").unwrap_or(0)).collect()).unwrap_or_default();
                let ops: Vec<EOp> = flags.iter().enumerate().filter_map(|(i, f)| { let new = if i == n { f | 2 } else { f & !2 }; (new != *f).then(|| set(format!("Stages[{i}].StageIndex.Flags"), new)) }).collect();
                self.apply_ops(q, &ops)
            }
            (Spot::Start, Spot::Talk(t)) => self.put_gate(q, *t, &BTreeSet::new(), &[]),
            (Spot::Start, Spot::Wait(a, sc)) => { let (_, have) = self.hook(q, *a, sc)?; match have.iter().find(|h| AFTER.iter().any(|x| x.eq_ignore_ascii_case(h))).cloned() { Some(h) => self.put_hook(q, *a, sc, &h, -1), None => Ok(()) } }
            (Spot::Start, Spot::Scene(k)) => { let f = self.int_at(*k, "Flags").unwrap_or(0); self.apply_ops(*k, &[set("Flags", f | 1)]) }
            (Spot::Stage(a), Spot::Stage(b)) => {
                ensure!(a != b, t!("узел не ведёт сам в себя"));
                self.stage_at(q, *b)?;
                let (b, side) = (*b, side);
                self.weave_deeds(q, q, Slot::Stage(*a as u16, 0), shelf, &|v| {
                    if side > 0 { if let Some(Step { deed: Deed::Fork(t, y, n), .. }) = v.iter().find(|s| matches!(s.deed, Deed::Fork(..))).cloned() {
                        let i = v.iter().position(|s| matches!(s.deed, Deed::Fork(..))).unwrap();
                        v[i] = Step::new(if side == 1 { Deed::Fork(t, b, n) } else { Deed::Fork(t, y, Some(b)) });
                        return;
                    } }
                    if !v.iter().any(|s| s.deed == Deed::Stage(b)) { v.push(Step::new(Deed::Stage(b))) }
                })
            }
            (Spot::Stage(a), Spot::Talk(t)) => { let mut open = self.opened_by(q, *t); open.insert(*a); self.put_gate(q, *t, &open, &[]) }
            (Spot::Stage(a), Spot::Wait(id, sc)) => {
                let (_, have) = self.hook(q, *id, sc)?;
                // Имя свойства — как у этого скрипта; у общего скрипта игры — `prereqStageOPT`.
                let name = have.iter().find(|h| AFTER.iter().any(|x| x.eq_ignore_ascii_case(h))).cloned().unwrap_or_else(|| if sc.eq_ignore_ascii_case(WAITER) || sc.eq_ignore_ascii_case("defaultSetStageActRefAliasScript") { AFTER[0] } else { AFTER[1] }.into());
                self.put_hook(q, *id, sc, &name, *a)
            }
            (Spot::Stage(a), Spot::Scene(k)) => {
                self.stage_at(q, *a)?;
                self.ready_script(q, shelf)?;
                let name = self.lend(q, *k, shelf)?;
                self.weave_deeds(q, q, Slot::Stage(*a as u16, 0), shelf, &|v| if !v.iter().any(|s| s.deed == Deed::Begin(name.clone())) { v.push(Step::new(Deed::Begin(name.clone()))) })
            }
            (Spot::Talk(t), Spot::Stage(b)) => {
                self.stage_at(q, *b)?;
                let info = info.or_else(|| self.talk_infos(*t).into_iter().rev().map(|x| x.1).find(|i| self.forms_at(*i, "LinkTo").is_empty())).context(t!("в разговоре нет ни одного ответа"))?;
                self.put_goals(q, info, &[], &[*b], shelf)?;
                // Исход случился — предлагать то же самое больше незачем.
                let open = self.opened_by(q, *t);
                if open.contains(b) { return Ok(()) }
                self.put_gate(q, *t, &open, &[(*b, true)])
            }
            (Spot::Wait(id, sc), Spot::Stage(b)) => {
                self.stage_at(q, *b)?;
                let (_, have) = self.hook(q, *id, sc)?;
                let name = have.iter().find(|h| TO.iter().any(|x| x.eq_ignore_ascii_case(h))).cloned().unwrap_or_else(|| if sc.eq_ignore_ascii_case(WAITER) { TO[0] } else { TO[1] }.into());
                self.put_hook(q, *id, sc, &name, *b)
            }
            (Spot::Scene(k), Spot::Stage(b)) => { self.stage_at(q, *b)?; self.put_goals(q, *k, &[], &[*b], shelf) }
            // Между двумя событиями нужна стадия: она и запомнит, что первое случилось.
            (Spot::Talk(_) | Spot::Wait(..) | Spot::Scene(_), Spot::Talk(_) | Spot::Wait(..) | Spot::Scene(_)) => {
                ensure!(from != to, t!("узел не ведёт сам в себя"));
                let mid = Spot::Stage(self.new_stage_in(q)?);
                self.wire_in(q, from, &mid, info, side, shelf)?;
                self.wire_in(q, &mid, to, None, 0, shelf)
            }
            _ => bail!(t!("так соединить нельзя: в начало ничто не ведёт, а чужой скрипт правят в нём самом")),
        }
    }
    /// Убрать верёвочку.
    pub fn unwire(&mut self, q: Key, w: &Wire, shelf: &mut Shelf) -> Result<()> {
        self.txn(tf!("{}: убрать связь", self.describe(q)), None, |s| s.unwire_in(q, w, shelf))
    }
    fn unwire_in(&mut self, q: Key, w: &Wire, shelf: &mut Shelf) -> Result<()> {
        match (&w.from, &w.to, &w.how) {
            (Spot::Start, Spot::Stage(n), How::First) => { let i = self.stage_at(q, *n)?; let f = self.int_at(q, &format!("Stages[{i}].StageIndex.Flags")).unwrap_or(0); self.apply_ops(q, &[set(format!("Stages[{i}].StageIndex.Flags"), f & !2)]) }
            (Spot::Start, Spot::Scene(k), _) => { let f = self.int_at(*k, "Flags").unwrap_or(0); self.apply_ops(*k, &[set("Flags", f & !1)]) }
            (Spot::Start, ..) => bail!(t!("этот узел доступен с самого начала. Подключите его к стадии — связь с началом исчезнет сама")),
            (Spot::Stage(a), Spot::Stage(b), How::Goes(_, side)) => {
                let (b, side) = (*b, *side);
                self.weave_deeds(q, q, Slot::Stage(*a as u16, 0), shelf, &|v| {
                    if side == 0 { return v.retain(|s| s.deed != Deed::Stage(b)) }
                    for s in v.iter_mut() {
                        if let Deed::Fork(t, y, n) = s.deed.clone() {
                            if side == 1 && y == b { *s = Step::new(Deed::Fork(t, -1, n)) } else if side == 2 && n == Some(b) { *s = Step::new(Deed::Fork(t, y, Some(-1))) }
                        }
                    }
                })
            }
            (Spot::Stage(a), Spot::Talk(t), _) => { let mut open = self.opened_by(q, *t); open.remove(a); self.put_gate(q, *t, &open, &[]) }
            (Spot::Stage(_), Spot::Wait(..), _) => self.wire_in(q, &Spot::Start, &w.to, None, 0, shelf),
            (Spot::Stage(a), Spot::Scene(k), _) => { let name = self.lend(q, *k, shelf)?; self.weave_deeds(q, q, Slot::Stage(*a as u16, 0), shelf, &|v| v.retain(|s| s.deed != Deed::Begin(name.clone()))) }
            (Spot::Talk(t), Spot::Stage(b), How::Says(i)) => {
                self.put_goals(q, *i, &[*b], &[], shelf)?;
                let open = self.opened_by(q, *t);
                self.put_gate(q, *t, &open, &[(*b, false)])
            }
            (Spot::Wait(id, sc), Spot::Stage(_), _) => { let (_, have) = self.hook(q, *id, sc)?; let name = have.iter().find(|h| TO.iter().any(|x| x.eq_ignore_ascii_case(h))).cloned().context(t!("свойство не найдено"))?; self.put_hook(q, *id, sc, &name, -1) }
            (Spot::Scene(k), Spot::Stage(b), _) => self.put_goals(q, *k, &[*b], &[], shelf),
            _ => bail!(t!("эта связь записана в чужом скрипте: её меняют в самом скрипте")),
        }
    }

    /// Новый узел и, если тянули верёвочку, сразу связь к нему. Всё вместе — одна отмена.
    pub fn grow(&mut self, q: Key, what: New, from: Option<(&Spot, Option<Key>, u8)>, shelf: &mut Shelf) -> Result<Spot> {
        self.txn(tf!("{}: новый узел", self.describe(q)), None, |s| {
            let me = match what {
                New::Step => Spot::Stage(s.add_step_in(q, Kind::Step, shelf)?),
                New::Fork => Spot::Stage(s.add_step_in(q, Kind::Fork, shelf)?),
                New::End(won) => { let n = s.add_step_in(q, Kind::End, shelf)?; if !won { s.put_end(q, n, Some(false))?; s.weave_deeds(q, q, Slot::Stage(n as u16, 0), shelf, &|v| v.clear())? } Spot::Stage(n) }
                New::Talk => Spot::Talk(s.add_talk_in(q, None, None, &[], shelf)?.0),
                New::Wait(c) => { let a = s.blank_role(q)?; s.add_wait_in(q, a, c)? }
                New::Scene => {
                    let base = s.edid_now(q);
                    let name = (1..).map(|i| format!("{base}Scene{i:02}")).find(|n| !s.edid_taken(n)).unwrap();
                    Spot::Scene(s.new_scene_in(q, &name)?)
                }
            };
            if let Some((a, info, side)) = from { s.wire_in(q, a, &me, info, side, shelf)? }
            Ok(me)
        })
    }
    /// Новый шаг, развилка или конец. Возвращает номер стадии.
    pub fn add_step(&mut self, q: Key, kind: Kind, shelf: &mut Shelf) -> Result<i64> {
        self.txn(tf!("{}: новый узел", self.describe(q)), None, |s| s.add_step_in(q, kind, shelf))
    }
    fn add_step_in(&mut self, q: Key, kind: Kind, shelf: &mut Shelf) -> Result<i64> {
        let n = self.new_stage_in(q)?;
        let first: Option<Deed> = match kind {
            Kind::Fork => Some(Deed::Fork("True".into(), -1, Some(-1))),
            Kind::End => Some(Deed::AllDone),
            _ => None,
        };
        if kind == Kind::End { self.put_end(q, n, Some(true))? }
        if let Some(d) = first { self.weave_deeds(q, q, Slot::Stage(n as u16, 0), shelf, &|v| v.push(Step::new(d.clone())))? }
        Ok(n)
    }
    fn put_end(&mut self, q: Key, n: i64, end: Option<bool>) -> Result<()> {
        let i = self.stage_at(q, n)?;
        let p = format!("Stages[{i}].LogEntries[0].StageFlags");
        if self.int_at(q, &p).is_none() { self.apply_ops(q, &[EOp::Add(format!("Stages[{i}].LogEntries"))])? }
        let f = self.int_at(q, &p).unwrap_or(0) & !3;
        self.apply_ops(q, &[set(p, f | match end { Some(true) => 1, Some(false) => 2, None => 0 })])
    }
    /// Кончается ли квест на этой стадии.
    pub fn set_end(&mut self, q: Key, n: i64, end: Option<bool>) -> Result<()> {
        self.txn(tf!("{}: конец квеста", self.describe(q)), None, |s| s.put_end(q, n, end))
    }
    /// Запись журнала стадии.
    pub fn set_log(&mut self, q: Key, n: i64, text: &str) -> Result<()> {
        let i = self.stage_at(q, n)?;
        self.txn(tf!("{}: журнал стадии {n}", self.describe(q)), Some(format!("{q}:log{n}")), |s| {
            if s.int_at(q, &format!("Stages[{i}].LogEntries[0].StageFlags")).is_none() { s.apply_ops(q, &[EOp::Add(format!("Stages[{i}].LogEntries"))])? }
            s.apply_ops(q, &[word(format!("Stages[{i}].LogEntries[0].LogEntry"), text)])
        })
    }
    /// Поменять действия стадии.
    pub fn set_deeds(&mut self, q: Key, n: i64, steps: &[Step], shelf: &mut Shelf) -> Result<()> {
        self.stage_at(q, n)?;
        self.txn(tf!("{}: действия стадии {n}", self.describe(q)), None, |s| s.weave_deeds(q, q, Slot::Stage(n as u16, 0), shelf, &|v| *v = steps.to_vec()))
    }
    /// Действие над записью: свойство скрипта появляется само. `make` получает его имя.
    pub fn add_deed(&mut self, q: Key, n: i64, forms: &[Key], make: &dyn Fn(&[String]) -> Deed, shelf: &mut Shelf) -> Result<()> {
        self.txn(tf!("{}: действия стадии {n}", self.describe(q)), None, |s| s.add_deed_in(q, n, forms, make, shelf))
    }
    fn add_deed_in(&mut self, q: Key, n: i64, forms: &[Key], make: &dyn Fn(&[String]) -> Deed, shelf: &mut Shelf) -> Result<()> {
        self.stage_at(q, n)?;
        if !forms.is_empty() { self.ready_script(q, shelf)? }
        let names = forms.iter().map(|f| self.lend(q, *f, shelf)).collect::<Result<Vec<_>>>()?;
        let d = make(&names);
        // Переходы стоят последними: после `SetStage` игра уже выполняет следующую стадию.
        self.weave_deeds(q, q, Slot::Stage(n as u16, 0), shelf, &|v| { let at = v.iter().position(|s| matches!(s.deed, Deed::Stage(_) | Deed::Fork(..))).unwrap_or(v.len()); v.insert(at, Step::new(d.clone())) })
    }
    /// Показать на этой стадии новую цель. Маркер встаёт на того, с кем связан следующий узел `next`. Номер цели — номер стадии,
    /// если он свободен.
    pub fn add_goal(&mut self, q: Key, n: i64, text: &str, next: Option<&Spot>, shelf: &mut Shelf) -> Result<i64> {
        self.txn(tf!("{}: новая цель", self.describe(q)), None, |s| { let a = match next { Some(x) => s.marker_in(q, x)?, None => None }; s.add_goal_in(q, n, text, a, shelf) })
    }
    /// На кого указывает маркер, если дальше идёт этот узел. Собеседнику роль заводится сама, лишь бы он был один на всю игру.
    fn marker_in(&mut self, q: Key, to: &Spot) -> Result<Option<i64>> {
        Ok(match to {
            Spot::Wait(a, _) => self.role_of(q, *a).map(|_| *a),
            Spot::Talk(t) => match self.talk_speaker(q, *t) {
                Some(Who::Alias(a)) => Some(a),
                Some(Who::Npc(k)) if self.single(k) => Some(self.alias_for_in(q, k)?),
                _ => None,
            },
            _ => None,
        })
    }
    /// Цели, которые показывает стадия `n`: без маркера или с маркером на прежней роли `old` — теперь на узел `to`.
    fn aim_marks(&mut self, q: Key, n: i64, old: Option<i64>, to: &Spot, shelf: &mut Shelf) -> Result<()> {
        if !matches!(to, Spot::Wait(..) | Spot::Talk(_)) { return Ok(()) }
        let shown: Vec<i64> = self.fragments(q)?.iter().filter(|e| matches!(e.slot, Slot::Stage(x, _) if x as i64 == n)).flat_map(|e| self.deeds(q, q, e, shelf).0).filter_map(|s| if let Deed::Show(g) = s.deed { Some(g) } else { None }).collect();
        let need: Vec<i64> = shown.into_iter().filter(|g| { let m = self.goal_marks(q, *g); m.is_empty() || old.is_some() && m[..] == [old.unwrap()] }).collect();
        if need.is_empty() { return Ok(()) }
        let Some(a) = self.marker_in(q, to)? else { return Ok(()) };
        for g in need { self.put_marks(q, g, &[a])? }
        Ok(())
    }
    fn goal_at(&self, q: Key, g: i64) -> Result<usize> {
        let (_, d) = self.decode_winner(q)?;
        find(&d.nodes, "Objectives").and_then(|l| l.children.iter().position(|x| whole(x, "ObjectiveIndex") == Some(g))).with_context(|| tf!("цели {g} в квесте нет"))
    }
    /// На ком стоят маркеры цели: номера ролей.
    pub fn goal_marks(&self, q: Key, g: i64) -> Vec<i64> {
        let Ok((_, d)) = self.decode_winner(q) else { return vec![] };
        let Ok(i) = self.goal_at(q, g) else { return vec![] };
        find(&d.nodes, &format!("Objectives[{i}].Targets")).map_or(vec![], |l| l.children.iter().filter_map(|t| whole(t, "Target.Alias")).collect())
    }
    fn put_marks(&mut self, q: Key, g: i64, to: &[i64]) -> Result<()> {
        let (i, have) = (self.goal_at(q, g)?, self.goal_marks(q, g).len());
        // Условия на маркере живут внутри него: первый меняем на месте, а не заводим заново.
        let mut ops: Vec<EOp> = (to.len()..have).rev().map(|n| EOp::Remove(format!("Objectives[{i}].Targets[{n}]"))).collect();
        for (n, a) in to.iter().enumerate() {
            if n >= have { ops.push(EOp::Add(format!("Objectives[{i}].Targets"))) }
            ops.push(set(format!("Objectives[{i}].Targets[{n}].Target.Alias"), *a));
        }
        self.apply_ops(q, &ops)
    }
    /// Поставить маркер цели на роль или убрать его.
    pub fn mark_goal(&mut self, q: Key, g: i64, to: Option<i64>) -> Result<()> {
        self.txn(tf!("{}: маркер цели", self.describe(q)), None, |s| s.put_marks(q, g, to.as_slice()))
    }
    /// То же на записи: роль заводится сама.
    pub fn mark_goal_on(&mut self, q: Key, g: i64, k: Key) -> Result<()> {
        self.txn(tf!("{}: маркер цели", self.describe(q)), None, |s| { let a = s.alias_for_in(q, k)?; s.put_marks(q, g, &[a]) })
    }
    /// Действие персонажа: скрипт обращается к нему через роль. `make` получает её имя в скрипте.
    pub fn add_deed_on(&mut self, q: Key, n: i64, k: Key, make: &dyn Fn(String) -> Deed, shelf: &mut Shelf) -> Result<()> {
        self.txn(tf!("{}: действия стадии {n}", self.describe(q)), None, |s| {
            let a = s.alias_for_in(q, k)?;
            let name = s.fragment_alias_property(q, a)?;
            s.add_deed_in(q, n, &[], &|_| make(name.clone()), shelf)
        })
    }
    /// Новый участник сцены. Роль заводится сама.
    pub fn add_actor(&mut self, scene: Key, k: Key) -> Result<()> {
        let q = self.quest_of(scene).context(t!("у сцены нет квеста"))?;
        self.txn(tf!("{}: новый участник", self.describe(scene)), None, |s| {
            let a = s.alias_for_in(q, k)?;
            let (_, d) = s.decode_winner(scene)?;
            let have: Vec<i64> = find(&d.nodes, "Actors").map_or(vec![], |l| l.children.iter().filter_map(|x| whole(x, "ActorID")).collect());
            ensure!(!have.contains(&a), t!("этот участник в сцене уже есть"));
            s.apply_ops(scene, &[EOp::Add("Actors".into()), set(format!("Actors[{}].ActorID", have.len()), a)])
        })
    }
    fn add_goal_in(&mut self, q: Key, n: i64, text: &str, target: Option<i64>, shelf: &mut Shelf) -> Result<i64> {
        let (_, d) = self.decode_winner(q)?;
        let have: Vec<i64> = find(&d.nodes, "Objectives").map(|l| l.children.iter().filter_map(|x| whole(x, "ObjectiveIndex")).collect()).unwrap_or_default();
        let g = (n..).find(|x| !have.contains(x)).unwrap();
        let i = have.len();
        let mut ops = vec![EOp::Add("Objectives".into()), set(format!("Objectives[{i}].ObjectiveIndex"), g), word(format!("Objectives[{i}].DisplayText"), text)];
        if let Some(a) = target { ops.extend([EOp::Add(format!("Objectives[{i}].Targets")), set(format!("Objectives[{i}].Targets[0].Target.Alias"), a)]) }
        self.apply_ops(q, &ops)?;
        self.add_deed_in(q, n, &[], &|_| Deed::Show(g), shelf)?;
        Ok(g)
    }

    /// Алиас, за которым стоит эта запись: готовый или новый. Размещённый объект — «конкретный объект», NPC — «уникальный».
    pub fn alias_for(&mut self, q: Key, k: Key) -> Result<i64> {
        if let Some(a) = self.alias_with(q, k) { return Ok(a) }
        self.txn(tf!("{}: новый алиас", self.describe(q)), None, |s| s.alias_for_in(q, k))
    }
    /// Роль, в которой эта запись уже есть. Одну запись в двух ролях игра почти не держит (59 случаев на 6 798), поэтому роль всегда одна.
    fn alias_with(&self, q: Key, k: Key) -> Option<i64> {
        let (p, d) = self.decode_winner(q).ok()?;
        find(&d.nodes, "ReferenceAlias")?.children.iter().find(|a| ["Reference", "Actor", "Object"].iter().any(|f| matches!(find(&a.children, f).and_then(|n| n.val()), Some(Val::Form(x)) if self.global(p, *x) == Some(k)))).and_then(|a| whole(a, "AliasID"))
    }
    fn alias_for_in(&mut self, q: Key, k: Key) -> Result<i64> {
        if let Some(a) = self.alias_with(q, k) { return Ok(a) }
        let sig = self.sig_of(k).context(t!("запись не найдена"))?;
        ensure!(sig == *b"NPC_" || crate::session::WORLD_SIGS.contains(&&sig), tf!("{}: нужен размещённый объект или NPC", self.describe(k)));
        let base = self.placed(k).filter(|x| !x.edid.is_empty()).map(|x| x.edid.to_string()).or_else(|| self.row(k).map(|r| r.edid.to_string())).or_else(|| self.placed(k).and_then(|x| x.base).and_then(|b| self.row(b)).map(|r| r.edid.to_string())).unwrap_or_default();
        let id = self.new_alias_in(q, &base)?;
        self.cast_in(q, id, k, None)?;
        Ok(id)
    }
    /// Предмет, который создаётся в начале квеста внутри алиаса или рядом с ним.
    fn alias_made_in(&mut self, q: Key, item: Key, inside: i64) -> Result<i64> {
        let base = self.row(item).map(|r| r.edid.to_string()).unwrap_or_default();
        let id = self.new_alias_in(q, &base)?;
        self.cast_in(q, id, item, Some(inside))?;
        Ok(id)
    }
    /// Кто или что стоит за алиасом: объект мира, уникальный NPC или предмет, который создаётся внутри другого алиаса.
    pub fn cast_alias(&mut self, q: Key, id: i64, k: Key, inside: Option<i64>) -> Result<()> {
        self.txn(tf!("{}: кто за алиасом", self.describe(q)), None, |s| s.cast_in(q, id, k, inside))
    }
    fn cast_in(&mut self, q: Key, id: i64, k: Key, inside: Option<i64>) -> Result<()> {
        let sig = self.sig_of(k).context(t!("запись не найдена"))?;
        let at = self.alias_at(q, id)?;
        let have = find(&self.decode_winner(q)?.1.nodes, &at).cloned().context(t!("такого алиаса нет"))?;
        // В файлах игры за «уникальным NPC» стоят только уникальные: все 2 900. Обычных стражников много, и квест не знал бы, о ком речь.
        ensure!(sig != *b"NPC_" || self.single(k), tf!("{}: таких в игре может быть много. Выберите одного из них в мире", self.voice_names(q, Who::Npc(k)).into_iter().next().unwrap_or_else(|| self.describe(k))));
        // Поля другого способа заполнения CK рядом не оставляет.
        let old: Vec<EOp> = crate::alias::fill_fields(false).into_iter().filter(|f| have.children.iter().any(|c| c.key == *f && !matches!(c.kind, crate::tree::Kind::Missing(_)))).map(|f| EOp::Remove(format!("{at}.{f}"))).collect();
        self.apply_ops(q, &old)?;
        // Пока роль была пуста, она числилась необязательной.
        let f = self.int_at(q, &format!("{at}.Flags")).unwrap_or(0);
        if f & 2 != 0 { self.apply_ops(q, &[set(format!("{at}.Flags"), f & !2)])? }
        let put = |s: &mut Session, f: &str| s.apply_ops(q, &[EOp::Add(format!("{at}.{f}")), EOp::Set(format!("{at}.{f}"), EVal::Form(Some(k)))]);
        if sig == *b"NPC_" { return put(self, "Actor") }
        if crate::session::WORLD_SIGS.contains(&&sig) { return put(self, "Reference") }
        let place = inside.or_else(|| self.aliases(q).into_iter().find(|a| !a.2 && a.0 != id).map(|a| a.0)).context(t!("предмету нужно место: сначала выберите, у кого или в чём он лежит"))?;
        put(self, "Object")?;
        if self.int_at(q, &format!("{at}.Alias3.Alias")).is_none() { self.apply_ops(q, &[EOp::Add(format!("{at}.Alias3"))])? }
        // «Create: In» — внутри сундука или NPC, «At» — на том месте, где стоит остальное. Флаг 4 — предмет квеста: его нельзя выбросить и продать.
        let f = self.int_at(q, &format!("{at}.Flags")).unwrap_or(0);
        self.apply_ops(q, &[set(format!("{at}.Alias3.Alias"), place), set(format!("{at}.Alias3.Create"), if self.holds(q, place) { 0x8000 } else { 0 }), set(format!("{at}.Flags"), f | 4)])
    }
    /// Один такой NPC на всю игру.
    pub fn single(&self, npc: Key) -> bool {
        self.int_at(npc, "Config.Flags").unwrap_or(0) & 0x20 != 0
    }
    /// Можно ли положить что-то внутрь: сундук и NPC — да, метка и дверь — нет.
    fn holds(&self, q: Key, alias: i64) -> bool {
        let Some(k) = self.role_of(q, alias) else { return true };
        let base = self.placed(k).and_then(|p| p.base).unwrap_or(k);
        matches!(self.sig_of(base).as_ref(), Some(b"NPC_" | b"CONT" | b"LVLN"))
    }
    /// Сменить говорящего во всём разговоре. Реплики, которые говорит кто-то третий, не меняются. Маркеры целей идут за новым собеседником.
    pub fn recast_talk(&mut self, q: Key, root: Key, who: Who, shelf: &mut Shelf) -> Result<()> {
        self.txn(tf!("{}: кто говорит", self.topic_title(root)), None, |s| {
            let all: Vec<Key> = s.talk_infos(root).into_iter().map(|x| x.1).collect();
            let mut main = None;
            for i in all {
                let (p, terms) = Speller::new(s).terms(i, Some(q));
                let was = s.speaker_of(p, &terms);
                if main.is_none() { main = was.map(|x| x.1) }
                if was.is_some() && was.map(|x| x.1) != main { continue }
                let rest = crate::asks::join_terms(terms.iter().enumerate().filter(|(k, _)| was.is_none_or(|w| w.0 != *k)).map(|(_, t)| (t.text.as_str(), t.or)));
                let plan = s.plan_asks(i, Some(q), &terms, Some(who), &rest, &[])?;
                s.put_asks(i, &plan)?;
            }
            let old = match main { Some(Who::Alias(a)) => Some(a), Some(Who::Npc(k)) => s.alias_with(q, k), None => None };
            for n in s.opened_by(q, root) { s.aim_marks(q, n, old, &Spot::Talk(root), shelf)? }
            if let Some(a) = old { s.release(q, a, shelf)? }
            Ok(())
        })
    }
    /// Проверка развилки. `forms` — записи, которые в ней названы: свойства для них появляются сами.
    pub fn set_fork(&mut self, q: Key, n: i64, forms: &[Key], make: &dyn Fn(&[String]) -> String, shelf: &mut Shelf) -> Result<()> {
        self.stage_at(q, n)?;
        self.txn(tf!("{}: проверка развилки", self.describe(q)), None, |s| {
            if !forms.is_empty() { s.ready_script(q, shelf)? }
            let names = forms.iter().map(|f| s.lend(q, *f, shelf)).collect::<Result<Vec<_>>>()?;
            let test = make(&names);
            ensure!(!test.trim().is_empty() && !test.contains(['\n', ';']), t!("проверка — одна строка Papyrus"));
            s.weave_deeds(q, q, Slot::Stage(n as u16, 0), shelf, &|v| for x in v.iter_mut() { if let Deed::Fork(_, a, b) = x.deed.clone() { *x = Step::new(Deed::Fork(test.clone(), a, b)) } })
        })
    }
    fn alias_at(&self, q: Key, id: i64) -> Result<String> {
        let (_, d) = self.decode_winner(q)?;
        find(&d.nodes, "ReferenceAlias").and_then(|l| l.children.iter().position(|a| whole(a, "AliasID") == Some(id))).map(|i| format!("ReferenceAlias[{i}]")).with_context(|| tf!("у квеста нет алиаса с номером {id}"))
    }
    fn new_alias_in(&mut self, q: Key, base: &str) -> Result<i64> {
        let have = self.aliases(q);
        let clean: String = base.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        let base = if clean.is_empty() { "Alias".to_string() } else { clean };
        let name = (1..).map(|i| if i == 1 { base.clone() } else { format!("{base}{i:02}") }).find(|n| !have.iter().any(|a| a.1.eq_ignore_ascii_case(n))).unwrap();
        let n = find(&self.decode_winner(q)?.1.nodes, "ReferenceAlias").map_or(0, |n| n.children.len());
        self.apply_ops(q, &[EOp::Add("ReferenceAlias".into()), word(format!("ReferenceAlias[{n}].AliasName"), &name)])?;
        self.int_at(q, &format!("ReferenceAlias[{n}].AliasID")).context(t!("такого алиаса нет"))
    }

    /// Кого или чего ждёт узел. Роль берётся готовая или заводится, прежняя, если больше не нужна, исчезает; вместе с узлом переезжают
    /// событие, обе верёвочки и маркер цели. `place` — где лежит предмет, если его создаёт сам квест. Возвращает новое место узла.
    pub fn aim_wait(&mut self, q: Key, spot: &Spot, k: Key, place: Option<Key>, shelf: &mut Shelf) -> Result<Spot> {
        self.txn(tf!("{}: кого или чего ждать", self.describe(q)), None, |s| {
            let Spot::Wait(a, _) = spot else { bail!(t!("этот узел ничего не ждёт")) };
            let sig = s.sig_of(k).context(t!("запись не найдена"))?;
            let to = if sig == *b"NPC_" || crate::session::WORLD_SIGS.contains(&&sig) { s.alias_for_in(q, k)? } else {
                let near = match place { Some(p) => s.alias_for_in(q, p)?, None => s.role_place(q, *a).context(t!("предмету нужно место: сначала выберите, у кого или в чём он лежит"))? };
                match s.alias_with(q, k) { Some(b) => { s.cast_in(q, b, k, Some(near))?; b } None => s.alias_made_in(q, k, near)? }
            };
            s.move_wait(q, spot, to, shelf)
        })
    }
    /// То же, но роль уже есть в квесте.
    pub fn aim_wait_at(&mut self, q: Key, spot: &Spot, role: i64, shelf: &mut Shelf) -> Result<Spot> {
        self.txn(tf!("{}: кого или чего ждать", self.describe(q)), None, |s| s.move_wait(q, spot, role, shelf))
    }
    fn move_wait(&mut self, q: Key, spot: &Spot, to: i64, shelf: &mut Shelf) -> Result<Spot> {
        let Spot::Wait(a, sc) = spot else { bail!(t!("этот узел ничего не ждёт")) };
        let (cause, after, then) = {
            let (_, d) = self.decode_winner(q)?;
            let h = hung(&d.nodes).into_iter().find(|h| h.0 == *a && h.2.label.eq_ignore_ascii_case(sc)).context(t!("скрипт не найден"))?;
            told_by(h.2)
        };
        let cause = cause.context(t!("это чужой скрипт: кого он ждёт, меняют в нём самом"))?;
        let mut now = spot.clone();
        if to != *a {
            let Spot::Wait(b, script) = self.add_wait_in(q, to, cause)? else { unreachable!() };
            let w = self.waiter(&script);
            for (name, v) in [(w.2, after), (w.1, then)] { if let Some(v) = v { self.put_hook(q, b, &script, name, v)? } }
            let (path, _) = self.hook(q, *a, sc)?;
            self.apply_ops(q, &[EOp::Remove(path)])?;
            now = Spot::Wait(b, script);
        }
        if let Some(n) = after.filter(|n| *n > 0) { self.aim_marks(q, n, Some(*a), &now, shelf)? }
        if to != *a { self.release(q, *a, shelf)? }
        Ok(now)
    }
    /// Убрать роль, которая больше ни для чего не нужна. Любая настройка или упоминание её сохраняет.
    fn release(&mut self, q: Key, a: i64, shelf: &mut Shelf) -> Result<()> {
        let Ok(at) = self.alias_at(q, a) else { return Ok(()) };
        let (_, d) = self.decode_winner(q)?;
        // Группа — самостоятельное назначение роли, даже когда с неё сняли последний узел.
        let groups = crate::alias_group::Groups::new(&d);
        if groups.members.iter().any(|((loc, _), rows)| !loc && rows.iter().any(|&i| groups.rows[i].id == a)) {
            return Ok(());
        }
        let node = find(&d.nodes, &at).context(t!("такого алиаса нет"))?;
        let plain: Vec<&str> = ["AliasID", "AliasName", "Flags", "VoiceTypes", "AliasEnd"].into_iter().chain(crate::alias::fill_fields(false)).collect();
        if node.children.iter().any(|c| !plain.contains(&c.key) && !matches!(c.kind, crate::tree::Kind::Missing(_)) && !(c.val().is_none() && c.children.is_empty())) { return Ok(()) }
        if hung(&self.decode_winner(q)?.1.nodes).iter().any(|h| h.0 == a) { return Ok(()) }
        let prop = self.fragment_alias_property(q, a)?;
        let own = self.fragment_script(q)?;
        let mine = { let script = &own; tf!("свойство {} скрипта {script}", prop) };
        if self.alias_uses(q, a, None).iter().any(|u| u.1 != mine) { return Ok(()) }
        // Имя роли в коде стадий. Кода не видно — значит, и убирать нельзя.
        if !self.fragments(q)?.is_empty() {
            let Some(t) = shelf.get(&own) else { return Ok(()) };
            let low = prop.to_lowercase();
            let said = |l: &str| { let l = l.trim().to_lowercase(); !l.starts_with(';') && !l.contains(" property ") && l.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|w| w == low) };
            if t.lines().any(said) { return Ok(()) }
        }
        let near = self.role_place(q, a);
        self.unlend_named(q, &[prop], shelf)?;
        self.cut_alias_scripts(q, a)?;
        self.apply_ops(q, &[EOp::Remove(at)])?;
        if let Some(t) = shelf.get(&own) { shelf.put(&own, crate::fragments::sync_aliases(&t, &self.fragment_aliases(q, &own))) }
        // Предмета нет — и место, где он лежал, могло стать ненужным.
        match near { Some(p) if p != a => self.release(q, p, shelf), _ => Ok(()) }
    }
    /// Пустое место для скриптов убранной роли в конце блока скриптов.
    fn cut_alias_scripts(&mut self, q: Key, a: i64) -> Result<()> {
        let (_, d) = self.decode_winner(q)?;
        let all: Vec<&Field> = d.nodes.iter().filter(|n| n.key == "Scripts").flat_map(|n| &n.children).filter(|c| c.key == "AliasScripts").collect();
        let (Some(first), Some(b)) = (all.first(), all.iter().find(|c| whole(c, "Alias") == Some(a))) else { return Ok(()) };
        let r = self.active.records[&q].clone();
        let mut subs = r.subs()?;
        let v = &mut subs[b.loc.sub].data;
        // Перед первым блоком стоит их число.
        let count = first.loc.off.checked_sub(2).context(t!("блок алиасов повреждён"))?;
        ensure!(crate::plugin::u16at(v, count) as usize == all.len(), t!("блок алиасов повреждён"));
        v.drain(b.loc.off..b.loc.off + b.loc.len);
        v[count..count + 2].copy_from_slice(&(all.len() as u16 - 1).to_le_bytes());
        self.put(q, Some(r.with_subs(&subs)));
        Ok(())
    }
    /// Имя скрипта, его свойства «куда» и «после чего» и ссылка на квест, если она ему нужна.
    fn waiter(&self, script: &str) -> (&'static str, &'static str, &'static str, Option<&'static str>) {
        SPARE.iter().map(|s| s.1).find(|s| s.0.eq_ignore_ascii_case(script)).unwrap_or((WAITER, TO[0], AFTER[0], None))
    }

    /// Новый узел «Ждать»: готовый скрипт игры на алиасе. Общий скрипт на алиасе бывает один, поэтому второму ожиданию того же
    /// персонажа достаётся отдельный скрипт игры для его события.
    pub fn add_wait(&mut self, q: Key, alias: i64, cause: Cause) -> Result<Spot> {
        self.txn(tf!("{}: новый узел", self.describe(q)), None, |s| s.add_wait_in(q, alias, cause))
    }
    /// То же, когда ещё не решено, кого ждать: у узла появляется свой пустой алиас.
    pub fn add_wait_new(&mut self, q: Key, cause: Cause) -> Result<Spot> {
        self.txn(tf!("{}: новый узел", self.describe(q)), None, |s| { let a = s.blank_role(q)?; s.add_wait_in(q, a, cause) })
    }
    /// Роль, которую ещё не выбрали. Пустые роли в файлах игры необязательны (892 из 923): обязательная могла бы не дать квесту начаться.
    fn blank_role(&mut self, q: Key) -> Result<i64> {
        let a = self.new_alias_in(q, "Target")?;
        let at = self.alias_at(q, a)?;
        self.apply_ops(q, &[set(format!("{at}.Flags"), 2)])?;
        Ok(a)
    }
    fn add_wait_in(&mut self, q: Key, alias: i64, cause: Cause) -> Result<Spot> {
        ensure!(self.aliases(q).iter().any(|a| a.0 == alias && !a.2), tf!("у квеста нет алиаса с номером {alias}"));
        let w = if self.hook(q, alias, WAITER).is_err() { self.waiter(WAITER) } else {
            SPARE.iter().find(|s| s.0 == cause && self.hook(q, alias, s.1 .0).is_err()).map(|s| s.1).with_context(|| tf!("«{}» уже ждёт другой узел, а двух таких ожиданий игра не различит. Соедините верёвочки с тем узлом или выберите другое событие", self.role_title(q, alias)))?
        };
        self.ensure_active(q)?;
        let list = |s: &Session| -> Result<Option<String>> {
            let (_, d) = s.decode_winner(q)?;
            let Some(top) = d.nodes.iter().find(|n| n.key == "Scripts") else { return Ok(None) };
            Ok(top.children.iter().enumerate().find(|(_, c)| c.key == "AliasScripts" && whole(c, "Alias") == Some(alias)).map(|(i, c)| format!("{}.Scripts", child_path("Scripts", top, i, c))))
        };
        if list(self)?.is_none() { self.add_alias_scripts_in(q, &[alias])? }
        let at = list(self)?.context(t!("нет блока скриптов"))?;
        self.apply_ops(q, &[EOp::AddScript(at, w.0.into())])?;
        if let Some(p) = w.3 {
            let (path, have) = self.hook(q, alias, w.0)?;
            self.apply_ops(q, &[EOp::AddProp(path.clone(), p.into(), 1), EOp::Set(format!("{path}.Property[{}].Form", have.len()), EVal::Form(Some(q)))])?;
        }
        // Стадии «−1» в игре нет: узел без верёвочки ничего не сделает.
        for (n, v) in [(w.1, -1), (w.2, -1)] { self.put_hook(q, alias, w.0, n, v)? }
        if w.0 == WAITER { self.put_hook(q, alias, WAITER, "TriggerType", cause.no())? }
        Ok(Spot::Wait(alias, w.0.into()))
    }
    pub fn set_cause(&mut self, q: Key, alias: i64, script: &str, cause: Cause) -> Result<()> {
        ensure!(script.eq_ignore_ascii_case(WAITER), t!("этот узел ждёт только своего события. Для другого поставьте новый узел «Ждать»"));
        self.txn(tf!("{}: чего ждать", self.describe(q)), None, |s| s.put_hook(q, alias, script, "TriggerType", cause.no()))
    }
    /// Новый разговор: ветка, начальная тема и первая реплика, которую говорит `who`.
    pub fn add_talk(&mut self, q: Key, who: Option<Who>, shelf: &mut Shelf) -> Result<Key> {
        self.txn(tf!("{}: новый разговор", self.describe(q)), None, |s| s.add_talk_in(q, who, None, &[], shelf).map(|x| x.0))
    }
    /// То же с готовым текстом. Возвращает первую тему и новые стадии.
    fn add_talk_in(&mut self, q: Key, who: Option<Who>, text: Option<&str>, names: &[(i64, String)], shelf: &mut Shelf) -> Result<(Key, Vec<(i64, String)>)> {
        let base = self.edid_now(q);
        let name = (1..).map(|i| format!("{base}Talk{i:02}")).find(|n| !self.edid_taken(n) && !self.edid_taken(&format!("{n}Topic")) && !self.fresh_edid(n)).unwrap();
        self.check_edid(&name)?;
        let (_, t) = self.new_branch_in(q, &name)?;
        let i = self.ordered_infos(t)[0];
        if let Some(w) = who { let plan = self.plan_asks(i, Some(q), &[], Some(w), "", &[])?; self.put_asks(i, &plan)? }
        let mut out = vec![];
        if let Some(x) = text {
            let mut old = self.talk_text(q, t, names, shelf);
            // Пока слов нет, говорящего в тексте не видно: назовём его сами.
            if let Some(w) = who { let n = self.who_name(q, w); if !old.who.iter().any(|x| x.0 == n) { old.who.push((n, Some(w))) } }
            out = self.put_talk(&old, x, names, shelf)?.stages;
        }
        Ok((t, out))
    }
    /// Имя уже получила другая запись этой же правки: в общем списке её ещё нет.
    fn fresh_edid(&self, n: &str) -> bool {
        self.active.records.values().any(|r| matches!(&r.h.sig, b"DLBR" | b"DIAL") && r.subs().is_ok_and(|v| v.iter().any(|x| x.sig == *b"EDID" && crate::strings::decode(crate::plugin::cut(&x.data)).eq_ignore_ascii_case(n))))
    }

    /// Убрать узел вместе с его верёвочками.
    pub fn drop_node(&mut self, q: Key, p: &Plot, spot: &Spot, shelf: &mut Shelf) -> Result<()> {
        self.txn(tf!("{}: убрать узел", self.describe(q)), None, |s| {
            match spot {
                Spot::Start => bail!(t!("начало убрать нельзя")),
                Spot::Other(..) => bail!(t!("этот узел живёт в другой записи: откройте её и правьте там")),
                Spot::Stage(n) => {
                    for w in p.wires.iter().filter(|w| w.to == *spot && !matches!(w.from, Spot::Start | Spot::Other(..))) { s.unwire_in(q, w, shelf)? }
                    let logs: Vec<Slot> = s.fragments(q)?.into_iter().map(|e| e.slot).filter(|x| matches!(x, Slot::Stage(k, _) if *k as i64 == *n)).collect();
                    for x in logs { s.weave_deeds(q, q, x, shelf, &|v| v.clear())? }
                    let i = s.stage_at(q, *n)?;
                    s.apply_ops(q, &[EOp::Remove(format!("Stages[{i}]"))])?;
                    // Разговоры и ожидания, которые открывались этой стадией, снова доступны с начала.
                    for w in p.wires.iter().filter(|w| w.from == *spot && matches!(w.to, Spot::Talk(_) | Spot::Wait(..))) { s.unwire_in(q, w, shelf)? }
                    Ok(())
                }
                Spot::Talk(t) => {
                    let all: FxHashSet<Key> = s.talk_infos(*t).into_iter().map(|x| x.0).chain([*t]).collect();
                    ensure!(all.iter().all(|k| key_plugin(*k) == s.active.idx), t!("разговор из чужого плагина не удалить"));
                    let mut gone: Vec<Key> = all.iter().copied().filter(|k| s.active_refs(*k).into_iter().all(|r| s.sig_of(r) != Some(*b"INFO") || s.parent(r).is_some_and(|p| all.contains(&p.0)))).collect();
                    gone.extend(s.form_of(*t, "Branch"));
                    s.remove_in(&gone).map(|_| ())
                }
                Spot::Wait(a, sc) => { let (path, _) = s.hook(q, *a, sc)?; s.apply_ops(q, &[EOp::Remove(path)])?; s.release(q, *a, shelf) }
                Spot::Scene(k) => {
                    ensure!(key_plugin(*k) == s.active.idx, t!("сцену из чужого плагина не удалить"));
                    for w in p.wires.iter().filter(|w| w.to == *spot && matches!(w.from, Spot::Stage(_))) { s.unwire_in(q, w, shelf)? }
                    s.unlend(q, *k, shelf)?;
                    s.remove_in(&[*k]).map(|_| ())
                }
            }
        })
    }
}
/// Первые слова: подпись на верёвочке и в замечаниях.
pub fn brief(t: &str) -> String {
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() > 34 { t.chars().take(33).chain(['…']).collect() } else { t }
}

// ───── заготовки ─────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mould {
    Fetch,
    Kill,
    Tell,
    Choice,
}
/// Из чего собрать квест: кто даёт задание, о ком или о чём оно, где лежит предмет и сколько заплатят.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cast {
    pub giver: Option<Key>,
    pub about: Option<Key>,
    pub place: Option<Key>,
    pub pay: i64,
}
impl Mould {
    pub const ALL: [Mould; 4] = [Mould::Fetch, Mould::Kill, Mould::Tell, Mould::Choice];
    pub fn title(self) -> &'static str {
        match self { Mould::Fetch => t!("Принеси предмет"), Mould::Kill => t!("Убей и вернись"), Mould::Tell => t!("Поговори и вернись"), Mould::Choice => t!("Выбор с двумя концовками") }
    }
}
/// Золото игры.
const GOLD: Key = 0xF;

impl Session {
    /// Готовый квест по заготовке. Возвращает его и имена стадий для схемы.
    pub fn mould(&mut self, what: Mould, edid: &str, name: &str, c: Cast, shelf: &mut Shelf) -> Result<(Key, Vec<(i64, String)>)> {
        self.check_edid(edid)?;
        let giver = c.giver.context(t!("выберите, кто даёт задание"))?;
        let about = c.about.context(t!("выберите, о ком или о чём задание"))?;
        self.txn(tf!("Квест по заготовке: {name}"), None, |s| {
            let q = s.create_in(*b"QUST", edid, None)?;
            // Запуск вместе с игрой и обычный приоритет побочного квеста.
            let f = s.int_at(q, "General.Flags").unwrap_or(0);
            if find(&s.decode_winner(q)?.1.nodes, "Name").and_then(|n| n.val()).is_none() { s.apply_ops(q, &[EOp::Add("Name".into())])? }
            s.apply_ops(q, &[word("Name", name), set("General.Flags", f | 0x11), set("General.Priority", 50), set("General.Type", 8)])?;
            let who = s.alias_for_in(q, giver)?;
            let me = Who::Alias(who);
            let boss = s.who_name(q, me);
            let gold = s.sig_of(GOLD) == Some(*b"MISC") && c.pay > 0;
            let mut names: Vec<(i64, String)> = vec![];
            let mut stage = |s: &mut Session, n: &str, log: &str, end: Option<bool>, shelf: &mut Shelf| -> Result<i64> {
                let k = s.add_step_in(q, if end.is_some() { Kind::End } else { Kind::Step }, shelf)?;
                if end == Some(false) { s.put_end(q, k, end)?; s.weave_deeds(q, q, Slot::Stage(k as u16, 0), shelf, &|v| v.clear())? }
                let i = s.stage_at(q, k)?;
                if !log.is_empty() { s.apply_ops(q, &[word(format!("Stages[{i}].LogEntries[0].LogEntry"), log)])? }
                names.push((k, n.to_string()));
                Ok(k)
            };
            let took = stage(s, t!("согласен"), t!("Я взялся за это поручение."), None, shelf)?;
            let thing = |s: &Session, k: Key| s.row(k).map(|r| r.name.to_string()).filter(|n| !n.is_empty()).or_else(|| s.row(k).map(|r| r.edid.to_string())).or_else(|| s.placed(k).and_then(|p| p.base).and_then(|b| s.row(b)).map(|r| r.name.to_string())).unwrap_or_default();
            let what_name = thing(s, about);
            let offer = tf!("> Чем могу помочь?\n    {boss}: Есть одно дело. Возьмёшься?\n    > Возьмусь.\n        {boss}: Спасибо! Буду ждать.  → {}\n    > Не сейчас.\n        {boss}: Как знаешь.  → конец", t!("согласен"));
            let back = |ok: &str| tf!("> Всё сделано.\n    {boss}: Вот это дело! Держи награду.  → {ok}  → конец");
            // Стадия, после которой пора возвращаться.
            let ready = match what {
                Mould::Fetch | Mould::Kill | Mould::Tell => stage(s, match what { Mould::Fetch => t!("найдено"), Mould::Kill => t!("убит"), _ => t!("поговорили") }, "", None, shelf)?,
                Mould::Choice => took,
            };
            let win = stage(s, t!("успех"), t!("Дело сделано, награда получена."), Some(true), shelf)?;
            let lose = if what == Mould::Choice { Some(stage(s, t!("отказ"), t!("Я поступил по-своему."), Some(false), shelf)?) } else { None };
            let gate = |s: &mut Session, t: Key, from: i64, shut: &[i64]| s.put_gate(q, t, &BTreeSet::from([from]), &shut.iter().map(|n| (*n, true)).collect::<Vec<_>>());
            let known = names.clone();
            let (t, _) = s.add_talk_in(q, Some(me), Some(&offer), &known, shelf)?;
            s.put_gate(q, t, &BTreeSet::new(), &[(took, true)])?;
            // О ком задание.
            let target = match what {
                Mould::Fetch => match s.sig_of(about) {
                    Some(x) if crate::session::WORLD_SIGS.contains(&&x) => s.alias_for_in(q, about)?,
                    _ => { let place = c.place.context(t!("выберите, где лежит предмет: сундук, NPC или место"))?; let at = s.alias_for_in(q, place)?; s.alias_made_in(q, about, at)? }
                },
                _ => s.alias_for_in(q, about)?,
            };
            let words = match what { Mould::Fetch => tf!("Найти: {what_name}"), Mould::Kill => tf!("Убить: {what_name}"), Mould::Tell | Mould::Choice => tf!("Поговорить: {what_name}") };
            let g = s.add_goal_in(q, took, &words, Some(target), shelf)?;
            match what {
                Mould::Fetch | Mould::Kill => {
                    let w = s.add_wait_in(q, target, if what == Mould::Fetch { Cause::Taken } else { Cause::Dead })?;
                    s.wire_in(q, &Spot::Stage(took), &w, None, 0, shelf)?;
                    s.wire_in(q, &w, &Spot::Stage(ready), None, 0, shelf)?;
                    if what == Mould::Kill { let at = s.alias_at(q, target)?; let f = s.int_at(q, &format!("{at}.Flags")).unwrap_or(0); s.apply_ops(q, &[set(format!("{at}.Flags"), f | 16)])? }
                }
                Mould::Tell => {
                    let him = Who::Alias(target);
                    let n = s.who_name(q, him);
                    let (t, _) = s.add_talk_in(q, Some(him), Some(&tf!("> Меня прислали поговорить.\n    {n}: Хорошо, что ты здесь. Передай, что я всё понял.  → {}  → конец", t!("поговорили"))), &known, shelf)?;
                    gate(s, t, took, &[ready])?;
                }
                Mould::Choice => {
                    let him = Who::Alias(target);
                    let n = s.who_name(q, him);
                    let (t, _) = s.add_talk_in(q, Some(him), Some(&tf!("> Мне нужно с тобой поговорить.\n    {n}: Знаю, зачем ты здесь. И что ты решишь?\n    > Сделаю, как просили.\n        {n}: Что ж, твоё право.  → {}  → конец\n    > Я на твоей стороне.\n        {n}: Спасибо. Этого я не забуду.  → {}  → конец", t!("успех"), t!("отказ"))), &known, shelf)?;
                    gate(s, t, took, &[win, lose.unwrap_or(win)])?;
                }
            }
            if ready != took {
                s.add_deed_in(q, ready, &[], &|_| Deed::Done(g), shelf)?;
                s.add_goal_in(q, ready, &tf!("Вернуться: {boss}"), Some(who), shelf)?;
                let (t, _) = s.add_talk_in(q, Some(me), Some(&back(t!("успех"))), &known, shelf)?;
                gate(s, t, ready, &[win])?;
            }
            if let Some(x) = lose { s.add_deed_in(q, x, &[], &|_| Deed::Fail(g), shelf)? }
            if gold { s.add_deed_in(q, win, &[GOLD], &|n| Deed::Give(n[0].clone(), c.pay), shelf)? }
            if what == Mould::Fetch {
                let name = s.aliases(q).into_iter().find(|a| a.0 == target).map(|a| a.1).unwrap_or_default();
                s.add_deed_in(q, win, &[], &|_| Deed::Take(format!("Alias_{name}"), 1), shelf)?;
            }
            Ok((q, names))
        })
    }
}

// ───── прогон ─────

/// Прохождение схемы по шагам. Бой, пути и чужие скрипты проверяет только игра.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub done: BTreeSet<i64>,
    /// Что случилось, по порядку.
    pub story: Vec<(Spot, String)>,
    pub over: Option<bool>,
    /// Развилка, которая ждёт решения.
    pub fork: Option<i64>,
}
impl Run {
    pub fn new(p: &Plot) -> Run {
        let mut r = Run::default();
        for w in p.wires.iter().filter(|w| w.how == How::First) { if let Spot::Stage(n) = w.to { r.reach(p, n) } }
        r
    }
    /// Стадия пройдена: журнал, цели и всё, что идёт следом само.
    pub fn reach(&mut self, p: &Plot, n: i64) {
        // Стадию игра отмечает один раз.
        if self.over.is_some() || !self.done.insert(n) { return }
        let me = Spot::Stage(n);
        let Some(node) = p.node(&me) else { return self.story.push((me, tf!("стадии {n} в квесте нет"))) };
        self.story.push((me.clone(), if node.log.is_empty() { if node.title.is_empty() { tf!("стадия {n}") } else { node.title.clone() } } else { node.log.clone() }));
        for s in &node.steps {
            let goal = |g: i64| p.goals.iter().find(|x| x.0 == g).map_or(g.to_string(), |x| x.1.clone());
            match &s.deed {
                Deed::Show(g) => self.story.push((me.clone(), tf!("новая цель: {}", goal(*g)))),
                Deed::Done(g) => self.story.push((me.clone(), tf!("цель выполнена: {}", goal(*g)))),
                Deed::Give(x, n) => self.story.push((me.clone(), tf!("игрок получил: {x} × {n}"))),
                Deed::Take(x, n) => self.story.push((me.clone(), tf!("игрок отдал: {x} × {n}"))),
                Deed::Stage(to) => self.reach(p, *to),
                Deed::Fork(..) => self.fork = Some(n),
                _ => {}
            }
        }
        if let Some(e) = node.end { if self.over.is_none() { self.over = Some(e); self.story.push((me, if e { t!("квест пройден").into() } else { t!("квест провален").into() })) } }
    }
    /// Что игрок может сделать сейчас: верёвочки из разговоров, ожиданий и сцен, которые уже открыты.
    pub fn ways<'a>(&self, p: &'a Plot) -> Vec<&'a Wire> {
        if self.over.is_some() { return vec![] }
        if let Some(n) = self.fork { return p.wires.iter().filter(|w| w.from == Spot::Stage(n) && matches!(w.how, How::Goes(_, 1 | 2))).collect() }
        let open = |s: &Spot| { let mut v = p.wires.iter().filter(|w| w.to == *s).peekable(); v.peek().is_some() && v.any(|w| match &w.from { Spot::Start => true, Spot::Stage(n) => self.done.contains(n), _ => false }) };
        p.wires.iter().filter(|w| !matches!(w.from, Spot::Start | Spot::Stage(_)) && open(&w.from) && !matches!(w.to, Spot::Stage(n) if self.done.contains(&n))).collect()
    }
    pub fn go(&mut self, p: &Plot, w: &Wire) {
        self.fork = None;
        if let Spot::Stage(n) = w.to {
            let title = p.node(&w.from).map_or(String::new(), |n| n.title.clone());
            if !matches!(w.from, Spot::Stage(_)) { self.story.push((w.from.clone(), if w.label.is_empty() { title } else { format!("{title}: {}", brief(&w.label)) })) }
            self.reach(p, n)
        }
    }
}

// ───── расположение ─────

/// Где стоят узлы и как названы стадии. В плагине хранить это негде, поэтому рядом с исходниками лежит отдельный файл. Без него
/// узлы встают сами, а квест не меняется.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    pub quests: std::collections::BTreeMap<Key, Sheet>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub at: std::collections::BTreeMap<Spot, (f32, f32)>,
    pub names: std::collections::BTreeMap<i64, String>,
}
impl Sheet {
    pub fn list(&self) -> Vec<(i64, String)> {
        self.names.iter().filter(|x| !x.1.is_empty()).map(|(n, t)| (*n, t.clone())).collect()
    }
}
impl Places {
    /// Строки «вид<Tab>…». Записи названы плагином и номером: от порядка загрузки файл не зависит.
    pub fn write(&self, s: &Session) -> String {
        let now = |k: Key| s.renames().get(&k).copied().unwrap_or(k);
        let form = |k: Key| { let k = now(k); format!("{}|{:06X}", s.plugin(key_plugin(k)).name, crate::session::key_id(k)) };
        let mut o = format!("; {}\n", t!("ForgeKit: расположение узлов и имена стадий на схемах квестов"));
        for (q, sheet) in self.quests.iter().filter(|x| s.exists(now(*x.0))) {
            if sheet.at.is_empty() && sheet.names.is_empty() { continue }
            o += &format!("quest\t{}\n", form(*q));
            for (spot, (x, y)) in &sheet.at {
                let id = match spot { Spot::Start => "start".into(), Spot::Stage(n) => format!("stage {n}"), Spot::Talk(k) => format!("talk {}", form(*k)), Spot::Scene(k) => format!("scene {}", form(*k)), Spot::Wait(a, t) => format!("wait {a} {t}"), Spot::Other(k, t) => format!("other {} {t}", form(*k)) };
                o += &format!("at\t{id}\t{x:.0}\t{y:.0}\n");
            }
            for (n, t) in sheet.names.iter().filter(|x| !x.1.is_empty()) { o += &format!("name\t{n}\t{}\n", t.replace(['\t', '\n', '\r'], " ")) }
        }
        o
    }
    pub fn read(t: &str, s: &Session) -> Places {
        let form = |x: &str| -> Option<Key> { let (p, id) = x.rsplit_once('|')?; let i = (0..=s.active.idx).find(|i| s.plugin(*i).name.eq_ignore_ascii_case(p))?; Some(crate::session::key(i, u32::from_str_radix(id, 16).ok()?)) };
        let mut out = Places::default();
        let mut q = None;
        for l in t.lines() {
            let v: Vec<&str> = l.split('\t').collect();
            match (v[..].first().copied(), q) {
                (Some("quest"), _) => q = v.get(1).and_then(|x| form(x)),
                (Some("at"), Some(k)) if v.len() == 4 => {
                    // Имя плагина бывает с пробелами, имя скрипта — нет.
                    let (kind, rest) = v[1].split_once(' ').unwrap_or((v[1], ""));
                    let spot = match kind {
                        "start" => Some(Spot::Start), "stage" => rest.parse().ok().map(Spot::Stage), "talk" => form(rest).map(Spot::Talk), "scene" => form(rest).map(Spot::Scene),
                        "wait" => rest.split_once(' ').and_then(|(a, t)| Some(Spot::Wait(a.parse().ok()?, t.into()))),
                        "other" => rest.rsplit_once(' ').and_then(|(f, t)| Some(Spot::Other(form(f)?, t.into()))),
                        _ => None,
                    };
                    if let (Some(x), Ok(a), Ok(b)) = (spot, v[2].parse::<f32>(), v[3].parse::<f32>()) { if a.is_finite() && b.is_finite() { out.quests.entry(k).or_default().at.insert(x, (a, b)); } }
                }
                (Some("name"), Some(k)) if v.len() == 3 => if let Ok(n) = v[1].parse() { out.quests.entry(k).or_default().names.insert(n, v[2].into()); },
                _ => {}
            }
        }
        out
    }
}

/// Расстановка слева направо: глубина — кратчайший путь от начала. Размер узла знает тот, кто рисует.
pub fn arrange(p: &Plot, size: &dyn Fn(&Node) -> (f32, f32), gap: (f32, f32)) -> FxHashMap<Spot, (f32, f32)> {
    let at: FxHashMap<&Spot, usize> = p.nodes.iter().enumerate().map(|(i, n)| (n.spot(), i)).collect();
    let mut deep: Vec<Option<usize>> = vec![None; p.nodes.len()];
    let mut order: Vec<usize> = vec![];
    // Сначала то, что идёт от начала, затем узлы без входа, потом замкнутые круги.
    let into: FxHashSet<&Spot> = p.wires.iter().map(|w| &w.to).collect();
    let mut roots: Vec<usize> = (0..p.nodes.len()).collect();
    roots.sort_by_key(|&i| (*p.nodes[i].spot() != Spot::Start, into.contains(p.nodes[i].spot()), i));
    for r in roots {
        if deep[r].is_some() { continue }
        deep[r] = Some(0);
        let mut q = std::collections::VecDeque::from([r]);
        while let Some(i) = q.pop_front() {
            order.push(i);
            for w in p.wires.iter().filter(|w| w.from == *p.nodes[i].spot()) {
                if let Some(&t) = at.get(&w.to) { if deep[t].is_none() { deep[t] = Some(deep[i].unwrap() + 1); q.push_back(t) } }
            }
        }
    }
    let cols = deep.iter().flatten().max().map_or(0, |m| m + 1);
    let wide: Vec<f32> = (0..cols).map(|c| p.nodes.iter().enumerate().filter(|(i, _)| deep[*i] == Some(c)).map(|(_, n)| size(n).0).fold(0.0, f32::max)).collect();
    let mut next = vec![0f32; cols];
    let mut want: FxHashMap<usize, f32> = FxHashMap::default();
    let mut out = FxHashMap::default();
    for i in order {
        let c = deep[i].unwrap();
        let y = next[c].max(want.get(&i).copied().unwrap_or(0.0));
        let x: f32 = wide[..c].iter().map(|w| w + gap.0).sum();
        out.insert(p.nodes[i].spot().clone(), (x, y));
        next[c] = y + size(&p.nodes[i]).1 + gap.1;
        for w in p.wires.iter().filter(|w| w.from == *p.nodes[i].spot()) { if let Some(&t) = at.get(&w.to) { want.entry(t).or_insert(y); } }
    }
    out
}
