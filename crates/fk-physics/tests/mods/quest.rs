//! Мод 3. «Долг мельника»: задание от разговора до награды. Стадии с кодом, цели, алиасы, разговор с ветвлением, сцена, пакет ИИ,
//! запуск через менеджер сюжетов, скрипты, озвучка, перевод.
use super::kit::*;
use fk_core::fragments::{self, Slot};
use fk_core::papyrus::{compile_file, Env};
use fk_core::place::Site;
use fk_core::scripts;
use fk_core::session::*;
use fk_core::tree::Val;
use fk_core::voice::Cast;
use fk_core::world::Spot;
use fk_model::sound;

/// Объявления из скриптов игры, нужные моду. Тел у них нет: это `native`, как и в игре.
const GAME: [(&str, &str); 16] = [
    ("Form", "ScriptName Form Hidden\nInt Function GetFormID() native\nBool Function HasKeyword(Keyword akKeyword) native\nFunction RegisterForSingleUpdate(Float afInterval) native\nEvent OnUpdate()\nEndEvent\n"),
    ("Keyword", "ScriptName Keyword extends Form Hidden\n"),
    ("GlobalVariable", "ScriptName GlobalVariable extends Form Hidden\nFloat Function GetValue() native\nFunction SetValue(Float afNewValue) native\nInt Function GetValueInt()\n    Return GetValue() as Int\nEndFunction\n"),
    ("ObjectReference", "ScriptName ObjectReference extends Form Hidden\nInt Function GetItemCount(Form akItem) native\nFunction AddItem(Form akItemToAdd, Int aiCount = 1, Bool abSilent = false) native\nFunction RemoveItem(Form akItemToRemove, Int aiCount = 1, Bool abSilent = false, ObjectReference akOtherContainer = None) native\nFunction Enable(Bool abFadeIn = false) native\nFunction Disable(Bool abFadeOut = false) native\nFunction Activate(ObjectReference akActivator, Bool abDefaultProcessingOnly = false) native\nObjectReference Function GetLinkedRef(Keyword apKeyword = None) native\nEvent OnActivate(ObjectReference akActionRef)\nEndEvent\nEvent OnTriggerEnter(ObjectReference akActionRef)\nEndEvent\nEvent OnContainerChanged(ObjectReference akNewContainer, ObjectReference akOldContainer)\nEndEvent\n"),
    ("Actor", "ScriptName Actor extends ObjectReference Hidden\nBool Function IsDead() native\nFunction SetRelationshipRank(Actor akOther, Int aiRank) native\nFunction EvaluatePackage() native\nEvent OnDeath(Actor akKiller)\nEndEvent\n"),
    ("Quest", "ScriptName Quest extends Form Hidden\nBool Function SetStage(Int aiStage) native\nBool Function SetCurrentStageID(Int aiStageID) native\nInt Function GetStage() native\nBool Function GetStageDone(Int aiStage) native\nFunction SetObjectiveDisplayed(Int aiObjective, Bool abDisplayed = true, Bool abForce = false) native\nFunction SetObjectiveCompleted(Int aiObjective, Bool abCompleted = true) native\nFunction CompleteAllObjectives() native\nFunction Stop() native\nBool Function Start() native\n"),
    ("Alias", "ScriptName Alias Hidden\nQuest Function GetOwningQuest() native\n"),
    ("ReferenceAlias", "ScriptName ReferenceAlias extends Alias Hidden\nObjectReference Function GetReference() native\nActor Function GetActorReference()\n    Return GetReference() as Actor\nEndFunction\nObjectReference Function GetRef()\n    Return GetReference()\nEndFunction\nEvent OnActivate(ObjectReference akActionRef)\nEndEvent\nEvent OnDeath(Actor akKiller)\nEndEvent\n"),
    ("LocationAlias", "ScriptName LocationAlias extends Alias Hidden\n"),
    ("TopicInfo", "ScriptName TopicInfo extends Form Hidden\nQuest Function GetOwningQuest() native\n"),
    ("Scene", "ScriptName Scene extends Form Hidden\nFunction Start() native\nFunction Stop() native\nQuest Function GetOwningQuest() native\n"),
    ("Package", "ScriptName Package extends Form Hidden\nQuest Function GetOwningQuest() native\n"),
    ("Perk", "ScriptName Perk extends Form Hidden\n"),
    ("MiscObject", "ScriptName MiscObject extends Form Hidden\n"),
    ("Game", "ScriptName Game Hidden\nActor Function GetPlayer() native global\n"),
    ("Debug", "ScriptName Debug Hidden\nFunction Notification(String asNotificationText) native global\nFunction Trace(String asTextToPrint, Int aiSeverity = 0) native global\n"),
];

#[test]
fn a_quest_mod() {
    let shop = Shop::open("quest");
    shop.models();
    let src = shop.data.join("Source/Scripts");
    let out = shop.data.join("Scripts");
    for p in [&src, &out] { std::fs::create_dir_all(p).unwrap(); }
    for (n, t) in GAME { std::fs::write(src.join(format!("{n}.psc")), t).unwrap(); }
    let mut d = shop.plugin("MillersDebt.esp", &["Skyrim.esm"]);
    d.parts();

    // Место и люди.
    d.mk(b"LCTN", "MillLocation", "Name = Dawn Mill");
    let mill = d.s.create_cell("DawnMill").unwrap();
    d.put(mill, "Name = Dawn Mill\nLocation = MillLocation");
    for (x, y) in [(-256.0, -256.0), (256.0, -256.0), (-256.0, 256.0), (256.0, 256.0)] { d.at("KitFloor", mill, [x, y, -16.0], 0.0); }
    d.mk(b"FACT", "MillFaction", "Name = Dawn Mill\nRanks[0].Rank = 0\nRanks[0].MaleTitle = Hand\nRanks[1].Rank = 1\nRanks[1].MaleTitle = Miller");
    let who = |n: &str, v: &str| format!("Name = {n}\nRace = NordRace\nClass = EncClassBanditMelee\nVoice = {v}\nConfig.Flags = 0x32\nConfig.Level = 5\nFactions[0].Faction = MillFaction\n");
    let miller = d.mk(b"NPC_", "MillerHrolf", &who("Hrolf", "MaleNord"));
    let wife = d.mk(b"NPC_", "MillerInga", &(who("Inga", "FemaleNord") + "Config.Flags = 0x33\n"));
    d.mk(b"RELA", "HrolfInga", "Data.Parent = MillerHrolf\nData.Child = MillerInga\nData.Rank = 0");
    let place = |d: &mut Desk, b: Key, p: [f32; 3]| d.s.place(b, Site::Cell(mill), Spot { pos: p, ..Default::default() }).unwrap();
    let (hrolf, inga) = (place(&mut d, miller, [100.0, 0.0, 0.0]), place(&mut d, wife, [-100.0, 0.0, 0.0]));
    let chest = d.at("KitChest", mill, [0.0, 400.0, 0.0], 0.0);
    d.s.set_persistent(&[hrolf, inga, chest], true).unwrap();
    d.mk(b"MISC", "DebtNote", "Name = Debt Note\nData.Value = 0\nModel = kit\\crate.nif");
    d.mk(b"GLOB", "MillReward", "Type = 115\nValue = 300");

    // Квест: запускается с игрой, пять стадий, цели с метками.
    let q = d.mk(b"QUST", "MillersDebt", "Name = The Miller's Debt\nGeneral.Flags = 0x11\nGeneral.Priority = 50\nGeneral.Type = 8\nTextDisplayGlobals[0] = MillReward\nObjectWindowFilter = Dawn\\\\");
    for (i, (n, log)) in [(0, ""), (10, "Hrolf of the Dawn Mill owes money. The note is in his strongbox."), (20, "I have the debt note."), (30, "I burned the note. Hrolf paid me <Global=MillReward> gold."), (40, "I gave the note to the lender.")].iter().enumerate() {
        d.put(q, &format!("Stages[{i}].StageIndex.StageIndex = {n}"));
        if !log.is_empty() { d.put(q, &format!("Stages[{i}].LogEntries[0].LogEntry = {log}")); }
        if *n >= 30 { d.put(q, &format!("Stages[{i}].LogEntries[0].StageFlags = 1")); }
    }
    for (i, a) in ["Player", "Hrolf", "Inga", "Strongbox", "Note"].iter().enumerate() { d.put(q, &format!("ReferenceAlias[{i}].AliasName = {a}")); }
    let fill = |s: &mut Session, i: usize, p: &str, k: Key| s.edit(q, &[EOp::Add(format!("ReferenceAlias[{i}].{p}")), EOp::Set(format!("ReferenceAlias[{i}].{p}"), EVal::Form(Some(k)))]).unwrap();
    let player = d.s.named_refs();
    let _ = player;
    let pref = d.s.children(d.k("Elsweyr")).into_iter().find(|k| key_id(*k) == 0x14).unwrap();
    for (i, k) in [(0, pref), (1, hrolf), (2, inga), (3, chest)] { fill(&mut d.s, i, "Reference", k); }
    d.put(q, "ReferenceAlias[1].Flags = 0x40");
    // Записка создаётся в сундуке, когда квест начинается.
    d.put(q, "ReferenceAlias[4].Object = DebtNote\nReferenceAlias[4].Alias3.Alias = 3\nReferenceAlias[4].Alias3.Create = 32768\nReferenceAlias[4].Flags = 6");
    assert_eq!(d.s.aliases(q).iter().map(|a| (a.0, a.1.as_str())).collect::<Vec<_>>(), [(0, "Player"), (1, "Hrolf"), (2, "Inga"), (3, "Strongbox"), (4, "Note")]);
    for (i, (n, t, a)) in [(10, "Find the debt note", 4), (20, "Decide what to do with the note", 1)].iter().enumerate() {
        d.put(q, &format!("Objectives[{i}].ObjectiveIndex = {n}\nObjectives[{i}].DisplayText = {t}\nObjectives[{i}].Targets[0].Target.Alias = {a}"));
    }

    // Разговор: просьба, согласие или отказ, развязка в двух вариантах.
    let (branch, ask) = d.s.new_branch(q, "MillDebtBranch").unwrap();
    d.put(ask, "Name = You look worried.");
    let speak = |d: &mut Desk, i: Key, t: &str| { d.put(i, &format!("Responses[0].ResponseText = {t}\nResponses[0].ResponseData.EmotionType = 0\nResponses[0].ResponseData.EmotionValue = 50")); };
    let topic = |d: &mut Desk, e: &str, title: &str, up: Option<Key>| { let t = d.s.new_topic(q, e, up).unwrap(); d.put(t, &format!("Name = {title}")); (t, d.s.children(t)[0]) };
    let a0 = d.s.children(ask)[0];
    speak(&mut d, a0, "I owe more than the mill is worth. The note is in my strongbox.");
    let (yes, yes_i) = topic(&mut d, "MillDebtYes", "I will get rid of the note.", Some(branch));
    let (no, no_i) = topic(&mut d, "MillDebtNo", "Not my trouble.", Some(branch));
    speak(&mut d, yes_i, "You would do that? Bless you.");
    speak(&mut d, no_i, "No. No, it is not.");
    d.put(no_i, "Data2.ResponseFlags = 1");
    for t in [yes, no] { d.s.link_topic(a0, t, true).unwrap(); }
    let (_, burn_i) = topic(&mut d, "MillDebtBurn", "The note is ash.", Some(branch));
    speak(&mut d, burn_i, "Then we are free. Take this.");
    // Условия: просьба — только от Хрольфа и до стадии 10, развязка — на стадии 20.
    let hr = "MillerHrolf";
    d.put(a0, &format!("Conditions[0].Condition.Function = 72\nConditions[0].Condition.Param1 = {hr}\nConditions[0].Condition.Value = 1\nConditions[1].Condition.Function = 58\nConditions[1].Condition.Param1 = MillersDebt\nConditions[1].Condition.Op = 0x80\nConditions[1].Condition.Value = 10"));
    d.put(burn_i, &format!("Conditions[0].Condition.Function = 72\nConditions[0].Condition.Param1 = {hr}\nConditions[0].Condition.Value = 1\nConditions[1].Condition.Function = 58\nConditions[1].Condition.Param1 = MillersDebt\nConditions[1].Condition.Value = 20"));
    for i in [yes_i, no_i] {
        // Без условия «кто говорит» реплику мог бы сказать любой: у неё нет и голоса.
        assert!(!Cast::new(&d.s).voices(&d.s, i).known);
        d.put(i, &format!("Conditions[0].Condition.Function = 72\nConditions[0].Condition.Param1 = {hr}\nConditions[0].Condition.Value = 1"));
        assert!(Cast::new(&d.s).voices(&d.s, i).known);
    }
    // Вторая реплика той же темы: после развязки. Порядок реплик — порядок проверки игрой.
    let later = d.s.create_info(ask).unwrap();
    speak(&mut d, later, "The wheel turns lighter these days.");
    d.put(later, &format!("Conditions[0].Condition.Function = 72\nConditions[0].Condition.Param1 = {hr}\nConditions[0].Condition.Value = 1\nConditions[1].Condition.Function = 59\nConditions[1].Condition.Param1 = MillersDebt\nConditions[1].Condition.Param2 = 30\nConditions[1].Condition.Value = 1"));
    d.s.move_info(ask, later, 0).unwrap();
    assert_eq!(d.s.ordered_infos(ask), [later, a0]);
    let parts = d.s.quest_parts(q, None);
    assert_eq!(d.s.dialog_graph(&parts).len(), 4);
    assert!(d.s.blocked_at(a0, q, 0).is_none() && d.s.blocked_at(a0, q, 20).is_some() && d.s.blocked_at(burn_i, q, 20).is_none());

    // Код: у стадий, у реплики и у сцены. Имена скриптов — как их даёт CK.
    let mut code: Vec<(String, String)> = vec![];
    let mut put = |d: &mut Desk, k: Key, slot: Slot, body: &str| {
        let sig = d.s.sig_of(k).unwrap();
        let name = d.s.fragment_script(k).unwrap();
        let at = code.iter().position(|c| c.0 == name).unwrap_or_else(|| { code.push((name.clone(), fragments::new_source(sig, &name))); code.len() - 1 });
        let (text, func) = fragments::add(&code[at].1, sig).unwrap();
        code[at].1 = fragments::set_code(&text, &func, body).unwrap();
        d.s.set_fragment(k, slot, &name, Some(&func)).unwrap();
    };
    put(&mut d, q, Slot::Stage(10, 0), "SetObjectiveDisplayed(10)");
    put(&mut d, q, Slot::Stage(20, 0), "SetObjectiveCompleted(10)\nSetObjectiveDisplayed(20)");
    put(&mut d, q, Slot::Stage(30, 0), "CompleteAllObjectives()\nAlias_Player.GetReference().AddItem(Gold001, MillReward.GetValueInt())\nStop()");
    put(&mut d, yes_i, Slot::End, "GetOwningQuest().SetStage(10)");
    put(&mut d, burn_i, Slot::End, "GetOwningQuest().SetStage(30)");
    // Сцена: Инга и Хрольф, реплика, прогулка по пакету, ожидание.
    let sc = d.s.new_scene(q, "MillScene").unwrap();
    d.put(sc, "Phases[0].Name = Greeting\nPhases[1].Name = Talk\nActors[0].ActorID = 1\nActors[1].ActorID = 2");
    let (_, hail_i) = topic(&mut d, "MillSceneHail", "", None);
    speak(&mut d, hail_i, "Inga, someone is here to help.");
    let hail = d.s.parent(hail_i).unwrap().0;
    let a = d.s.add_action(sc, 0, 1, 0).unwrap();
    d.s.edit(sc, &[EOp::Set(format!("Actions[{a}].Topic"), EVal::Form(Some(hail)))]).unwrap();
    let w = d.s.add_action(sc, 2, 2, 1).unwrap();
    d.put(sc, &format!("Actions[{w}].Timer.DurationSeconds = 3"));
    put(&mut d, sc, Slot::PhaseBegin(1), "Debug.Notification(\"Inga nods.\")");

    // Свой скрипт на алиасе: записку взяли — следующая стадия. Имя свойства совпадает с записью и заполняется само.
    d.s.add_alias_scripts(q, 4).unwrap();
    std::fs::write(src.join("MillNoteAlias.psc"), "ScriptName MillNoteAlias extends ReferenceAlias\n{The note leaves the strongbox}\nMiscObject Property DebtNote Auto\nGlobalVariable Property MillReward Auto\nInt Property NextStage = 20 Auto\n\nEvent OnActivate(ObjectReference akActionRef)\n    If akActionRef == Game.GetPlayer() && !GetOwningQuest().GetStageDone(NextStage)\n        GetOwningQuest().SetStage(NextStage)\n        Debug.Trace(\"reward \" + MillReward.GetValueInt())\n    EndIf\nEndEvent\n").unwrap();
    // Место под скрипты алиаса в форме: `Scripts.AliasScripts[n].Scripts`.
    let spot = (0..40).map(|i| format!("Scripts.AliasScripts[{i}].Scripts")).find(|p| fk_core::tree::find(&d.s.decode_winner(q).unwrap().1.nodes, p).is_some()).expect("у алиаса есть место под скрипты");
    d.s.edit(q, &[EOp::AddScript(spot, "MillNoteAlias".into())]).unwrap();
    // Скрипт квеста получает свойства, которых требует код фрагментов.
    let quest_code = code.iter_mut().find(|c| c.0.starts_with("QF_")).unwrap();
    quest_code.1 = fragments::sync_aliases(&quest_code.1, &d.s.aliases(q).into_iter().map(|a| (a.1, a.2)).collect::<Vec<_>>());
    quest_code.1.push_str("\nMiscObject Property Gold001 Auto\nGlobalVariable Property MillReward Auto\n");
    for (n, t) in &code { std::fs::write(src.join(format!("{n}.psc")), t).unwrap(); }
    let env = Env::of_data(&shop.data, None);
    for n in code.iter().map(|c| c.0.clone()).chain(["MillNoteAlias".into()]).chain(GAME.iter().map(|g| g.0.to_string())) {
        let o = compile_file(&env.text(&n).unwrap(), &format!("{n}.psc"), &out, &env).unwrap();
        assert!(o.pex.is_some() && o.diags.iter().all(|d| d.warn), "{n}: {:?}\n{}", o.diags, env.text(&n).unwrap());
    }
    assert!(scripts::stale(&shop.data).is_empty(), "{:?}", scripts::stale(&shop.data));
    let lib = fk_core::pex::Library::scan(&shop.data);
    let refs = d.s.named_refs();
    let fills = d.s.fills(q, &lib, &refs);
    let mut names: Vec<&str> = fills.iter().map(|f| f.prop.name.as_str()).collect();
    names.sort();
    println!("заполнится само: {names:?}");
    d.s.fill(q, &fills).unwrap();
    assert!(d.s.fills(q, &lib, &refs).is_empty());
    assert!(["Gold001", "MillReward", "DebtNote"].iter().all(|n| names.iter().any(|x| x.eq_ignore_ascii_case(n))), "{names:?}");

    // Менеджер сюжетов: второй, маленький квест по смене локации.
    let small = d.mk(b"QUST", "MillRumor", "Name = Mill Rumor\nGeneral.Priority = 10\nEvent = 1129270339\nStages[0].StageIndex.StageIndex = 0");
    let ev = d.k("SMEventChangeLocation");
    let sb = d.s.new_story_node(*b"SMBN", "MillStoryBranch", ev).unwrap();
    let node = d.s.new_story_node(*b"SMQN", "MillStoryNode", sb).unwrap();
    d.put(node, "Quests[0].Quest = MillRumor\nMaxConcurrentQuests = 1");
    assert_eq!(d.s.story_quests(node), [small]);
    // В файл SEQ попадает только тот, что запускается сразу.
    assert_eq!(d.s.seq_quests(), [q]);

    // Озвучка: у каждой реплики свой голос и имя файла, а готовая запись раскладывается по ним.
    let cast = Cast::new(&d.s);
    let infos: Vec<Key> = d.s.infos(None);
    println!("реплик {}", infos.len());
    let sound = sound::Pcm { rate: 44100, channels: 1, data: vec![0; 44100] }.wav();
    let mut heard = 0;
    for i in &infos {
        let v = cast.voices(&d.s, *i);
        for l in d.s.lines(*i) { for voice in &v.list {
            let dir = shop.data.join(d.s.voice_dir(*i, *voice).replace('\\', "/"));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(format!("{}.fuz", l.stem)), sound::make_fuz(&[], &sound)).unwrap();
            heard += 1;
        } }
    }
    println!("файлов озвучки {heard}");
    assert_eq!(heard, infos.len());

    // Перевод: выгрузить тексты, перевести пару строк и загрузить обратно одной отменой.
    let table = d.s.texts_out(true);
    assert!(table.rows() > 15, "{}", table.rows());
    let r = d.s.retext(&d.s.texts(true).into_iter().filter(|t| t.text == "Dawn Mill").map(|t| (t.key, t.path, "Рассветная мельница".to_string())).collect::<Vec<_>>()).unwrap();
    assert_eq!(r, 3, "ячейка, локация, фракция");
    d.s.undo().unwrap();

    let d = d.ship(&shop);
    let q = d.k("MillersDebt");
    assert_eq!(d.s.fragments(q).unwrap().iter().map(|f| f.slot).collect::<Vec<_>>(), [Slot::Stage(10, 0), Slot::Stage(20, 0), Slot::Stage(30, 0)]);
    assert_eq!(d.s.ordered_infos(d.k("MillDebtBranchTopic")).len(), 2);
    assert_eq!(d.val(q, "ReferenceAlias[4].Alias3.Alias"), Some(Val::Int(3)));
}
