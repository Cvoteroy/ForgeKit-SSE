//! Как заполняется алиас: рамка «Fill Type» в окнах CK «Reference Alias» и «Location Alias». У каждого способа свои поля,
//! чужих рядом с ними CK не оставляет: так у всех 735 алиасов открытых модов.
use crate::session::{EOp, EVal, Key, Session};
use crate::tree::{find, Kind, Node, Val};
use anyhow::{ensure, Context, Result};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fill {
    /// Пусто: заполнит скрипт или другой алиас.
    Empty,
    Specific,
    /// Уникальный NPC. Только у ссылок.
    Unique,
    /// Объект нужного вида из алиаса локации, а у локации — место, связанное с объектом из алиаса ссылки.
    Through,
    External,
    /// Создать предмет или NPC. Только у ссылок.
    Create,
    Match,
}
impl Fill {
    pub fn all(location: bool) -> &'static [Fill] {
        use Fill::*;
        if location { &[Empty, Specific, Through, External, Match] } else { &[Empty, Specific, Unique, Through, External, Create, Match] }
    }
    pub fn title(self, location: bool) -> &'static str {
        match (self, location) {
            (Fill::Empty, _) => t!("Скриптом или другим алиасом"),
            (Fill::Specific, false) => t!("Конкретный объект"),
            (Fill::Specific, true) => t!("Конкретная локация"),
            (Fill::Unique, _) => t!("Уникальный NPC"),
            (Fill::Through, false) => t!("Объект из алиаса локации"),
            (Fill::Through, true) => t!("Локация объекта из алиаса"),
            (Fill::External, _) => t!("Алиас другого квеста"),
            (Fill::Create, _) => t!("Создать предмет или NPC"),
            (Fill::Match, _) => t!("Найти подходящее"),
        }
    }
    /// Поля этого способа. Первые обязательны, остальные — по желанию.
    pub fn fields(self, location: bool) -> (&'static [&'static str], &'static [&'static str]) {
        match (self, location) {
            (Fill::Empty, _) => (&[], &[]),
            (Fill::Specific, false) => (&["Reference"], &[]),
            (Fill::Unique, _) => (&["Actor"], &[]),
            (Fill::Through, false) => (&["Alias", "RefType"], &[]),
            (Fill::External, _) => (&["Quest", "Alias2"], &[]),
            (Fill::Create, _) => (&["Object", "Alias3", "Level"], &[]),
            (Fill::Match, false) => (&[], &["Alias4", "NearType", "Event", "Data"]),
            (Fill::Specific, true) => (&["Location"], &[]),
            (Fill::Through, true) => (&["Alias", "Keyword"], &[]),
            (Fill::Match, true) => (&[], &["FromEvent", "EventData"]),
        }
    }
}
/// Все поля способов заполнения алиаса.
pub fn fill_fields(location: bool) -> Vec<&'static str> {
    Fill::all(location).iter().flat_map(|f| { let (a, b) = f.fields(location); a.iter().chain(b) }).copied().collect()
}
fn there(n: &Node, key: &str) -> bool {
    n.children.iter().any(|c| c.key == key && !matches!(c.kind, Kind::Missing(_)))
}
/// Каким способом заполняется этот алиас.
pub fn fill_of(n: &Node, location: bool) -> Fill {
    let own = |f: &Fill| { let (a, b) = f.fields(location); a.iter().chain(b).any(|k| there(n, k)) };
    if let Some(f) = Fill::all(location).iter().find(|f| own(f)) { return *f }
    if n.children.iter().any(|c| c.key == "MatchConditions" && !c.children.is_empty()) { Fill::Match } else { Fill::Empty }
}

impl Session {
    /// PlayerRef — встроенная ссылка Skyrim.esm. В дереве записей её может не быть.
    pub fn player_ref(&self) -> Option<Key> {
        let i = self.base.plugins.iter().position(|p| p.name.eq_ignore_ascii_case("Skyrim.esm"))?;
        Some(crate::session::key(i as u16, crate::place::PLAYER_REF))
    }

    pub fn set_player_alias(&mut self, q: Key, path: &str) -> Result<()> {
        ensure!(path.starts_with("ReferenceAlias[") && path.ends_with(']') && !path.contains('.'), t!("так этот алиас не заполняется"));
        let player = self.player_ref().context(t!("Для выбора игрока загрузите Skyrim.esm"))?;
        let mut ops = self.fill_ops(q, path, Fill::Specific)?;
        ops.push(EOp::Set(format!("{path}.Reference"), EVal::Form(Some(player))));
        self.edit(q, &ops)
    }

    fn alias_node(&self, q: Key, path: &str) -> Result<Node> {
        let (_, d) = self.decode_winner(q)?;
        find(&d.nodes, path).cloned().context(t!("такого алиаса нет"))
    }
    /// Сменить способ заполнения: лишние поля убираются, нужные появляются.
    pub fn set_fill(&mut self, q: Key, path: &str, to: Fill) -> Result<()> {
        let ops = self.fill_ops(q, path, to)?;
        if ops.is_empty() { return Ok(()) }
        self.edit(q, &ops)
    }
    fn fill_ops(&self, q: Key, path: &str, to: Fill) -> Result<Vec<EOp>> {
        let n = self.alias_node(q, path)?;
        self.fill_node_ops(q, path, to, &n)
    }
    fn fill_node_ops(&self, q: Key, path: &str, to: Fill, n: &Node) -> Result<Vec<EOp>> {
        let loc = path.starts_with("LocationAlias");
        ensure!(Fill::all(loc).contains(&to), t!("так этот алиас не заполняется"));
        let (need, may) = to.fields(loc);
        let mut ops: Vec<EOp> = fill_fields(loc).into_iter().filter(|k| there(n, k) && !need.contains(k) && !may.contains(k)).map(|k| EOp::Remove(format!("{path}.{k}"))).collect();
        // Уровень у создаваемого предмета ставит сама правка, как только появляется предмет.
        let fresh: Vec<&str> = need.iter().copied().filter(|k| !there(n, k) && *k != "Level").collect();
        ops.extend(fresh.iter().map(|k| EOp::Add(format!("{path}.{k}"))));
        // Условия поиска у других способов ни на что не влияют, но при смене туда и обратно их жаль терять: они остаются.
        if to == Fill::Create && fresh.contains(&"Alias3") {
            // Предмет создаётся внутри или рядом с другим алиасом: берём первый, кроме самого себя.
            let me = find(&n.children, "AliasID").and_then(|x| x.val()).cloned();
            if let Some(a) = self.aliases(q).into_iter().find(|a| !a.2 && Some(&Val::Int(a.0)) != me.as_ref()) { ops.push(EOp::Set(format!("{path}.Alias3.Alias"), EVal::Val(Val::Int(a.0)))) }
        }
        Ok(ops)
    }
    pub fn set_group_fill(&mut self, q: Key, group: &crate::alias_group::GroupKey, choice: Option<Fill>) -> Result<()> {
        let (p, d) = self.decode_winner(q)?;
        let groups = crate::alias_group::Groups::new(&d);
        let rows = groups.sorted(group);
        ensure!(rows.len() >= 2 && (choice.is_some() || !group.0), t!("так этот алиас не заполняется"));
        let mut ops = vec![];
        for row in rows {
            ops.extend(self.fill_node_ops(q, &row.path, choice.unwrap_or(Fill::Specific), row.node)?);
            let reference = format!("{}.Reference", row.path);
            if choice.is_none() {
                let player = self.player_ref().context(t!("Для выбора игрока загрузите Skyrim.esm"))?;
                ops.push(EOp::Set(reference, EVal::Form(Some(player))));
            } else if choice == Some(Fill::Specific) && !group.0 && self.player_ref().is_some_and(|player|
                matches!(find(&row.node.children, "Reference").and_then(Node::val), Some(Val::Form(f)) if self.global(p, *f) == Some(player))) {
                ops.push(EOp::Set(reference, EVal::Form(None)));
            }
        }
        if ops.is_empty() { return Ok(()) }
        self.edit(q, &ops)
    }

    /// «Near Alias»: искать возле другого алиаса — среди связанных с ним через Linked Ref. Иной близости CK не знает.
    pub fn set_near(&mut self, q: Key, path: &str, alias: Option<i64>) -> Result<()> {
        let n = self.alias_node(q, path)?;
        let at = |k: &str| format!("{path}.{k}");
        let two = ["Alias4", "NearType"];
        let ops: Vec<EOp> = match alias {
            None => two.into_iter().filter(|k| there(&n, k)).map(|k| EOp::Remove(at(k))).collect(),
            Some(a) => two.into_iter().filter(|k| !there(&n, k)).map(|k| EOp::Add(at(k))).chain([EOp::Set(at("Alias4"), EVal::Val(Val::Int(a)))]).collect(),
        };
        if ops.is_empty() { return Ok(()) }
        self.edit(q, &ops)
    }
    /// «From Event»: брать участника события, которое запустило квест. Событие у алиаса всегда то же, что у квеста.
    pub fn set_from_event(&mut self, q: Key, path: &str, who: Option<i64>) -> Result<()> {
        let (ev, data) = if path.starts_with("LocationAlias") { ("FromEvent", "EventData") } else { ("Event", "Data") };
        let n = self.alias_node(q, path)?;
        let at = |k: &str| format!("{path}.{k}");
        let Some(who) = who else {
            let ops: Vec<EOp> = [ev, data].into_iter().filter(|k| there(&n, k)).map(|k| EOp::Remove(at(k))).collect();
            return if ops.is_empty() { Ok(()) } else { self.edit(q, &ops) };
        };
        let event = self.int_at(q, "Event").context(t!("у квеста не выбрано событие: вкладка «Данные», поле «Событие»"))?;
        let mut ops: Vec<EOp> = [ev, data].into_iter().filter(|k| !there(&n, k)).map(|k| EOp::Add(at(k))).collect();
        ops.extend([EOp::Set(at(ev), EVal::Val(Val::Int(event))), EOp::Set(at(data), EVal::Val(Val::Int(who)))]);
        self.edit(q, &ops)
    }
}
