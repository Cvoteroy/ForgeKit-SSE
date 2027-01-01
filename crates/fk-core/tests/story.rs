//! «Сюжет»: разговор текстом и квест схемой.
use fk_core::deeds::Shelf;
use fk_core::script_text::{align, parse, Goal, Next, Talk};
use fk_core::session::*;
use fk_core::tree::Val;
use std::cell::RefCell;
use std::collections::BTreeMap;

fn new() -> (tempfile::TempDir, Session) {
    let t = tempfile::tempdir().unwrap();
    let s = Session::load(t.path(), &[], ActiveSpec::New { name: "Story.esp".into(), light: false, version: 1.7 }, "russian").unwrap();
    (t, s)
}
/// Исходники в памяти: вместо папки и редактора.
#[derive(Default)]
struct Files(RefCell<BTreeMap<String, String>>);
impl Files {
    fn run<T>(&self, f: impl FnOnce(&mut Shelf) -> T) -> T {
        let load = |n: &str| self.0.borrow().get(&n.to_lowercase()).cloned();
        let mut shelf = Shelf::new(&load, None);
        let r = f(&mut shelf);
        let out = std::mem::take(&mut shelf.out);
        for (n, _, t) in out { self.0.borrow_mut().insert(n.to_lowercase(), t); }
        r
    }
}
fn word(p: &str, v: &str) -> EOp {
    EOp::Set(p.into(), EVal::Val(Val::Str(v.into())))
}
fn whole(s: &Session) -> Vec<(Key, Vec<u8>)> {
    let mut v: Vec<(Key, Vec<u8>)> = s.active.records.iter().map(|(k, r)| (*k, [r.h.form_id.to_le_bytes().to_vec(), r.payload.to_vec()].concat())).collect();
    v.sort();
    v
}
fn show(s: &Session, f: &Files, q: Key, root: Key, names: &[(i64, String)]) -> Talk {
    f.run(|x| s.talk_text(q, root, names, x))
}

/// NPC, который в игре один: только таких квест держит в ролях.
fn person(s: &mut Session, name: &str) -> Key {
    let k = s.create(*b"NPC_", name).unwrap();
    let f = s.int_at(k, "Config.Flags").unwrap();
    s.edit(k, &[EOp::Set("Config.Flags".into(), EVal::Val(Val::Int(f | 0x20)))]).unwrap();
    k
}
/// Квест, кузнец, меч и пустая ветка.
fn smith(s: &mut Session) -> (Key, Key, Key) {
    let q = s.create(*b"QUST", "SwordQuest").unwrap();
    let npc = person(s, "HaldorNpc");
    s.edit(npc, &[word("Name", "Хальдор")]).unwrap();
    s.create(*b"MISC", "IronSword").unwrap();
    let (_, t) = s.new_branch(q, "SwordBranch").unwrap();
    (q, npc, t)
}

const TALK: &str = "> Что случилось?
    Хальдор (злость): Украли прямо из кузни!
    Хальдор: Поможешь?
    > Я найду его.  → согласен
    > Сколько заплатишь?
        [если у игрока Красноречие ≥ 30] Хальдор: Триста, не больше.  → назад
    > Уже нашёл.
        * [если у игрока есть IronSword] Хальдор (радость 80): Мой меч!  → стадия 50  → конец
        * Хальдор: Не вижу.  → назад
    > Не сейчас.
        Хальдор: Жаль.  → отказ  → конец";

#[test]
fn a_conversation_is_written_as_text() {
    let (_t, mut s) = new();
    let f = Files::default();
    let (q, npc, root) = smith(&mut s);
    let empty = show(&s, &f, q, root, &[]);
    assert_eq!(empty.text, ">");
    s.seal();
    let was = whole(&s);
    let done = f.run(|x| s.set_talk(&empty, TALK, &[], x)).unwrap_or_else(|e| panic!("{e:#}"));
    assert_eq!(done.stages, [(10, "согласен".to_string()), (20, "отказ".to_string())]);
    let names = done.stages.clone();
    let t = show(&s, &f, q, root, &names);
    assert_eq!(t.text, TALK, "\n{}", t.text);
    // Говорящий стоит условием, фраза — темой, переход — кодом.
    let parts = s.quest_parts(q, None);
    assert_eq!((parts.topics.len(), s.text_at(root, "Name").as_str()), (5, "Что случилось?"));
    let info = s.ordered_infos(root)[0];
    assert_eq!(s.conditions_told(info).iter().map(|c| c.text()).collect::<Vec<_>>(), ["GetIsID(HaldorNpc) = 1"]);
    assert_eq!(s.lines(info).iter().map(|l| (l.number, l.emotion, l.force)).collect::<Vec<_>>(), [(1, 1, 50), (2, 0, 50)]);
    assert_eq!(s.forms_at(info, "LinkTo").len(), 4);
    let src = f.0.borrow().values().cloned().collect::<Vec<_>>().join("\n");
    assert_eq!(src.matches("GetOwningQuest().SetStage(").count(), 3, "{src}");
    assert!(s.validate().iter().all(|i| i.sev != Severity::Error), "{:?}", s.validate());
    let _ = npc;
    // Тот же текст ничего не меняет.
    let now = whole(&s);
    let step = s.position();
    f.run(|x| s.set_talk(&t, &t.text, &names, x)).unwrap();
    assert!(whole(&s) == now && s.position() == step, "пустая правка не создаёт шага");
    // Всё это — одна отмена.
    s.undo().unwrap();
    assert!(whole(&s) == was);
}

#[test]
fn an_edit_touches_only_its_lines() {
    let (_t, mut s) = new();
    let f = Files::default();
    let (q, _, root) = smith(&mut s);
    let t = show(&s, &f, q, root, &[]);
    let names = f.run(|x| s.set_talk(&t, TALK, &[], x)).unwrap().stages;
    let edit = |s: &mut Session, text: &str| -> usize {
        let old = show(s, &f, q, root, &names);
        let was = whole(s);
        f.run(|x| s.set_talk(&old, text, &names, x)).unwrap_or_else(|e| panic!("{e:#}\n{text}"));
        assert_eq!(show(s, &f, q, root, &names).text, text);
        let now = whole(s);
        now.iter().filter(|x| !was.contains(x)).count()
    };
    let keys = |s: &Session| { let t = show(s, &f, q, root, &names); t.text.lines().map(|l| l.trim().to_string()).zip(t.binds).collect::<Vec<_>>() };
    let first = keys(&s);
    let find = |v: &[(String, fk_core::script_text::Bind)], w: &str| v.iter().find(|x| x.0.contains(w)).unwrap_or_else(|| panic!("нет «{w}»")).1;
    // Слово в реплике — одна запись.
    let a = TALK.replace("Триста, не больше", "Двести, не больше");
    assert_eq!(edit(&mut s, &a), 1);
    assert_eq!(find(&keys(&s), "Двести").info, find(&first, "Триста").info);
    // Новый ответ в середине: прежние номера ответов целы, новый — следующий.
    let b = a.replace("    Хальдор: Поможешь?", "    Хальдор: Клинок был отцовский.\n    Хальдор: Поможешь?");
    assert_eq!(edit(&mut s, &b), 1);
    let info = s.ordered_infos(root)[0];
    assert_eq!(s.lines(info).iter().map(|l| (l.number, l.text.as_str())).collect::<Vec<_>>(), [(1, "Украли прямо из кузни!"), (3, "Клинок был отцовский."), (2, "Поможешь?")]);
    // Вариант перенесли выше: записи те же, меняется порядок связей — у самой реплики и у двух, которые ведут «назад» к ним же.
    let c = b.replace("    > Не сейчас.\n        Хальдор: Жаль.  → отказ  → конец", "").trim_end().replace("    > Я найду его.", "    > Не сейчас.\n        Хальдор: Жаль.  → отказ  → конец\n    > Я найду его.");
    assert_eq!(edit(&mut s, &c), 3);
    assert_eq!((find(&keys(&s), "Не сейчас").topic, find(&keys(&s), "Жаль").info), (find(&first, "Не сейчас").topic, find(&first, "Жаль").info));
    // Условие сменилось — слова и озвучка нет; говорящий остался первым.
    let d = c.replace("Красноречие ≥ 30", "Красноречие ≥ 50 и не пройдено «отказ»");
    assert_eq!(edit(&mut s, &d), 1);
    assert_eq!(s.conditions_told(find(&keys(&s), "Двести").info.unwrap()).len(), 3);
    // Молчаливой фразе дали ответ: переход остаётся, реплика та же.
    let e = d.replace("    > Я найду его.  → согласен", "    > Я найду его.\n        Хальдор: Вот это дело.  → согласен");
    edit(&mut s, &e);
    assert_eq!(find(&keys(&s), "Вот это дело").info, find(&first, "Я найду его").info);
    // И отняли.
    edit(&mut s, &d);
    assert_eq!(find(&keys(&s), "Я найду его").info, find(&first, "Я найду его").info);
    // Вариант убран: тема и её реплики уходят, связь тоже.
    let n = s.quest_parts(q, None).topics.len();
    let g = d.lines().filter(|l| !["Уже нашёл", "Мой меч", "Не вижу"].iter().any(|w| l.contains(w))).collect::<Vec<_>>().join("\n");
    edit(&mut s, &g);
    assert_eq!((s.quest_parts(q, None).topics.len(), s.forms_at(info, "LinkTo").len()), (n - 1, 3));
    // Переход сменили: код реплики теперь ведёт на другую стадию.
    let h = g.replace("→ отказ", "→ согласен");
    edit(&mut s, &h);
    // Ответ переехал под другую фразу вместе со своей записью.
    let i = h.replace("        Хальдор: Жаль.  → согласен  → конец\n", "").replace("    > Сколько заплатишь?", "    > Сколько заплатишь?\n        * Хальдор: Жаль.  → согласен  → конец").replace("        [если", "        * [если");
    edit(&mut s, &i);
    assert_eq!(find(&keys(&s), "Жаль").info, find(&first, "Жаль").info);
    assert!(s.validate().iter().all(|i| i.sev != Severity::Error), "{:?}", s.validate());
    // Отмена по шагам возвращает прежнее.
    let mut count = 0;
    while s.undo_label().is_some_and(|l| l.starts_with("Разговор")) { s.undo().unwrap(); count += 1; }
    assert_eq!(count, 10);
    assert_eq!(s.quest_parts(q, None).topics.len(), 1);
}

#[test]
fn labels_loops_and_foreign_starts_survive() {
    let (_t, mut s) = new();
    let f = Files::default();
    let (q, _, root) = smith(&mut s);
    // Разговор начинает NPC; по метке можно вернуться к теме, набранной ниже.
    let text = "Хальдор: Стой!\n> Кто ты?  #WhoAreYou\n    Хальдор: Кузнец.\n    > А ещё?\n        Хальдор: Просто кузнец.\n        → #WhoAreYou\n> Мне пора.\n    Хальдор: Заходи\\n→ ещё \\\\ раз.  → конец".replace("\\n→", "\\n\\→");
    let old = show(&s, &f, q, root, &[]);
    f.run(|x| s.set_talk(&old, &text, &[], x)).unwrap_or_else(|e| panic!("{e:#}"));
    let t = show(&s, &f, q, root, &[]);
    assert_eq!(t.text, text);
    assert_eq!(s.resolve("WhoAreYou").ok(), t.binds[1].topic, "метка стала EditorID темы");
    let last = *s.ordered_infos(t.binds[6].topic.unwrap()).first().unwrap();
    assert_eq!(s.lines(last)[0].text, "Заходи\n→ ещё \\ раз.");
    // Ссылка на начало другой ветки — меткой, а не копией.
    let (_, other) = s.new_branch(q, "OtherBranch").unwrap();
    let more = format!("{text}\n    → #OtherBranchTopic");
    f.run(|x| s.set_talk(&t, &more, &[], x)).unwrap();
    assert_eq!(s.forms_at(last, "LinkTo"), [other]);
    assert_eq!(show(&s, &f, q, root, &[]).text, more);
    assert_eq!(s.talk_roots(&s.quest_parts(q, None)).iter().map(|x| x.0).collect::<Vec<_>>(), [root, other]);
}

#[test]
fn mistakes_are_named_by_line_and_nothing_changes() {
    let (_t, mut s) = new();
    let f = Files::default();
    let (q, _, root) = smith(&mut s);
    let old = show(&s, &f, q, root, &[]);
    s.seal();
    let was = whole(&s);
    for (text, line, part) in [
        ("> Да\n    Кто-то: Привет", 1, "говорящего"), ("> Да\n    [если чепуха] Хальдор: Привет", 1, "чепуха"), ("> Да\n    [если пройдено 5 Хальдор: Привет", 1, "не закрыта"), ("> Да\n    [лишнее] Хальдор: Привет", 1, "не распознана"),
        ("> Да\n> Нет", 1, "одно начало"), ("> Да\n    Хальдор: Привет → ", 1, "куда ведёт"), ("> Да\n    Хальдор: Привет → #Нету", 1, "метки"), ("> Да\n    Хальдор: Привет → назад", 1, "некуда"),
        ("> Да\n    Хальдор: Привет\n    > Что\n    Хальдор: Ещё", 3, "после вариантов"), ("> Да\n    Хальдор: Привет\n    Любой: Ещё", 2, "кто-то один"), ("> Да\n    Привет", 1, "кто это говорит"), ("> Да\n    Хальдор: А\n    > Б #X\n    > В #x", 2, "дважды"),
    ] {
        let v = s.check_talk(&old, text);
        assert!(v.iter().any(|x| x.line == line && x.text.contains(part)), "{text}: {v:?}");
        assert!(f.run(|x| s.set_talk(&old, text, &[], x)).is_err());
    }
    assert!(whole(&s) == was && f.0.borrow().is_empty());
    assert!(s.check_talk(&old, TALK).is_empty(), "{:?}", s.check_talk(&old, TALK));
}

#[test]
fn text_is_read_by_indents() {
    let (v, bad) = parse(TALK);
    assert!(bad.is_empty(), "{bad:?}");
    assert_eq!(v.iter().map(|a| (a.text.as_str(), a.replies.len(), a.up)).collect::<Vec<_>>(), [("Что случилось?", 1, None), ("Я найду его.", 1, Some((0, 0))), ("Сколько заплатишь?", 1, Some((0, 0))), ("Уже нашёл.", 2, Some((0, 0))), ("Не сейчас.", 1, Some((0, 0)))]);
    assert_eq!((&v[1].replies[0].goals[..], &v[2].replies[0].next[..], v[3].replies[0].says[0].mood), (&[Goal::Named("согласен".into())][..], &[Next::Back][..], Some((5, 80))));
    // Табуляция и обычная стрелка — то же самое.
    let tabs = TALK.replace("    ", "\t").replace('→', "->");
    assert_eq!(parse(&tabs), (v, vec![]));
    assert_eq!(align(&["a", "b", "c"], &["b", "c", "a"]), [Some(1), Some(2), Some(0)]);
    assert_eq!(align(&["H: Один два три", "H: Четыре"], &["H: Новое", "H: Один два три!", "H: Четыре"]), [None, Some(0), Some(1)]);
}

// ───── схема ─────

use fk_core::deeds::{Deed, Step};
use fk_core::plot::{arrange, Cast, Cause, How, Kind, Mould, Plot, Run, Spot};

fn plot(s: &Session, f: &Files, q: Key, names: &[(i64, String)]) -> Plot {
    let parts = s.quest_parts(q, None);
    f.run(|x| s.plot(q, &parts, None, names, x))
}
/// Верёвочки без подписей: откуда и куда.
fn ties(p: &Plot) -> Vec<(Spot, Spot)> {
    let mut v: Vec<(Spot, Spot)> = p.wires.iter().map(|w| (w.from.clone(), w.to.clone())).collect();
    v.sort();
    v.dedup();
    v
}

#[test]
fn a_quest_is_drawn_and_wired_without_code_by_hand() {
    let (_t, mut s) = new();
    let f = Files::default();
    let q = s.create(*b"QUST", "FetchQuest").unwrap();
    let npc = person(&mut s, "HaldorNpc");
    let sword = s.create(*b"MISC", "IronSword").unwrap();
    let start = f.run(|x| s.add_step(q, Kind::Step, x)).unwrap();
    let found = f.run(|x| s.add_step(q, Kind::Step, x)).unwrap();
    let fork = f.run(|x| s.add_step(q, Kind::Fork, x)).unwrap();
    let (good, bad) = (f.run(|x| s.add_step(q, Kind::End, x)).unwrap(), f.run(|x| s.add_step(q, Kind::End, x)).unwrap());
    s.set_end(q, bad, Some(false)).unwrap();
    let who = s.alias_for(q, npc).unwrap();
    assert_eq!(s.alias_for(q, npc).unwrap(), who, "второй раз алиас тот же");
    let talk = f.run(|x| s.add_talk(q, Some(fk_core::asks::Who::Alias(who)), x)).unwrap();
    let wait = s.add_wait(q, who, Cause::Dead).unwrap();
    assert!(s.add_wait(q, who, Cause::Read).is_err(), "у этого события запасного скрипта нет");
    let scene = s.new_scene(q, "FetchScene").unwrap();
    let (st, tk, sc) = (Spot::Stage, Spot::Talk(talk), Spot::Scene(scene));
    let join = |s: &mut Session, a: &Spot, b: &Spot, side: u8| f.run(|x| s.wire(q, a, b, None, side, x)).unwrap_or_else(|e| panic!("{a:?} → {b:?}: {e:#}"));
    join(&mut s, &tk, &st(start), 0);
    join(&mut s, &st(start), &wait, 0);
    join(&mut s, &wait, &st(found), 0);
    join(&mut s, &st(found), &sc, 0);
    join(&mut s, &sc, &st(fork), 0);
    join(&mut s, &st(fork), &st(good), 1);
    join(&mut s, &st(fork), &st(bad), 2);
    let p = plot(&s, &f, q, &[(start, "взял дело".into())]);
    assert_eq!(ties(&p), { let mut v = vec![(Spot::Start, tk.clone()), (tk.clone(), st(start)), (st(start), wait.clone()), (wait.clone(), st(found)), (st(found), sc.clone()), (sc.clone(), st(fork)), (st(fork), st(good)), (st(fork), st(bad))]; v.sort(); v });
    let kind = |x: &Spot| p.node(x).unwrap().kind();
    assert_eq!([&tk, &st(start), &wait, &sc, &st(fork), &st(good), &st(bad)].map(kind), [Kind::Talk, Kind::Step, Kind::Wait, Kind::Scene, Kind::Fork, Kind::End, Kind::End]);
    assert_eq!((p.node(&wait).unwrap().cause, p.node(&st(start)).unwrap().title.as_str(), p.node(&st(bad)).unwrap().end), (Some(Cause::Dead), "взял дело", Some(false)));
    // Разговор закрыт после своего исхода, и замечаний нет.
    let info = s.ordered_infos(talk)[0];
    assert_eq!(s.conditions_told(info).iter().map(|c| c.text()).collect::<Vec<_>>(), ["GetIsAliasRef(HaldorNpc) = 1".to_string(), format!("GetStageDone(FetchQuest, {start}) = 0")]);
    assert_eq!(s.troubles(q, &p), []);
    // Действия над записями: свойство появляется в исходнике и у записи.
    f.run(|x| s.add_deed(q, good, &[sword], &|n| Deed::Give(n[0].clone(), 2), x)).unwrap();
    f.run(|x| s.add_deed(q, good, &[sword], &|n| Deed::Take(n[0].clone(), 1), x)).unwrap();
    let g = f.run(|x| s.add_goal(q, start, "Найти меч", Some(&wait), x)).unwrap();
    let src = f.0.borrow().iter().find(|x| x.0.starts_with("qf_")).unwrap().1.clone();
    assert!(src.contains("Game.GetPlayer().AddItem(IronSword, 2)") && src.matches("MiscObject Property IronSword Auto").count() == 1 && src.contains("Scene Property FetchScene Auto") && src.contains("Alias_HaldorNpc"), "{src}");
    assert!(fk_core::papyrus_ast::parse(&src).1.iter().all(|d| d.warn), "{src}");
    let p = plot(&s, &f, q, &[]);
    assert!(s.troubles(q, &p).iter().any(|t| t.spot == st(start) && t.text.contains(&format!("цель {g}"))) || p.nodes.iter().any(|n| n.steps.iter().any(|x| x.deed == Deed::AllDone)));
    // Условие развилки меняется, выходы остаются.
    f.run(|x| s.set_deeds(q, fork, &[Step::new(Deed::Fork("Game.GetPlayer().GetLevel() >= 10".into(), good, Some(bad)))], x)).unwrap();
    // Прогон: до развилки, затем оба выхода.
    let p = plot(&s, &f, q, &[]);
    let mut r = Run::new(&p);
    for want in [&tk, &wait, &sc] {
        let w: Vec<_> = r.ways(&p).into_iter().cloned().collect();
        assert_eq!(w.iter().map(|w| &w.from).collect::<Vec<_>>(), [want]);
        r.go(&p, &w[0]);
    }
    let mut other = r.clone();
    let w: Vec<_> = r.ways(&p).into_iter().cloned().collect();
    assert_eq!(w.len(), 2);
    r.go(&p, &w[0]);
    other.go(&p, &w[1]);
    assert_eq!((r.over, other.over, r.ways(&p).len()), (Some(true), Some(false), 0));
    // Расстановка: слева направо и без наложений.
    let at = arrange(&p, &|_| (200.0, 60.0), (60.0, 20.0));
    assert_eq!(at.len(), p.nodes.len());
    assert!(at[&Spot::Start].0 < at[&tk].0 && at[&tk].0 < at[&st(start)].0);
    for (a, x) in &at { for (b, y) in &at { assert!(a == b || (x.0 - y.0).abs() >= 200.0 || (x.1 - y.1).abs() >= 60.0, "{a:?} и {b:?}"); } }
    // Верёвочки снимаются, узлы убираются, и всё возвращается отменой.
    s.seal();
    let was = whole(&s);
    let n = s.position();
    // Исходники отменяет окно, здесь — сами.
    let texts = f.0.borrow().clone();
    for w in p.wires.iter().filter(|w| w.from != Spot::Start) { f.run(|x| s.unwire(q, w, x)).unwrap_or_else(|e| panic!("{w:?}: {e:#}")); }
    let bare = plot(&s, &f, q, &[]);
    assert!(bare.wires.iter().all(|w| w.from == Spot::Start), "{:?}", bare.wires);
    assert!(!s.troubles(q, &bare).is_empty());
    while s.position() != n { s.undo().unwrap(); }
    *f.0.borrow_mut() = texts;
    assert!(whole(&s) == was);
    for x in [&tk, &wait, &sc, &st(found)] { let p = plot(&s, &f, q, &[]); f.run(|z| s.drop_node(q, &p, x, z)).unwrap_or_else(|e| panic!("{x:?}: {e:#}")); }
    let p = plot(&s, &f, q, &[]);
    assert_eq!((p.nodes.len(), s.quest_parts(q, None).topics.len()), (5, 0));
    assert!(p.wires.iter().all(|w| p.node(&w.from).is_some() && p.node(&w.to).is_some()), "{:?}", p.wires);
    assert!(s.validate().iter().all(|i| i.sev != Severity::Error), "{:?}", s.validate());
}

#[test]
fn moulds_make_quests_that_can_be_finished() {
    for what in Mould::ALL {
        let (_t, mut s) = new();
        let f = Files::default();
        let giver = person(&mut s, "HaldorNpc");
        let other = person(&mut s, "BanditNpc");
        s.edit(other, &[word("Name", "Разбойник")]).unwrap();
        let sword = s.create(*b"MISC", "IronSword").unwrap();
        s.seal();
        let was = whole(&s);
        let cast = Cast { giver: Some(giver), about: Some(if what == Mould::Fetch { sword } else { other }), place: Some(other), pay: 300 };
        let (q, names) = f.run(|x| s.mould(what, "MyFirstQuest", "Дело кузнеца", cast, x)).unwrap_or_else(|e| panic!("{what:?}: {e:#}"));
        let p = plot(&s, &f, q, &names);
        assert_eq!(s.troubles(q, &p), [], "{what:?} {:#?}", p.wires);
        assert_eq!(s.seq_quests(), [q]);
        // Имена скрипта, веток и тем — от имени квеста, хотя всё это создано одной правкой.
        assert!(s.fragment_script(q).unwrap().starts_with("QF_MyFirstQuest_"), "{}", s.fragment_script(q).unwrap());
        for k in s.quest_parts(q, None).topics { assert!(s.row(k).unwrap().edid.starts_with("MyFirstQuestTalk"), "{}", s.describe(k)); }
        // Проходится до конца каждым путём, и ни один не застревает.
        let (mut left, mut ends) = (vec![Run::new(&p)], vec![]);
        while let Some(r) = left.pop() {
            if let Some(e) = r.over { ends.push(e); continue }
            let ways: Vec<_> = r.ways(&p).into_iter().cloned().collect();
            assert!(!ways.is_empty(), "{what:?}: тупик после {:?}", r.story);
            for w in ways { let mut n = r.clone(); n.go(&p, &w); left.push(n) }
        }
        ends.sort();
        assert_eq!(ends, if what == Mould::Choice { vec![false, true] } else { vec![true] }, "{what:?}");
        // Все исходники читаются без ошибок, а повторное чтение схемы из сохранённого файла даёт то же.
        for (n, t) in f.0.borrow().iter() { let bad: Vec<_> = fk_core::papyrus_ast::parse(t).1.into_iter().filter(|d| !d.warn).collect(); assert!(bad.is_empty(), "{n}: {bad:?}\n{t}"); }
        assert!(s.validate().iter().all(|i| i.sev != Severity::Error), "{what:?}: {:?}", s.validate());
        let steps = s.history().count();
        s.save(&_t.path().join("bak"), false).unwrap();
        let again = Session::load(_t.path(), &["Story.esp".into()], ActiveSpec::Existing("Story.esp".into()), "russian").unwrap();
        assert_eq!(plot(&again, &f, q, &names), p, "{what:?}");
        s.undo().unwrap();
        assert!(whole(&s) == was, "{what:?}: весь квест — одна отмена из {steps}");
        assert!(p.wires.iter().any(|w| matches!(w.how, How::Says(_))));
    }
}

#[test]
fn places_names_and_casting() {
    use fk_core::plot::{Places, Sheet};
    let (_t, mut s) = new();
    let f = Files::default();
    let (q, npc, root) = smith(&mut s);
    let other = person(&mut s, "OtherNpc");
    let (chest, sword) = (s.alias_for(q, npc).unwrap(), s.resolve("IronSword").unwrap());
    // Файл расположения переживает запись и чтение, мусор в нём не мешает.
    let mut p = Places::default();
    p.quests.insert(q, Sheet { at: [(Spot::Start, (0.0, 0.0)), (Spot::Stage(20), (12.0, -5.0)), (Spot::Talk(root), (300.0, 40.0)), (Spot::Wait(1, "MyScript".into()), (1.0, 2.0)), (Spot::Other(q, String::new()), (3.0, 4.0))].into(), names: [(20, "нашёл меч".to_string())].into() });
    let text = p.write(&s);
    assert_eq!(Places::read(&text, &s), p, "{text}");
    assert_eq!(Places::read(&format!("чепуха\nat\tstage x\t1\t2\nquest\tНет.esp|1\n{text}at\tstage 5\tNaN\t1\n"), &s), p);
    // Ожидание без цели просит её, а получив — успокаивается.
    let w = s.add_wait_new(q, Cause::Taken).unwrap();
    let Spot::Wait(a, sc) = w.clone() else { panic!() };
    let empty = |s: &Session| { let p = plot(s, &f, q, &[]); s.troubles(q, &p).iter().any(|t| t.spot == w && t.text.contains("выберите, кто")) };
    assert!(empty(&s));
    s.cast_alias(q, a, sword, Some(chest)).unwrap();
    assert!(!empty(&s));
    let fields = |s: &Session| { let (_, d) = s.decode_winner(q).unwrap(); fk_core::alias::fill_of(&fk_core::tree::find(&d.nodes, "ReferenceAlias").unwrap().children[1], false) };
    assert_eq!((fields(&s), s.int_at(q, "ReferenceAlias[1].Alias3.Alias"), s.int_at(q, "ReferenceAlias[1].Alias3.Create")), (fk_core::alias::Fill::Create, Some(chest), Some(0x8000)));
    s.cast_alias(q, a, other, None).unwrap();
    assert_eq!((fields(&s), s.form_of(q, "ReferenceAlias[1].Actor")), (fk_core::alias::Fill::Unique, Some(other)));
    s.set_cause(q, a, &sc, Cause::Read).unwrap();
    assert_eq!(plot(&s, &f, q, &[]).node(&w).unwrap().cause, Some(Cause::Read));
    // Говорящего сменили сразу во всём разговоре, условия остались.
    let t = show(&s, &f, q, root, &[]);
    let names = f.run(|x| s.set_talk(&t, TALK, &[], x)).unwrap().stages;
    f.run(|x| s.recast_talk(q, root, fk_core::asks::Who::Alias(a), x)).unwrap();
    assert_eq!(show(&s, &f, q, root, &names).text, TALK.replace("Хальдор", "OtherNpc"));
    // Развилка называет предмет: свойство появилось само.
    let n = f.run(|x| s.add_step(q, Kind::Fork, x)).unwrap();
    f.run(|x| s.set_fork(q, n, &[sword], &|p| format!("Game.GetPlayer().GetItemCount({}) >= 1", p[0]), x)).unwrap();
    assert!(plot(&s, &f, q, &[]).nodes.iter().any(|n| matches!(&n.steps[..], [x] if x.deed == Deed::Fork("Game.GetPlayer().GetItemCount(IronSword) >= 1".into(), -1, Some(-1)))));
    assert!(s.validate().iter().all(|i| i.sev != Severity::Error), "{:?}", s.validate());
}

#[test]
fn a_node_grows_from_a_pulled_wire_in_one_step() {
    use fk_core::plot::New;
    let (_t, mut s) = new();
    let f = Files::default();
    let q = s.create(*b"QUST", "GrowQuest").unwrap();
    s.seal();
    let was = whole(&s);
    let talk = f.run(|x| s.grow(q, New::Talk, Some((&Spot::Start, None, 0)), x)).unwrap();
    // Из разговора прямо в ожидание: стадия между ними встаёт сама.
    let wait = f.run(|x| s.grow(q, New::Wait(Cause::Taken), Some((&talk, None, 0)), x)).unwrap_or_else(|e| panic!("{e:#}"));
    let p = plot(&s, &f, q, &[]);
    assert_eq!(ties(&p), { let mut v = vec![(Spot::Start, talk.clone()), (talk.clone(), Spot::Stage(10)), (Spot::Stage(10), wait.clone())]; v.sort(); v });
    let mid = f.run(|x| s.grow(q, New::Scene, Some((&Spot::Stage(10), None, 0)), x)).unwrap();
    assert!(f.0.borrow().values().any(|t| t.contains("GrowQuestScene01.Start()") && t.contains("Scene Property GrowQuestScene01 Auto")), "{mid:?}");
    s.undo().unwrap();
    let end = f.run(|x| s.grow(q, New::End(false), Some((&wait, None, 0)), x)).unwrap();
    let p = plot(&s, &f, q, &[]);
    assert_eq!((p.node(&end).unwrap().end, p.node(&end).unwrap().steps.len()), (Some(false), 0));
    assert!(f.run(|x| s.wire(q, &end, &Spot::Start, None, 0, x)).is_err());
    for _ in 0..3 { s.undo().unwrap(); }
    assert!(whole(&s) == was, "три узла — три отмены");
}

/// Свойства скрипта фрагментов, как они записаны у квеста.
fn props(s: &Session, q: Key) -> Vec<String> {
    let (_, d) = s.decode_winner(q).unwrap();
    d.nodes.iter().filter(|n| n.key == "Scripts").flat_map(|n| &n.children).filter(|n| n.key == "Script" && n.label.starts_with("QF_")).flat_map(|n| &n.children).map(|p| p.label.to_string()).collect()
}
#[test]
fn moving_and_removing_a_wait_keeps_numbered_aliases() {
    use fk_core::alias_group::Change;
    let (t, mut s) = new();
    let f = Files::default();
    let q = s.create(*b"QUST", "SlotQuest").unwrap();
    let group = (false, "Slot".into());
    s.change_alias_group(q, &group, Change::Create(2, &Default::default()), None).unwrap();
    let slots = s.aliases(q);
    let (a, b) = (slots[0].0, slots[1].0);
    let w = s.add_wait(q, a, Cause::Dead).unwrap();
    let moved = f.run(|x| s.aim_wait_at(q, &w, b, x)).unwrap();
    let p = plot(&s, &f, q, &[]);
    assert!(p.node(&w).is_none() && p.node(&moved).is_some());
    assert_eq!(s.aliases(q), slots);
    f.run(|x| s.drop_node(q, &p, &moved, x)).unwrap();
    assert!(plot(&s, &f, q, &[]).node(&moved).is_none());
    assert_eq!(s.aliases(q), slots);
    s.undo().unwrap();
    assert!(plot(&s, &f, q, &[]).node(&moved).is_some());
    s.save(&t.path().join("bak"), false).unwrap();
}

#[test]
fn growing_a_group_copies_the_template_wait_with_a_separate_id() {
    use fk_core::alias_group::Change;
    let (_t, mut s) = new();
    let f = Files::default();
    let q = s.create(*b"QUST", "GroupWaitQuest").unwrap();
    let group = (false, "Slot".into());
    s.change_alias_group(q, &group, Change::Create(2, &Default::default()), None).unwrap();
    let w = s.add_wait(q, s.aliases(q)[0].0, Cause::Dead).unwrap();
    let Spot::Wait(_, script) = &w else { panic!() };
    s.change_alias_group(q, &group, Change::Resize(3), None).unwrap();
    let copy = Spot::Wait(s.aliases(q)[2].0, script.clone());
    let p = plot(&s, &f, q, &[]);
    assert_ne!(w, copy);
    assert!(p.node(&w).is_some() && p.node(&copy).is_some());
    s.undo().unwrap();
    let p = plot(&s, &f, q, &[]);
    assert!(p.node(&w).is_some() && p.node(&copy).is_none());
}

#[test]
fn graph_actions_keep_script_properties_after_group_rename() {
    use fk_core::alias_group::Change;
    let (_t, mut s) = new();
    let f = Files::default();
    let q = s.create(*b"QUST", "GroupQuest").unwrap();
    let npc = person(&mut s, "BanditChief");
    let group = (false, "Slot".into());
    s.change_alias_group(q, &group, Change::Create(2, &Default::default()), None).unwrap();
    let id = s.aliases(q)[0].0;
    s.cast_alias(q, id, npc, None).unwrap();
    let n = f.run(|x| s.add_step(q, Kind::End, x)).unwrap();
    assert!(props(&s, q).contains(&"Alias_Slot00".to_string()));
    s.change_alias_group(q, &group, Change::Rename("Guard"), None).unwrap();
    f.run(|x| s.add_deed_on(q, n, npc, &Deed::Attack, x)).unwrap();
    assert_eq!(s.alias_for(q, npc).unwrap(), id);
    assert_eq!(s.aliases(q)[0].1, "Guard00");
    let p = plot(&s, &f, q, &[]);
    assert!(p.node(&Spot::Stage(n)).unwrap().steps.iter().any(|x| x.deed == Deed::Attack("Alias_Slot00".into())));
    assert!(f.0.borrow().values().any(|src| src.contains("Property Alias_Slot00 ") && !src.contains("Alias_Guard00")));
    assert!(s.change_alias_group(q, &(false, "Guard".into()), Change::Delete, None).is_err());
}

#[test]
fn an_alias_made_after_the_code_reaches_the_script() {
    let (_t, mut s) = new();
    let f = Files::default();
    let q = s.create(*b"QUST", "LateQuest").unwrap();
    let foe = person(&mut s, "LateFoe");
    let n = f.run(|x| s.add_step(q, Kind::End, x)).unwrap();
    s.alias_for(q, foe).unwrap();
    assert!(!props(&s, q).contains(&"Alias_LateFoe".to_string()));
    f.run(|x| s.add_deed(q, n, &[], &|_| Deed::Attack("Alias_LateFoe".into()), x)).unwrap();
    assert!(props(&s, q).contains(&"Alias_LateFoe".to_string()), "без свойства в записи действие в игре молча ничего не сделает: {:?}", props(&s, q));
}
#[test]
fn a_refusal_fails_the_objective() {
    let (_t, mut s) = new();
    let f = Files::default();
    let (a, b) = (person(&mut s, "GiverNpc"), person(&mut s, "OtherNpc"));
    let (q, names) = f.run(|x| s.mould(Mould::Choice, "ChoiceQuest", "Выбор", Cast { giver: Some(a), about: Some(b), place: None, pay: 0 }, x)).unwrap();
    let p = plot(&s, &f, q, &names);
    let deeds = |won| p.nodes.iter().find(|n| n.end == Some(won)).unwrap().steps.iter().map(|x| x.deed.clone()).collect::<Vec<_>>();
    assert_eq!((deeds(true), deeds(false)), (vec![Deed::AllDone], vec![Deed::Fail(10)]));
}

/// Имена алиасов-ссылок квеста и сколько у него блоков со скриптами алиасов.
fn cast(s: &Session, q: Key) -> (Vec<String>, usize) {
    let (_, d) = s.decode_winner(q).unwrap();
    (s.aliases(q).into_iter().map(|a| a.1).collect(), d.nodes.iter().filter(|n| n.key == "Scripts").flat_map(|n| &n.children).filter(|n| n.key == "AliasScripts").count())
}
/// Квест от начала до конца собран людьми, предметами и местами: ни одного алиаса руками.
#[test]
fn roles_come_and_go_by_themselves() {
    use fk_core::plot::New;
    let (_t, mut s) = new();
    let f = Files::default();
    let q = s.create(*b"QUST", "RoleQuest").unwrap();
    let (smith, thief) = (person(&mut s, "SmithNpc"), person(&mut s, "ThiefNpc"));
    for (k, n) in [(smith, "Кузнец"), (thief, "Вор")] { s.edit(k, &[word("Name", n)]).unwrap(); }
    let (sword, axe) = (s.create(*b"WEAP", "MySword").unwrap(), s.create(*b"WEAP", "MyAxe").unwrap());
    let guard = s.create(*b"NPC_", "AnyGuard").unwrap();
    let grow = |s: &mut Session, w, from: &Spot| f.run(|x| s.grow(q, w, Some((from, None, 0)), x)).unwrap_or_else(|e| panic!("{e:#}"));
    // Говорящий выбран как NPC, роли ещё нет: она никому не нужна.
    let talk = grow(&mut s, New::Talk, &Spot::Start);
    let Spot::Talk(root) = talk.clone() else { panic!() };
    f.run(|x| s.recast_talk(q, root, fk_core::asks::Who::Npc(smith), x)).unwrap();
    assert!(cast(&s, q).0.is_empty());
    let step = grow(&mut s, New::Step, &talk);
    let Spot::Stage(n) = step else { panic!() };
    let g = f.run(|x| s.add_goal(q, n, "Вернуть украденное", None, x)).unwrap();
    // Узел «Ждать» без хозяина необязателен и ничем не мешает квесту; маркера пока нет.
    let wait = grow(&mut s, New::Wait(Cause::Taken), &step);
    assert_eq!((s.int_at(q, "ReferenceAlias[0].Flags"), s.goal_marks(q, g), s.roles(q).len()), (Some(2), vec![], 0));
    assert_eq!(plot(&s, &f, q, &[]).node(&wait).unwrap().title, "не выбрано");
    let done = grow(&mut s, New::End(true), &wait);
    // Предмету нужно место; обычного стражника квест не примет и скажет почему.
    let aim = |s: &mut Session, w: &Spot, k, at| f.run(|x| s.aim_wait(q, w, k, at, x));
    assert!(aim(&mut s, &wait, sword, None).unwrap_err().to_string().contains("нужно место"));
    assert!(aim(&mut s, &wait, guard, None).unwrap_err().to_string().contains("может быть много"));
    s.seal();
    let was = whole(&s);
    let w2 = aim(&mut s, &wait, sword, Some(thief)).unwrap();
    let Spot::Wait(a, _) = w2 else { panic!() };
    // Меч лежит внутри вора, маркер цели встал на меч, верёвочки переехали, пустая роль исчезла вместе с блоком скриптов.
    assert_eq!((cast(&s, q), s.role_title(q, a).as_str()), ((vec!["ThiefNpc".into(), "MySword".into()], 1), "MySword"));
    assert_eq!((s.goal_marks(q, g), s.role_place(q, a).map(|p| s.role_title(q, p))), (vec![a], Some("Вор".into())));
    let p = plot(&s, &f, q, &[]);
    assert!(ties(&p).contains(&(step.clone(), w2.clone())) && ties(&p).contains(&(w2.clone(), done.clone())), "{:?}", p.wires);
    assert_eq!((p.node(&w2).unwrap().cause, s.troubles(q, &p).iter().filter(|t| t.spot == w2).count()), (Some(Cause::Taken), 0));
    // Одна отмена возвращает всё.
    s.undo().unwrap();
    assert!(whole(&s) == was);
    let w2 = aim(&mut s, &wait, sword, Some(thief)).unwrap();
    // Передумали: топор вместо меча, место прежнее. Меч и лишние роли не остались.
    let w3 = aim(&mut s, &w2, axe, None).unwrap();
    assert_eq!(cast(&s, q).0, ["ThiefNpc", "MyAxe"]);
    // Ждём смерти вора: он уже в квесте, вторая роль ему не нужна, топор исчез.
    let w4 = aim(&mut s, &w3, thief, None).unwrap();
    s.set_cause(q, match &w4 { Spot::Wait(a, _) => *a, _ => panic!() }, match &w4 { Spot::Wait(_, n) => n, _ => panic!() }, Cause::Dead).unwrap();
    assert_eq!((cast(&s, q), s.goal_marks(q, g).len()), ((vec!["ThiefNpc".into()], 1), 1));
    // Второе ожидание того же вора — отдельным скриптом игры, третьего такого же не бывает, и сказано это по-человечески.
    let hit = grow(&mut s, New::Wait(Cause::Hit), &step);
    let hit = aim(&mut s, &hit, thief, None).unwrap();
    assert!(matches!(&hit, Spot::Wait(_, n) if n.eq_ignore_ascii_case("defaultsetStageOnHitAliasScript")), "{hit:?}");
    let more = grow(&mut s, New::Wait(Cause::Hit), &step);
    let e = aim(&mut s, &more, thief, None).unwrap_err().to_string();
    assert!(e.contains("Вор") && !e.contains("алиас"), "{e}");
    let p = plot(&s, &f, q, &[]);
    assert_eq!(p.node(&hit).unwrap().cause, Some(Cause::Hit));
    assert!(ties(&p).contains(&(step.clone(), hit.clone())));
    // Узлы убраны — роль вора держит только маркер цели; снят и он — роли нет.
    for x in [&more, &hit, &w4] { let p = plot(&s, &f, q, &[]); f.run(|z| s.drop_node(q, &p, x, z)).unwrap(); }
    assert_eq!(cast(&s, q).0, ["ThiefNpc"]);
    // Возвращение к кузнецу: роль появляется сама, потому что её ждёт маркер.
    s.mark_goal(q, g, None).unwrap();
    let back = grow(&mut s, New::Talk, &step);
    let Spot::Talk(t2) = back else { panic!() };
    f.run(|x| s.recast_talk(q, t2, fk_core::asks::Who::Npc(smith), x)).unwrap();
    assert_eq!(s.goal_marks(q, g).iter().map(|a| s.role_title(q, *a)).collect::<Vec<_>>(), ["Кузнец"]);
    // Действие персонажа тоже без алиасов.
    f.run(|x| s.add_deed_on(q, n, smith, &Deed::Attack, x)).unwrap();
    assert!(f.0.borrow().values().any(|t| t.contains("Alias_SmithNpc.GetActorReference().StartCombat")));
    assert!(s.validate().iter().all(|i| i.sev != Severity::Error), "{:?}", s.validate());
    for t in f.0.borrow().values() { assert!(fk_core::papyrus_ast::parse(t).1.iter().all(|d| d.warn), "{t}"); }
    // Файл переживает запись и чтение.
    let p = plot(&s, &f, q, &[]);
    s.save(&_t.path().join("bak"), false).unwrap();
    let again = Session::load(_t.path(), &["Story.esp".into()], ActiveSpec::Existing("Story.esp".into()), "russian").unwrap();
    assert_eq!(plot(&again, &f, q, &[]), p);
}
/// Ничего лишнего не удаляется: роль с настройкой, с упоминанием в коде или чужая остаётся.
#[test]
fn a_role_in_use_is_kept() {
    let (_t, mut s) = new();
    let f = Files::default();
    let q = s.create(*b"QUST", "KeepQuest").unwrap();
    let (a, b, c) = (person(&mut s, "NpcOne"), person(&mut s, "NpcTwo"), person(&mut s, "NpcThree"));
    let n = f.run(|x| s.add_step(q, Kind::End, x)).unwrap();
    // Первый упомянут в коде стадии, у второго есть ключевое слово, третьему ничего не нужно.
    f.run(|x| s.add_deed_on(q, n, a, &Deed::Attack, x)).unwrap();
    let key = s.create(*b"KYWD", "MyKeyword").unwrap();
    let two = s.alias_for(q, b).unwrap();
    s.edit(q, &[EOp::Add("ReferenceAlias[1].Keywords".into()), EOp::Set("ReferenceAlias[1].Keywords[0]".into(), EVal::Form(Some(key)))]).unwrap_or_else(|e| panic!("{e:#}"));
    let mut w = s.add_wait_new(q, Cause::Dead).unwrap();
    for k in [a, b, c, a] { w = f.run(|x| s.aim_wait(q, &w, k, None, x)).unwrap(); }
    assert_eq!(cast(&s, q).0, ["NpcOne", "NpcTwo"], "третий исчез, первые два остались");
    assert_eq!(s.role_title(q, two), "NpcTwo");
    // Участник сцены.
    let sc = s.new_scene(q, "KeepScene").unwrap();
    s.add_actor(sc, c).unwrap();
    assert!(s.add_actor(sc, c).is_err());
    assert_eq!((cast(&s, q).0.len(), s.int_at(sc, "Actors[0].ActorID")), (3, s.aliases(q).iter().find(|x| x.1 == "NpcThree").map(|x| x.0)));
    assert!(s.validate().iter().all(|i| i.sev != Severity::Error), "{:?}", s.validate());
}
