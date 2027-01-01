//! Разговор и сцена целиком: перенести и скопировать реплики, темы и ветки, сделать реплику общей, вставить фазу, повторить
//! действие, алиас, стадию и цель. В CK это всплывающие меню окон диалога, сцены и квеста.
use crate::fragments::{self, Slot};
use crate::names::{maybe, param_source, target_source, Source};
use crate::schema::schema;
use crate::session::{key_plugin, EOp, EVal, Key, Session};
use crate::tree::{self, find, Node, Val};
use anyhow::{bail, ensure, Context, Result};

/// Чем кончился перенос в другой квест.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Carried {
    /// Сколько записей ушло в другой квест: темы, их реплики, сцены.
    pub records: usize,
    /// Сколько номеров алиасов заменено: в другом квесте тот же алиас под другим номером.
    pub aliases: usize,
    /// Алиасы, которых в новом квесте нет. Их номера остались прежними.
    pub lost: Vec<String>,
}
fn int(n: &Node, key: &str) -> Option<i64> {
    match find(&n.children, key)?.val()? { Val::Int(i) => Some(*i), _ => None }
}
fn set(p: String, v: i64) -> EOp {
    EOp::Set(p, EVal::Val(Val::Int(v)))
}

impl Session {
    // ───── реплики ─────

    /// Поставить реплику сразу за другой той же темы; без неё — первой.
    pub(crate) fn seat_info(&mut self, info: Key, after: Option<Key>) -> Result<()> {
        self.apply_ops(info, &[EOp::Set("PreviousINFO".into(), EVal::Form(after))])?;
        let topic = self.parent(info).context(t!("у реплики нет темы"))?.0;
        // Кто был записан за той же репликой, идёт теперь за новой. Двух реплик за одной быть не должно: кто из них первый,
        // решал бы порядок в файле, а он при сохранении другой.
        let next: Vec<Key> = self.ordered_infos(topic).into_iter().filter(|k| *k != info && self.prev_of(*k) == Some(after)).collect();
        for k in next { self.apply_ops(k, &[EOp::Set("PreviousINFO".into(), EVal::Form(Some(info)))])? }
        Ok(())
    }
    /// «Move to Topic» и «Replicate to Topic»: реплики уходят или копируются в конец другой темы. Если она из другого квеста,
    /// номера алиасов в условиях меняются на номера одноимённых алиасов.
    pub fn send_infos(&mut self, infos: &[Key], topic: Key, copy: bool) -> Result<(Vec<Key>, Carried)> {
        ensure!(self.sig_of(topic) == Some(*b"DIAL"), t!("реплику можно создать только в теме диалога"));
        for k in infos {
            ensure!(self.sig_of(*k) == Some(*b"INFO"), t!("это не реплика"));
            ensure!(copy || key_plugin(*k) == self.active.idx, tf!("{}: реплику чужого плагина можно только скопировать", self.describe_nested(*k)));
        }
        let label = if copy { tf!("Копия реплик в тему {}", self.topic_title(topic)) } else { tf!("Перенос реплик в тему {}", self.topic_title(topic)) };
        self.txn(label, None, |s| {
            let (mut out, mut all) = (vec![], Carried::default());
            s.ensure_active(topic)?;
            for &k in infos {
                let from = s.parent(k).context(t!("у реплики нет темы"))?.0;
                if from == topic && !copy { continue }
                let spots = s.alias_spots(k);
                let quest = s.quest_of(k);
                let last = s.ordered_infos(topic).last().copied();
                let n = if copy { s.clone_as(k, Some((topic, 7)))? } else { s.leave_topic(k, topic)?; k };
                s.seat_info(n, last)?;
                if let (Some(a), Some(b)) = (quest, s.quest_of(topic)) { s.carry_aliases(n, &spots, a, b, &mut all)? }
                all.records += 1;
                out.push(n);
            }
            s.fix_info_count(topic)?;
            Ok((out, all))
        })
    }
    /// Реплика уходит в другую тему, очередь прежней смыкается: кто шёл за ней, идёт теперь за её предыдущей.
    fn leave_topic(&mut self, k: Key, topic: Key) -> Result<()> {
        let from = self.parent(k).context(t!("у реплики нет темы"))?.0;
        let order = self.ordered_infos(from);
        let i = order.iter().position(|x| *x == k).context(t!("реплика не из этой темы"))?;
        let before = i.checked_sub(1).map(|i| order[i]);
        let next: Vec<Key> = order.into_iter().filter(|x| self.prev_of(*x) == Some(Some(k))).collect();
        self.set_parent(k, Some((topic, 7)));
        for x in next { self.apply_ops(x, &[EOp::Set("PreviousINFO".into(), EVal::Form(before))])? }
        self.fix_info_count(from)
    }
    /// То же внутри квеста: реплика встаёт последней в новой теме.
    pub(crate) fn rehome(&mut self, k: Key, topic: Key) -> Result<()> {
        ensure!(key_plugin(k) == self.active.idx, tf!("{}: реплику чужого плагина можно только скопировать", self.describe_nested(k)));
        self.ensure_active(topic)?;
        let last = self.ordered_infos(topic).last().copied();
        self.leave_topic(k, topic)?;
        self.seat_info(k, last)?;
        self.fix_info_count(topic)
    }
    /// «Make Shared Info»: ответ уходит в особую тему квеста, а реплика начинает брать его оттуда. После этого тот же ответ, с одной
    /// озвучкой, может дать любая другая реплика.
    ///
    /// Как выглядит такая реплика, снято с модов: у всех 139 своих ответов нет. **[П]** Вид темы: подтип «SharedInfo» с кодом `IDAT`
    /// и категория «Miscellaneous», как у его соседей по списку; самих таких тем в модах не нашлось.
    pub fn share_info(&mut self, info: Key) -> Result<Key> {
        let quest = self.quest_of(info).context(t!("у реплики нет квеста"))?;
        ensure!(self.form_of(info, "SharedInfo").is_none(), t!("эта реплика уже берёт ответ у общей"));
        let answers = self.decode_winner(info)?.1;
        ensure!(find(&answers.nodes, "Responses").is_some_and(|n| !n.children.is_empty()), t!("у реплики нет ответа: делать общим нечего"));
        let shared = |s: &Session, k: Key| s.active.records.contains_key(&k) && s.form_of(k, "Quest") == Some(quest) && s.int_at(k, "SubtypeName") == Some(u32::from_le_bytes(*b"IDAT") as i64);
        let topic = self.rows.iter().find(|r| r.alive && r.sig == *b"DIAL" && shared(self, r.key)).map(|r| r.key);
        self.txn(tf!("{}: общая реплика", self.describe(info)), None, |s| {
            let topic = match topic {
                Some(t) => t,
                None => {
                    let base = s.row(quest).map_or(String::new(), |r| r.edid.to_string());
                    let name = (0..).map(|i| if i == 0 { format!("{base}SharedInfo") } else { format!("{base}SharedInfo{i:02}") }).find(|n| s.check_edid(n).is_ok()).unwrap();
                    let t = s.create_in(*b"DIAL", &name, None)?;
                    s.apply_ops(t, &[EOp::Set("Quest".into(), EVal::Form(Some(quest))), set("Data.Category".into(), 7), set("Data.Subtype".into(), 90), set("SubtypeName".into(), u32::from_le_bytes(*b"IDAT") as i64)])?;
                    t
                }
            };
            s.ensure_active(info)?;
            let last = s.ordered_infos(topic).last().copied();
            let n = s.clone_as(info, Some((topic, 7)))?;
            // У общей реплики остаётся только сам ответ: условия, код и ссылки на темы — дело тех, кто им пользуется.
            let r = s.active.records[&n].clone();
            let mut subs = r.subs()?;
            subs.retain(|x| !matches!(&x.sig, b"VMAD" | b"CTDA" | b"CIS1" | b"CIS2" | b"TCLT" | b"TWAT" | b"TPIC" | b"RNAM" | b"DNAM"));
            s.put(n, Some(r.with_subs(&subs)));
            s.seat_info(n, last)?;
            s.fix_info_count(topic)?;
            let count = find(&s.decode_winner(info)?.1.nodes, "Responses").map_or(0, |n| n.children.len());
            let mut ops: Vec<EOp> = (0..count).rev().map(|i| EOp::Remove(format!("Responses[{i}]"))).collect();
            ops.push(EOp::Set("SharedInfo".into(), EVal::Form(Some(n))));
            s.apply_ops(info, &ops)?;
            Ok(n)
        })
    }

    // ───── темы, ветки, сцены: другой хозяин ─────

    /// «Move to Branch»: тема переходит в другую ветку, а с ней и в её квест. `None` — вынуть из ветки.
    pub fn topic_to_branch(&mut self, topic: Key, branch: Option<Key>) -> Result<Carried> {
        let old = self.form_of(topic, "Branch");
        if old == branch { return Ok(Carried::default()) }
        if let Some(o) = old {
            ensure!(self.form_of(o, "StartingTopic") != Some(topic), tf!("это начальная тема ветки {}: сначала назначьте ветке другую", self.describe(o)));
        }
        let to = branch.and_then(|b| self.quest_of(b));
        self.txn(tf!("{}: другая ветка", self.describe(topic)), None, |s| {
            let mut all = Carried::default();
            if let Some(q) = to.filter(|q| s.quest_of(topic) != Some(*q)) { s.topic_to_quest(topic, q, &mut all)? }
            match branch {
                Some(b) => {
                    s.apply_ops(topic, &[EOp::Set("Branch".into(), EVal::Form(Some(b)))])?;
                    if s.form_of(b, "StartingTopic").is_none() { s.apply_ops(b, &[EOp::Set("StartingTopic".into(), EVal::Form(Some(topic)))])? }
                }
                None => s.apply_ops(topic, &[EOp::Remove("Branch".into())])?,
            }
            Ok(all)
        })
    }
    /// «Move to Quest»: ветка вместе с темами, отдельная тема, сцена вместе со своими темами или пакет.
    pub fn send_to_quest(&mut self, k: Key, quest: Key) -> Result<Carried> {
        ensure!(self.sig_of(quest) == Some(*b"QUST"), t!("это не квест"));
        let sig = self.sig_of(k).context(t!("запись не найдена"))?;
        ensure!(matches!(&sig, b"DLBR" | b"DIAL" | b"SCEN" | b"PACK"), t!("в другой квест переносятся ветки, темы, сцены и пакеты"));
        if self.quest_of(k) == Some(quest) { return Ok(Carried::default()) }
        self.txn(tf!("{}: в квест {}", self.describe(k), self.describe(quest)), None, |s| {
            let mut all = Carried::default();
            match &sig {
                b"DLBR" => {
                    let topics: Vec<Key> = s.rows.iter().filter(|r| r.alive && r.sig == *b"DIAL").map(|r| r.key).filter(|t| s.form_of(*t, "Branch") == Some(k)).collect();
                    for t in topics { s.topic_to_quest(t, quest, &mut all)? }
                    s.apply_ops(k, &[EOp::Set("Quest".into(), EVal::Form(Some(quest)))])?;
                    all.records += 1;
                }
                b"DIAL" => {
                    if let Some(b) = s.form_of(k, "Branch") {
                        ensure!(s.form_of(b, "StartingTopic") != Some(k), tf!("это начальная тема ветки {}: сначала назначьте ветке другую", s.describe(b)));
                        s.apply_ops(k, &[EOp::Remove("Branch".into())])?;
                    }
                    s.topic_to_quest(k, quest, &mut all)?;
                }
                b"SCEN" => {
                    let from = s.quest_of(k);
                    let spots = s.alias_spots(k);
                    let n = find(&s.decode_winner(k)?.1.nodes, "Actions").map_or(0, |n| n.children.len());
                    let topics: Vec<Key> = (0..n).filter_map(|i| s.form_of(k, &format!("Actions[{i}].Topic"))).collect();
                    for t in topics { if s.quest_of(t) != Some(quest) { s.topic_to_quest(t, quest, &mut all)? } }
                    s.apply_ops(k, &[EOp::Set("ParentQuest".into(), EVal::Form(Some(quest)))])?;
                    if let Some(a) = from { s.carry_aliases(k, &spots, a, quest, &mut all)? }
                    all.records += 1;
                }
                _ => {
                    let (from, spots) = (s.quest_of(k), s.alias_spots(k));
                    s.apply_ops(k, &[EOp::Set("OwnerQuest".into(), EVal::Form(Some(quest)))])?;
                    if let Some(a) = from { s.carry_aliases(k, &spots, a, quest, &mut all)? }
                    all.records += 1;
                }
            }
            Ok(all)
        })
    }
    fn topic_to_quest(&mut self, t: Key, quest: Key, all: &mut Carried) -> Result<()> {
        let from = self.quest_of(t);
        let infos: Vec<(Key, Vec<(String, i64)>)> = self.ordered_infos(t).into_iter().map(|k| (k, self.alias_spots(k))).collect();
        self.apply_ops(t, &[EOp::Set("Quest".into(), EVal::Form(Some(quest)))])?;
        all.records += 1 + infos.len();
        if let Some(a) = from { for (k, spots) in infos { self.carry_aliases(k, &spots, a, quest, all)? } }
        Ok(())
    }
    /// Где в реплике, сцене и пакете стоят номера алиасов своего квеста.
    pub(crate) fn alias_spots(&self, k: Key) -> Vec<(String, i64)> {
        let (Some(sig), Some(quest), Ok((p, d))) = (self.sig_of(k), self.quest_of(k), self.decode_winner(k)) else { return vec![] };
        let val = |at: &str| find(&d.nodes, at).and_then(|n| n.val().cloned());
        let whole = |at: &str| match val(at) { Some(Val::Int(i)) => Some(i), _ => None };
        let mut out = vec![];
        tree::leaves(&d.nodes, &mut |path, n| {
            let Some(Val::Int(v)) = n.val() else { return };
            if !maybe(sig, path) { return }
            let (up, last) = path.rsplit_once('.').unwrap_or(("", path));
            let key = last.split('[').next().unwrap_or(last);
            let near = |x: &str| whole(&if up.is_empty() { x.to_string() } else { format!("{up}.{x}") });
            let hit = if up.ends_with("Condition") {
                let from = if key == "Param3" { near("RunOn").and_then(|r| target_source(r, k, Some(quest))) } else {
                    let p1 = match val(&format!("{up}.Param1")) { Some(Val::Form(f)) => self.global(p, f), _ => None };
                    near("Function").and_then(|f| schema().func(f as u16)).and_then(|f| param_source(f, (key == "Param2") as usize, near("Op")?, k, Some(quest), p1))
                };
                matches!(from, Some(Source::Aliases(..)))
            } else {
                match (&sig, key) {
                    (b"SCEN", "ActorID" | "HeadtrackActorID") => *v >= 0,
                    (b"PACK", "LocationValue") => matches!(near("Type"), Some(8 | 9)),
                    (b"PACK", "Target") => near("Type") == Some(4),
                    _ => false,
                }
            };
            if hit { out.push((path.to_string(), *v)) }
        });
        out
    }
    /// Заменить номера алиасов: тот же алиас по имени в другом квесте.
    fn carry_aliases(&mut self, k: Key, spots: &[(String, i64)], from: Key, to: Key, all: &mut Carried) -> Result<()> {
        if from == to || spots.is_empty() { return Ok(()) }
        let (a, b) = (self.aliases(from), self.aliases(to));
        let mut ops = vec![];
        for (path, id) in spots {
            let Some((_, name, loc)) = a.iter().find(|x| x.0 == *id) else { continue };
            match b.iter().find(|x| x.1.eq_ignore_ascii_case(name) && x.2 == *loc) {
                Some(x) if x.0 != *id => ops.push(set(path.clone(), x.0)),
                Some(_) => {}
                None => if !all.lost.contains(name) { all.lost.push(name.clone()) },
            }
        }
        all.aliases += ops.len();
        if !ops.is_empty() { self.apply_ops(k, &ops)? }
        Ok(())
    }

    // ───── сцены ─────

    /// «Insert Phase Before»: пустая фаза на месте `i`. Действия и код следующих фаз сдвигаются вместе с ними.
    pub fn insert_phase(&mut self, scene: Key, i: usize) -> Result<()> {
        self.txn(tf!("{}: новая фаза {}", self.describe(scene), i + 1), None, |s| {
            s.ensure_active(scene)?;
            let (_, d) = s.decode_winner(scene)?;
            let n = find(&d.nodes, "Phases").map_or(0, |n| n.children.len());
            ensure!(i <= n, t!("такой фазы нет"));
            let mut ops = vec![EOp::Add("Phases".into())];
            if i < n { ops.push(EOp::Move(format!("Phases[{n}]"), i)) }
            for (a, x) in find(&d.nodes, "Actions").map(|n| n.children.as_slice()).unwrap_or_default().iter().enumerate() {
                // Действие, которое шло через это место, идёт и через новую фазу.
                for (key, from) in [("StartPhase", i as i64), ("EndPhase", i as i64)] {
                    if let Some(v) = int(x, key).filter(|v| *v >= from) { ops.push(set(format!("Actions[{a}].{key}"), v + 1)) }
                }
            }
            s.apply_ops(scene, &ops)?;
            s.shift_phase_code(scene, i as u32)
        })
    }
    fn shift_phase_code(&mut self, scene: Key, at: u32) -> Result<()> {
        let r = self.active.records[&scene].clone();
        let mut subs = r.subs()?;
        if !subs.iter().any(|x| x.sig == *b"VMAD") { return Ok(()) }
        let mut t = fragments::read(*b"SCEN", &subs)?;
        for e in &mut t.entries {
            if let Slot::PhaseBegin(p) | Slot::PhaseEnd(p) | Slot::PhaseOther(_, p) = &mut e.slot { *p += (*p >= at) as u32 }
        }
        fragments::write(*b"SCEN", &mut subs, &t)?;
        self.put(scene, Some(r.with_subs(&subs)));
        Ok(())
    }
    /// «Copy Action» и «Paste Action»: действие этой или другой сцены — актёру `actor`, начиная с фазы `phase`. Возвращает место нового.
    pub fn copy_action(&mut self, from: Key, i: usize, to: Key, actor: i64, phase: i64) -> Result<usize> {
        let path = format!("Actions[{i}]");
        let c = self.lift(from, &path)?;
        let (_, d) = self.decode_winner(from)?;
        let old = find(&d.nodes, &path).context(t!("такого действия нет"))?;
        let long = int(old, "EndPhase").unwrap_or(0) - int(old, "StartPhase").unwrap_or(0);
        let (_, d) = self.decode_winner(to)?;
        let list = find(&d.nodes, "Actions").map(|n| n.children.as_slice()).unwrap_or_default();
        let (n, last) = (list.len(), find(&d.nodes, "Phases").map_or(0, |n| n.children.len()) as i64 - 1);
        ensure!(last >= 0, t!("Сначала добавьте актёра и фазу"));
        // Номер действия не переиспользуется: на него ссылаются условия и журналы.
        let next = list.iter().filter_map(|a| int(a, "Index")).max().unwrap_or(0).max(self.int_at(to, "LastActionIndex").unwrap_or(0)) + 1;
        let start = phase.clamp(0, last);
        self.txn(tf!("{}: копия действия", self.describe(to)), None, |s| {
            s.lay_in(to, "Actions", n, &[c])?;
            let at = |k: &str| format!("Actions[{n}].{k}");
            s.apply_ops(to, &[set(at("ActorID"), actor), set(at("Index"), next), set(at("StartPhase"), start), set(at("EndPhase"), (start + long.max(0)).min(last)), set("LastActionIndex".into(), next)])?;
            Ok(n)
        })
    }

    // ───── квест ─────

    /// «Duplicate» у списков квеста: алиас, стадия или цель под новым номером. Возвращает место копии.
    pub fn twin_part(&mut self, q: Key, list: &str, i: usize) -> Result<usize> {
        let path = format!("{list}[{i}]");
        let c = self.lift(q, &path)?;
        let (_, d) = self.decode_winner(q)?;
        let all = &find(&d.nodes, list).context(t!("такого списка нет"))?.children;
        let one = all.get(i).context(t!("в списке нет такого места"))?;
        let deep = |n: &Node, p: &str| find(&n.children, p).and_then(|x| x.val()).and_then(|v| if let Val::Int(i) = v { Some(*i) } else { None });
        self.txn(tf!("{}: копия «{path}»", self.describe(q)), None, |s| {
            match list {
                "ReferenceAlias" | "LocationAlias" => {
                    let id = s.aliases(q).iter().map(|a| a.0).max().map_or(0, |m| m + 1).max(s.int_at(q, "NextAliasID").unwrap_or(0));
                    let old = int(one, "AliasID").context(t!("у алиаса нет номера"))?;
                    let name = match find(&one.children, "AliasName").and_then(|n| n.val()) { Some(Val::Str(t)) => t.clone(), _ => String::new() };
                    let have: Vec<String> = s.aliases(q).into_iter().map(|a| a.1.to_lowercase()).collect();
                    let new = (1..).map(|n| format!("{name}Copy{n:02}")).find(|n| !have.contains(&n.to_lowercase())).unwrap();
                    s.lay_in(q, list, i + 1, &[c])?;
                    let at = |k: &str| format!("{list}[{}].{k}", i + 1);
                    s.apply_ops(q, &[set(at("AliasID"), id), EOp::Set(at("AliasName"), EVal::Val(Val::Str(new)))])?;
                    if s.int_at(q, "NextAliasID").is_some() { s.apply_ops(q, &[set("NextAliasID".into(), id + 1)])? }
                    s.copy_alias_blocks(q, old, id..id + 1)?;
                    Ok(i + 1)
                }
                "Stages" => {
                    let no = |n: &Node| deep(n, "StageIndex.StageIndex");
                    let was = no(one).context(t!("у стадии нет номера"))?;
                    let used: Vec<i64> = all.iter().filter_map(no).collect();
                    let id = (was + 1..=u16::MAX as i64).find(|x| !used.contains(x)).context(t!("свободных номеров стадий нет"))?;
                    // Стадии стоят по возрастанию номера.
                    let to = used.iter().filter(|x| **x < id).count();
                    s.lay_in(q, list, to, &[c])?;
                    s.apply_ops(q, &[set(format!("{list}[{to}].StageIndex.StageIndex"), id)])?;
                    Ok(to)
                }
                "Objectives" => {
                    let used: Vec<i64> = all.iter().filter_map(|n| int(n, "ObjectiveIndex")).collect();
                    let was = int(one, "ObjectiveIndex").context(t!("у цели нет номера"))?;
                    let id = (was + 1..=i16::MAX as i64).find(|x| !used.contains(x)).context(t!("свободных номеров целей нет"))?;
                    s.lay_in(q, list, i + 1, &[c])?;
                    s.apply_ops(q, &[set(format!("{list}[{}].ObjectiveIndex", i + 1), id)])?;
                    Ok(i + 1)
                }
                _ => bail!(t!("этот список так не копируется")),
            }
        })
    }
    /// Скрипты алиаса достаются и его копии.
    pub(crate) fn copy_alias_blocks(&mut self, q: Key, from: i64, targets: std::ops::Range<i64>) -> Result<()> {
        let (_, d) = self.decode_winner(q)?;
        let root = d.nodes.iter().find(|n| n.key == "Scripts");
        let Some(b) = root.and_then(|n| n.children.iter().find(|c| c.key == "AliasScripts" && int(c, "Alias") == Some(from))) else { return Ok(()) };
        let r = self.active.records[&q].clone();
        let mut subs = r.subs()?;
        let mut block = subs[b.loc.sub].data[b.loc.off..b.loc.off + b.loc.len].to_vec();
        // Номер алиаса: в новой раскладке он перед ссылкой на квест, в старой — после неё.
        let at = if crate::plugin::u16at(&block, 10) == 2 { 2 } else { 4 };
        let mut t = fragments::read(*b"QUST", &subs)?;
        for to in targets {
            block[at..at + 2].copy_from_slice(&i16::try_from(to)?.to_le_bytes());
            t.push_alias(&block)?;
        }
        fragments::write(*b"QUST", &mut subs, &t)?;
        self.put(q, Some(r.with_subs(&subs)));
        Ok(())
    }
}
/// Что можно делать с элементом списка записи.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Powers {
    /// Менять порядок, копировать, вставлять.
    pub loose: bool,
    /// Повторить с новым номером.
    pub twin: bool,
    /// Только порядок: номер записан при самом элементе, а место ни на что не влияет.
    pub order: bool,
}
pub fn powers(sig: crate::Sig, list: &str) -> Powers {
    let loose = crate::clip::loose(sig, list);
    let alias = sig == *b"QUST" && matches!(list, "ReferenceAlias" | "LocationAlias");
    let twin = alias || sig == *b"QUST" && matches!(list, "Stages" | "Objectives");
    Powers { loose, twin: loose || twin, order: loose || alias || sig == *b"QUST" && list == "Objectives" }
}
