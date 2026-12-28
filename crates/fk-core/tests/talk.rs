//! Перестановка разговоров, сцен и частей квеста: что делают всплывающие меню CK.
use fk_core::fragments::Slot;
use fk_core::session::*;
use fk_core::tree::Val;

fn new() -> (tempfile::TempDir, Session) {
    let t = tempfile::tempdir().unwrap();
    let s = Session::load(t.path(), &[], ActiveSpec::New { name: "Talk.esp".into(), light: false, version: 1.7 }, "russian").unwrap();
    (t, s)
}
fn int(p: impl Into<String>, v: i64) -> EOp {
    EOp::Set(p.into(), EVal::Val(Val::Int(v)))
}
fn word(p: impl Into<String>, v: &str) -> EOp {
    EOp::Set(p.into(), EVal::Val(Val::Str(v.into())))
}
/// Квест с алиасами по порядку номеров.
fn quest(s: &mut Session, name: &str, aliases: &[&str]) -> Key {
    let q = s.create(*b"QUST", name).unwrap();
    for (i, a) in aliases.iter().enumerate() {
        s.edit(q, &[EOp::Add("ReferenceAlias".into())]).unwrap();
        s.edit(q, &[word(format!("ReferenceAlias[{i}].AliasName"), a)]).unwrap();
    }
    q
}
/// Условие «это алиас `param`», которое проверяется на алиасе `on`.
fn ask(s: &mut Session, k: Key, at: &str, param: i64, on: i64) {
    let n = fk_core::tree::find(&s.decode_winner(k).unwrap().1.nodes, at).map_or(0, |n| n.children.len());
    let c = format!("{at}[{n}].Condition");
    s.edit(k, &[EOp::Add(at.into()), int(format!("{c}.Function"), 566), int(format!("{c}.Param1"), param), int(format!("{c}.RunOn"), 5), int(format!("{c}.Param3"), on)]).unwrap();
}
fn seen(s: &Session, k: Key, at: &str) -> (i64, i64) {
    (s.int_at(k, &format!("{at}[0].Condition.Param1")).unwrap(), s.int_at(k, &format!("{at}[0].Condition.Param3")).unwrap())
}
fn whole(s: &Session) -> Vec<(Key, Vec<u8>)> {
    let mut v: Vec<(Key, Vec<u8>)> = s.active.records.iter().map(|(k, r)| (*k, [r.h.form_id.to_le_bytes().to_vec(), r.payload.to_vec()].concat())).collect();
    v.sort();
    v
}

#[test]
fn infos_move_and_copy_between_topics() {
    let (_t, mut s) = new();
    let one = quest(&mut s, "QuestOne", &["Hero", "Smith"]);
    // Те же имена под другими номерами и без «Hero».
    let two = quest(&mut s, "QuestTwo", &["Guard", "Dog", "Smith"]);
    let (a, b) = (s.new_topic(one, "TopicOne", None).unwrap(), s.new_topic(two, "TopicTwo", None).unwrap());
    let first = s.children(a)[0];
    let (mid, last) = (s.create_info(a).unwrap(), s.create_info(a).unwrap());
    let there = s.children(b)[0];
    ask(&mut s, mid, "Conditions", 1, 1);
    ask(&mut s, last, "Conditions", 0, 1);
    s.seal();
    let was = whole(&s);
    // Перенос: очередь смыкается, счётчики сходятся, «Smith» получает свой новый номер.
    let (v, c) = s.send_infos(&[mid], b, false).unwrap();
    assert_eq!((v, c.records, c.aliases, c.lost.len()), (vec![mid], 1, 2, 0));
    assert_eq!((s.ordered_infos(a), s.ordered_infos(b)), (vec![first, last], vec![there, mid]));
    assert_eq!((s.int_at(a, "InfoCount"), s.int_at(b, "InfoCount"), s.quest_of(mid)), (Some(2), Some(2), Some(two)));
    assert_eq!(seen(&s, mid, "Conditions"), (2, 2));
    // Копия: оригинал на месте; алиаса «Hero» в новом квесте нет, и это сказано.
    let (v, c) = s.send_infos(&[last], b, true).unwrap();
    assert_eq!((c.records, c.aliases, c.lost), (1, 1, vec!["Hero".to_string()]));
    assert!(v[0] != last && s.ordered_infos(b) == [there, mid, v[0]] && s.ordered_infos(a) == [first, last]);
    assert_eq!((seen(&s, v[0], "Conditions"), seen(&s, last, "Conditions")), ((0, 2), (0, 1)));
    s.undo().unwrap();
    s.undo().unwrap();
    assert!(whole(&s) == was && s.ordered_infos(a) == [first, mid, last]);
    // Обычный дубль встаёт сразу за оригиналом.
    let n = s.duplicate(&[first]).unwrap()[0];
    assert_eq!((s.ordered_infos(a), s.int_at(a, "InfoCount")), (vec![first, n, mid, last], Some(4)));
    s.save(&_t.path().join("bak"), false).unwrap();
    let s = Session::load(_t.path(), &["Talk.esp".into()], ActiveSpec::Existing("Talk.esp".into()), "russian").unwrap();
    assert_eq!(s.ordered_infos(a), [first, n, mid, last], "порядок пережил сохранение");
}

#[test]
fn a_response_is_shared_by_several_infos() {
    let (_t, mut s) = new();
    let q = quest(&mut s, "MyQuest", &["Hero"]);
    let t = s.new_topic(q, "MyTopic", None).unwrap();
    let i = s.children(t)[0];
    s.edit(i, &[word("Responses[0].ResponseText", "Доброго дня")]).unwrap();
    ask(&mut s, i, "Conditions", 0, 0);
    s.seal();
    let was = whole(&s);
    let n = s.share_info(i).unwrap();
    let home = s.parent(n).unwrap().0;
    // Ответ переехал в особую тему, условие осталось у самой реплики.
    assert_eq!((s.text_at(n, "Responses[0].ResponseText").as_str(), s.form_of(i, "SharedInfo")), ("Доброго дня", Some(n)));
    let sigs = |s: &Session, k: Key| s.active.records[&k].subs().unwrap().iter().map(|x| fk_core::sig_str(x.sig)).collect::<Vec<_>>();
    assert!(!sigs(&s, i).contains(&"TRDT".to_string()) && sigs(&s, i).contains(&"CTDA".to_string()) && !sigs(&s, n).contains(&"CTDA".to_string()));
    assert_eq!((s.row(home).unwrap().edid.to_string(), s.quest_of(home), s.int_at(home, "Data.Category"), s.int_at(home, "Data.Subtype"), s.int_at(home, "InfoCount")), ("MyQuestSharedInfo".into(), Some(q), Some(7), Some(90), Some(1)));
    assert!(s.active.records[&home].subs().unwrap().iter().any(|x| x.sig == *b"SNAM" && x.data == b"IDAT"));
    assert!(s.share_info(i).is_err(), "делать общим уже нечего");
    // Вторая общая реплика ложится в ту же тему.
    let j = s.create_info(t).unwrap();
    s.edit(j, &[word("Responses[0].ResponseText", "Прощай")]).unwrap();
    let m = s.share_info(j).unwrap();
    assert_eq!((s.parent(m).unwrap().0, s.ordered_infos(home)), (home, vec![n, m]));
    for _ in 0..4 { s.undo().unwrap(); }
    assert!(whole(&s) == was);
}

#[test]
fn branches_scenes_and_topics_change_their_quest() {
    let (_t, mut s) = new();
    let (one, two) = (quest(&mut s, "QuestOne", &["Hero", "Smith"]), quest(&mut s, "QuestTwo", &["Smith", "Hero"]));
    let (b, t) = s.new_branch(one, "MyBranch").unwrap();
    let side = s.new_topic(one, "MySide", Some(b)).unwrap();
    let said = s.children(side)[0];
    ask(&mut s, said, "Conditions", 0, 1);
    // Начальную тему из ветки не вынуть: ветка осталась бы без начала.
    assert!(s.topic_to_branch(t, None).is_err() && s.send_to_quest(t, two).is_err());
    let c = s.send_to_quest(b, two).unwrap();
    assert_eq!((c.records, c.aliases, c.lost.len()), (5, 2, 0), "ветка, две темы и две реплики");
    assert_eq!([b, t, side].map(|k| s.quest_of(k)), [Some(two); 3]);
    assert_eq!(seen(&s, s.children(side)[0], "Conditions"), (1, 0));
    assert_eq!(s.quest_parts(two, None).topics.len(), 2);
    // Тема уходит в ветку прежнего квеста и возвращается в него сама.
    let (b1, _) = s.new_branch(one, "Other").unwrap();
    s.topic_to_branch(side, Some(b1)).unwrap();
    assert_eq!((s.quest_of(side), s.form_of(side, "Branch"), seen(&s, s.children(side)[0], "Conditions")), (Some(one), Some(b1), (0, 1)));
    s.topic_to_branch(side, None).unwrap();
    assert!(s.form_of(side, "Branch").is_none() && !s.active.records[&side].subs().unwrap().iter().any(|x| x.sig == *b"BNAM"));
    // Сцена: актёры, взгляды, условия фаз и темы реплик.
    let sc = s.new_scene(one, "MyScene").unwrap();
    s.edit(sc, &[EOp::Add("Actors".into()), int("Actors[0].ActorID", 1)]).unwrap();
    s.add_action(sc, 0, 1, 0).unwrap();
    let line = s.new_topic(one, "MyLine", None).unwrap();
    s.edit(sc, &[EOp::Set("Actions[0].Topic".into(), EVal::Form(Some(line))), int("Actions[0].HeadtrackActorID", 0)]).unwrap();
    ask(&mut s, sc, "Phases[0].CompletionConditions", 1, 0);
    let c = s.send_to_quest(sc, two).unwrap();
    assert_eq!((s.quest_of(sc), s.quest_of(line), c.lost.len()), (Some(two), Some(two), 0));
    assert_eq!((s.int_at(sc, "Actors[0].ActorID"), s.int_at(sc, "Actions[0].ActorID"), s.int_at(sc, "Actions[0].HeadtrackActorID")), (Some(0), Some(0), Some(1)));
    assert_eq!(seen(&s, sc, "Phases[0].CompletionConditions"), (0, 1));
    s.undo().unwrap();
    assert_eq!((s.quest_of(sc), s.int_at(sc, "Actors[0].ActorID")), (Some(one), Some(1)));
    assert!(s.send_to_quest(one, two).is_err() && s.send_to_quest(sc, b).is_err());
}

#[test]
fn a_phase_is_inserted_and_actions_are_copied() {
    let (_t, mut s) = new();
    let q = quest(&mut s, "MyQuest", &["Hero", "Smith"]);
    let sc = s.new_scene(q, "MyScene").unwrap();
    s.edit(sc, &[EOp::Add("Phases".into()), EOp::Add("Phases".into())]).unwrap();
    for (i, n) in ["Утро", "День", "Вечер"].iter().enumerate() { s.edit(sc, &[word(format!("Phases[{i}].Name"), n)]).unwrap(); }
    let phases = |s: &Session| (0..).map_while(|i| fk_core::tree::find(&s.decode_winner(sc).unwrap().1.nodes, &format!("Phases[{i}]")).map(|_| s.text_at(sc, &format!("Phases[{i}].Name")))).collect::<Vec<_>>();
    // Первое действие идёт через все фазы, второе — только в последней.
    s.add_action(sc, 2, 0, 0).unwrap();
    s.add_action(sc, 2, 1, 2).unwrap();
    s.edit(sc, &[int("Actions[0].EndPhase", 2)]).unwrap();
    let f = s.fragment_script(sc).unwrap();
    s.set_fragment(sc, Slot::PhaseBegin(0), &f, Some("Fragment_0")).unwrap();
    s.set_fragment(sc, Slot::PhaseEnd(2), &f, Some("Fragment_1")).unwrap();
    s.seal();
    let was = whole(&s);
    let span = |s: &Session, i: usize| (s.int_at(sc, &format!("Actions[{i}].StartPhase")).unwrap(), s.int_at(sc, &format!("Actions[{i}].EndPhase")).unwrap());
    s.insert_phase(sc, 1).unwrap();
    assert_eq!(phases(&s), ["Утро", "", "День", "Вечер"]);
    assert_eq!((span(&s, 0), span(&s, 1)), ((0, 3), (3, 3)));
    assert_eq!(s.fragments(sc).unwrap().iter().map(|e| e.slot).collect::<Vec<_>>(), [Slot::PhaseBegin(0), Slot::PhaseEnd(3)]);
    // Вставка и удаление той же фазы возвращают всё как было.
    s.remove_phase(sc, 1).unwrap();
    assert!(whole(&s) == was);
    s.insert_phase(sc, 3).unwrap();
    assert_eq!((phases(&s), span(&s, 0)), (vec!["Утро".into(), "День".into(), "Вечер".into(), String::new()], (0, 2)));
    s.undo().unwrap();
    assert!(s.insert_phase(sc, 9).is_err() && whole(&s) == was);
    // Копия действия: свой номер, другой актёр; длинное обрезается концом сцены.
    let n = s.copy_action(sc, 0, sc, 1, 1).unwrap();
    assert_eq!((n, span(&s, 2), s.int_at(sc, "Actions[2].ActorID"), s.int_at(sc, "Actions[2].Index"), s.int_at(sc, "LastActionIndex")), (2, (1, 2), Some(1), Some(3), Some(3)));
    let other = s.new_scene(q, "Other").unwrap();
    s.copy_action(sc, 1, other, 0, 5).unwrap();
    assert_eq!((s.int_at(other, "Actions[0].StartPhase"), s.int_at(other, "Actions[0].Index"), s.int_at(other, "Actions[0].Type")), (Some(0), Some(1), Some(2)));
}

#[test]
fn quest_parts_are_doubled_under_new_numbers() {
    let (_t, mut s) = new();
    let q = quest(&mut s, "MyQuest", &["Hero", "Smith"]);
    s.add_alias_scripts(q, 0).unwrap();
    s.edit(q, &[EOp::AddScript("Scripts.AliasScripts[1].Scripts".into(), "MyAlias".into())]).unwrap();
    s.edit(q, &[EOp::AddProp("Scripts.AliasScripts[1].Scripts.Script[0]".into(), "Count".into(), 3), int("Scripts.AliasScripts[1].Scripts.Script[0].Property[0]", 7)]).unwrap();
    let at = s.twin_part(q, "ReferenceAlias", 0).unwrap();
    assert_eq!((at, s.aliases(q)), (1, vec![(0, "Hero".into(), false), (1, "Smith".into(), false), (2, "HeroCopy01".into(), false)]));
    assert_eq!(s.text_at(q, "ReferenceAlias[1].AliasName"), "HeroCopy01", "копия стоит рядом");
    assert_eq!(s.int_at(q, "NextAliasID"), Some(3));
    // Скрипт алиаса со всеми свойствами достался и копии, а у оригинала не изменился.
    let (_, d) = s.decode_winner(q).unwrap();
    let all: Vec<(i64, i64)> = d.nodes.iter().find(|n| n.key == "Scripts").unwrap().children.iter().filter(|c| c.key == "AliasScripts").map(|c| {
        let v = |p: &str| match fk_core::tree::find(&c.children, p).unwrap().val() { Some(Val::Int(i)) => *i, v => panic!("{v:?}") };
        (v("Alias"), v("Scripts.Script[0].Property[0]"))
    }).collect();
    assert_eq!((all, d.opaque), (vec![(0, 7), (2, 7)], false));
    s.edit(q, &[int("ReferenceAlias[1].Flags", 2)]).unwrap();
    assert_eq!(s.int_at(q, "ReferenceAlias[0].Flags"), Some(0));
    // Стадия получает следующий свободный номер и встаёт на своё место по порядку, цель — рядом с оригиналом.
    s.edit(q, &[EOp::Add("Stages".into()), int("Stages[0].StageIndex.StageIndex", 10)]).unwrap();
    s.edit(q, &[EOp::Add("Stages".into()), int("Stages[1].StageIndex.StageIndex", 11)]).unwrap();
    s.edit(q, &[EOp::Add("Stages".into()), int("Stages[2].StageIndex.StageIndex", 20)]).unwrap();
    let at = s.twin_part(q, "Stages", 0).unwrap();
    let no = |s: &Session, n: usize| (0..n).map(|i| s.int_at(q, &format!("Stages[{i}].StageIndex.StageIndex")).unwrap()).collect::<Vec<_>>();
    assert_eq!((at, no(&s, 4)), (2, vec![10, 11, 12, 20]));
    s.edit(q, &[EOp::Add("Objectives".into()), int("Objectives[0].ObjectiveIndex", 5), word("Objectives[0].DisplayText", "Найти меч")]).unwrap();
    s.twin_part(q, "Objectives", 0).unwrap();
    assert_eq!((s.int_at(q, "Objectives[1].ObjectiveIndex"), s.text_at(q, "Objectives[1].DisplayText").as_str()), (Some(6), "Найти меч"));
    assert!(s.twin_part(q, "Objectives", 9).is_err() && s.twin_part(q, "TextDisplayGlobals", 0).is_err());
    assert!(s.validate().iter().all(|i| i.sev != Severity::Error), "{:?}", s.validate());
}
