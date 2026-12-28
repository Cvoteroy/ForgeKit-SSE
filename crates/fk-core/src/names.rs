//! Имена, которые стоят за числами: алиас квеста, стадия, фаза и действие сцены, входное значение пакета, ранг фракции.
//! В окнах CK на этих местах списки, а в записи лежит один номер.
use crate::schema::{schema, CondFunc, Ty};
use crate::session::{Key, Session};
use crate::tree::{find, Node, Val};
use crate::Sig;

/// Что может стоять в поле. `none` — число, которым записано «никто»; без него «никого» записать нельзя.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Names {
    pub list: Vec<(i64, String)>,
    pub none: Option<i64>,
}
impl Names {
    pub fn name(&self, v: i64) -> Option<&str> {
        self.list.iter().find(|x| x.0 == v).map(|x| x.1.as_str())
    }
}

/// Подпись параметра условия по его виду. В CK у каждой функции подписано, о чём она спрашивает.
pub fn param_title(word: &str) -> Option<&'static str> {
    Some(match word {
        "Actor" => t!("Актёр"), "Reference" => t!("Объект"), "ActorBase" => t!("NPC (запись)"), "ActorValue" => t!("Параметр (AV)"), "Alias" => t!("Алиас"), "Alignment" => t!("Нрав"),
        "AssociationType" => t!("Вид связи"), "Axis" => t!("Ось"), "BaseObject" => t!("Базовая запись"), "CastingSource" => t!("Чем применяет"), "Cell" => t!("Ячейка"), "Class" => t!("Класс"),
        "CrimeType" => t!("Преступление"), "CriticalStage" => t!("Стадия смерти"), "EffectItem" => t!("Заклинание или предмет"), "EncounterZone" => t!("Зона"), "EquipType" => t!("Тип экипировки"),
        "Event" => t!("О ком событие"), "EventData" => t!("С чем сравнить"), "Faction" | "FactionNull" => t!("Фракция"), "Float" => t!("Число"), "FormList" => t!("Список"), "FormType" => t!("Вид записи"),
        "Furniture" => t!("Мебель"), "FurnitureAnim" => t!("Поза"), "FurnitureEntry" => t!("С какой стороны"), "Global" => t!("Глобальная переменная"), "IdleForm" => t!("Анимация"), "Integer" => t!("Число"),
        "InventoryObject" => t!("Предмет"), "Keyword" => t!("Ключевое слово"), "Knowable" => t!("Что известно"), "Location" => t!("Локация"), "LocationRefType" => t!("Вид объекта локации"), "MagicEffect" => t!("Эффект"),
        "MiscStat" => t!("Статистика"), "Owner" => t!("Владелец"), "Package" => t!("Пакет"), "Packdata" => t!("Входное значение"), "Perk" => t!("Перк"), "PlayerAction" => t!("Действие игрока"),
        "Quest" => t!("Квест"), "QuestStage" => t!("Стадия"), "Race" => t!("Раса"), "Region" => t!("Регион"), "Scene" => t!("Сцена"), "Sex" => t!("Пол"), "Shout" => t!("Крик"), "String" => t!("Имя переменной"),
        "VATSValueFunction" => t!("О чём удар"), "VATSValueParam" => t!("С чем сравнить"), "VoiceType" => t!("Голос"), "WardState" => t!("Оберег"), "Weather" => t!("Погода"), "Worldspace" | "WorldSpace" => t!("Мир"),
        _ => return None,
    })
}
/// Может ли за этим числом кто-то стоять. Дёшево: спрашивают о каждом числе формы.
pub fn maybe(sig: Sig, path: &str) -> bool {
    let (up, last) = path.rsplit_once('.').unwrap_or(("", path));
    let key = last.split('[').next().unwrap_or(last);
    match (&sig, key) {
        (_, "Param1" | "Param2" | "Param3") => up.ends_with("Condition"),
        (_, "Alias") if path.starts_with("Scripts") => true,
        (_, "Rank") => up.ends_with("Extra") || sig == *b"NPC_" && up.starts_with("Factions") || sig == *b"ECZN",
        (_, "FactionRank") => true,
        (b"QUST", "Alias" | "Alias2" | "Alias4" | "ForceIntoAliasWhenFilled") => true,
        (b"SCEN", "ActorID" | "HeadtrackActorID" | "StartPhase" | "EndPhase") => true,
        (b"PACK", "LocationValue" | "Target" | "DataInputIndexes") => true,
        (b"PERK", "Stage") => true,
        _ => false,
    }
}

fn text(n: &Node, key: &str) -> String {
    match find(&n.children, key).and_then(|x| x.val()) {
        Some(Val::Str(s)) => s.clone(),
        Some(Val::LStr(_, Some(s))) => s.clone(),
        _ => String::new(),
    }
}
fn whole(n: &Node, key: &str) -> Option<i64> {
    match find(&n.children, key)?.val()? { Val::Int(i) => Some(*i), _ => None }
}
/// Номер и подпись; длинный текст обрезан по словам не бывает: список показывает одну строку.
fn line(n: i64, t: &str) -> (i64, String) {
    let t: String = t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect();
    (n, if t.is_empty() { n.to_string() } else { format!("{n} · {t}") })
}

/// Где лежат имена для числа из условия.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Source {
    Aliases(Key, Option<bool>),
    Inputs(Key),
    Stages(Key),
    Actions(Key),
    /// Участники события менеджера сюжетов.
    Members,
}
/// Откуда имена параметра условия. `k` — запись с условием, `p1` — первый параметр, если это ссылка.
pub(crate) fn param_source(f: &CondFunc, i: usize, flags: i64, k: Key, quest: Option<Key>, p1: Option<Key>) -> Option<Source> {
    if f.aliasable[i] && flags & 2 != 0 { return Some(Source::Aliases(quest?, Some(false))) }
    if (f.aliasable[i] || matches!(f.tys[i], Ty::F32)) && flags & 8 != 0 { return Some(Source::Inputs(k)) }
    Some(match f.words[i] {
        "Alias" => Source::Aliases(quest?, None),
        "Packdata" => Source::Inputs(k),
        "QuestStage" => Source::Stages(p1?),
        "Integer" if f.name == "IsSceneActionComplete" => Source::Actions(p1?),
        _ => return None,
    })
}
/// Откуда имя того, на ком условие проверяется.
pub(crate) fn target_source(run_on: i64, k: Key, quest: Option<Key>) -> Option<Source> {
    Some(match run_on { 5 => Source::Aliases(quest?, None), 6 => Source::Inputs(k), 7 => Source::Members, _ => return None })
}

impl Session {
    pub(crate) fn names_from(&self, x: Source) -> Vec<(i64, String)> {
        match x {
            Source::Aliases(q, want) => self.alias_names(q, want),
            Source::Inputs(p) => self.input_names(p),
            Source::Stages(q) => self.stage_names(q),
            Source::Actions(s) => self.action_names(s),
            Source::Members => schema().enums.get("EventMember").map_or(vec![], |e| e.items.iter().map(|x| (x.0, x.1.clone())).collect()),
        }
    }
    fn rows(&self, k: Key, list: &str, f: impl Fn(usize, &Node) -> Option<(i64, String)>) -> Vec<(i64, String)> {
        let Ok((_, d)) = self.decode_winner(k) else { return vec![] };
        find(&d.nodes, list).map_or(vec![], |n| n.children.iter().enumerate().filter_map(|(i, c)| f(i, c)).collect())
    }
    /// Алиасы квеста: имя, у локаций — с пометкой.
    fn alias_names(&self, q: Key, want: Option<bool>) -> Vec<(i64, String)> {
        self.aliases(q).into_iter().filter(|a| want.is_none_or(|w| w == a.2)).map(|(i, n, loc)| (i, if loc && want.is_none() { tf!("{n} · локация") } else { n })).collect()
    }
    /// Стадии квеста с первой строкой журнала.
    pub fn stage_names(&self, q: Key) -> Vec<(i64, String)> {
        self.rows(q, "Stages", |_, n| {
            let i = whole(n, "StageIndex.StageIndex")?;
            let log = find(&n.children, "LogEntries").and_then(|l| l.children.iter().map(|e| text(e, "LogEntry")).find(|t| !t.is_empty())).unwrap_or_default();
            Some(line(i, &log))
        })
    }
    pub fn phase_names(&self, scene: Key) -> Vec<(i64, String)> {
        self.rows(scene, "Phases", |i, n| Some(line(i as i64, &text(n, "Name"))))
    }
    /// Действия сцены: номер — не место в списке, а записанный при действии.
    pub fn action_names(&self, scene: Key) -> Vec<(i64, String)> {
        self.rows(scene, "Actions", |_, n| Some(line(whole(n, "Index")?, &text(n, "Name"))))
    }
    /// Ранги фракции с титулами.
    pub fn rank_names(&self, faction: Key) -> Vec<(i64, String)> {
        self.rows(faction, "Ranks", |_, n| Some(line(whole(n, "Rank")?, &text(n, "MaleTitle"))))
    }
    /// Входные значения пакета. Имена есть только у шаблона.
    pub fn input_names(&self, pack: Key) -> Vec<(i64, String)> {
        let t = self.form_of(pack, "Counter.PackageTemplate").unwrap_or(pack);
        self.template_inputs(t).into_iter().map(|(i, n, _)| line(i as i64, &n)).collect()
    }

    /// Кто стоит за числом в этом поле записи.
    pub fn names_at(&self, k: Key, path: &str) -> Option<Names> {
        let sig = self.sig_of(k)?;
        if !maybe(sig, path) { return None }
        let (p, d) = self.decode_winner(k).ok()?;
        let val = |at: &str| find(&d.nodes, at).and_then(|n| n.val());
        let int = |at: &str| match val(at) { Some(Val::Int(i)) => Some(*i), _ => None };
        let form = |at: &str| match val(at) { Some(Val::Form(f)) => self.global(p, *f), _ => None };
        let (up, last) = path.rsplit_once('.').unwrap_or(("", path));
        let key = last.split('[').next().unwrap_or(last);
        let near = |x: &str| if up.is_empty() { x.to_string() } else { format!("{up}.{x}") };
        // Число лежит в поле только пока вид поля не ссылка: у места пакета вид меняет соседнее поле.
        int(path)?;
        let some = |list: Vec<(i64, String)>, none: Option<i64>| Some(Names { list, none });
        let quest = self.quest_of(k);
        if up.ends_with("Condition") {
            let (func, flags) = (schema().func(int(&near("Function"))? as u16), int(&near("Op"))?);
            if key == "Param3" { return some(self.names_from(target_source(int(&near("RunOn"))?, k, quest)?), Some(-1)) }
            return some(self.names_from(param_source(func?, (key == "Param2") as usize, flags, k, quest, form(&near("Param1")))?), None);
        }
        match (&sig, key) {
            // Свойство скрипта: алиас того квеста, на который указывает ссылка рядом.
            (_, "Alias") if path.starts_with("Scripts") => some(self.alias_names(form(&near("Form")).filter(|q| self.sig_of(*q) == Some(*b"QUST"))?, None), Some(-1)),
            (_, "Rank") if up.ends_with("Extra") => some(self.rank_names(form(&near("Owner")).filter(|f| self.sig_of(*f) == Some(*b"FACT"))?), None),
            (b"NPC_", "Rank") => some(self.rank_names(form(&near("Faction"))?), Some(-1)),
            (b"ECZN", "Rank") | (_, "FactionRank") => some(self.rank_names(form(&near("Owner")).filter(|f| self.sig_of(*f) == Some(*b"FACT"))?), None),
            (b"QUST", _) => match (path.starts_with("LocationAlias"), key) {
                (_, "Alias2") => some(self.alias_names(form(&near("Quest"))?, Some(path.starts_with("LocationAlias"))), None),
                (loc, "ForceIntoAliasWhenFilled") => some(self.alias_names(k, Some(loc)), None),
                // Место у предмета из алиаса локации, а локация — у предмета из алиаса ссылки.
                (loc, "Alias") if !up.ends_with("Alias3") && !path.starts_with("Objectives") => some(self.alias_names(k, Some(!loc)), None),
                _ => some(self.alias_names(k, Some(false)), if path.starts_with("Objectives") { Some(-1) } else { None }),
            },
            (b"SCEN", "StartPhase" | "EndPhase") => some(self.phase_names(k), None),
            (b"SCEN", _) => some(self.alias_names(quest?, Some(false)), Some(-1)),
            (b"PACK", "DataInputIndexes") => some(self.input_names(k), Some(255)),
            (b"PACK", "LocationValue") => some(self.alias_names(quest?, Some(int(&near("Type"))? == 9)), None).filter(|_| matches!(int(&near("Type")), Some(8 | 9))),
            (b"PACK", _) => some(self.alias_names(quest?, Some(false)), None).filter(|_| int(&near("Type")) == Some(4)),
            (b"PERK", _) => some(self.stage_names(form(&near("Quest"))?), None),
            _ => None,
        }
    }
}
