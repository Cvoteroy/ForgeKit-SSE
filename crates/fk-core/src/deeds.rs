//! Код стадии и реплики действиями: «дать 300 Gold001», «показать цель 10», «дальше — стадия 20». В CK это пишут на Papyrus руками.
//!
//! Чего здесь не узнали, остаётся строками кода и не меняется. Без исходника действия читаются из собранного скрипта, но только для показа.
use crate::fragments::{self, Entry, Slot};
use crate::pex::Library;
use crate::pexfile::{op, Func, V};
use crate::scripts::{with_property, NewProp};
use crate::session::{EOp, EVal, Key, Session};
use crate::tree::{find, Val};
use crate::Sig;
use anyhow::{bail, ensure, Context, Result};

/// Что происходит. Вещи названы свойствами скрипта: `Gold001`, `Alias_Smith`.
#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    /// Перейти к стадии своего квеста.
    Stage(i64),
    Show(i64),
    Done(i64),
    Fail(i64),
    AllDone,
    Give(String, i64),
    Take(String, i64),
    Enable(String),
    Disable(String),
    /// Начать другой квест или сцену.
    Begin(String),
    /// Остановить: пустое имя — свой квест.
    Halt(String),
    Move(String, String),
    /// Напасть на игрока.
    Attack(String),
    /// Проверка на Papyrus и куда идти, если она верна и если нет.
    Fork(String, i64, Option<i64>),
    Code(String),
}
/// Действие и строки, которыми оно записано: нетронутое пишется обратно ими же.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub deed: Deed,
    raw: Option<String>,
}
impl Step {
    pub fn new(deed: Deed) -> Step {
        Step { deed, raw: None }
    }
    pub fn text(&self) -> String {
        self.raw.clone().unwrap_or_else(|| self.deed.code())
    }
}
/// Обращение к размещённому объекту: алиас сначала спрашивают, кто в нём.
fn thing(n: &str) -> String {
    if n.to_lowercase().starts_with("alias_") { format!("{n}.GetReference()") } else { n.to_string() }
}
impl Deed {
    pub fn code(&self) -> String {
        match self {
            Deed::Stage(n) => format!("SetStage({n})"),
            Deed::Show(n) => format!("SetObjectiveDisplayed({n})"),
            Deed::Done(n) => format!("SetObjectiveCompleted({n})"),
            Deed::Fail(n) => format!("SetObjectiveFailed({n})"),
            Deed::AllDone => "CompleteAllObjectives()".into(),
            Deed::Give(x, n) => format!("Game.GetPlayer().AddItem({}, {n})", thing(x)),
            Deed::Take(x, n) => format!("Game.GetPlayer().RemoveItem({}, {n})", thing(x)),
            Deed::Enable(x) => format!("{}.Enable()", thing(x)),
            Deed::Disable(x) => format!("{}.Disable()", thing(x)),
            Deed::Begin(x) => format!("{x}.Start()"),
            Deed::Halt(x) if x.is_empty() => "Stop()".into(),
            Deed::Halt(x) => format!("{x}.Stop()"),
            Deed::Move(x, to) => format!("{}.MoveTo({})", thing(x), thing(to)),
            Deed::Attack(x) if x.to_lowercase().starts_with("alias_") => format!("{x}.GetActorReference().StartCombat(Game.GetPlayer())"),
            Deed::Attack(x) => format!("{x}.StartCombat(Game.GetPlayer())"),
            Deed::Fork(t, a, None) => format!("If {t}\n    SetStage({a})\nEndIf"),
            Deed::Fork(t, a, Some(b)) => format!("If {t}\n    SetStage({a})\nElse\n    SetStage({b})\nEndIf"),
            Deed::Code(t) => t.clone(),
        }
    }
    /// Свойства, которые называет действие.
    pub fn things(&self) -> Vec<&str> {
        match self {
            Deed::Give(x, _) | Deed::Take(x, _) | Deed::Enable(x) | Deed::Disable(x) | Deed::Begin(x) | Deed::Attack(x) => vec![x],
            Deed::Halt(x) if !x.is_empty() => vec![x],
            Deed::Move(a, b) => vec![a, b],
            _ => vec![],
        }
    }
    /// На какие стадии своего квеста переводит.
    pub fn stages(&self) -> Vec<i64> {
        match self {
            Deed::Stage(n) => vec![*n],
            Deed::Fork(_, a, b) => [Some(*a), *b].into_iter().flatten().collect(),
            _ => vec![],
        }
    }
}

/// Вызов, который занимает строку целиком: «кто.Функция(доводы)».
fn call(l: &str) -> Option<(String, String, Vec<String>)> {
    let l = l.trim();
    let open = {
        // Скобка последнего вызова в цепочке.
        let mut deep = 0;
        l.strip_suffix(')')?;
        l.char_indices().rev().find(|(_, c)| { match c { ')' => deep += 1, '(' => deep -= 1, _ => {} } deep == 0 })?.0
    };
    let (head, args) = (&l[..open], &l[open + 1..l.len() - 1]);
    let (who, name) = head.rsplit_once('.').unwrap_or(("", head));
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') || l.contains(['"', ';', '=']) { return None }
    let (mut v, mut deep, mut cur) = (vec![], 0, String::new());
    for c in args.chars() {
        match c { '(' => deep += 1, ')' => deep -= 1, _ => {} }
        if c == ',' && deep == 0 { v.push(std::mem::take(&mut cur).trim().to_string()) } else { cur.push(c) }
    }
    if !cur.trim().is_empty() || !v.is_empty() { v.push(cur.trim().to_string()) }
    Some((who.trim().to_string(), name.to_lowercase(), v))
}
fn plain(x: &str) -> bool {
    !x.is_empty() && x.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !x.starts_with(|c: char| c.is_ascii_digit())
}
/// Имя свойства, за которым стоит объект: `Alias_X.GetReference()` и `Alias_X.GetActorRef()` — это «Alias_X».
fn named(x: &str) -> Option<String> {
    let low = x.to_lowercase();
    for t in [".getreference()", ".getref()", ".getactorreference()", ".getactorref()"] {
        if let Some(n) = low.strip_suffix(t) { return plain(n).then(|| x[..n.len()].to_string()) }
    }
    plain(x).then(|| x.to_string())
}
/// Одна строка. `own` — указывает ли свойство на этот же квест.
fn line(l: &str, own: &dyn Fn(&str) -> bool) -> Option<Deed> {
    let (who, f, a) = call(l)?;
    let low = who.to_lowercase();
    let me = matches!(low.as_str(), "" | "self" | "getowningquest()") || own(&who);
    let n = |i: usize| a.get(i).and_then(|x| x.parse::<i64>().ok());
    // «Показать» с последним доводом false — уже другое действие.
    let plain_flag = a.len() == 1 || a.len() == 2 && matches!(a[1].to_lowercase().as_str(), "true" | "1");
    let player = matches!(low.as_str(), "game.getplayer()" | "playerref" | "alias_player.getreference()");
    Some(match f.as_str() {
        "setstage" | "setcurrentstageid" if me && a.len() == 1 => Deed::Stage(n(0)?),
        "setobjectivedisplayed" if me && plain_flag => Deed::Show(n(0)?),
        "setobjectivecompleted" if me && plain_flag => Deed::Done(n(0)?),
        "setobjectivefailed" if me && plain_flag => Deed::Fail(n(0)?),
        "completeallobjectives" if me && a.is_empty() => Deed::AllDone,
        "stop" if a.is_empty() && me => Deed::Halt(String::new()),
        "additem" if player && matches!(a.len(), 1 | 2) => Deed::Give(named(&a[0])?, if a.len() == 1 { 1 } else { n(1)? }),
        "removeitem" if player && matches!(a.len(), 1 | 2) => Deed::Take(named(&a[0])?, if a.len() == 1 { 1 } else { n(1)? }),
        "enable" if a.is_empty() => Deed::Enable(named(&who)?),
        "disable" if a.is_empty() => Deed::Disable(named(&who)?),
        "start" if a.is_empty() && !me => Deed::Begin(named(&who)?),
        "stop" if a.is_empty() => Deed::Halt(named(&who)?),
        "moveto" if a.len() == 1 => Deed::Move(named(&who)?, named(&a[0])?),
        "startcombat" if a.len() == 1 && a[0].eq_ignore_ascii_case("game.getplayer()") => Deed::Attack(named(&who)?),
        _ => return None,
    })
}
/// Код фрагмента действиями. Незнакомые строки подряд становятся одним куском «как есть».
pub fn read(code: &str, own: &dyn Fn(&str) -> bool) -> Vec<Step> {
    let l: Vec<&str> = code.lines().collect();
    let (mut out, mut i): (Vec<Step>, usize) = (vec![], 0);
    let word = |i: usize| l.get(i).map(|x| x.trim().to_lowercase()).unwrap_or_default();
    let to = |i: usize| match l.get(i).and_then(|x| line(x, own)) { Some(Deed::Stage(n)) => Some(n), _ => None };
    while i < l.len() {
        if let Some(t) = l[i].trim().get(..3).filter(|t| t.eq_ignore_ascii_case("if ")).map(|_| l[i].trim()[3..].trim()) {
            let hit = match (to(i + 1), word(i + 2).as_str(), to(i + 3), word(i + 4).as_str()) {
                (Some(a), "endif", ..) => Some((a, None, 3)),
                (Some(a), "else", Some(b), "endif") => Some((a, Some(b), 5)),
                _ => None,
            };
            if let Some((a, b, n)) = hit.filter(|_| !t.contains(';')) {
                out.push(Step { deed: Deed::Fork(t.to_string(), a, b), raw: Some(l[i..i + n].join("\n")) });
                i += n;
                continue;
            }
            // Чужое ветвление целиком: иначе его середина выглядела бы безусловными действиями.
            let mut deep = 0;
            let mut e = i;
            while e < l.len() {
                let w = word(e);
                deep += (w.starts_with("if ") || w.starts_with("if(") || w.starts_with("while")) as i32 - (w.starts_with("endif") || w.starts_with("endwhile")) as i32;
                e += 1;
                if deep == 0 { break }
            }
            raw(&mut out, &l[i..e]);
            i = e;
            continue;
        }
        match line(l[i], own) {
            Some(d) => out.push(Step { deed: d, raw: Some(l[i].to_string()) }),
            None => raw(&mut out, &l[i..i + 1]),
        }
        i += 1;
    }
    out.retain(|s| !matches!(&s.deed, Deed::Code(t) if t.trim().is_empty()));
    out
}
fn raw(out: &mut Vec<Step>, l: &[&str]) {
    let t = l.join("\n");
    match out.last_mut() {
        Some(Step { deed: Deed::Code(x), raw }) => { *x += "\n"; *x += &t; *raw = Some(x.clone()) }
        _ => out.push(Step { deed: Deed::Code(t.clone()), raw: Some(t) }),
    }
}
pub fn write(v: &[Step]) -> String {
    v.iter().map(Step::text).collect::<Vec<_>>().join("\n")
}

/// Действия из собранного скрипта: исходника чужого мода обычно нет.
fn read_pex(f: &Func, own: &dyn Fn(&str) -> bool) -> Vec<Deed> {
    let mut held: Vec<(String, String)> = vec![];
    let (call, cast, assign) = (op("callmethod"), op("cast"), op("assign"));
    let id = |v: &V| if let V::Id(x) = v { x.clone() } else { String::new() };
    let mut out = vec![];
    for i in &f.code {
        // Свойство хранится в переменной «::Имя_var», ответы вызовов — во временных.
        let who = |v: &V, held: &[(String, String)]| -> String {
            let x = id(v);
            held.iter().rev().find(|h| h.0.eq_ignore_ascii_case(&x)).map(|h| h.1.clone()).unwrap_or_else(|| x.strip_prefix("::").and_then(|x| x.strip_suffix("_var")).unwrap_or(&x).to_string())
        };
        if (i.op == cast || i.op == assign) && i.args.len() == 2 {
            let x = match &i.args[1] { V::Int(n) => n.to_string(), V::Bool(b) => b.to_string(), v => who(v, &held) };
            held.push((id(&i.args[0]), x));
        }
        if i.op == op("callstatic") && i.args.len() == 3 && id(&i.args[1]).eq_ignore_ascii_case("GetPlayer") { held.push((id(&i.args[2]), "Game.GetPlayer()".into())) }
        if i.op != call || i.args.len() != 3 { continue }
        let (name, obj) = (id(&i.args[0]), who(&i.args[1], &held));
        let arg = |v: &V| match v { V::Int(n) => n.to_string(), V::Bool(b) => b.to_string(), V::Float(x) => x.to_string(), V::Str(_) | V::None => "?".into(), V::Id(_) => who(v, &held) };
        let mut a: Vec<String> = i.extra.iter().map(arg).collect();
        // Компилятор дописывает доводы по умолчанию: без них строка узнаётся так же, как в исходнике.
        let keep = match name.to_lowercase().as_str() { "additem" | "removeitem" => 2, "enable" | "disable" | "start" | "stop" => 0, "moveto" | "startcombat" => 1, "setobjectivedisplayed" | "setobjectivecompleted" | "setobjectivefailed" => 2, _ => a.len() };
        a.truncate(keep);
        let text = format!("{}{name}({})", if obj.is_empty() || obj.eq_ignore_ascii_case("self") { String::new() } else { format!("{obj}.") }, a.join(", "));
        held.push((id(&i.args[2]), match name.to_lowercase().as_str() { "getowningquest" => "self".into(), "getreference" | "getref" | "getactorreference" | "getactorref" => obj.clone(), _ => text.clone() }));
        if let Some(d) = line(&text, own) { out.push(d) } else if !name.to_lowercase().starts_with("get") { out.push(Deed::Code(text)) }
    }
    out
}

/// Исходники, которые правка меняет вместе с записями. Что лежит на диске, а что открыто в редакторе, знает тот, кто их держит.
pub struct Shelf<'a> {
    load: &'a dyn Fn(&str) -> Option<String>,
    lib: Option<&'a Library>,
    /// Изменённое: имя, прежний текст, новый.
    pub out: Vec<(String, Option<String>, String)>,
}
impl<'a> Shelf<'a> {
    pub fn new(load: &'a dyn Fn(&str) -> Option<String>, lib: Option<&'a Library>) -> Shelf<'a> {
        Shelf { load, lib, out: vec![] }
    }
    /// На какие стадии переводит собранный скрипт: вызовы `SetStage` с числом. Чей это квест, отсюда не узнать.
    pub(crate) fn sets(&self, script: &str) -> std::collections::BTreeSet<i64> {
        let Some(o) = self.lib.and_then(|l| l.object(script)) else { return Default::default() };
        o.states.iter().flat_map(|s| &s.1).flat_map(|f| read_pex(&f.1, &|_| true)).flat_map(|d| d.stages()).collect()
    }
    pub(crate) fn get(&self, n: &str) -> Option<String> {
        self.out.iter().find(|x| x.0.eq_ignore_ascii_case(n)).map(|x| x.2.clone()).or_else(|| (self.load)(n)).map(|t| t.replace("\r\n", "\n"))
    }
    pub(crate) fn put(&mut self, n: &str, t: String) {
        let t = t.replace("\r\n", "\n");
        match self.out.iter_mut().find(|x| x.0.eq_ignore_ascii_case(n)) {
            Some(x) => x.2 = t,
            None => { let was = (self.load)(n).map(|t| t.replace("\r\n", "\n")); if was.as_ref() != Some(&t) { self.out.push((n.into(), was, t)) } }
        }
    }
}

/// Тип свойства Papyrus для записи.
pub fn papyrus_type(sig: Sig) -> &'static str {
    match &sig {
        b"NPC_" => "ActorBase", b"ACHR" => "Actor", b"REFR" | b"PGRE" | b"PMIS" | b"PHZD" | b"PARW" | b"PBAR" | b"PBEA" | b"PCON" | b"PFLA" => "ObjectReference", b"QUST" => "Quest", b"SCEN" => "Scene",
        b"WEAP" => "Weapon", b"ARMO" => "Armor", b"MISC" => "MiscObject", b"KEYM" => "Key", b"BOOK" => "Book", b"ALCH" => "Potion", b"INGR" => "Ingredient", b"AMMO" => "Ammo", b"SCRL" => "Scroll", b"SLGM" => "SoulGem",
        b"LVLI" => "LeveledItem", b"SPEL" => "Spell", b"PERK" => "Perk", b"FACT" => "Faction", b"GLOB" => "GlobalVariable", b"MESG" => "Message", b"FLST" => "FormList", b"CONT" => "Container", b"KYWD" => "Keyword",
        _ => "Form",
    }
}

impl Session {
    /// Какие свойства скрипта указывают на этот квест: `MyQuest.SetStage(20)` — то же, что `SetStage(20)`.
    fn quest_props(&self, k: Key, quest: Key) -> Vec<String> {
        let Ok((p, d)) = self.decode_winner(k) else { return vec![] };
        let mut v = vec![];
        for s in d.nodes.iter().filter(|n| n.key == "Scripts").flat_map(|n| &n.children).filter(|n| n.key == "Script") {
            for x in &s.children {
                let is = |key: &str| find(&x.children, key).and_then(|n| n.val().cloned());
                if matches!(is("Form"), Some(Val::Form(f)) if self.global(p, f) == Some(quest)) && !matches!(is("Alias"), Some(Val::Int(a)) if a >= 0) { v.push(x.label.to_string()) }
            }
        }
        v
    }
    /// Действия фрагмента и можно ли их править: без исходника они только видны.
    pub fn deeds(&self, k: Key, quest: Key, e: &Entry, shelf: &Shelf) -> (Vec<Step>, bool) {
        let props = self.quest_props(k, quest);
        let own = |n: &str| props.iter().any(|p| p.eq_ignore_ascii_case(n));
        if let Some(c) = shelf.get(&e.script).and_then(|t| fragments::get_code(&t, &e.func)) {
            // Первая строка кода реплики и пакета у CK бывает служебной.
            return (read(&c, &own), true);
        }
        let f = shelf.lib.and_then(|l| l.object(&e.script)).and_then(|o| o.states.into_iter().flat_map(|s| s.1).find(|f| f.0.eq_ignore_ascii_case(&e.func)).map(|f| f.1));
        (f.map_or(vec![], |f| read_pex(&f, &own).into_iter().map(Step::new).collect()), false)
    }
    /// Изменить код одного места: фрагмент появляется, меняется или исчезает вместе с текстом скрипта.
    pub(crate) fn weave(&mut self, k: Key, slot: Slot, shelf: &mut Shelf, f: &dyn Fn(&str) -> Result<String>) -> Result<()> {
        let sig = self.ensure_active(k)?.h.sig;
        let (all, name) = (self.fragments(k)?, self.fragment_script(k)?);
        let have = all.iter().find(|e| e.slot == slot).cloned();
        let mut src = match shelf.get(&name) {
            Some(t) => t,
            // Имя уже записано в плагине, а исходника нет: новый файл потерял бы чужой код.
            None if !all.is_empty() => bail!(tf!("исходник {name}.psc не найден. Без него код этого места не изменить: положите исходник в Source\\Scripts")),
            None => fragments::new_source(sig, &name),
        };
        let old = match &have { Some(e) => fragments::get_code(&src, &e.func).with_context(|| tf!("в скрипте нет пометок фрагмента {}", e.func))?, None => String::new() };
        let new = f(&old)?;
        if new.trim() == old.trim() { return Ok(()) }
        match (have, new.trim().is_empty()) {
            (Some(e), true) => { self.put_fragment(k, slot, &e.script, None)?; src = fragments::remove(&src, &e.func) }
            (Some(e), false) => { src = fragments::set_code(&src, &e.func, &new)?; self.touch(k) }
            (None, _) => {
                let (t, func) = fragments::add(&src, sig)?;
                self.put_fragment(k, slot, &name, Some(&func))?;
                src = fragments::set_code(&t, &func, &new)?;
            }
        }
        // Алиас могли создать после кода: без свойства в записи `Alias_Имя` в игре пуст, и действие молча пропадает.
        if sig == *b"QUST" && !self.fragments(k)?.is_empty() { self.sync_alias_props(k, &name)? }
        if sig == *b"QUST" { src = fragments::sync_aliases(&src, &self.aliases(k).into_iter().map(|a| (a.1, a.2)).collect::<Vec<_>>()) }
        shelf.put(&name, src);
        Ok(())
    }
    /// Поменять список действий в этом месте.
    pub(crate) fn weave_deeds(&mut self, k: Key, quest: Key, slot: Slot, shelf: &mut Shelf, f: &dyn Fn(&mut Vec<Step>)) -> Result<()> {
        let props = self.quest_props(k, quest);
        // Реплика и сцена — не квест: к стадиям они идут через него.
        let far = self.sig_of(k) != Some(*b"QUST");
        self.weave(k, slot, shelf, &|c| {
            let mut v = read(c, &|n| props.iter().any(|p| p.eq_ignore_ascii_case(n)));
            f(&mut v);
            Ok(v.iter().map(|s| match (&s.raw, &s.deed) {
                (None, Deed::Stage(n)) if far => format!("GetOwningQuest().SetStage({n})"),
                _ => s.text(),
            }).collect::<Vec<_>>().join("\n"))
        })
    }
    /// Дать скрипту фрагментов свойство, которое указывает на запись: строка в исходнике и значение у записи. Возвращает имя свойства.
    pub(crate) fn lend(&mut self, k: Key, form: Key, shelf: &mut Shelf) -> Result<String> {
        let sig = self.sig_of(form).context(t!("запись не найдена"))?;
        self.ensure_active(k)?;
        let script = self.fragment_script(k)?;
        let base: String = Some(self.edid_now(form)).filter(|e| !e.is_empty()).or_else(|| self.placed(form).map(|p| p.edid.to_string())).unwrap_or_default().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        let base = if base.is_empty() || base.starts_with(|c: char| c.is_ascii_digit()) { format!("{}_{:06X}", papyrus_type(sig), crate::session::key_id(form)) } else { base };
        let has = |s: &Session| -> Result<Vec<(String, Option<Key>)>> {
            let (p, d) = s.decode_winner(k)?;
            Ok(d.nodes.iter().filter(|n| n.key == "Scripts").flat_map(|n| &n.children).filter(|n| n.key == "Script" && n.label.eq_ignore_ascii_case(&script)).flat_map(|n| &n.children)
                .map(|x| (x.label.to_string(), match find(&x.children, "Form").and_then(|n| n.val()) { Some(Val::Form(f)) => s.global(p, *f), _ => None })).collect())
        };
        let have = has(self)?;
        if let Some(x) = have.iter().find(|x| x.1 == Some(form)) { return Ok(x.0.clone()) }
        let src = shelf.get(&script).with_context(|| tf!("исходник {script}.psc не найден. Без него код этого места не изменить: положите исходник в Source\\Scripts"))?;
        let low = src.to_lowercase();
        let name = (1..).map(|i| if i == 1 { base.clone() } else { format!("{base}_{i}") }).find(|n| !have.iter().any(|x| x.0.eq_ignore_ascii_case(n)) && !low.contains(&format!(" property {} ", n.to_lowercase()))).unwrap();
        shelf.put(&script, with_property(&src, &NewProp { ty: papyrus_type(sig).into(), name: name.clone(), ..Default::default() })?);
        let (_, d) = self.decode_winner(k)?;
        let list = d.nodes.iter().find(|n| n.key == "Scripts").context(t!("нет блока скриптов"))?;
        let i = list.children.iter().filter(|n| n.key == "Script").position(|n| n.label.eq_ignore_ascii_case(&script)).context(t!("скрипт не добавлен"))?;
        let path = format!("Scripts.Script[{i}]");
        let at = list.children.iter().filter(|n| n.key == "Script").nth(i).map_or(0, |n| n.children.len());
        self.apply_ops(k, &[EOp::AddProp(path.clone(), name.clone(), 1), EOp::Set(format!("{path}.Property[{at}].Form"), EVal::Form(Some(form)))])?;
        Ok(name)
    }
    /// Забрать у скрипта фрагментов свойство, которое указывает на эту запись: её удаляют.
    pub(crate) fn unlend(&mut self, k: Key, form: Key, shelf: &mut Shelf) -> Result<()> {
        let p = self.decode_winner(k)?.0;
        let gone: Vec<String> = self.script_props(k)?.into_iter().filter(|x| x.1.is_some_and(|f| self.global(p, f) == Some(form))).map(|x| x.0).collect();
        self.unlend_named(k, &gone, shelf)
    }
    /// Свойства скрипта фрагментов: имя и запись.
    fn script_props(&self, k: Key) -> Result<Vec<(String, Option<u32>)>> {
        let script = self.fragment_script(k)?;
        let (_, d) = self.decode_winner(k)?;
        Ok(d.nodes.iter().filter(|n| n.key == "Scripts").flat_map(|n| &n.children).filter(|n| n.key == "Script" && n.label.eq_ignore_ascii_case(&script)).flat_map(|n| &n.children)
            .map(|x| (x.label.to_string(), match find(&x.children, "Form").and_then(|n| n.val()) { Some(Val::Form(f)) => Some(*f), _ => None })).collect())
    }
    /// То же по именам свойств.
    pub(crate) fn unlend_named(&mut self, k: Key, names: &[String], shelf: &mut Shelf) -> Result<()> {
        let script = self.fragment_script(k)?;
        let (_, d) = self.decode_winner(k)?;
        let mut gone = vec![];
        for top in d.nodes.iter().filter(|n| n.key == "Scripts") {
            for (i, sc) in top.children.iter().enumerate().filter(|x| x.1.key == "Script" && x.1.label.eq_ignore_ascii_case(&script)) {
                let at = crate::tree::child_path("Scripts", top, i, sc);
                for (j, x) in sc.children.iter().enumerate() {
                    if names.iter().any(|n| x.label.eq_ignore_ascii_case(n)) { gone.push((crate::tree::child_path(&at, sc, j, x), x.label.to_lowercase())) }
                }
            }
        }
        for (path, _) in gone.iter().rev() { self.apply_ops(k, &[EOp::Remove(path.clone())])? }
        if let Some(t) = shelf.get(&script).filter(|_| !gone.is_empty()) {
            let dead = |l: &str| { let w: Vec<String> = l.split_whitespace().map(str::to_lowercase).collect(); matches!(&w[..], [_, p, n, a] if p == "property" && a == "auto" && gone.iter().any(|g| g.1 == *n)) };
            shelf.put(&script, t.split('\n').filter(|l| !dead(l)).collect::<Vec<_>>().join("\n"));
        }
        Ok(())
    }
    /// Скрипт фрагментов есть и у записи, и исходником — даже если кода пока нет.
    pub(crate) fn ready_script(&mut self, k: Key, shelf: &mut Shelf) -> Result<()> {
        let sig = self.ensure_active(k)?.h.sig;
        let name = self.fragment_script(k)?;
        if shelf.get(&name).is_none() {
            ensure!(self.fragments(k)?.is_empty(), tf!("исходник {name}.psc не найден. Без него код этого места не изменить: положите исходник в Source\\Scripts"));
            shelf.put(&name, fragments::new_source(sig, &name));
        }
        let (_, d) = self.decode_winner(k)?;
        if !d.nodes.iter().filter(|n| n.key == "Scripts").flat_map(|n| &n.children).any(|n| n.key == "Script" && n.label.eq_ignore_ascii_case(&name)) {
            self.apply_ops(k, &[EOp::AddScript("Scripts".into(), name)])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_is_told_as_deeds_and_unknown_lines_survive() {
        let code = "; начало\nSetObjectiveDisplayed(10)\nMyQuest.SetStage(30)\nGame.GetPlayer().AddItem(Gold001, 300)\nAlias_Smith.GetActorRef().StartCombat(Game.GetPlayer())\nAlias_Door.GetReference().Disable()\n\
            If Game.GetPlayer().GetItemCount(Sword) >= 1\n\tSetStage(40)\nElse\n\tSetStage(50)\nEndIf\nif x\n  SetStage(60)\n  y()\nendif\nSetObjectiveDisplayed(10, false)\nMyScene.Start()\nOther.SetStage(5)\nStop()";
        let v = read(code, &|n| n == "MyQuest");
        let d: Vec<Deed> = v.iter().map(|s| s.deed.clone()).collect();
        assert_eq!(d, [
            Deed::Code("; начало".into()), Deed::Show(10), Deed::Stage(30), Deed::Give("Gold001".into(), 300), Deed::Attack("Alias_Smith".into()), Deed::Disable("Alias_Door".into()),
            Deed::Fork("Game.GetPlayer().GetItemCount(Sword) >= 1".into(), 40, Some(50)), Deed::Code("if x\n  SetStage(60)\n  y()\nendif\nSetObjectiveDisplayed(10, false)".into()),
            Deed::Begin("MyScene".into()), Deed::Code("Other.SetStage(5)".into()), Deed::Halt(String::new()),
        ]);
        assert_eq!(write(&v), code, "нетронутое пишется теми же буквами");
        // Что пишем сами, сами и узнаём.
        for x in &d {
            let back = read(&x.code(), &|_| false);
            assert_eq!(back.iter().map(|s| s.deed.clone()).collect::<Vec<_>>(), [x.clone()], "{}", x.code());
        }
    }
}
