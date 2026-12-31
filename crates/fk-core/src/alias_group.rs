//! Группы вычисляются из одной записи QUST. Индексы строк соответствуют списку редактора.
use crate::session::{EOp, EVal, Key, Refs, Session};
use crate::tree::{find, Decoded, Kind, Node, Val};
use anyhow::{ensure, Result};
use std::collections::{BTreeMap, HashMap, HashSet};

pub type GroupKey = (bool, String);
pub const MAX_COUNT: usize = 999;

pub fn alias_split(name: &str) -> Option<(&str, u32)> {
    let b = name.as_bytes();
    let mut i = b.len();
    while i > 0 && b[i - 1].is_ascii_digit() {
        i -= 1;
    }
    if i == b.len() || i == 0 {
        return None;
    }
    Some((&name[..i], name[i..].parse::<u32>().ok()?))
}

pub struct AliasRow<'a> {
    pub node: &'a Node,
    pub path: String,
    pub id: i64,
    pub name: String,
    pub loc: bool,
    pub num: Option<u32>,
    pub base: Option<String>,
}

#[derive(Default)]
pub struct Groups<'a> {
    pub rows: Vec<AliasRow<'a>>,
    /// В порядке записи, в том числе если между участниками есть другие алиасы.
    pub members: HashMap<GroupKey, Vec<usize>>,
}
impl<'a> Groups<'a> {
    pub fn new(d: &'a Decoded) -> Self {
        let mut out = Self::default();
        for (list, loc) in [("ReferenceAlias", false), ("LocationAlias", true)] {
            let Some(n) = find(&d.nodes, list) else { continue };
            for (i, node) in n.children.iter().enumerate() {
                let get = |k| find(&node.children, k).and_then(Node::val);
                let id = match get("AliasID") { Some(Val::Int(v)) => *v, _ => -1 };
                let name = match get("AliasName") { Some(Val::Str(s)) => s.clone(), _ => String::new() };
                let (base, num) = alias_split(&name).map_or((None, None), |(b, n)| (Some(b.to_owned()), Some(n)));
                if let Some(b) = &base { out.members.entry((loc, b.clone())).or_default().push(out.rows.len()); }
                out.rows.push(AliasRow { node, path: format!("{list}[{i}]"), id, name, loc, num, base });
            }
        }
        out.members.retain(|_, v| v.len() >= 2);
        out
    }
    pub fn sorted(&self, key: &GroupKey) -> Vec<&AliasRow<'a>> {
        let mut v: Vec<_> = self.rows.iter().filter(|r| r.loc == key.0 && r.base.as_ref() == Some(&key.1)).collect();
        v.sort_by_key(|r| (r.num, r.id));
        v
    }
}

/// Индексы строк относятся к тому же снимку QUST, что и Groups.
pub struct Differences {
    /// При равенстве частот нет единственного образца.
    pub example: Option<usize>,
    pub fields: BTreeMap<usize, Vec<String>>,
}

// Сравниваем данные без смещений, служебных счётчиков и подписей из интерфейса.
// Для VMAD важны имена, для условий, пакетов и массивов — порядок.
#[derive(PartialEq, Eq, Hash)]
enum Content<'a> {
    Missing,
    Marker,
    Int(i64),
    Float(u32),
    Div(u64),
    Text(&'a str),
    Local(u32),
    Form(u32),
    Bytes(&'a [u8]),
    Children(Vec<(&'static str, Content<'a>)>),
    Properties(Vec<(String, Content<'a>)>),
    Array(u8, Vec<Content<'a>>),
}

fn content(n: &Node) -> Content<'_> {
    use crate::tree::Vm;
    match &n.kind {
        Kind::Missing(_) => Content::Missing,
        Kind::Leaf(_, v) => match v {
            Val::None => Content::Marker,
            Val::Int(x) => Content::Int(*x),
            Val::F32(x) => Content::Float(x.to_bits()),
            Val::Div(x) => Content::Div(x.to_bits()),
            Val::Str(x) => Content::Text(x),
            Val::LStr(id, None) => Content::Local(*id),
            Val::LStr(_, Some(x)) => Content::Text(x),
            Val::Form(x) => Content::Form(*x),
            Val::Bytes(x) => Content::Bytes(x),
        },
        Kind::Vm(Vm::Script | Vm::Scripts, _) => {
            let mut fields: Vec<_> = n.children.iter().map(|c| (c.label.to_ascii_lowercase(), content(c))).collect();
            fields.sort_by(|a, b| a.0.cmp(&b.0));
            Content::Properties(fields)
        }
        Kind::Vm(Vm::Array(ty), _) => Content::Array(*ty, n.children.iter().map(content).collect()),
        _ => Content::Children(n.children.iter().map(|c| (c.key, content(c))).collect()),
    }
}

impl Groups<'_> {
    pub fn differences(&self, d: &Decoded) -> HashMap<GroupKey, Differences> {
        let mut scripts = HashMap::new();
        if let Some(vm) = find(&d.nodes, "Scripts") {
            for block in vm.children.iter().filter(|n| n.key == "AliasScripts") {
                if let (Some(Val::Int(id)), Some(list)) = (find(&block.children, "Alias").and_then(Node::val), find(&block.children, "Scripts")) {
                    if !list.children.is_empty() { scripts.insert(*id, list); }
                }
            }
        }
        let mut result = HashMap::new();
        for (key, members) in &self.members {
            let mut variants = HashMap::new();
            for &i in members {
                let row = &self.rows[i];
                let mut fields: BTreeMap<_, _> = row.node.children.iter()
                    .filter(|n| !matches!(n.key, "AliasID" | "AliasName" | "AliasEnd") && !matches!(n.kind, Kind::Missing(_)))
                    .map(|n| (n.key, content(n))).collect();
                if let Some(list) = scripts.get(&row.id) { fields.insert("Scripts", content(list)); }
                variants.entry(fields).or_insert_with(Vec::new).push(i);
            }
            if variants.len() < 2 { continue; }
            let (base, common) = variants.iter().max_by_key(|(_, rows)| rows.len()).unwrap();
            let tied = variants.values().filter(|rows| rows.len() == common.len()).count() > 1;
            let example = (!tied).then_some(common[0]);
            let mut fields = BTreeMap::new();
            let mut all = std::collections::BTreeSet::new();
            for (variant, rows) in &variants {
                if std::ptr::eq(base, variant) { continue; }
                let mut labels = vec![];
                for &field in base.keys().chain(variant.keys().filter(|k| !base.contains_key(*k))) {
                    if base.get(field) == variant.get(field) { continue; }
                    let label = if field == "Scripts" { t!("Скрипты").to_owned() } else {
                        find(&self.rows[common[0]].node.children, field).or_else(|| find(&self.rows[rows[0]].node.children, field))
                            .map_or_else(|| field.to_owned(), |n| n.label.to_string())
                    };
                    labels.push(label);
                }
                if tied { all.extend(labels); }
                else { for &i in rows { fields.insert(i, labels.clone()); } }
            }
            if tied {
                let labels: Vec<_> = all.into_iter().collect();
                for &i in members { fields.insert(i, labels.clone()); }
            }
            result.insert(key.clone(), Differences { example, fields });
        }
        result
    }
}

pub enum Change<'a> {
    Create(usize, &'a HashSet<i64>),
    Include(&'a HashSet<i64>),
    Rename(&'a str),
    Resize(usize),
    Delete,
}

impl Session {
    pub fn change_alias_group(&mut self, q: Key, key: &GroupKey, change: Change<'_>, refs: Option<&Refs>) -> Result<()> {
        ensure!(self.sig_of(q) == Some(*b"QUST"), t!("такого алиаса нет"));
        let (_, d) = self.decode_winner(q)?;
        let groups = Groups::new(&d);
        let mut rows = groups.sorted(key);
        let mut ids = HashSet::new();
        ensure!(groups.rows.iter().all(|r| r.id >= 0 && ids.insert(r.id)), t!("Некорректные номера алиасов"));
        if !matches!(change, Change::Create(..)) { ensure!(rows.len() >= 2, t!("такого алиаса нет")); }
        let base = match change { Change::Rename(s) => s, _ => &key.1 };
        ensure!(!base.is_empty() && !base.ends_with(|c: char| c.is_ascii_digit()) && !base.contains(char::is_control), t!("Имя базы не должно быть пустым и заканчиваться цифрой"));
        if let Change::Create(_, picked) | Change::Include(picked) = change {
            let before = rows.len();
            rows.extend(groups.rows.iter().filter(|r| r.loc == key.0 && r.base.as_ref() != Some(&key.1) && picked.contains(&r.id)));
            ensure!(rows.len() == before + picked.len(), t!("такого алиаса нет"));
        }
        let count = match change {
            Change::Create(n, _) => {
                ensure!(n >= rows.len(), tf!("Выбрано алиасов больше, чем количество ({})", n));
                n
            }
            Change::Resize(n) => n,
            Change::Delete => 0,
            _ => rows.len(),
        };
        ensure!(matches!(change, Change::Delete) || (2..=MAX_COUNT).contains(&count), t!("В группе должно быть от 2 до 999 алиасов"));
        let selected: HashSet<_> = rows.iter().map(|r| r.id).collect();
        if matches!(change, Change::Rename(_)) {
            let n = base;
            ensure!(!groups.rows.iter().any(|r| !selected.contains(&r.id) && r.loc == key.0 && r.base.as_deref() == Some(base)), tf!("имя {n} уже занято другим алиасом"));
        }
        let mut taken: HashSet<_> = groups.rows.iter().filter(|r| !selected.contains(&r.id)).map(|r| r.name.to_lowercase()).collect();
        let mut ops = vec![];
        let mut names = vec![];
        for i in 0..count {
            let n = if matches!(change, Change::Rename(_)) { format!("{base}{}", &rows[i].name[key.1.len()..]) } else { format!("{base}{i:02}") };
            ensure!(taken.insert(n.to_lowercase()), tf!("имя {n} уже занято другим алиасом"));
            if let Some(r) = rows.get(i) {
                if r.name != n { ops.push(EOp::Set(format!("{}.AliasName", r.path), EVal::Val(Val::Str(n)))); }
            } else { names.push(n); }
        }
        let check: Vec<_> = rows.iter().skip(count).map(|r| r.id).collect();
        let removed: HashSet<_> = check.iter().copied().collect();
        if let Some((id, k, why)) = self.alias_uses_many(q, &check, refs).first() {
            anyhow::bail!(tf!("Алиас {id} используется в {} ({why})", self.describe(*k)));
        }
        for r in groups.rows.iter().rev().filter(|r| removed.contains(&r.id)) { ops.push(EOp::Remove(r.path.clone())); }
        if ops.is_empty() && names.is_empty() { return Ok(()); }
        let list = if key.0 { "LocationAlias" } else { "ReferenceAlias" };
        let at = groups.rows.iter().filter(|r| r.loc == key.0).count();
        let template = rows.first().filter(|_| !names.is_empty()).map(|r| self.lift(q, &r.path)).transpose()?;
        let first = (ids.into_iter().max().unwrap_or(-1) + 1).max(self.int_at(q, "NextAliasID").unwrap_or(0));
        if !names.is_empty() { ensure!(first + names.len() as i64 <= 32768, t!("слишком много алиасов")); }
        self.txn(tf!("{}: группа алиасов", self.describe(q)), None, |s| {
            s.ensure_active(q)?;
            if !removed.is_empty() { s.remove_alias_blocks(q, &removed)?; }
            s.apply_ops(q, &ops)?;
            for (i, name) in names.iter().enumerate() {
                let index = at + i;
                if let Some(clip) = &template {
                    s.lay_in(q, list, index, std::slice::from_ref(clip))?;
                    s.apply_ops(q, &[EOp::Set(format!("{list}[{index}].AliasID"), EVal::Val(Val::Int(first + i as i64)))])?;
                } else { s.apply_ops(q, &[EOp::Add(list.into())])?; }
                s.apply_ops(q, &[EOp::Set(format!("{list}[{index}].AliasName"), EVal::Val(Val::Str(name.clone())))])?;
            }
            if template.is_some() {
                if s.int_at(q, "NextAliasID").is_some() {
                    s.apply_ops(q, &[EOp::Set("NextAliasID".into(), EVal::Val(Val::Int(first + names.len() as i64)))])?;
                }
                s.copy_alias_blocks(q, rows[0].id, first..first + names.len() as i64)?;
            }
            Ok(())
        })
    }

    fn remove_alias_blocks(&mut self, q: Key, removed: &HashSet<i64>) -> Result<()> {
        let (_, d) = self.decode_winner(q)?;
        let Some(sc) = find(&d.nodes, "Scripts") else { return Ok(()) };
        if matches!(sc.kind, Kind::Missing(_)) { return Ok(()); }
        let r = self.active.records[&q].clone();
        let mut subs = r.subs()?;
        let mut tail = crate::fragments::read(*b"QUST", &subs)?;
        let mut blocks = vec![];
        for b in sc.children.iter().filter(|n| n.key == "AliasScripts") {
            let Some(Val::Int(id)) = find(&b.children, "Alias").and_then(Node::val) else { anyhow::bail!(t!("блок алиасов повреждён")); };
            blocks.push((removed.contains(id), &subs[b.loc.sub].data[b.loc.off..b.loc.off + b.loc.len]));
        }
        if !blocks.iter().any(|b| b.0) { return Ok(()) }
        tail.retain_aliases(&blocks)?;
        crate::fragments::write(*b"QUST", &mut subs, &tail)?;
        self.put(q, Some(r.with_subs(&subs)));
        Ok(())
    }
}

/// Пути формы живут только до следующей правки записи. В VMAD номер дочернего
/// узла локален, поэтому скрипты и свойства сопоставляются по имени.
pub struct GroupForm<'a> {
    pub data: &'a Decoded,
    pub roots: &'a [String],
}

fn compatible(a: &Node, b: &Node) -> bool {
    match (&a.kind, &b.kind) {
        (Kind::Vm(l, _), Kind::Vm(r, _)) => l == r,
        (Kind::Leaf(l, _), Kind::Leaf(r, _)) => std::ptr::eq(*l, *r),
        (Kind::Struct, Kind::Struct) => true,
        _ => false,
    }
}

fn same(a: &Node, b: &Node) -> bool {
    a.key == b.key && a.val() == b.val() && a.children.len() == b.children.len()
        && a.children.iter().zip(&b.children).all(|(l, r)| same(l, r))
}

impl GroupForm<'_> {
    pub fn paths(&self, path: &str) -> Result<Vec<String>> {
        let Some(from) = self.roots.first() else { anyhow::bail!(t!("такого алиаса нет")); };
        let Some(suffix) = path.strip_prefix(from) else { anyhow::bail!(t!("Группа изменилась. Повторите действие.")); };
        ensure!(suffix.is_empty() || suffix.starts_with('.'), t!("Группа изменилась. Повторите действие."));
        let mut paths = self.roots.to_vec();
        let mut source = from.clone();
        for part in suffix.split('.').skip(1) {
            let next = format!("{source}.{part}");
            if part.starts_with("Script[") || part.starts_with("Property[") {
                ensure!(!part.contains("]["), t!("Состав списка различается. Измените элементы по отдельности."));
                let Some(node) = find(&self.data.nodes, &next) else { anyhow::bail!(t!("Группа изменилась. Повторите действие.")); };
                for target in &mut paths {
                    let Some(parent) = find(&self.data.nodes, target) else { anyhow::bail!(t!("Группа изменилась. Повторите действие.")); };
                    let mut found = parent.children.iter().enumerate().filter(|(_, c)| c.key == node.key && c.label.eq_ignore_ascii_case(&node.label));
                    let Some((i, c)) = found.next() else { anyhow::bail!(t!("Состав списка различается. Измените элементы по отдельности.")); };
                    ensure!(found.next().is_none() && compatible(c, node), t!("Состав списка различается. Измените элементы по отдельности."));
                    *target = crate::tree::child_path(target, parent, i, c);
                }
            } else {
                if let Some((key, idx)) = part.split_once('[') {
                    let list = format!("{source}.{key}");
                    let Some(original) = find(&self.data.nodes, &list) else { anyhow::bail!(t!("Группа изменилась. Повторите действие.")); };
                    for target in &mut paths {
                        let name = format!("{target}.{key}");
                        let Some(other) = find(&self.data.nodes, &name) else { anyhow::bail!(t!("Состав списка различается. Измените элементы по отдельности.")); };
                        if idx == format!("{}]", original.children.len()) {
                            *target = format!("{name}[{}]", other.children.len());
                        } else {
                            ensure!(same(original, other), t!("Состав списка различается. Измените элементы по отдельности."));
                            *target = format!("{target}.{part}");
                        }
                    }
                } else {
                    for target in &mut paths { target.push('.'); target.push_str(part); }
                }
            }
            source = next;
        }
        Ok(paths)
    }

    pub fn append(&self, list: &str, tail: &str) -> Result<Vec<(String, usize, String)>> {
        self.paths(list)?.into_iter().map(|p| {
            let Some(n) = find(&self.data.nodes, &p) else { anyhow::bail!(t!("Группа изменилась. Повторите действие.")); };
            Ok((p, n.children.len(), tail.to_owned()))
        }).collect()
    }

    pub fn edits(&self, list: &[EOp]) -> Result<Vec<EOp>> {
        // «Убрать все» должно учитывать порядок скриптов каждого участника.
        if list.len() > 1 && list.iter().all(|o| matches!(o, EOp::Remove(p) if p.contains(".Script["))) {
            let mut paths = vec![];
            for op in list {
                if let EOp::Remove(p) = op { paths.extend(self.paths(p)?); }
            }
            paths.sort_by_cached_key(|p| std::cmp::Reverse(p.trim_end_matches(']').rsplit_once('[').and_then(|x| x.1.parse::<usize>().ok())));
            return Ok(paths.into_iter().map(EOp::Remove).collect());
        }
        let mut out = vec![];
        for op in list {
            let path = match op {
                EOp::Set(p, _) | EOp::Add(p) | EOp::Remove(p) | EOp::Move(p, _) | EOp::AddScript(p, _) | EOp::AddProp(p, ..) => p,
            };
            ensure!(!path.ends_with(".AliasID") && !path.ends_with(".AliasName"), t!("Действие доступно для отдельного алиаса"));
            let original = find(&self.data.nodes, path);
            for p in self.paths(path)? {
                let current = find(&self.data.nodes, &p);
                let missing = current.is_none_or(|n| matches!(n.kind, Kind::Missing(_)));
                out.push(match op {
                    EOp::Set(_, EVal::Val(Val::Int(new))) if matches!(original.map(|n| &n.kind), Some(Kind::Leaf(crate::schema::Ty::Flags(..), _))) => {
                        let Some(Val::Int(old)) = original.and_then(Node::val) else { unreachable!() };
                        let mask = new ^ old;
                        let Some(Val::Int(v)) = current.and_then(Node::val) else { anyhow::bail!(t!("Разные значения")); };
                        EOp::Set(p, EVal::Val(Val::Int((v & !mask) | (new & mask))))
                    }
                    EOp::Set(_, v) => EOp::Set(p, v.clone()),
                    EOp::Remove(_) if missing => continue,
                    EOp::Add(_) if current.is_some_and(|n| n.optional && !missing) => continue,
                    EOp::Add(_) => EOp::Add(p),
                    EOp::Remove(_) => EOp::Remove(p),
                    EOp::AddScript(_, n) => EOp::AddScript(p, n.clone()),
                    EOp::AddProp(_, n, ty) => EOp::AddProp(p, n.clone(), *ty),
                    EOp::Move(_, to) => EOp::Move(p, *to),
                });
            }
        }
        Ok(out)
    }
}
