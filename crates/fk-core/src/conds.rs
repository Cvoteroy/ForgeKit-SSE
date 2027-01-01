//! Условия словами и «что если»: окно CK «Dialogue Connections» и его список «Forced function evaluations».
//!
//! Что вернёт функция, без игры не узнать. Но можно предположить: «стадия квеста 20», «игрок состоит во фракции» —
//! и увидеть, какие реплики при этом точно не прозвучат.
use crate::names::{param_source, target_source, Source};
use crate::plugin::{u16at, u32at};
use crate::schema::{schema, Ty};
use crate::session::{Key, Session};
use crate::tree::{cond_param_ty, Val};
use rustc_hash::FxHashMap;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Одно условие, готовое к показу и к проверке.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    /// О чём спрашивают: на ком, функция, параметры. По этой строке одинаковые вопросы узнают друг друга.
    pub call: String,
    /// Сравнение: «≥ 10».
    pub test: String,
    op: u8,
    /// `None` — сравнивают с глобальной переменной, её значение известно только в игре.
    value: Option<f32>,
}
impl Said {
    /// Связано со следующим через «или».
    pub fn or(&self) -> bool {
        self.op & 1 != 0
    }
    pub fn text(&self) -> String {
        format!("{} {}", self.call, self.test)
    }
    /// Выполнится ли условие, если функция вернёт `x`.
    pub fn holds(&self, x: f32) -> Option<bool> {
        let v = self.value?;
        Some(match self.op >> 5 { 0 => x == v, 1 => x != v, 2 => x > v, 3 => x >= v, 4 => x < v, 5 => x <= v, _ => return None })
    }
}
/// Предположения: вопрос → что ответит игра.
pub type Forced = BTreeMap<String, f32>;
/// Какие условия при таких ответах точно не выполнены. Соседи, связанные «или», мешают только все вместе.
pub fn fails(list: &[Said], f: &Forced) -> Option<String> {
    if f.is_empty() { return None }
    list.split_inclusive(|c| !c.or()).find(|g| g.iter().all(|c| f.get(&c.call).and_then(|x| c.holds(*x)) == Some(false)))
        .map(|g| g.iter().map(Said::text).collect::<Vec<_>>().join(t!(" или ")))
}

/// Пишет условия словами. Списки алиасов и стадий читаются по разу на квест, а не на каждое условие.
pub struct Speller<'a> {
    s: &'a Session,
    known: FxHashMap<Source, Arc<FxHashMap<i64, String>>>,
    /// Для текста, который читают обратно: стадия — номером, без слов журнала рядом.
    pub(crate) plain: bool,
    /// Имена стадий со схемы: вместо номера пишется «имя».
    pub(crate) stages: Vec<(i64, String)>,
}
/// `PlayerRef` в файлах не записан: этот номер знает сама игра.
pub(crate) const PLAYER: Key = 0x14;
impl<'a> Speller<'a> {
    pub fn new(s: &'a Session) -> Speller<'a> {
        Speller { s, known: Default::default(), plain: false, stages: vec![] }
    }
    fn name(&mut self, from: Source, n: i64) -> Option<String> {
        if self.plain && !matches!(from, Source::Aliases(..) | Source::Members) { return None }
        let s = self.s;
        self.known.entry(from).or_insert_with(|| Arc::new(s.names_from(from).into_iter().collect())).get(&n).cloned()
    }
    fn form(&self, plugin: u16, f: u32) -> String {
        if f == 0 { return "—".into() }
        let Some(k) = self.s.global(plugin, f) else { return format!("{f:08X}") };
        if k == PLAYER && !self.s.exists(k) { return "PlayerRef".into() }
        self.s.row(k).filter(|r| !r.edid.is_empty()).map_or_else(|| self.s.describe(k), |r| r.edid.to_string())
    }
    /// Условия записи по порядку. У квеста и сцены в один список попадают условия всех их частей.
    pub fn of(&mut self, k: Key) -> Vec<Said> {
        let mut raw: Vec<(Vec<u8>, [Option<String>; 2])> = vec![];
        let Some((p, _)) = self.s.peek(k, &mut |t, d| {
            match &t {
                b"CTDA" if d.len() >= 28 => raw.push((d.to_vec(), [None, None])),
                b"CIS1" | b"CIS2" => if let Some(l) = raw.last_mut() { l.1[(t[3] - b'1') as usize] = Some(crate::strings::decode(crate::plugin::cut(d))) },
                _ => {}
            }
            true
        }) else { return vec![] };
        let quest = if raw.is_empty() { None } else { self.s.quest_of(k) };
        raw.into_iter().map(|(d, text)| self.one(k, quest, p, &d, text)).collect()
    }
    pub(crate) fn session(&self) -> &'a Session {
        self.s
    }
    pub(crate) fn one(&mut self, k: Key, quest: Option<Key>, p: u16, d: &[u8], text: [Option<String>; 2]) -> Said {
        let (op, id) = (d[0], u16at(d, 8));
        let f = schema().func(id);
        let first = matches!(cond_param_ty(1, d), Some(Ty::Form(_))).then(|| self.s.global(p, u32at(d, 12))).flatten();
        let about: Vec<String> = match f {
            None => vec![u32at(d, 12).to_string(), u32at(d, 16).to_string()],
            Some(f) => (0..2).filter(|&i| f.words[i] != "-").map(|i| {
                if let Some(t) = &text[i] { return t.clone() }
                let v = u32at(d, 12 + 4 * i);
                if let Some(n) = param_source(f, i, op as i64, k, quest, first).and_then(|x| self.name(x, v as i32 as i64)) { return n }
                match cond_param_ty(i as u8 + 1, d) {
                    Some(Ty::Form(_)) => self.form(p, v),
                    Some(Ty::F32) => f32::from_bits(v).to_string(),
                    Some(t @ Ty::Enum(i, _)) => self.s.fmt_val(p, t, &Val::Int(if matches!(i, crate::schema::Int::I32) { v as i32 as i64 } else { v as i64 })),
                    Some(t @ Ty::Flags(..)) => self.s.fmt_val(p, t, &Val::Int(v as i64)),
                    _ => (v as i32).to_string(),
                }
            }).collect(),
        };
        let (run, third) = (u32at(d, 20) as i64, if d.len() >= 32 { u32at(d, 28) as i32 as i64 } else { -1 });
        let on = match run {
            0 => String::new(),
            2 => self.form(p, u32at(d, 24)) + ": ",
            _ => target_source(run, k, quest).and_then(|x| self.name(x, third)).or_else(|| schema().enums.get("RunOn").and_then(|e| e.name(run)).map(String::from)).unwrap_or_default() + ": ",
        };
        let name = f.map_or_else(|| id.to_string(), |f| f.name.to_string());
        let sign = ["=", "≠", ">", "≥", "<", "≤", "?", "?"][(op >> 5) as usize];
        let (value, shown) = if op & 4 != 0 { (None, self.form(p, u32at(d, 4))) } else { let v = f32::from_bits(u32at(d, 4)); (Some(v), v.to_string()) };
        Said { call: format!("{on}{name}({})", about.join(", ")), test: format!("{sign} {shown}"), op, value }
    }
}

impl Session {
    /// Условия записи словами.
    pub fn conditions_told(&self, k: Key) -> Vec<Said> {
        Speller::new(self).of(k)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{ActiveSpec, EOp, EVal};

    #[test]
    fn conditions_are_told_and_tried() {
        let t = tempfile::tempdir().unwrap();
        let mut s = Session::load(t.path(), &[], ActiveSpec::New { name: "My.esp".into(), light: false, version: 1.7 }, "english").unwrap();
        let q = s.create(*b"QUST", "TalkQuest").unwrap();
        let num = |p: String, v: i64| EOp::Set(p, EVal::Val(Val::Int(v)));
        s.edit(q, &[EOp::Add("ReferenceAlias".into()), EOp::Set("ReferenceAlias[0].AliasName".into(), EVal::Val(Val::Str("Hero".into())))]).unwrap();
        let faction = s.create(*b"FACT", "Guild").unwrap();
        let topic = s.new_topic(q, "TalkTopic", None).unwrap();
        let info = s.ordered_infos(topic)[0];
        let func = |n: &str| schema().cond_funcs.iter().find(|f| f.name == n).unwrap().id as i64;
        // «Стадия не меньше 20» и («Герой в гильдии» или «это сам Герой»).
        let at = |i: usize, f: &str| format!("Conditions[{i}].Condition.{f}");
        let have = s.conditions_told(info).len();
        s.edit(info, &[EOp::Add("Conditions".into()), num(at(have, "Function"), func("GetStage")), EOp::Set(at(have, "Param1"), EVal::Form(Some(q))), num(at(have, "Op"), 3 << 5), EOp::Set(at(have, "Value"), EVal::Val(Val::F32(20.0))),
            EOp::Add("Conditions".into()), num(at(have + 1, "Function"), func("GetInFaction")), EOp::Set(at(have + 1, "Param1"), EVal::Form(Some(faction))), num(at(have + 1, "Op"), 1), EOp::Set(at(have + 1, "Value"), EVal::Val(Val::F32(1.0))), num(at(have + 1, "RunOn"), 5), num(at(have + 1, "Param3"), 0),
            EOp::Add("Conditions".into()), num(at(have + 2, "Function"), func("GetIsAliasRef")), num(at(have + 2, "Param1"), 0), EOp::Set(at(have + 2, "Value"), EVal::Val(Val::F32(1.0)))]).unwrap();
        let v = s.conditions_told(info).split_off(have);
        assert_eq!(v.iter().map(Said::text).collect::<Vec<_>>(), ["GetStage(TalkQuest) ≥ 20", "Hero: GetInFaction(Guild) = 1", "GetIsAliasRef(Hero) = 1"]);
        let f = |x: &[(&str, f32)]| -> Forced { x.iter().map(|x| (x.0.to_string(), x.1)).collect() };
        assert_eq!(fails(&v, &f(&[])), None);
        assert_eq!(fails(&v, &f(&[("GetStage(TalkQuest)", 10.0)])).as_deref(), Some("GetStage(TalkQuest) ≥ 20"));
        assert_eq!(fails(&v, &f(&[("GetStage(TalkQuest)", 30.0)])), None);
        // Половина «или» ещё ничего не решает, обе — решают.
        assert_eq!(fails(&v, &f(&[("Hero: GetInFaction(Guild)", 0.0)])), None);
        assert!(fails(&v, &f(&[("Hero: GetInFaction(Guild)", 0.0), ("GetIsAliasRef(Hero)", 0.0)])).is_some());
    }
}
