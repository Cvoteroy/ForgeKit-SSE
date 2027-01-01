//! Прогон интерфейса без экрана: щелчки и ввод идут через настоящую обработку событий egui.
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use fk_app::{Editor, Screen};
use fk_core::session::*;
use fk_core::tree::Val;

fn harness() -> (tempfile::TempDir, Harness<'static, fk_app::App>) {
    isolate();
    let t = tempfile::tempdir().unwrap();
    let mut s = Session::load(t.path(), &[], ActiveSpec::New { name: "Ui.esp".into(), light: true, version: 1.7 }, "russian").unwrap();
    for (i, n) in ["AlphaSword", "BetaSword", "GammaAxe"].iter().enumerate() {
        let k = s.create(*b"WEAP", n).unwrap();
        s.edit(k, &[EOp::Set("Game.Damage".into(), EVal::Val(Val::Int(10 + i as i64)))]).unwrap();
    }
    s.create(*b"KYWD", "UiKeyword").unwrap();
    s.create(*b"PERK", "UiPerk").unwrap();
    // Папка указана явно: иначе на компьютере с игрой программа нашла бы настоящую.
    let mut app = fk_app::App::new(Some(t.path().display().to_string()), None, None);
    app.screen = Screen::Edit(Box::new(editor(s)));
    let h = Harness::builder().with_size([1500.0, 900.0]).with_accessibility_check(false).build_ui_state(|ui, a: &mut fk_app::App| a.draw(ui), app);
    (t, h)
}
#[test]
fn new_record_type_search() {
    use eframe::egui::{Key, Modifiers};
    let (_t, mut h) = harness();
    steps(&mut h, 4);
    h.key_press_modifiers(Modifiers::COMMAND, Key::N);
    steps(&mut h, 4);
    h.event(eframe::egui::Event::Text("TestSearchQuest".into()));
    steps(&mut h, 2);
    h.query_all_by_label("Тип").last().unwrap().click();
    steps(&mut h, 4);
    h.get_by_label("Поиск типа записи").type_text("xyzzy");
    steps(&mut h, 3);
    assert!(h.query_by_label("Ничего не найдено").is_some());
    h.key_press(Key::Escape);
    steps(&mut h, 3);
    assert!(h.query_by_label("Поиск типа записи").is_none());
    for query in ["кВеС", "qUsT", "кве qu"] {
        h.query_all_by_label("Тип").last().unwrap().click();
        steps(&mut h, 4);
        h.event(eframe::egui::Event::Text(query.into()));
        steps(&mut h, 3);
        assert!(h.query_by_label("Оружие · WEAP").is_none());
        click(&mut h, "Квест · QUST");
        assert!(h.query_by_label("Поиск типа записи").is_none());
    }
    click(&mut h, "Создать");
    assert!(ed(&mut h).s.rows.iter().any(|r| r.sig == *b"QUST" && &*r.edid == "TestSearchQuest"));
}
#[test]
fn new_record_type_search_clear_restores_height() {
    use eframe::egui::{Event, Key, Modifiers};
    let (_t, mut h) = harness();
    steps(&mut h, 4);
    h.key_press_modifiers(Modifiers::COMMAND, Key::N);
    steps(&mut h, 4);
    h.event(Event::Text("TestSearchLight".into()));
    steps(&mut h, 2);
    h.query_all_by_label("Тип").last().unwrap().click();
    steps(&mut h, 4);
    h.event(Event::Text("qust".into()));
    steps(&mut h, 6);
    assert!(h.query_by_label("Источники света · LIGH").is_none());
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.key_press(Key::Backspace);
    steps(&mut h, 5);
    // Двенадцатая строка снова доступна без прокрутки.
    click(&mut h, "Источники света · LIGH");
    click(&mut h, "Создать");
    assert!(ed(&mut h).s.rows.iter().any(|r| r.sig == *b"LIGH" && &*r.edid == "TestSearchLight"));
}
fn click(h: &mut Harness<'static, fk_app::App>, label: &str) {
    // Вкладки идут раньше содержимого, где та же подпись может повториться.
    h.query_all_by_label(label).next().unwrap_or_else(|| panic!("нет «{label}»")).click();
    steps(h, 3);
}
/// Кадры и проверка, что у каждого элемента управления есть имя. Проверка та же, что встроена в egui_kittest,
/// кроме разделителей панелей: egui_dock 0.23 имени им не даёт, и задать его снаружи нельзя.
fn steps(h: &mut Harness<'static, fk_app::App>, n: usize) {
    h.run_steps(n);
    let v: Vec<String> = h.unnamed_widgets().into_iter().filter(|w| !w.starts_with("Splitter at")).collect();
    assert!(v.is_empty(), "без имени: {v:#?}");
}
/// Редактор с обычным расположением панелей: тесты идут одновременно и не должны менять его друг другу.
fn editor(s: Session) -> Editor {
    let mut e = Editor::new(s);
    e.dock = fk_app::Dock::in_memory();
    e.kinds = Default::default();
    e.preview.start = Some(Box::new(|| Err("в этом тесте не нужен".into())));
    e
}
/// Дождаться, пока закончится работа в фоне.
fn settle(h: &mut Harness<'static, fk_app::App>) {
    let t = std::time::Instant::now();
    steps(h, 1);
    while ed(h).busy() {
        assert!(t.elapsed().as_secs() < 20, "работа в фоне не закончилась");
        std::thread::sleep(std::time::Duration::from_millis(5));
        steps(h, 1);
    }
    steps(h, 2);
}
/// Дождаться, пока таблица покажет столько строк: поиск идёт в другом потоке.
fn rows(h: &mut Harness<'static, fk_app::App>, n: usize) {
    let t = std::time::Instant::now();
    while ed(h).view.len() != n {
        assert!(t.elapsed().as_secs() < 20, "в таблице {} строк, а не {n}", ed(h).view.len());
        std::thread::sleep(std::time::Duration::from_millis(5));
        steps(h, 1);
    }
    steps(h, 2);
}
fn failed(h: &mut Harness<'static, fk_app::App>) -> bool {
    ed(h).msg.as_ref().is_some_and(|m| m.1)
}
fn ed<'a>(h: &'a mut Harness<'static, fk_app::App>) -> &'a mut Editor {
    match &mut h.state_mut().screen {
        Screen::Edit(e) => e,
        _ => panic!("не редактор"),
    }
}
fn damage(e: &Editor, n: &str) -> Val {
    let k = e.s.resolve(n).unwrap();
    let (_, d) = e.s.decode_winner(k).unwrap();
    fk_core::tree::find(&d.nodes, "Game.Damage").unwrap().val().unwrap().clone()
}

#[test]
fn search_select_duplicate_undo() {
    let (_t, mut h) = harness();
    steps(&mut h, 3);
    ed(&mut h).query = "sword damage>10".into();
    settle(&mut h);
    assert_eq!(ed(&mut h).view.len(), 1);
    h.get_by_label("BetaSword").click();
    steps(&mut h, 3);
    let k = ed(&mut h).s.resolve("BetaSword").unwrap();
    assert_eq!(ed(&mut h).current, Some(k));
    // Форма открыта: видны подписи полей из схемы.
    assert!(h.query_all_by_label_contains("Урон").count() >= 1);
    h.key_press_modifiers(eframe::egui::Modifiers::COMMAND, eframe::egui::Key::D);
    steps(&mut h, 3);
    assert!(ed(&mut h).s.resolve("BetaSwordCopy01").is_ok());
    h.key_press_modifiers(eframe::egui::Modifiers::COMMAND, eframe::egui::Key::Z);
    steps(&mut h, 3);
    assert!(ed(&mut h).s.resolve("BetaSwordCopy01").is_err());
}

#[test]
fn every_record_form_and_tab_renders() {
    let (_t, mut h) = harness();
    steps(&mut h, 3);
    let k = ed(&mut h).s.resolve("AlphaSword").unwrap();
    ed(&mut h).open(k);
    steps(&mut h, 2);
    // С пустыми полями видны все кнопки: отсутствующий в шрифте символ уронит тест.
    h.get_by_label("пустые поля").click();
    let kw = ed(&mut h).s.resolve("UiKeyword").unwrap();
    ed(&mut h).s.bulk_list(&[k], "Keywords", kw, true).unwrap();
    steps(&mut h, 2);
    let width = ed(&mut h).form_width;
    let sigs: Vec<_> = fk_core::schema::schema().records.iter().map(|r| r.sig).filter(|s| fk_core::session::no_create(*s).is_none()).collect();
    for s in sigs {
        let k = ed(&mut h).s.create(s, &format!("fForm{}", fk_core::sig_str(s))).unwrap();
        ed(&mut h).open(k);
        steps(&mut h, 4);
        assert_eq!(ed(&mut h).form_width, width, "{} раздвигает панель", fk_core::sig_str(s));
    }
    let t = ed(&mut h).s.resolve("fFormDIAL").unwrap();
    ed(&mut h).open(t);
    steps(&mut h, 2);
    h.get_by_label("Содержимое").click();
    steps(&mut h, 2);
    h.get_by_label("+ Реплика").click();
    steps(&mut h, 3);
    assert_eq!(ed(&mut h).s.children(t).len(), 1);
    for t in ["Сравнение (1)", "Где используется", "Поля"] {
        h.get_by_label(t).click();
        steps(&mut h, 3);
    }
}

#[test]
fn bulk_dialog_applies_to_selection() {
    let (_t, mut h) = harness();
    steps(&mut h, 2);
    let e = ed(&mut h);
    e.scope = fk_app::scope_of(*b"WEAP");
    settle(&mut h);
    h.key_press_modifiers(eframe::egui::Modifiers::COMMAND, eframe::egui::Key::A);
    steps(&mut h, 2);
    assert_eq!(ed(&mut h).sel.len(), 3);
    let keys: Vec<Key> = ed(&mut h).sel.iter().copied().collect();
    ed(&mut h).s.bulk(&keys, "Game.Damage", &fk_core::edit::Bulk::Mul(2.0)).unwrap();
    h.key_press_modifiers(eframe::egui::Modifiers::COMMAND, eframe::egui::Key::B);
    steps(&mut h, 3);
    h.get_by_label("Массовая правка · записей: 3");
    assert_eq!(damage(ed(&mut h), "GammaAxe"), Val::Int(24));
}

#[test]
fn script_is_added_through_dialogs() {
    let (t, mut h) = harness();
    std::fs::create_dir(t.path().join("Scripts")).unwrap();
    steps(&mut h, 3);
    let k = ed(&mut h).s.resolve("AlphaSword").unwrap();
    ed(&mut h).open(k);
    // Папка скриптов читается в фоне.
    for _ in 0..50 {
        steps(&mut h, 1);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    h.get_by_label("+ Скрипт").click();
    steps(&mut h, 3);
    h.event(eframe::egui::Event::Text("FkScript".into()));
    steps(&mut h, 2);
    h.get_by_label("Добавить").click();
    steps(&mut h, 3);
    h.get_by_label("+ Свойство").click();
    steps(&mut h, 3);
    h.event(eframe::egui::Event::Text("Target".into()));
    steps(&mut h, 2);
    h.get_by_label("Добавить").click();
    steps(&mut h, 3);
    let e = ed(&mut h);
    let (_, d) = e.s.decode_winner(k).unwrap();
    assert!(fk_core::tree::find(&d.nodes, "Scripts.Script[0].Property[0].Form").is_some(), "{:?}", e.msg.as_ref().map(|m| &m.0));
}

#[test]
fn object_id_is_changed_from_the_form() {
    let (_t, mut h) = harness();
    steps(&mut h, 3);
    let k = ed(&mut h).s.resolve("AlphaSword").unwrap();
    ed(&mut h).open(k);
    steps(&mut h, 2);
    let id = ed(&mut h).s.form_id(k);
    h.get_by_role_and_label(eframe::egui::accesskit::Role::Button, &id).click();
    steps(&mut h, 3);
    h.key_press_modifiers(eframe::egui::Modifiers::COMMAND, eframe::egui::Key::A);
    steps(&mut h, 1);
    h.event(eframe::egui::Event::Text("ABC".into()));
    steps(&mut h, 1);
    h.key_press(eframe::egui::Key::Enter);
    steps(&mut h, 3);
    let e = ed(&mut h);
    let n = e.s.resolve("AlphaSword").unwrap();
    assert_eq!((key_id(n), e.current), (0xABC, Some(n)));
}

/// Каталог настроек в тестах — временный, чтобы копии не попадали в папку пользователя.
fn isolate() {
    static DIR: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let t = tempfile::tempdir().unwrap();
        unsafe { std::env::set_var("APPDATA", t.path()) };
        t
    });
}

#[test]
fn quest_window_builds_a_quest_with_dialog_code_and_scene() {
    use fk_core::fragments::Slot;
    let (t, mut h) = harness();
    isolate();
    let src = t.path().join("Source/Scripts");
    std::fs::create_dir_all(&src).unwrap();
    for (n, x) in [("Form", "ScriptName Form Hidden\n"), ("Quest", "ScriptName Quest extends Form Hidden\nBool Function SetStage(Int aiStage) native\n"), ("ReferenceAlias", "ScriptName ReferenceAlias Hidden\n"), ("TopicInfo", "ScriptName TopicInfo extends Form Hidden\nQuest Function GetOwningQuest() native\n"), ("ObjectReference", "ScriptName ObjectReference extends Form Hidden\n"), ("Actor", "ScriptName Actor extends ObjectReference Hidden\n")] {
        std::fs::write(src.join(format!("{n}.psc")), x).unwrap();
    }
    steps(&mut h, 3);
    // Исходники появились после запуска: список нужно перечитать.
    click(&mut h, "Скрипты");
    click(&mut h, "Обновить");
    settle(&mut h);
    click(&mut h, "Квест");
    click(&mut h, "+ Квест");
    h.event(eframe::egui::Event::Text("UiQuest".into()));
    steps(&mut h, 1);
    h.key_press(eframe::egui::Key::Enter);
    steps(&mut h, 3);
    let q = ed(&mut h).s.resolve("UiQuest").unwrap();
    assert_eq!(ed(&mut h).qw.key, Some(q));
    // Новый квест открывается схемой, прежние вкладки рядом.
    click(&mut h, "Стадии");
    click(&mut h, "+ Стадия");
    click(&mut h, "+ Код");
    let e = ed(&mut h);
    assert_eq!(e.s.fragments(q).unwrap()[0].slot, Slot::Stage(10, 0));
    let name = e.s.fragments(q).unwrap()[0].script.clone();
    let d = &mut e.code.docs[0];
    d.text = fk_core::fragments::set_code(&d.text, "Fragment_0", "SetStage(\"x\")").unwrap().replace("\r\n", "\n");
    std::thread::sleep(std::time::Duration::from_millis(450));
    steps(&mut h, 3);
    // Клавиши в коде стадии относятся к коду, а не к записи таблицы.
    let (n, was) = (ed(&mut h).s.active.records.len(), ed(&mut h).code.docs[0].text.clone());
    h.get_by_label("Код Papyrus").focus();
    steps(&mut h, 2);
    h.key_press_modifiers(eframe::egui::Modifiers::COMMAND, eframe::egui::Key::D);
    steps(&mut h, 3);
    assert_eq!((ed(&mut h).s.active.records.len(), ed(&mut h).code.docs[0].text.matches("SetStage(\"x\")").count()), (n, 2));
    ed(&mut h).code.docs[0].text = was;
    std::thread::sleep(std::time::Duration::from_millis(450));
    steps(&mut h, 3);
    // Ошибка видна прямо под кодом стадии.
    assert!(h.query_all_by_label_contains("нужен тип Int").count() >= 1);
    ed(&mut h).save(false);
    settle(&mut h);
    assert!(failed(&mut h) && !t.path().join(format!("Scripts/{name}.pex")).exists());
    let e = ed(&mut h);
    let d = &mut e.code.docs[0];
    d.text = d.text.replace("\"x\"", "20");
    ed(&mut h).save(false);
    settle(&mut h);
    assert!(!failed(&mut h), "{:?}", ed(&mut h).msg.as_ref().map(|m| &m.0));
    assert!(t.path().join(format!("Scripts/{name}.pex")).is_file() && src.join(format!("{name}.psc")).is_file());

    click(&mut h, "Цели");
    click(&mut h, "+ Цель");
    click(&mut h, "Алиасы");
    click(&mut h, "+ Ссылка");
    click(&mut h, "+ Скрипты алиаса");
    click(&mut h, "Диалоги (0)");
    click(&mut h, "+ Ветка");
    click(&mut h, "Создать");
    assert_eq!(ed(&mut h).s.quest_parts(q, None).topics.len(), 1);
    h.query_all_by_label_contains("Тема: ").next().unwrap().click();
    steps(&mut h, 3);
    click(&mut h, "+ Реплика в тему");
    let topic = ed(&mut h).s.quest_parts(q, None).topics[0];
    let v = ed(&mut h).s.ordered_infos(topic);
    assert_eq!((v.len(), ed(&mut h).current), (2, Some(v[1])));
    click(&mut h, "▲");
    assert_eq!(ed(&mut h).s.ordered_infos(topic), [v[1], v[0]]);

    click(&mut h, "Сцены (0)");
    click(&mut h, "+ Сцена");
    click(&mut h, "Создать");
    click(&mut h, "+ Актёр");
    click(&mut h, "Alias01");
    click(&mut h, "+ Фаза");
    click(&mut h, "+ Таймер");
    click(&mut h, "+ Диалог");
    let e = ed(&mut h);
    let sc = e.s.quest_parts(q, None).scenes[0];
    assert_eq!((e.s.int_at(sc, "Actions[0].Type"), e.s.int_at(sc, "Actions[1].Type")), (Some(2), Some(0)));
    // Тема без имени не то же самое, что тема не заданная.
    steps(&mut h, 2);
    assert!(h.query_all_by_label_contains("тема не задана").count() > 0);
    let e = ed(&mut h);
    let mute = e.s.new_topic(q, "UiMute", None).unwrap();
    e.s.edit(mute, &[EOp::Remove("EditorID".into())]).unwrap();
    e.s.edit(sc, &[EOp::Set("Actions[1].Topic".into(), EVal::Form(Some(mute)))]).unwrap();
    steps(&mut h, 3);
    assert_eq!(h.query_all_by_label_contains("тема не задана").count(), 0);
    assert!(h.query_all_by_label_contains("Диалог: [DIAL:").count() > 0);
    for t in ["Пакеты (0)", "Скрипты квеста", "Данные", "Стадии"] {
        click(&mut h, t);
    }
    for t in ["Менеджер сюжетов", "Скрипты", "Таблица"] {
        click(&mut h, t);
    }
    assert!(ed(&mut h).s.validate().iter().all(|i| i.sev != Severity::Error));
}

#[test]
fn script_filter_keeps_uncompiled_sources() {
    let (t, mut h) = harness();
    for path in ["Source/Scripts/OnlySource.psc", "Scripts/Source/BothFiles.psc", "Scripts/bothfiles.pex", "Scripts/OnlyCompiled.pex"] {
        let p = t.path().join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, "").unwrap();
    }
    steps(&mut h, 3);
    click(&mut h, "Скрипты");
    click(&mut h, "Обновить");
    let start = std::time::Instant::now();
    while h.query_by_label("OnlyCompiled").is_none() {
        assert!(start.elapsed().as_secs() < 10);
        steps(&mut h, 1);
    }
    assert!(h.query_by_label("Скриптов: 3").is_some());
    for (name, hint) in [
        ("BothFiles", "Есть исходник (.psc)"),
        ("OnlySource", "Есть исходник (.psc)"),
        ("OnlyCompiled", "Исходник (.psc) не найден"),
    ] {
        h.get_by_label(name).hover();
        h.run_steps(8);
        assert!(h.query_by_label(hint).is_some(), "{name}");
    }
    click(&mut h, "Только с исходниками");
    assert!(h.query_by_label("OnlyCompiled").is_none());
    assert!(h.query_by_label("OnlySource").is_some());
    assert!(h.query_by_label("BothFiles").is_some());
    assert!(h.query_by_label("Скриптов: 2").is_some());
    click(&mut h, "Только с исходниками");
    assert!(h.query_by_label("OnlyCompiled").is_some());
    let k = ed(&mut h).s.resolve("AlphaSword").unwrap();
    ed(&mut h).s.edit(k, &[
        EOp::AddScript("Scripts".into(), "onlysource".into()),
        EOp::AddScript("Scripts".into(), "OnlyCompiled".into()),
    ]).unwrap();
    click(&mut h, "Только из активного плагина");
    let wait_count = |h: &mut Harness<'static, fk_app::App>, count: usize| {
        let start = std::time::Instant::now();
        while h.query_by_label(&format!("Скриптов: {count}")).is_none() {
            assert!(start.elapsed().as_secs() < 5, "ожидалось скриптов: {count}");
            steps(h, 1);
        }
    };
    wait_count(&mut h, 2);
    assert!(h.query_by_label("BothFiles").is_none());
    click(&mut h, "Только с исходниками");
    assert!(h.query_by_label("OnlySource").is_some());
    assert!(h.query_by_label("OnlyCompiled").is_none());
    ed(&mut h).s.undo().unwrap();
    wait_count(&mut h, 0);
    ed(&mut h).s.redo().unwrap();
    wait_count(&mut h, 1);
    click(&mut h, "Только из активного плагина");
    assert!(h.query_by_label("BothFiles").is_some());
}

#[test]
fn script_list_shows_source_even_when_opening_invalid_code() {
    let (t, mut h) = harness();
    let src = t.path().join("Source/Scripts");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(t.path().join("Scripts")).unwrap();
    std::fs::write(src.join("BrokenQuest.psc"), "ScriptName BrokenQuest\n").unwrap();
    let old = fk_core::scripts::build_all(t.path(), None, &[], &["BrokenQuest".into()], &|| true)
        .pop().unwrap().pex.unwrap();
    let pex = t.path().join("Scripts/BrokenQuest.pex");
    std::fs::write(&pex, &old).unwrap();
    std::fs::write(src.join("BrokenQuest.psc"), "ScriptName BrokenQuest\ndontcompile\n").unwrap();
    steps(&mut h, 3);
    click(&mut h, "Скрипты");
    click(&mut h, "Обновить");
    let start = std::time::Instant::now();
    while h.query_by_label("BrokenQuest").is_none() {
        assert!(start.elapsed().as_secs() < 10);
        steps(&mut h, 1);
    }
    click(&mut h, "BrokenQuest");
    let code = &ed(&mut h).code;
    assert!(!code.dirty() && code.docs[0].diags.iter().any(|d| !d.warn));
    h.query_all_by_label("BrokenQuest").next().unwrap().hover();
    h.run_steps(8);
    assert!(h.query_by_label("Есть исходник (.psc)").is_some());
    assert_eq!(std::fs::read(pex).unwrap(), old);
}

#[test]
fn script_editor_shows_errors_and_builds() {
    let (t, mut h) = harness();
    isolate();
    steps(&mut h, 3);
    click(&mut h, "Скрипты");
    click(&mut h, "+ Скрипт");
    h.event(eframe::egui::Event::Text("UiScript".into()));
    steps(&mut h, 1);
    click(&mut h, "Создать");
    assert!(h.query_all_by_label_contains("не найден родительский скрипт").count() == 1);
    let d = &mut ed(&mut h).code.docs[0];
    d.text = "ScriptName UiScript\nInt Function Twice(Int a) global\n  Return a * 2 ; удвоить «ёж»\nEndFunction\n".into();
    h.key_press(eframe::egui::Key::F7);
    steps(&mut h, 3);
    let e = ed(&mut h);
    assert!(e.code.docs[0].diags.is_empty() && !e.code.dirty(), "{:?}", e.code.docs[0].diags);
    assert!(t.path().join("Scripts/UiScript.pex").is_file());
    let old = std::fs::read(t.path().join("Scripts/UiScript.pex")).unwrap();
    let valid = e.code.docs[0].text.clone();
    e.code.docs[0].text.push_str("dontcompile\n");
    h.key_press(eframe::egui::Key::F7);
    steps(&mut h, 3);
    assert_eq!(std::fs::read(t.path().join("Scripts/UiScript.pex")).unwrap(), old);
    assert!(!ed(&mut h).code.docs[0].diags.is_empty());
    click(&mut h, "Обновить");
    h.query_all_by_label("UiScript").next().unwrap().hover();
    h.run_steps(8);
    assert!(h.query_by_label("Есть исходник (.psc)").is_some());
    ed(&mut h).code.docs[0].text = valid;
    h.key_press(eframe::egui::Key::F7);
    steps(&mut h, 3);
    h.query_all_by_label("UiScript").next().unwrap().hover();
    h.run_steps(8);
    assert!(h.query_by_label("Есть исходник (.psc)").is_some());
}

#[test]
fn alias_tree_marks_inventory_changes_and_undo() {
    let (_t, mut h) = harness();
    steps(&mut h, 3);
    let q = ed(&mut h).s.create(*b"QUST", "InventoryQuest").unwrap();
    let item = ed(&mut h).s.create(*b"MISC", "Token").unwrap();
    ed(&mut h).s.change_alias_group(q, &(false, "Slot".into()), fk_core::alias_group::Change::Create(3, &Default::default()), None).unwrap();
    ed(&mut h).open_quest(q);
    steps(&mut h, 3);
    click(&mut h, "Алиасы");
    assert!(h.query_all_by_label("⚠ 1").next().is_none());
    ed(&mut h).s.edit(q, &[EOp::Add("ReferenceAlias[0].Items".into()),
        EOp::Set("ReferenceAlias[0].Items[0].Item.Item".into(), EVal::Form(Some(item)))]).unwrap();
    steps(&mut h, 3);
    assert_eq!(h.query_all_by_label("⚠ 1").count(), 1);
    assert!(h.query_all_by_label("⚠").next().is_none());
    click(&mut h, "▶");
    assert_eq!(h.query_all_by_label("⚠").count(), 1);
    assert!(h.get_by_label("⚠ 1").rect().left() >= h.get_by_label("Slot (3)").rect().right());
    let warning = h.get_by_label("⚠").rect();
    let marked = h.query_all_by_label_contains("Slot00").find(|n| (n.rect().top()..=n.rect().bottom()).contains(&warning.center().y)).unwrap().rect();
    let plain = h.query_all_by_label_contains("Slot01").next().unwrap().rect();
    assert_eq!(marked.left(), plain.left());
    assert!(warning.left() >= marked.right());
    ed(&mut h).s.undo().unwrap();
    steps(&mut h, 3);
    assert!(h.query_all_by_label_contains("⚠").next().is_none());
    ed(&mut h).s.redo().unwrap();
    steps(&mut h, 3);
    assert_eq!(h.query_all_by_label("⚠ 1").count(), 1);
}

#[test]
fn alias_group_panel_renders_and_renumbers() {
    let (_t, mut h) = harness();
    steps(&mut h, 3);
    let q = ed(&mut h).s.create(*b"QUST", "AliasQuest").unwrap();
    ed(&mut h).s.change_alias_group(q, &(false, "Slot".into()), fk_core::alias_group::Change::Create(2, &Default::default()), None).unwrap();
    ed(&mut h).s.edit(q, &[EOp::Set("ReferenceAlias[1].AliasName".into(), EVal::Val(Val::Str("Slot03".into())))]).unwrap();
    ed(&mut h).open_quest(q);
    steps(&mut h, 3);
    click(&mut h, "Алиасы");
    click(&mut h, "Slot (2)");
    assert!(h.query_all_by_label_contains("Базовое имя").count() >= 1);
    assert!(h.query_all_by_label_contains("Slot03").next().is_none());
    click(&mut h, "▶");
    click(&mut h, "Slot (2)");
    assert!(h.query_all_by_label_contains("Slot03").next().is_some());
    click(&mut h, "▼");
    click(&mut h, "Slot (2)");
    assert!(h.query_all_by_label_contains("Slot03").next().is_none());
    click(&mut h, "▶");
    click(&mut h, "Упорядочить");
    let names: Vec<String> = ed(&mut h).s.aliases(q).into_iter().map(|a| a.1).collect();
    assert_eq!(names, ["Slot00", "Slot01"]);
    // Участники группы видны в списке, когда она развёрнута.
    assert!(h.query_all_by_label_contains("Slot01").count() >= 1);
    choose(&mut h, "Как заполняется", "Уникальный NPC");
    for i in 0..2 {
        assert!(ed(&mut h).s.int_at(q, &format!("ReferenceAlias[{i}].AliasID")).is_some());
        let (_, d) = ed(&mut h).s.decode_winner(q).unwrap();
        let node = fk_core::tree::find(&d.nodes, &format!("ReferenceAlias[{i}]")).unwrap();
        assert_eq!(fk_core::alias::fill_of(node, false), fk_core::alias::Fill::Unique);
    }
    click(&mut h, "Дерево групп");
    assert!(h.query_all_by_label("Slot (2)").next().is_none());
    assert!(h.query_all_by_label_contains("Slot01").next().is_some());
}

fn set_damage(e: &mut Editor, n: &str, v: i64) {
    let k = e.s.resolve(n).unwrap();
    e.s.edit(k, &[EOp::Set("Game.Damage".into(), EVal::Val(Val::Int(v)))]).unwrap();
}

#[test]
fn saving_does_not_stop_editing() {
    let (t, mut h) = harness();
    isolate();
    steps(&mut h, 3);
    set_damage(ed(&mut h), "AlphaSword", 50);
    ed(&mut h).save(false);
    // Правка сразу после начала сохранения: в файл она не попадает и остаётся несохранённой.
    set_damage(ed(&mut h), "AlphaSword", 60);
    ed(&mut h).save(false);
    settle(&mut h);
    let e = ed(&mut h);
    assert!(e.s.dirty() && damage(e, "AlphaSword") == Val::Int(60));
    let on_disk = |t: &tempfile::TempDir| {
        let s = Session::load(t.path(), &["Ui.esp".into()], ActiveSpec::Existing("Ui.esp".into()), "russian").unwrap();
        damage(&Editor::new(s), "AlphaSword")
    };
    assert_eq!(on_disk(&t), Val::Int(50));
    ed(&mut h).save(false);
    settle(&mut h);
    assert!(!ed(&mut h).s.dirty());
    assert_eq!(on_disk(&t), Val::Int(60));
}

#[test]
fn large_edit_runs_in_background_and_is_one_undo_step() {
    let (_t, mut h) = harness();
    isolate();
    steps(&mut h, 3);
    let e = ed(&mut h);
    let rev = e.s.revision;
    let k = e.s.resolve("BetaSword").unwrap();
    e.run("Проверка в фоне", 1_000_000, move |s| {
        std::thread::sleep(std::time::Duration::from_millis(300));
        s.bulk(&[k], "Game.Damage", &fk_core::edit::Bulk::Mul(3.0))
    }, |e, r| {
        assert_eq!(r.unwrap().changed, 1);
        e.query = "готово".into();
    });
    // Пока правка идёт, клавиши не действуют: данные менять нельзя.
    h.key_press_modifiers(eframe::egui::Modifiers::COMMAND, eframe::egui::Key::Z);
    steps(&mut h, 2);
    h.get_by_label("Проверка в фоне…");
    assert_eq!(ed(&mut h).s.revision, rev);
    settle(&mut h);
    let e = ed(&mut h);
    assert_eq!((damage(e, "BetaSword"), e.query.as_str(), e.s.revision > rev), (Val::Int(33), "готово", true));
    e.s.undo().unwrap();
    assert_eq!(damage(ed(&mut h), "BetaSword"), Val::Int(11));
    // Неудача в фоне данных не меняет.
    let rev = ed(&mut h).s.revision;
    ed(&mut h).run("Неудача", 1_000_000, |s| s.create(*b"KYWD", "UiKeyword"), |e, r| e.query = format!("{:#}", r.unwrap_err()));
    settle(&mut h);
    assert!(ed(&mut h).query.contains("занят") && ed(&mut h).s.revision == rev);
}

#[test]
fn unsaved_work_survives_a_crash() {
    isolate();
    let t = tempfile::tempdir().unwrap();
    let new = || {
        let mut s = Session::load(t.path(), &[], ActiveSpec::New { name: "Crash.esp".into(), light: true, version: 1.7 }, "russian").unwrap();
        s.create(*b"WEAP", "CrashSword").unwrap();
        s
    };
    // Соседний плагин виден в списке на стартовом экране.
    Session::load(t.path(), &[], ActiveSpec::New { name: "Other.esp".into(), light: false, version: 1.7 }, "russian").unwrap().save(&t.path().join("bak"), false).unwrap();
    let start = |screen| {
        let mut app = fk_app::App::new(Some(t.path().display().to_string()), None, None);
        if let Some(s) = screen {
            app.screen = s;
        }
        let mut h = Harness::builder().with_size([1500.0, 900.0]).with_accessibility_check(false).build_ui_state(|ui, a: &mut fk_app::App| a.draw(ui), app);
        steps(&mut h, 3);
        h
    };
    let mut h = start(Some(Screen::Edit(Box::new(editor(new())))));
    ed(&mut h).work.copy_every = std::time::Duration::ZERO;
    set_damage(ed(&mut h), "CrashSword", 77);
    click(&mut h, "Скрипты");
    click(&mut h, "+ Скрипт");
    h.event(eframe::egui::Event::Text("CrashScript".into()));
    steps(&mut h, 1);
    click(&mut h, "Создать");
    ed(&mut h).code.docs[0].text = "ScriptName CrashScript\n; не сохранено «ёж»\n".into();
    // Скрипт изменён в обход поля ввода, поэтому даём ещё одну правку плагина, чтобы копия обновилась.
    set_damage(ed(&mut h), "CrashSword", 78);
    settle(&mut h);
    // Окно исчезает без закрытия — как при вылете. На диске нет ни плагина, ни скрипта.
    drop(h);
    assert!(!t.path().join("Crash.esp").exists());

    let mut h = start(None);
    h.get_by_label("Crash.esp");
    h.get_by_label("Загружать Other.esp");
    h.get_by_label("Править Other.esp");
    click(&mut h, "Восстановить");
    let w = std::time::Instant::now();
    while !matches!(h.state().screen, Screen::Edit(_)) {
        // Что на экране вместо редактора: без этого по ошибке не понять, что случилось.
        assert!(w.elapsed().as_secs() < 20, "восстановление не закончилось: {:?}", h.query_all_by_label_contains("").map(|n| format!("{n:?}")).collect::<Vec<_>>());
        std::thread::sleep(std::time::Duration::from_millis(10));
        steps(&mut h, 1);
    }
    steps(&mut h, 2);
    let e = ed(&mut h);
    assert_eq!((damage(e, "CrashSword"), e.s.dirty()), (Val::Int(78), true));
    assert!(e.code.docs[0].text.contains("«ёж»") && e.code.dirty());
    e.save(false);
    settle(&mut h);
    assert!(t.path().join("Crash.esp").is_file() && t.path().join("Source/Scripts/CrashScript.psc").is_file());
    // Всё сохранено: предлагать больше нечего.
    drop(h);
    let h = start(None);
    assert!(h.query_by_label("Восстановить").is_none());
}

#[test]
fn undo_covers_the_record_and_its_code_together() {
    use fk_core::fragments::{get_code, Slot};
    let (_t, mut h) = harness();
    isolate();
    let e = ed(&mut h);
    let q = e.s.create(*b"QUST", "UndoQuest").unwrap();
    e.add_fragment(q, Slot::Stage(10, 0)).unwrap();
    let write = |e: &mut Editor, f: &str, c: &str| {
        let d = &mut e.code.docs[0];
        d.text = fk_core::fragments::set_code(&d.text, f, c).unwrap().replace("\r\n", "\n");
    };
    write(e, "Fragment_0", "SetStage(20)");
    e.add_fragment(q, Slot::Stage(20, 0)).unwrap();
    write(e, "Fragment_1", "SetStage(30)");
    let undo = |h: &mut Harness<'static, fk_app::App>, k| {
        h.key_press_modifiers(eframe::egui::Modifiers::COMMAND, k);
        steps(h, 2);
    };
    undo(&mut h, eframe::egui::Key::Z);
    let e = ed(&mut h);
    assert_eq!((e.s.fragments(q).unwrap().len(), get_code(&e.code.docs[0].text, "Fragment_1")), (1, None));
    assert_eq!(get_code(&e.code.docs[0].text, "Fragment_0").unwrap(), "SetStage(20)");
    // Повтор возвращает и запись, и набранный код.
    undo(&mut h, eframe::egui::Key::Y);
    let e = ed(&mut h);
    assert_eq!((e.s.fragments(q).unwrap().len(), get_code(&e.code.docs[0].text, "Fragment_1").as_deref()), (2, Some("SetStage(30)")));
    // Отмена обоих убирает и скрипт, который появился только ради них.
    undo(&mut h, eframe::egui::Key::Z);
    undo(&mut h, eframe::egui::Key::Z);
    let e = ed(&mut h);
    assert!(e.s.fragments(q).unwrap().is_empty() && e.code.docs.is_empty());
    undo(&mut h, eframe::egui::Key::Y);
    assert_eq!(get_code(&ed(&mut h).code.docs[0].text, "Fragment_0").unwrap(), "SetStage(20)");
}

#[test]
fn panes_can_be_closed_opened_and_reset() {
    use fk_app::{Mode, Pane};
    let (_t, mut h) = harness();
    steps(&mut h, 3);
    let k = ed(&mut h).s.resolve("AlphaSword").unwrap();
    ed(&mut h).open(k);
    steps(&mut h, 2);
    // Запись закрыта и открыта снова через меню «Вид».
    click(&mut h, "Вид");
    h.get_by_role_and_label(eframe::egui::accesskit::Role::CheckBox, "Запись").click();
    steps(&mut h, 3);
    assert_eq!(h.query_all_by_label_contains("Урон").count(), 0);
    ed(&mut h).show_pane(Pane::Record);
    steps(&mut h, 3);
    assert!(h.query_all_by_label_contains("Урон").count() >= 1);
    // Переход к рабочему месту открывает его панель, даже если её закрыли.
    click(&mut h, "Вид");
    h.get_by_role_and_label(eframe::egui::accesskit::Role::CheckBox, "Скрипты").click();
    steps(&mut h, 3);
    ed(&mut h).go(Mode::Scripts);
    steps(&mut h, 3);
    h.get_by_label("Обновить");
    // Проверка плагина сама показывает свою панель.
    h.key_press(eframe::egui::Key::F5);
    settle(&mut h);
    h.get_by_label("Проверить снова");
    click(&mut h, "Вид");
    click(&mut h, "Вернуть обычное расположение");
    assert!(h.query_by_label("Проверить снова").is_none() && ed(&mut h).mode == Mode::Scripts);
}

/// Вместо видеокарты: цвет кадра зависит от поворота камеры, все просьбы записываются.
struct Fake(std::sync::Arc<std::sync::Mutex<Vec<String>>>);
impl fk_app::preview::Painter for Fake {
    fn load(&mut self, w: &fk_app::preview::Want) -> Result<fk_app::preview::Info, String> {
        self.0.lock().unwrap().push(format!("{} {:?}{}", w.path, w.swaps.iter().map(|s| format!("{}={}", s.shape, s.textures[0])).collect::<Vec<_>>(), w.actor.as_ref().map_or("", |a| if a.female { " NPC ж" } else { " NPC м" }).to_string() + if w.wires { " каркас" } else { "" } + if w.fall { " падение" } else { "" }));
        if !w.flat.is_empty() {
            let home = fk_render::camera::Camera { target: [0.0; 3], distance: 10.0, yaw: 0.0, pitch: 0.0, fov: 0.8, radius: 3.0 };
            // Файл с буквой x в имени «потерян».
            let v: Vec<_> = w.flat.iter().map(|p| (!p.is_empty() && !p.contains('x')).then(|| (2, 2, vec![200; 16]))).collect();
            return Ok(fk_app::preview::Info { flat: v.into(), ..fk_app::preview::blank(home) });
        }
        match w.path.as_str() {
            "плохая.nif" => Err("Модель повреждена".into()),
            "упала.nif" => panic!("проверка: сбой при разборе модели"),
            _ => Ok(fk_app::preview::Info { levels: None, begun: w.event.as_ref().map_or(vec![], |e| vec![format!("{}.hkx", e.1.to_lowercase())]).into(), marks: vec![(0.4, "HitFrame".to_string())].into(), home: fk_render::camera::Camera { target: [0.0; 3], distance: 10.0, yaw: 0.0, pitch: 0.0, fov: 0.8, radius: 3.0 }, source: "Skyrim - Meshes0.bsa".into(), shapes: 3, triangles: 120, notes: vec!["Текстура a.dds: файла нет".into()], motions: if w.actor.is_some() { vec!["mt_idle.hkx".into(), "mt_run.hkx".into(), "sit.hkx".into()] } else { vec![] }.into(), playing: w.actor.as_ref().map(|_| (w.motion.clone().unwrap_or("mt_idle.hkx".into()), 2.0)).filter(|p| !p.0.is_empty()), live: w.fall || w.path == "огонь.nif", solid: if w.path == "щит.nif" { "тел 1, масса 9".into() } else { String::new() }, falls: w.path == "щит.nif", mimics: if w.actor.is_some() { vec!["Aah".into(), "DialogueHappy".into(), "BlinkLeft".into()] } else { vec![] }.into(), face: None, nodes: vec!["NPC Head [Head]".into(), "NPC Pelvis [Pelv]".into()].into(), flat: Default::default(), way: w.camera.then(|| std::sync::Arc::new(fk_model::way::Way { name: "Base".into(), long: 2.0, keys: [[0.0, -200.0, 90.0], [200.0, 0.0, 90.0]].map(|t| fk_model::nif::Transform { t, ..Default::default() }).into() })) }),
        }
    }
    fn frame(&mut self, l: &fk_app::preview::Look) -> Result<Vec<u8>, String> {
        // Спереди модель не видна, сбоку появляется точка.
        let mut px = [0, 0, 0, 255].repeat((l.size.0 * l.size.1) as usize);
        px[4] = (l.cam.yaw * 100.0) as u8;
        Ok(px)
    }
}

#[test]
fn preview_shows_the_model_of_the_record() {
    use eframe::egui::{self, vec2, PointerButton};
    let (_t, mut h) = harness();
    let calls: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
    let c = calls.clone();
    ed(&mut h).preview.start = Some(Box::new(move || Ok(Box::new(Fake(c)))));
    let wait = |h: &mut Harness<'static, fk_app::App>, f: &dyn Fn(&mut Editor) -> bool| {
        let t = std::time::Instant::now();
        loop {
            steps(h, 1);
            if f(ed(h)) {
                return;
            }
            assert!(t.elapsed().as_secs() < 20, "просмотр не ответил");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    steps(&mut h, 3);
    h.get_by_label("Выберите запись, чтобы увидеть её модель");
    let k = ed(&mut h).s.resolve("AlphaSword").unwrap();
    ed(&mut h).open(k);
    steps(&mut h, 2);
    h.get_by_label("У этой записи нет модели");
    assert!(calls.lock().unwrap().is_empty(), "без модели видеокарта не нужна");
    // Путь вписан в запись — модель появилась сама.
    let set = |h: &mut Harness<'static, fk_app::App>, p: &str| {
        let e = ed(h);
        let ops = [EOp::Add("Model".into()), EOp::Set("Model".into(), EVal::Val(Val::Str(p.into())))];
        let has = fk_core::tree::find(&e.s.decode_winner(k).unwrap().1.nodes, "Model").is_some_and(|n| n.val().is_some());
        e.s.edit(k, &ops[has as usize..]).unwrap();
    };
    set(&mut h, "меч.nif");
    wait(&mut h, &|e| e.preview.image.is_some());
    steps(&mut h, 2);
    h.get_by_label("Skyrim - Meshes0.bsa · форм 3 · треугольников 120");
    h.get_by_label("замечаний: 1");
    h.get_by_label("модель не видна");
    let r = h.get_by_role_and_label(egui::accesskit::Role::Image, "Просмотр модели").rect();
    let (l, _) = ed(&mut h).preview.image.clone().unwrap();
    assert_eq!((l.size.0 as f32, l.size.1 as f32), (r.width().trunc(), r.height().trunc()));
    // Мышь: левой — вращение, правой — сдвиг, колесо — ближе, двойной щелчок — всё сначала.
    let drag = |h: &mut Harness<'static, fk_app::App>, b: PointerButton| {
        let at = r.center();
        h.event(egui::Event::PointerMoved(at));
        for (p, on) in [(at, true), (at + vec2(30.0, 10.0), false)] {
            h.event(egui::Event::PointerMoved(p));
            steps(h, 1);
            h.event(egui::Event::PointerButton { pos: p, button: b, pressed: on, modifiers: Default::default() });
            steps(h, 1);
        }
        ed(h).preview.cam.unwrap()
    };
    let a = drag(&mut h, PointerButton::Primary);
    assert!(a.yaw > 0.2 && a.pitch > 0.05 && a.target == [0.0; 3], "{a:?}");
    let b = drag(&mut h, PointerButton::Secondary);
    assert!(b.yaw == a.yaw && b.target != a.target, "{b:?}");
    h.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, 120.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Default::default() });
    steps(&mut h, 10);
    assert!(ed(&mut h).preview.cam.unwrap().distance < 10.0);
    wait(&mut h, &|e| e.preview.image.as_ref().is_some_and(|i| Some(i.0.cam) == e.preview.cam));
    steps(&mut h, 1);
    assert!(h.query_by_label("модель не видна").is_none(), "сбоку она уже видна");
    h.get_by_label("⟲").click();
    steps(&mut h, 2);
    assert_eq!(ed(&mut h).preview.cam.unwrap().yaw, 0.0);
    // Ошибка и даже сбой в одной модели не мешают показать следующую.
    for (p, text) in [("плохая.nif", "Модель повреждена"), ("упала.nif", "Внутренняя ошибка просмотра")] {
        set(&mut h, p);
        wait(&mut h, &|e| matches!(&e.preview.info, Some(Err(x)) if x.starts_with(text)));
    }
    set(&mut h, "щит.nif");
    wait(&mut h, &|e| matches!(&e.preview.info, Some(Ok(_))) && e.preview.image.is_some());
    // Огонь горит сам: время идёт, пока его не остановят, и прокручивать нечего.
    set(&mut h, "огонь.nif");
    wait(&mut h, &|e| e.preview.play && e.preview.time > 0.0);
    assert!(h.query_by_label("Время движения").is_none());
    h.get_by_label("Стоп").click();
    steps(&mut h, 2);
    let at = ed(&mut h).preview.time;
    steps(&mut h, 3);
    assert_eq!(ed(&mut h).preview.time, at);
    set(&mut h, "щит.nif");
    wait(&mut h, &|e| matches!(&e.preview.info, Some(Ok(i)) if !i.live) && e.preview.image.is_some());
    assert!(!ed(&mut h).preview.play && h.query_by_label("Пуск").is_none());
    // Столкновения и падение: переключатели видны только у модели с телами, вид при этом не сбивается.
    let cam = ed(&mut h).preview.cam;
    let n = calls.lock().unwrap().len();
    h.get_by_label("Столкновения").click();
    wait(&mut h, &|_| calls.lock().unwrap().len() == n + 1);
    h.get_by_label("Падение").click();
    wait(&mut h, &|e| calls.lock().unwrap().len() == n + 2 && e.preview.play && e.preview.time > 0.0);
    assert!(calls.lock().unwrap()[n].ends_with(" каркас") && calls.lock().unwrap()[n + 1].ends_with(" каркас падение"));
    assert_eq!(ed(&mut h).preview.cam, cam);
    h.get_by_label("Падение").click();
    wait(&mut h, &|e| calls.lock().unwrap().len() == n + 3 && !e.preview.play && matches!(&e.preview.info, Some(Ok(_))));
    // У другой модели падение выключено, а каркас остаётся: его смотрят подряд у многих.
    set(&mut h, "меч.nif");
    wait(&mut h, &|e| matches!(&e.preview.info, Some(Ok(i)) if i.solid.is_empty()));
    assert!(h.query_by_label("Столкновения").is_none() && ed(&mut h).preview.wires && !ed(&mut h).preview.fall);
    set(&mut h, "щит.nif");
    wait(&mut h, &|e| matches!(&e.preview.info, Some(Ok(i)) if i.falls));
    // Перечитать с диска.
    let n = calls.lock().unwrap().len();
    h.get_all_by_label("Обновить").next().unwrap().click();
    wait(&mut h, &|_| calls.lock().unwrap().len() == n + 1);
    assert_eq!(calls.lock().unwrap().iter().map(|c| c.split(' ').next().unwrap().to_string()).collect::<Vec<_>>(), ["меч.nif", "плохая.nif", "упала.nif", "щит.nif", "огонь.nif", "щит.nif", "щит.nif", "щит.nif", "щит.nif", "меч.nif", "щит.nif", "щит.nif"]);
}

/// У NPC в просмотре он сам целиком: внешность собрана из записей и меняется вместе с ними.
#[test]
fn preview_shows_the_whole_npc() {
    use fk_core::plugin::{encode_subs, Header, Rec, RecHeader, Sub};
    isolate();
    let t = tempfile::tempdir().unwrap();
    // Расу в программе создать нельзя, поэтому она лежит в готовом мастере.
    let z = |s: &str| [s.as_bytes(), b"\0"].concat();
    let subs = [Sub::new(b"EDID", z("TestRace")), Sub::new(b"DESC", z("")), Sub::new(b"DATA", vec![0; 128]), Sub::new(b"MNAM", vec![]), Sub::new(b"ANAM", z("скелет.nif")), Sub::new(b"FNAM", vec![]), Sub::new(b"ANAM", z("скелет_ж.nif"))];
    let race = Rec { h: RecHeader { sig: *b"RACE", flags: 0, form_id: 0x800, vcs: 0, version: 44, unk: 0 }, payload: encode_subs(&subs).into() };
    let (mut head, mut body) = (vec![], vec![]);
    let mut h = Header::new(false, 1.7);
    h.h.flags = 1;
    h.write(&mut head);
    race.write(&mut body);
    head.extend(b"GRUP");
    head.extend((body.len() as u32 + 24).to_le_bytes());
    head.extend(b"RACE");
    head.extend([0; 12]);
    head.extend(body);
    std::fs::write(t.path().join("Skyrim.esm"), head).unwrap();
    let mut s = Session::load(t.path(), &["Skyrim.esm".into()], ActiveSpec::New { name: "Ui.esp".into(), light: true, version: 1.7 }, "russian").unwrap();
    let npc = s.create(*b"NPC_", "Bjorn").unwrap();
    let race = s.resolve("TestRace").unwrap();
    s.edit(npc, &[EOp::Set("Race".into(), EVal::Form(Some(race)))]).unwrap();
    let mut app = fk_app::App::new(Some(t.path().display().to_string()), None, None);
    app.screen = Screen::Edit(Box::new(editor(s)));
    let mut h = Harness::builder().with_size([1500.0, 900.0]).with_accessibility_check(false).build_ui_state(|ui, a: &mut fk_app::App| a.draw(ui), app);
    let calls: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
    let c = calls.clone();
    ed(&mut h).preview.start = Some(Box::new(move || Ok(Box::new(Fake(c)))));
    ed(&mut h).open(npc);
    let wait = |h: &mut Harness<'static, fk_app::App>, n: usize| {
        let t = std::time::Instant::now();
        while calls.lock().unwrap().len() < n {
            steps(h, 1);
            assert!(t.elapsed().as_secs() < 20, "просмотр не ответил");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    wait(&mut h, 1);
    ed(&mut h).s.edit(npc, &[EOp::Set("Config.Flags".into(), EVal::Val(Val::Int(1)))]).unwrap();
    wait(&mut h, 2);
    // Движение: сначала стойка без хода времени, затем выбранное из списка пошло само.
    let info = |h: &mut Harness<'static, fk_app::App>, f: &dyn Fn(&mut Editor) -> bool| {
        let t = std::time::Instant::now();
        while !f(ed(h)) {
            steps(h, 1);
            assert!(t.elapsed().as_secs() < 20, "просмотр не ответил");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    let name = |e: &mut Editor| if let Some(Ok(i)) = &e.preview.info { i.playing.as_ref().map(|p| p.0.clone()) } else { None };
    info(&mut h, &|e| name(e).as_deref() == Some("mt_idle.hkx") && e.preview.image.is_some());
    assert_eq!((ed(&mut h).preview.play, ed(&mut h).preview.time), (false, 0.0));
    h.get_by_label("Движение").click();
    steps(&mut h, 2);
    h.get_by_label("Поиск движения").click();
    steps(&mut h, 1);
    h.get_by_label("Поиск движения").type_text("run");
    steps(&mut h, 2);
    assert!(h.query_by_label("sit.hkx").is_none(), "поиск сузил список");
    h.get_by_label("mt_run.hkx").click();
    info(&mut h, &|e| name(e).as_deref() == Some("mt_run.hkx") && e.preview.time > 0.0);
    h.get_by_label("Стоп").click();
    steps(&mut h, 2);
    let at = ed(&mut h).preview.time;
    steps(&mut h, 3);
    assert_eq!((ed(&mut h).preview.time, ed(&mut h).preview.play), (at, false));
    // Мимика: ползунки по видам; сброс возвращает обычное лицо, а движение при этом остаётся.
    h.get_by_label("Мимика: 3").click();
    steps(&mut h, 3);
    assert_eq!(h.query_all_by_label("DialogueHappy").count(), 2, "подпись и ползунок");
    ed(&mut h).preview.mimic.insert("Aah".into(), 1.0);
    steps(&mut h, 3);
    click(&mut h, "Сбросить мимику");
    assert!(ed(&mut h).preview.mimic.is_empty() && ed(&mut h).preview.motion.as_deref() == Some("mt_run.hkx"));
    // Раса показывается двумя обычными представителями.
    ed(&mut h).open(race);
    info(&mut h, &|_| calls.lock().unwrap().last().is_some_and(|c| c.ends_with("NPC м")));
    // Части тела: чужая кость видна сразу, своя отмечается на скелете.
    let parts = ed(&mut h).s.create(*b"BPTD", "UiParts").unwrap();
    let text = |t: &str| EVal::Val(Val::Str(t.into()));
    ed(&mut h).s.edit(parts, &[EOp::Set("Model".into(), text("скелет.nif")), EOp::Add("BodyParts".into())]).unwrap();
    ed(&mut h).s.edit(parts, &[EOp::Set("BodyParts[0].PartNode".into(), text("NPC Head [Head]")), EOp::Set("BodyParts[0].VATSTarget".into(), text("Потерянная"))]).unwrap();
    ed(&mut h).open(parts);
    info(&mut h, &|e| matches!(&e.preview.info, Some(Ok(i)) if !i.nodes.is_empty()));
    steps(&mut h, 3);
    click(&mut h, "Кость NPC Head [Head]");
    assert_eq!(ed(&mut h).preview.marks, ["NPC Head [Head]"]);
    assert!(h.query_by_label("Кость Потерянная").is_some());
    // Запись анимации: показано движение, которое начинает её событие, на расе с таким же графом поведения.
    let frame = |f: &str| text(&format!("Actors\\Test\\Character Assets\\{f}.nif"));
    let e = ed(&mut h);
    e.s.edit(race, &[EOp::Set("MaleSkeletalModel".into(), frame("skeleton")), EOp::Set("FemaleSkeletalModel".into(), frame("skeleton_female"))]).unwrap();
    let wave = e.s.create(*b"IDLE", "UiWave").unwrap();
    e.s.edit(wave, &[EOp::Set("FileName".into(), text("Actors\\Test\\Behaviors\\Master.hkx")), EOp::Set("AnimationEvent".into(), text("MT_Run"))]).unwrap();
    e.open(wave);
    info(&mut h, &|e| matches!(&e.preview.info, Some(Ok(i)) if i.begun.as_slice() == ["mt_run.hkx"]));
    steps(&mut h, 3);
    assert!(h.query_by_label("Событие MT_Run:").is_some());
    click(&mut h, "mt_run.hkx");
    info(&mut h, &|e| name(e).as_deref() == Some("mt_run.hkx") && e.preview.play);
    // Другой NPC той же расы.
    click(&mut h, "На ком…");
    assert!(ed(&mut h).picker.is_some());
    steps(&mut h, 3);
    h.query_all_by_label_contains("Bjorn").last().unwrap().click();
    steps(&mut h, 2);
    click(&mut h, "Выбрать");
    info(&mut h, &|e| e.preview.stand_in == Some(npc) && e.picker.is_none());
    let female = || calls.lock().unwrap().last().is_some_and(|c| c.ends_with("NPC ж"));
    info(&mut h, &|_| female());
    // Существо другого вида это движение показать не может: снова раса с нужным графом.
    ed(&mut h).s.edit(wave, &[EOp::Set("FileName".into(), text("Actors\\Other\\Behaviors\\Master.hkx"))]).unwrap();
    steps(&mut h, 3);
    assert!(h.query_by_label("Нет события или нет расы с таким графом поведения").is_some());
    ed(&mut h).s.undo();
    // Окно выбора: запись, на которой остановились, видна ещё до выбора, а после отмены возвращается открытая.
    let n = calls.lock().unwrap().len();
    ed(&mut h).open(npc);
    wait(&mut h, n + 1);
    ed(&mut h).open(wave);
    info(&mut h, &|e| matches!(&e.preview.info, Some(Ok(i)) if !i.begun.is_empty()));
    menu(&mut h, "Игра", "Лицо и мимика");
    steps(&mut h, 3);
    assert!(ed(&mut h).picker.is_some() && ed(&mut h).preview.peek.is_none(), "пока ничего не отмечено, видна открытая запись");
    h.query_all_by_label_contains("Bjorn").last().unwrap().click();
    info(&mut h, &|e| e.preview.peek == Some(npc) && matches!(&e.preview.info, Some(Ok(i)) if i.begun.is_empty()));
    click(&mut h, "Отмена");
    info(&mut h, &|e| e.preview.peek.is_none() && matches!(&e.preview.info, Some(Ok(i)) if !i.begun.is_empty()));
    let c = calls.lock().unwrap();
    assert!(c[0].starts_with("скелет.nif") && c[0].ends_with("NPC м") && c[1].starts_with("скелет_ж.nif") && c[1].ends_with("NPC ж"), "{c:?}");
}

#[test]
fn an_older_file_is_brought_back_from_its_copy() {
    isolate();
    let t = tempfile::tempdir().unwrap();
    let mut s = Session::load(t.path(), &[], ActiveSpec::New { name: "Copied.esp".into(), light: false, version: 1.7 }, "russian").unwrap();
    s.create(*b"WEAP", "FirstSword").unwrap();
    let mut app = fk_app::App::new(Some(t.path().display().to_string()), None, None);
    app.screen = Screen::Edit(Box::new(editor(s)));
    let mut h = Harness::builder().with_size([1500.0, 900.0]).with_accessibility_check(false).build_ui_state(|ui, a: &mut fk_app::App| a.draw(ui), app);
    let file = t.path().join("Copied.esp");
    ed(&mut h).save(false);
    settle(&mut h);
    let first = std::fs::read(&file).unwrap();
    ed(&mut h).s.create(*b"WEAP", "SecondSword").unwrap();
    ed(&mut h).save(false);
    settle(&mut h);
    assert_ne!(std::fs::read(&file).unwrap(), first);
    // Чужая копия новее нашей: её поиск должен спрятать, а кнопка — не тронуть.
    let dir = fk_core::env::config_dir().join("backups");
    let other = t.path().join("Other.esp");
    std::fs::write(&other, "нетронутый").unwrap();
    std::fs::write(dir.join("Other.esp.20990101-000000.bak"), "чужая копия").unwrap();
    click(&mut h, "Файл");
    h.get_by_label_contains("Резервные копии…").click();
    steps(&mut h, 3);
    ed(&mut h).copies.policy = Some(Default::default());
    // Поле само не выделено: сначала щелчок, иначе набранное никуда не попадёт.
    h.get_by_label("Поиск копии").click();
    steps(&mut h, 2);
    h.get_by_label("Поиск копии").type_text("Copied.esp");
    steps(&mut h, 3);
    assert_eq!(ed(&mut h).copies.find, "Copied.esp");
    assert_eq!(h.query_all_by_label("Вернуть").count(), 1, "в списке только найденное");
    // Пока есть несохранённые правки, свой файл не возвращается.
    ed(&mut h).s.create(*b"WEAP", "ThirdSword").unwrap();
    steps(&mut h, 2);
    click(&mut h, "Вернуть");
    assert_ne!(std::fs::read(&file).unwrap(), first);
    ed(&mut h).s.undo();
    steps(&mut h, 2);
    h.query_all_by_label("Вернуть").next().unwrap().click();
    h.run_steps(3);
    let said = match &h.state().screen { Screen::Edit(e) => format!("{:?}", e.msg.as_ref().map(|m| (&m.0, m.1))), _ => "закрыт".into() };
    println!("возврат копии: {said}, повторов записи {}", fk_core::plugin::RETRIES.load(std::sync::atomic::Ordering::Relaxed));
    assert!(std::fs::read(&file).unwrap() == first, "файл не вернулся: {said}");
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "нетронутый");
    std::fs::remove_file(dir.join("Other.esp.20990101-000000.bak")).unwrap();
    assert!(!matches!(h.state().screen, Screen::Edit(_)), "плагин открывают заново");
}

#[test]
fn a_mod_is_packed_from_the_menu() {
    use fk_core::bsa::{self, Bsa, From};
    use fk_core::session::{EOp, EVal};
    isolate();
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let mut s = Session::load(d, &[], ActiveSpec::New { name: "Packed.esp".into(), light: false, version: 1.7 }, "russian").unwrap();
    let k = s.create(*b"WEAP", "MySword").unwrap();
    let _ = s.edit(k, &[EOp::Add("Model".into())]);
    s.edit(k, &[EOp::Set("Model".into(), EVal::Val(Val::Str("My\\Sword.nif".into())))]).unwrap();
    let lost = s.create(*b"WEAP", "MyLost").unwrap();
    let _ = s.edit(lost, &[EOp::Add("Model".into())]);
    s.edit(lost, &[EOp::Set("Model".into(), EVal::Val(Val::Str("My\\Lost.nif".into())))]).unwrap();
    let put = |p: &str, b: &[u8]| {
        std::fs::create_dir_all(d.join(p).parent().unwrap()).unwrap();
        std::fs::write(d.join(p), b).unwrap();
    };
    put("meshes/my/sword.nif", &[1; 5000]);
    put("meshes/actors/character/facegendata/facegeom/packed.esp/00000800.nif", b"nif");
    put("textures/actors/character/facegendata/facetint/packed.esp/00000800.dds", b"dds");
    // В прежнем архиве есть файл, которого отдельно уже нет.
    bsa::write(&d.join("Packed.bsa"), &[("meshes\\my\\old.nif".into(), From::Bytes(vec![2; 90]))], true, &|_| true).unwrap();
    let mut app = fk_app::App::new(Some(d.display().to_string()), None, None);
    app.screen = Screen::Edit(Box::new(editor(s)));
    let mut h = Harness::builder().with_size([1500.0, 900.0]).with_accessibility_check(false).build_ui_state(|ui, a: &mut fk_app::App| a.draw(ui), app);
    let done = |h: &mut Harness<'static, fk_app::App>| {
        let t = std::time::Instant::now();
        while ed(h).pack.busy() || ed(h).pack.found.is_none() {
            steps(h, 1);
            assert!(t.elapsed().as_secs() < 20, "упаковка не ответила");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        steps(h, 2);
    };
    click(&mut h, "Файл");
    h.get_by_label_contains("Упаковать мод в архив…").click();
    steps(&mut h, 2);
    ed(&mut h).pack.choice = Some(Default::default());
    done(&mut h);
    assert!(h.query_by_label("Не найдено файлов: 1").is_some());
    assert_eq!(ed(&mut h).pack.on, [true; 4]);
    // Список в файл и обратно. Лишний файл из папки Data добавляется, пропавший назван.
    let whole = ed(&mut h).give_list();
    assert!(whole.contains("Data\\\\meshes\\\\my\\\\sword.nif") && whole.matches(".nif").count() == 3);
    put("meshes/my/shield.nif", b"nif");
    ed(&mut h).take_list("[\"Data\\\\Meshes\\\\My\\\\Shield.nif\", \"meshes/my/sword.nif\", \"Data\\\\nowhere.nif\"]");
    let p = &ed(&mut h).pack;
    let on: Vec<&str> = p.found.as_ref().unwrap().list.iter().zip(&p.on).filter(|x| *x.1).map(|x| x.0.path.as_str()).collect();
    assert_eq!(on, ["meshes\\my\\sword.nif", "meshes\\my\\shield.nif"]);
    assert!(p.said.as_ref().is_some_and(|s| s.1 && s.0.contains("nowhere.nif")));
    ed(&mut h).take_list(&whole);
    assert_eq!((ed(&mut h).pack.on.clone(), ed(&mut h).pack.said.as_ref().unwrap().1), (vec![true, true, true, true, false], false));
    // Строка с ответом сдвинула список на экране.
    steps(&mut h, 2);
    // Старый файл из архива больше не нужен: галочку снимают.
    h.get_by_label("Взять meshes\\my\\old.nif").click();
    steps(&mut h, 2);
    let read = |n: &str| Bsa::open(&d.join(n)).unwrap().names().map(String::from).collect::<Vec<_>>();
    // Прежний архив держит открытым кто-то ещё, как окно просмотра моделей.
    let held = Bsa::open(&d.join("Packed.bsa")).unwrap();
    h.get_by_label("Упаковать").click();
    steps(&mut h, 1);
    done(&mut h);
    let said = ed(&mut h).pack.said.clone().unwrap();
    assert!(!said.1 && said.0.contains("Packed.bsa: файлов 2") && said.0.contains("Packed - Textures.bsa: файлов 1"), "{said:?}");
    let mut v = read("Packed.bsa");
    v.sort();
    assert_eq!(v, ["meshes\\actors\\character\\facegendata\\facegeom\\packed.esp\\00000800.nif", "meshes\\my\\sword.nif"]);
    assert_eq!(read("Packed - Textures.bsa").len(), 1);
    assert_eq!(held.read("meshes\\my\\old.nif").unwrap().unwrap(), [2; 90], "кто держал архив, дочитывает прежний");
    drop(held);
    let spare = fk_core::backups::list(&fk_core::env::config_dir().join("backups")).into_iter().find(|s| s.file == "Packed.bsa").unwrap();
    assert_eq!(Bsa::open(&spare.path).unwrap().read("meshes\\my\\old.nif").unwrap().unwrap(), [2; 90], "прежний архив — в копиях");
    // Всё в одном архиве: отдельный архив текстур больше не нужен и не остаётся.
    h.get_by_label("Текстуры отдельным архивом").click();
    steps(&mut h, 2);
    h.get_by_label("Упаковать").click();
    steps(&mut h, 1);
    done(&mut h);
    assert!(read("Packed.bsa").len() == 3 && !d.join("Packed - Textures.bsa").exists(), "{:?}", ed(&mut h).pack.said);
    let left: Vec<String> = std::fs::read_dir(d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.contains("new") || n.contains("fk")).collect();
    assert!(left.is_empty(), "остались рабочие файлы: {left:?}");
}

#[path = "../../fk-model/tests/common/mod.rs"]
mod head;

#[test]
fn faces_are_made_for_the_npcs_that_need_them() {
    use fk_core::face;
    use fk_core::session::{EOp, EVal};
    isolate();
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let put = |p: &str, b: &[u8]| {
        std::fs::create_dir_all(d.join(p).parent().unwrap()).unwrap();
        std::fs::write(d.join(p), b).unwrap();
    };
    put("meshes/my/head.nif", &head::part(4, &[[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]));
    put("meshes/my/chargen.tri", &head::tri(3, &[("NoseUp", [0, 0, 100]), ("NoseDown", [0, 0, -100])]));
    let mut s = Session::load(d, &[], ActiveSpec::New { name: "Faces.esp".into(), light: false, version: 1.7 }, "russian").unwrap();
    let text = |v: &str| EVal::Val(Val::Str(v.into()));
    let race = s.create(*b"RACE", "MyRace").unwrap();
    s.edit(race, &[EOp::Set("DATA.Flags".into(), EVal::Val(Val::Int(3)))]).unwrap();
    let part = s.create(*b"HDPT", "MyHead").unwrap();
    let _ = s.edit(part, &[EOp::Add("Model".into())]);
    s.edit(part, &[EOp::Set("Model".into(), text("my\\head.nif")), EOp::Set("Type".into(), EVal::Val(Val::Int(1))), EOp::Add("Parts".into())]).unwrap();
    s.edit(part, &[EOp::Set("Parts[0].PartType".into(), EVal::Val(Val::Int(2))), EOp::Set("Parts[0].Filename".into(), text("my\\chargen.tri"))]).unwrap();
    let npc = |s: &mut Session, id: &str| {
        let k = s.create(*b"NPC_", id).unwrap();
        s.edit(k, &[EOp::Set("Race".into(), EVal::Form(Some(race))), EOp::Add("HeadParts".into())]).unwrap();
        let _ = s.edit(k, &[EOp::Add("FaceMorph".into())]);
        s.edit(k, &[EOp::Set("HeadParts[0]".into(), EVal::Form(Some(part)))]).unwrap();
        k
    };
    let bjorn = npc(&mut s, "Bjorn");
    // Второй берёт внешность у первого: своё лицо ему не нужно.
    let twin = npc(&mut s, "Twin");
    s.edit(twin, &[EOp::Add("Template".into())]).unwrap();
    s.edit(twin, &[EOp::Set("Template".into(), EVal::Form(Some(bjorn))), EOp::Set("Config.TemplateFlags".into(), EVal::Val(Val::Int(1)))]).unwrap();
    assert_eq!(face::needed(&s).iter().map(|x| x.0).collect::<Vec<_>>(), [bjorn]);
    let mut app = fk_app::App::new(Some(d.display().to_string()), None, None);
    app.screen = Screen::Edit(Box::new(editor(s)));
    let mut h = Harness::builder().with_size([1500.0, 900.0]).with_accessibility_check(false).build_ui_state(|ui, a: &mut fk_app::App| a.draw(ui), app);
    let done = |h: &mut Harness<'static, fk_app::App>| {
        let t = std::time::Instant::now();
        while ed(h).faces.busy() || ed(h).faces.rows.is_none() {
            steps(h, 1);
            assert!(t.elapsed().as_secs() < 20, "лица не готовы");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        steps(h, 2);
    };
    let state = |h: &mut Harness<'static, fk_app::App>| ed(h).faces.rows.as_ref().unwrap().iter().map(|r| format!("{:?}", r.state)).collect::<Vec<_>>();
    click(&mut h, "Запись");
    h.get_by_label_contains("Лица NPC (FaceGen)…").click();
    steps(&mut h, 2);
    done(&mut h);
    assert_eq!(state(&mut h), ["Lost"]);
    assert!(h.query_by_label("нет файлов").is_some());
    h.get_by_label("Создать отмеченные: 1").click();
    steps(&mut h, 1);
    done(&mut h);
    assert!(ed(&mut h).faces.said.as_ref().is_some_and(|s| !s.1 && s.0.contains("Создано лиц: 1")), "{:?}", ed(&mut h).faces.said);
    assert_eq!(state(&mut h), ["Ready"]);
    let id = fk_core::session::key_id(bjorn);
    let file = d.join(format!("meshes/actors/character/facegendata/facegeom/faces.esp/{id:08x}.nif"));
    let first = std::fs::read(&file).unwrap();
    assert!(d.join(format!("textures/actors/character/facegendata/facetint/faces.esp/{id:08x}.dds")).is_file());
    // Ползунок сдвинут — готовый файл больше не подходит; Ctrl+F4 делает новый, прежний остаётся в копиях.
    ed(&mut h).s.edit(bjorn, &[EOp::Set("FaceMorph.NoseUp".into(), EVal::Val(Val::F32(1.0)))]).unwrap();
    steps(&mut h, 2);
    h.get_by_label("Обновить: записи изменились").click();
    steps(&mut h, 1);
    done(&mut h);
    assert_eq!(state(&mut h), ["Old"]);
    h.get_by_label("Создать отмеченные: 1").click();
    steps(&mut h, 1);
    done(&mut h);
    assert_eq!(state(&mut h), ["Ready"]);
    assert_ne!(std::fs::read(&file).unwrap(), first);
    let spare = fk_core::backups::list(&fk_core::env::config_dir().join("backups")).into_iter().find(|s| s.file.starts_with("facegeom~Faces.esp~")).unwrap();
    assert_eq!(std::fs::read(&spare.path).unwrap(), first);
}

#[test]
fn distant_land_is_made_for_a_new_world() {
    use fk_core::place::Site;
    use fk_core::session::{EOp, EVal};
    use fk_core::world::Spot;
    use fk_model::far::{kinds, trees, write_kinds, write_trees, Kind, Tree};
    use fk_model::nif::{Block, Nif};
    isolate();
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let put = |p: &str, b: &[u8]| {
        std::fs::create_dir_all(d.join(p).parent().unwrap()).unwrap();
        std::fs::write(d.join(p), b).unwrap();
    };
    put("meshes/lod/wall_lod.nif", &head::slab());
    let mut s = Session::load(d, &[], ActiveSpec::New { name: "Island.esp".into(), light: false, version: 1.7 }, "russian").unwrap();
    let path = |p: &str| EVal::Val(Val::Str(p.into()));
    let wall = s.create(*b"STAT", "Wall").unwrap();
    let _ = s.edit(wall, &[EOp::Add("DistantLOD".into())]);
    s.edit(wall, &[EOp::Set("DistantLOD.Level0".into(), path("LOD\\Wall_LOD.nif")), EOp::Set("DistantLOD.Level1".into(), path("LOD\\Lost_LOD.nif"))]).unwrap();
    let (pine, palm) = (s.create(*b"TREE", "Pine").unwrap(), s.create(*b"TREE", "Palm").unwrap());
    let at = |x: f32, y: f32, scale: f32| Spot { pos: [x, y, 50.0], rot: [0.0, 0.0, 1.0], scale };
    // Мир с готовыми картинками деревьев: в нём стоит сосна.
    let old = s.create_world("OldWorld").unwrap();
    let seen = s.place(pine, Site::World(old), at(100.0, 100.0, 1.0)).unwrap();
    let w = s.create_world("MyIsland").unwrap();
    for c in [(0, 0), (1, 0), (5, 5)] { s.create_land(w, c).unwrap(); }
    s.place(wall, Site::World(w), at(4096.0 * 1.5, 1000.0, 2.0)).unwrap();
    let hidden = s.place(wall, Site::World(w), at(300.0, 300.0, 1.0)).unwrap();
    s.set_record_flag(hidden, 0x800, true).unwrap();
    let mine = s.place(pine, Site::World(w), at(2000.0, 2000.0, 1.5)).unwrap();
    s.place(palm, Site::World(w), at(2500.0, 2000.0, 1.0)).unwrap();
    // Куст ниже 394 единиц издалека не виден.
    let bush = s.create(*b"TREE", "Bush").unwrap();
    let tall = |s: &mut Session, k, z| { s.edit(k, &[EOp::Set("Bounds.Z2".into(), EVal::Val(Val::Int(z)))]).unwrap(); };
    tall(&mut s, bush, 392);
    tall(&mut s, palm, 396);
    s.place(bush, Site::World(w), at(2700.0, 2000.0, 1.0)).unwrap();
    put("meshes/terrain/oldworld/trees/oldworld.lst", &write_kinds(&[Kind { size: [300.0, 700.0], from: [0.0, 0.0], to: [0.5, 1.0] }]));
    put("meshes/terrain/oldworld/trees/oldworld.4.0.0.btt", &write_trees(&[Tree { kind: 0, pos: [100.0, 100.0, 50.0], yaw: 0.0, scale: 1.0, form: s.file_id(seen) }]));
    put("textures/terrain/oldworld/trees/oldworldtreelod.dds", &fk_model::dds::write(vec![[10, 200, 30, 255]; 64 * 64], 64, 5, true));
    // Готовые плитки мира важнее роста: высокой пальмы в них нет, а куст есть — так и останется.
    s.place(palm, Site::World(old), at(200.0, 200.0, 1.0)).unwrap();
    let low = s.place(bush, Site::World(old), at(300.0, 200.0, 1.0)).unwrap();
    // Пальму за пределами готовых плиток они не судят, но вид у неё тот же.
    s.place(palm, Site::World(old), at(9.0 * 4096.0, 200.0, 1.0)).unwrap();
    let tile = |v: &[Key]| write_trees(&v.iter().map(|k| Tree { kind: 0, pos: [0.0; 3], yaw: 0.0, scale: 1.0, form: s.file_id(*k) }).collect::<Vec<_>>());
    put("meshes/terrain/oldworld/trees/oldworld.4.0.0.btt", &tile(&[seen, low]));
    let plan = fk_model::lodgen::Plan::new(&s, &fk_model::assets::Assets::open(d, &[]), old, &|| true).unwrap();
    let mut want = vec![pine, bush];
    want.sort_unstable();
    assert_eq!(plan.tree_kinds(), want);
    assert!(plan.notes.iter().any(|n| n.contains("Palm")), "{:?}", plan.notes);
    put("meshes/terrain/oldworld/trees/oldworld.4.0.0.btt", &tile(&[seen]));
    // Чужая плитка на месте нашей: она должна уйти в копии, а не пропасть.
    put("meshes/terrain/myisland/myisland.4.0.0.btr", b"other");
    let form = s.file_id(mine);
    let mut app = fk_app::App::new(Some(d.display().to_string()), None, None);
    app.screen = Screen::Edit(Box::new(editor(s)));
    let mut h = Harness::builder().with_size([1500.0, 900.0]).with_accessibility_check(false).build_ui_state(|ui, a: &mut fk_app::App| a.draw(ui), app);
    click(&mut h, "Файл");
    h.get_by_label_contains("Дальняя земля (LOD)…").click();
    steps(&mut h, 3);
    ed(&mut h).lod.order.world = Some(w);
    steps(&mut h, 2);
    h.get_by_label("Создать").click();
    let start = std::time::Instant::now();
    steps(&mut h, 1);
    while ed(&mut h).lod.busy() {
        steps(&mut h, 1);
        assert!(start.elapsed().as_secs() < 60, "дальняя земля не готова");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let (said, out) = (ed(&mut h).lod.said.clone().unwrap().0, ed(&mut h).lod.last.clone().unwrap());
    let read = |p: &str| std::fs::read(d.join(p)).unwrap_or_else(|_| panic!("нет {p}: {said}"));
    // Настройки мира: угол, сторона, уровни от 4 до 32.
    assert_eq!(read("lodsettings/myisland.lod"), [0, 0, 0, 0, 32, 0, 0, 0, 4, 0, 0, 0, 32, 0, 0, 0]);
    for n in ["4.0.0", "4.4.4", "8.0.0", "16.0.0", "32.0.0"] {
        let m = Nif::read(&read(&format!("meshes/terrain/myisland/myisland.{n}.btr"))).unwrap();
        assert!(m.unread.is_empty() && m.broken.is_empty(), "{n}");
        for t in ["", "_n"] { fk_model::dds::Texture::read(&read(&format!("textures/terrain/myisland/myisland.{n}{t}.dds"))).unwrap(); }
    }
    // Видимая стена стоит на своём месте; выключенной нет.
    let m = Nif::read(&read("meshes/terrain/myisland/objects/myisland.4.0.0.bto")).unwrap();
    assert!(m.unread.is_empty() && m.broken.is_empty(), "{:?} {:?}", m.unread, m.broken);
    let shapes: Vec<_> = m.blocks.iter().filter_map(|b| if let Block::Shape(s) = b { Some(s) } else { None }).collect();
    assert_eq!((shapes.len(), shapes[0].tris.len(), shapes[0].av.tr.s), (1, 2, 4.0));
    let p = shapes[0].verts.pos[0].map(|x| x * 4.0);
    assert!((p[0] - 6144.0).abs() < 0.1 && (p[1] - 1000.0).abs() < 0.1 && (p[2] - 70.0).abs() < 0.1, "{p:?}");
    assert!(m.blocks.iter().any(|b| matches!(b, Block::Textures(t) if t[0] == "data\\textures\\lod\\wall.dds")));
    // Дерево из готового мира узнано, для второго картинки нет, и об этом сказано.
    let (k, v) = (kinds(&read("meshes/terrain/myisland/trees/myisland.lst")), trees(&read("meshes/terrain/myisland/trees/myisland.4.0.0.btt")));
    assert_eq!((k.len(), k[&0].size, v), (1, [300.0, 700.0], vec![Tree { kind: 0, pos: [2000.0, 2000.0, 50.0], yaw: 1.0, scale: 1.5, form }]));
    assert!(said.contains("Нет картинки для дали у деревьев: Palm") && said.contains("lost_lod.nif"), "{said}");
    assert!(said.contains("Не видны издалека, как в игре (1): Bush"), "{said}");
    let spare = out.spare.unwrap();
    assert_eq!(std::fs::read(spare.join("meshes/terrain/myisland/myisland.4.0.0.btr")).unwrap(), b"other");
    std::fs::remove_dir_all(spare).unwrap();
    // Одна плитка: удалённая создаётся заново, остальные не трогаются.
    fn wait(h: &mut Harness<'static, fk_app::App>) -> (String, bool) {
        let start = std::time::Instant::now();
        steps(h, 1);
        while ed(h).lod.busy() { steps(h, 1); assert!(start.elapsed().as_secs() < 60); std::thread::sleep(std::time::Duration::from_millis(5)); }
        ed(h).lod.said.clone().unwrap()
    }
    let land = "meshes/terrain/myisland/myisland.8.0.0.btr";
    let was = read(land);
    std::fs::remove_file(d.join(land)).unwrap();
    std::fs::remove_file(d.join("meshes/terrain/myisland/myisland.4.4.4.btr")).unwrap();
    (ed(&mut h).lod.level, ed(&mut h).lod.cell) = (8, [5, 3]);
    ed(&mut h).lod.order.trees = false;
    ed(&mut h).lod_one();
    let said = wait(&mut h);
    assert!(read(land) == was && !d.join("meshes/terrain/myisland/myisland.4.4.4.btr").exists(), "{said:?}");
    // Сетка плитки — в файл и обратно: модель та же, что была посчитана.
    let obj = d.join("tile.obj");
    ed(&mut h).lod_mesh(obj.clone(), false);
    wait(&mut h);
    let text = std::fs::read_to_string(&obj).unwrap();
    assert!(text.contains("o land") && text.contains("\nf "));
    ed(&mut h).lod_mesh(obj.clone(), true);
    let said = wait(&mut h);
    let count = |b: &[u8]| Nif::read(b).unwrap().blocks.iter().filter_map(|b| if let Block::Shape(s) = b { Some(s.tris.len()) } else { None }).collect::<Vec<_>>();
    assert_eq!(count(&read(land)), count(&was), "{said:?}");
    assert!(!said.1, "{said:?}");
    // Половина земли: сетка ставится, но о дыре сказано.
    std::fs::write(&obj, "v 0 0 0\nv 32768 0 0\nv 32768 32768 0\nf 1 2 3\n").unwrap();
    ed(&mut h).lod_mesh(obj, true);
    let said = wait(&mut h);
    assert!(said.1 && said.0.contains("50 %") && count(&read(land))[0] == 5, "{said:?} {:?}", count(&read(land)));
    // Что тяжёлого: стена, один раз, два треугольника; второй модели нет.
    ed(&mut h).start_check(fk_app::checks::Check::Far);
    let start = std::time::Instant::now();
    while ed(&mut h).checks.busy() { steps(&mut h, 1); assert!(start.elapsed().as_secs() < 60); }
    let r = ed(&mut h).checks.got.clone().unwrap();
    assert_eq!((r.lines.len(), r.lines[0].cells[1..5].to_vec()), (1, ["1", "2", "0", "—"].map(String::from).to_vec()));
}

fn open_rec(h: &mut Harness<'static, fk_app::App>, sig: &fk_core::Sig, k: Key) {
    ed(h).scope = fk_app::scope_of(*sig);
    ed(h).current = Some(k);
    steps(h, 3);
}

#[test]
fn a_perk_action_is_added_with_its_code() {
    let (_t, mut h) = harness();
    let k = ed(&mut h).s.resolve("UiPerk").unwrap();
    open_rec(&mut h, b"PERK", k);
    click(&mut h, "Действия при активации");
    h.run_steps(20);
    click(&mut h, "+ Действие");
    assert!(!failed(&mut h), "{:?}", ed(&mut h).msg);
    click(&mut h, "+ Действие");
    let c = ed(&mut h).s.choices(k);
    assert_eq!(c.iter().map(|c| c.fragment).collect::<Vec<_>>(), [0, 1]);
    let f = ed(&mut h).s.fragments(k).unwrap();
    assert_eq!(f.iter().map(|e| e.func.as_str()).collect::<Vec<_>>(), ["Fragment_0", "Fragment_1"]);
    let doc = ed(&mut h).code.docs.iter().find(|d| d.name.starts_with("PRKF_UiPerk")).expect("исходник");
    assert!(doc.text.contains("Function Fragment_1(ObjectReference akTargetRef, Actor akActor)"), "{}", doc.text);
}

#[test]
fn the_procedure_tree_is_drawn_and_edited() {
    let (_t, mut h) = harness();
    let k = ed(&mut h).s.create(*b"PACK", "UiTemplate").unwrap();
    ed(&mut h).s.edit(k, &[EOp::Set("PackData.Type".into(), EVal::Val(Val::Int(19)))]).unwrap();
    open_rec(&mut h, b"PACK", k);
    let kinds = |h: &mut Harness<'static, fk_app::App>| ed(h).s.steps(k).unwrap().iter().map(|s| (s.deep, s.branch.clone().unwrap())).collect::<Vec<_>>();
    click(&mut h, "+ Ветвь");
    click(&mut h, "По порядку");
    assert!(!failed(&mut h), "{:?}", ed(&mut h).msg);
    click(&mut h, "+ Ветвь");
    click(&mut h, "Наугад");
    click(&mut h, "Шаг 0: По порядку");
    click(&mut h, "+ Ветвь");
    click(&mut h, "Одновременно");
    let s = |x: &str| x.to_string();
    assert_eq!(kinds(&mut h), [(0, s("Sequence")), (1, s("Random")), (1, s("Simultaneous"))]);
    assert_eq!(ed(&mut h).procs.cur, 2, "новый шаг выбран");
    click(&mut h, "Шаг выше");
    assert_eq!(kinds(&mut h)[1].1, "Simultaneous");
    click(&mut h, "Повторять после завершения");
    assert!(ed(&mut h).s.steps(k).unwrap()[1].repeat);
    // Мышью: случайную ветвь — внутрь одновременной.
    let at = |h: &Harness<'static, fk_app::App>, n: &str| h.get_by_label(n).rect().center();
    let (a, b) = (at(&h, "Шаг 2: Наугад"), at(&h, "Шаг 1: Одновременно"));
    use eframe::egui::{Event, Modifiers, PointerButton};
    h.event(Event::PointerMoved(a));
    h.event(Event::PointerButton { pos: a, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.run_steps(2);
    for i in 1..=4 { h.event(Event::PointerMoved(a + (b - a) * (i as f32 / 4.0))); h.run_steps(1); }
    h.event(Event::PointerButton { pos: b, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    steps(&mut h, 3);
    assert_eq!(kinds(&mut h), [(0, s("Sequence")), (1, s("Simultaneous")), (2, s("Random"))]);
    ed(&mut h).s.undo();
    assert_eq!(kinds(&mut h)[2].0, 1);
}

#[test]
fn code_is_completed_while_typing() {
    use eframe::egui::{Key as K, Modifiers};
    isolate();
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("Source").join("Scripts");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Actor.psc"), "ScriptName Actor\nFunction Kill(Actor akKiller = None) native\nFunction KnockOut(Int aiHow, Bool abLoud) native\n").unwrap();
    std::fs::write(dir.join("Mine.psc"), "ScriptName Mine extends Actor\n\nFunction Go(Actor who)\n\t\nEndFunction\n").unwrap();
    let s = Session::load(t.path(), &[], ActiveSpec::New { name: "Code.esp".into(), light: false, version: 1.7 }, "russian").unwrap();
    let mut app = fk_app::App::new(Some(t.path().display().to_string()), None, None);
    app.screen = Screen::Edit(Box::new(editor(s)));
    let mut h = Harness::builder().with_size([1500.0, 900.0]).with_accessibility_check(false).build_ui_state(|ui, a: &mut fk_app::App| a.draw(ui), app);
    ed(&mut h).open_script("Mine", Some(4));
    steps(&mut h, 4);
    let i = ed(&mut h).code.docs.iter().position(|d| d.name == "Mine").unwrap();
    // Файл поправили в другой программе: нетронутый здесь скрипт перечитывается сам.
    let file = dir.join("Mine.psc");
    let was = std::fs::read_to_string(&file).unwrap();
    let write = |t: &str, ahead: u64| {
        std::fs::write(&file, t).unwrap();
        // Время файла точнее секунды бывает не везде.
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(ahead)).unwrap();
    };
    let wait = |h: &mut Harness<'static, fk_app::App>, f: &dyn Fn(&mut Editor) -> bool| { let t = std::time::Instant::now(); while !f(ed(h)) { assert!(t.elapsed().as_secs() < 20, "правка снаружи не замечена"); std::thread::sleep(std::time::Duration::from_millis(20)); steps(h, 1); } };
    write(&format!("{was}; снаружи\n"), 10);
    wait(&mut h, &|e| e.code.docs[i].text.contains("; снаружи"));
    assert!(!ed(&mut h).code.dirty());
    write(&was, 20);
    wait(&mut h, &|e| !e.code.docs[i].text.contains("; снаружи"));
    // Свои несохранённые правки чужими не затираются.
    ed(&mut h).code.docs[i].text.push_str("; моё\n");
    write(&format!("{was}; снаружи\n"), 30);
    wait(&mut h, &|e| e.msg.as_ref().is_some_and(|m| m.1 && m.0.contains("Mine.psc")));
    assert!(ed(&mut h).code.docs[i].text.ends_with("; моё\n"));
    write(&was, 40);
    let clean = ed(&mut h).code.docs[i].text.replace("; моё\n", "");
    ed(&mut h).code.docs[i].text = clean;
    ed(&mut h).open_script("Mine", Some(4));
    steps(&mut h, 4);
    // Курсор стоит в начале четвёртой строки.
    let field = h.get_by_label("Код Papyrus");
    field.type_text("who.Kn");
    steps(&mut h, 3);
    let a = &ed(&mut h).code.assist;
    assert!(a.open, "{:?}", a.help);
    assert_eq!(a.help.tips.iter().map(|t| t.label.as_str()).collect::<Vec<_>>(), ["KnockOut"]);
    h.key_press_modifiers(Modifiers::NONE, K::Enter);
    steps(&mut h, 3);
    assert!(ed(&mut h).code.docs[i].text.contains("who.KnockOut("), "{}", ed(&mut h).code.docs[i].text);
    // Внутри скобок видны параметры, и нужный выделен.
    h.get_by_label("Код Papyrus").type_text("1, ");
    steps(&mut h, 3);
    let code = &ed(&mut h).code;
    let c = code.assist.help.call.clone().unwrap_or_else(|| panic!("{:?} {:?}", code.docs[i].text, code.assist.help));
    assert_eq!((c.name.as_str(), c.at, c.params[1].as_str()), ("KnockOut", 1, "Bool abLoud"));
    // Слово набрано до конца: Enter — новая строка, а не вставка.
    let lines = ed(&mut h).code.docs[i].text.matches('\n').count();
    h.get_by_label("Код Papyrus").type_text("true)");
    steps(&mut h, 2);
    h.key_press_modifiers(Modifiers::NONE, K::Enter);
    steps(&mut h, 3);
    assert_eq!(ed(&mut h).code.docs[i].text.matches('\n').count(), lines + 1, "{}", ed(&mut h).code.docs[i].text);
}

/// Плагин с двумя голосами, темой и двумя репликами.
fn talk(e: &mut Editor) -> (Key, Key) {
    let int = |p: &str, v: i64| EOp::Set(p.into(), EVal::Val(Val::Int(v)));
    let txt = |p: &str, v: &str| EOp::Set(p.into(), EVal::Val(Val::Str(v.into())));
    let form = |p: &str, k: Key| EOp::Set(p.into(), EVal::Form(Some(k)));
    let s = &mut e.s;
    let voice = s.create(*b"VTYP", "FemaleNord").unwrap();
    let anna = s.create(*b"NPC_", "Anna").unwrap();
    s.edit(anna, &[form("Voice", voice), txt("Name", "Анна")]).unwrap();
    let q = s.create(*b"QUST", "TalkQuest").unwrap();
    let t = s.new_topic(q, "TalkHello", None).unwrap();
    s.edit(t, &[txt("Name", "Кто ты?")]).unwrap();
    let a = s.ordered_infos(t)[0];
    let b = s.create_info(t).unwrap();
    s.edit(a, &[txt("Responses[0].ResponseText", "Меня зовут Анна"), EOp::Add("Conditions".into()), int("Conditions[0].Condition.Function", 72), form("Conditions[0].Condition.Param1", anna), EOp::Set("Conditions[0].Condition.Value".into(), EVal::Val(Val::F32(1.0)))]).unwrap();
    s.edit(b, &[txt("Responses[0].ResponseText", "Не твоё дело"), int("Responses[0].ResponseData.EmotionType", 1)]).unwrap();
    (a, b)
}
#[test]
fn voice_pane_lists_lines_and_files() {
    let (dir, mut h) = harness();
    steps(&mut h, 3);
    let (a, _) = talk(ed(&mut h));
    let stem = ed(&mut h).s.lines(a)[0].stem.clone();
    let place = dir.path().join("Sound/Voice/Ui.esp/FemaleNord");
    std::fs::create_dir_all(&place).unwrap();
    std::fs::write(place.join(format!("{stem}.wav")), fk_model::sound::Pcm { rate: 8000, channels: 1, data: vec![500; 1600] }.wav()).unwrap();
    ed(&mut h).go(fk_app::Mode::Voice);
    // Первый раз список собирается в фоне.
    let t = std::time::Instant::now();
    while h.query_by_label("Меня зовут Анна").is_none() {
        assert!(t.elapsed().as_secs() < 20, "список реплик не появился");
        std::thread::sleep(std::time::Duration::from_millis(10));
        steps(&mut h, 1);
    }
    assert!(h.query_by_label_contains("Ответов: 2 · файлов нужно 1 · есть 1 · нет 0").is_some());
    assert!(h.query_by_label_contains("голос не определён: 1").is_some());
    click(&mut h, "Меня зовут Анна");
    assert_eq!(ed(&mut h).current, Some(a));
    assert!(h.query_by_label(&stem).is_some());
    h.get_by_label("Прослушать FemaleNord").click();
    let t = std::time::Instant::now();
    let mut heard = false;
    while t.elapsed().as_millis() < 1500 { steps(&mut h, 1); heard |= ed(&mut h).audio().now().len > 0.1; std::thread::sleep(std::time::Duration::from_millis(5)); }
    // На сервере сборки звуковой карты нет: тогда об этом должно быть сказано, а не тишина без объяснений.
    let now = ed(&mut h).audio().now();
    if fk_app::sound::speakers() == 0 { assert!(!heard && now.error.is_some(), "{now:?}") } else { assert!(heard, "{now:?}") }
    // Кто скажет это таким голосом — поимённо.
    click(&mut h, "Кто говорит голосом FemaleNord");
    assert!(h.query_all_by_label_contains("NPC с голосом FemaleNord: 1").count() == 1 && h.query_all_by_label_contains("Anna [NPC_:").count() > 0);
    h.key_press(eframe::egui::Key::Escape);
    steps(&mut h, 2);
    // У второй реплики говорящий не назван: голос выбирают сами.
    click(&mut h, "Не твоё дело");
    assert_eq!(h.query_all_by_label("Прослушать FemaleNord").count(), 0);
    choose(&mut h, "+ Другой голос", "FemaleNord");
    assert_eq!(h.query_all_by_label("Прослушать FemaleNord").count(), 1);
    click(&mut h, "Меня зовут Анна");
    // Отборы: без озвучки остаётся только вторая реплика, без эмоции — только первая.
    click(&mut h, "Без озвучки");
    assert!(h.query_by_label("Меня зовут Анна").is_none() || h.query_all_by_label("Меня зовут Анна").count() == 1, "в списке её быть не должно, внизу она выбрана");
    click(&mut h, "Без озвучки");
    click(&mut h, "Без эмоции");
    assert!(h.query_by_label("Не твоё дело").is_none());
    click(&mut h, "Фразы игрока");
    click(&mut h, "Кто ты?");
    let k = ed(&mut h).current.unwrap();
    assert_eq!(ed(&mut h).s.sig_of(k), Some(*b"DIAL"));
}
#[test]
fn texts_are_found_replaced_and_undone() {
    let (_t, mut h) = harness();
    steps(&mut h, 3);
    let (a, _) = talk(ed(&mut h));
    h.key_press_modifiers(eframe::egui::Modifiers::COMMAND, eframe::egui::Key::H);
    steps(&mut h, 3);
    ed(&mut h).texts.ask = fk_app::texts::Ask { q: "анна".into(), to: "Ольга".into(), ..Default::default() };
    ed(&mut h).find_texts();
    let t = std::time::Instant::now();
    while ed(&mut h).texts.busy() { assert!(t.elapsed().as_secs() < 20); std::thread::sleep(std::time::Duration::from_millis(5)); steps(&mut h, 1); }
    steps(&mut h, 3);
    assert_eq!(ed(&mut h).texts.hits.len(), 2);
    click(&mut h, "Заменить отмеченные (2)");
    settle(&mut h);
    assert_eq!(ed(&mut h).s.lines(a)[0].text, "Меня зовут Ольга");
    ed(&mut h).s.undo();
    assert_eq!(ed(&mut h).s.lines(a)[0].text, "Меня зовут Анна");
    for p in ["Выгрузки", "Перевод"] { click(&mut h, p); }
    // Выгрузка пишется в фоне и читается обратно.
    let to = _t.path().join("out.txt");
    ed(&mut h).texts.every = false;
    ed(&mut h).export(fk_core::export::What::Dialogue, to.clone());
    let t = std::time::Instant::now();
    while ed(&mut h).texts.busy() { assert!(t.elapsed().as_secs() < 20); std::thread::sleep(std::time::Duration::from_millis(5)); steps(&mut h, 1); }
    let r = fk_core::text::Table::read(&std::fs::read(&to).unwrap());
    assert_eq!(r.len(), 3);
    assert!(r.iter().any(|r| r.contains(&"Меня зовут Анна".to_string())));
    // Перевод: правится одна строка.
    let b = ed(&mut h).s.texts_out(true).0.replace("\tНе твоё дело\r\n", "\tNone of your business\r\n");
    ed(&mut h).load_texts(b.as_bytes());
    settle(&mut h);
    assert_eq!(ed(&mut h).texts.loaded.as_ref().unwrap().changed, 1);
}

/// Дождаться менеджера скриптов: он работает в своих потоках.
fn managed(h: &mut Harness<'static, fk_app::App>) {
    let t = std::time::Instant::now();
    steps(h, 1);
    while ed(h).manager.busy() || ed(h).busy() { assert!(t.elapsed().as_secs() < 20, "менеджер скриптов не закончил"); std::thread::sleep(std::time::Duration::from_millis(5)); steps(h, 1); }
    steps(h, 2);
}
#[test]
fn many_scripts_are_built_filled_found_and_renamed() {
    use egui_kittest::kittest::NodeT;
    use fk_app::manager::{Page, Which};
    let (t, mut h) = harness();
    isolate();
    let src = t.path().join("Source/Scripts");
    std::fs::create_dir_all(&src).unwrap();
    let put = |n: &str, x: &str| std::fs::write(src.join(format!("{n}.psc")), x).unwrap();
    put("Form", "ScriptName Form Hidden\n");
    put("Keyword", "ScriptName Keyword extends Form Hidden\n");
    put("Quest", "ScriptName Quest extends Form Hidden\n");
    put("Alias", "ScriptName Alias Hidden\n");
    put("ReferenceAlias", "ScriptName ReferenceAlias extends Alias Hidden\n");
    put("MyJob", "ScriptName MyJob extends Quest\nKeyword Property UiWord Auto\nReferenceAlias Property Alias_Hero Auto\nFunction Go() global\nEndFunction\n");
    put("Helper", "ScriptName Helper extends Quest\nFunction Run()\n  MyJob.Go() ; MyJob\nEndFunction\n");
    put("Broken", "ScriptName Broken extends Quest\nInt x = \"a\" +\n");
    steps(&mut h, 3);
    click(&mut h, "Скрипты");
    click(&mut h, "Обновить");
    managed(&mut h);
    click(&mut h, "Собрать много…");
    managed(&mut h);
    let e = ed(&mut h);
    assert_eq!((e.manager.which, e.manager.list.iter().map(|x| (x.name.to_lowercase(), x.on)).collect::<Vec<_>>().len()), (Which::Changed, 8));
    assert!(e.manager.list.iter().all(|x| x.on && x.note.is_none()));
    click(&mut h, "Собрать отмеченные (8)");
    managed(&mut h);
    assert_eq!(ed(&mut h).manager.said.as_ref().unwrap().0, "Собрано: 7, с ошибками: 1");
    let e = ed(&mut h);
    // Остался только несобранный, и видно почему.
    assert_eq!(e.manager.list.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["Broken"]);
    assert!(e.manager.built.iter().any(|b| b.name == "Broken" && !b.diags.is_empty()));
    let pex = |n: &str| t.path().join(format!("Scripts/{n}.pex"));
    assert!(pex("MyJob").is_file() && pex("Helper").is_file() && !pex("Broken").exists());

    // Скрипт из чужого архива сам не отмечается, даже если рядом лежит отдельный файл: это может быть правка SKSE.
    fk_core::bsa::write(&t.path().join("Packed.bsa"), &[("scripts\\helper.pex".into(), fk_core::bsa::From::Bytes(std::fs::read(pex("Helper")).unwrap()))], true, &|_| true).unwrap();
    // В окне менеджера есть кнопка с такой же подписью.
    ed(&mut h).manager.open = false;
    steps(&mut h, 2);
    click(&mut h, "Обновить");
    managed(&mut h);
    ed(&mut h).open_manager(Page::Build);
    ed(&mut h).manager.which = Which::All;
    ed(&mut h).list_scripts();
    managed(&mut h);
    let e = ed(&mut h);
    let item = |e: &Editor, n: &str| e.manager.list.iter().find(|x| x.name == n).map(|x| (x.on, x.note.is_some())).unwrap();
    assert_eq!((item(e, "Helper"), item(e, "MyJob")), ((false, true), (true, false)));

    // Свойства заполняются кнопкой в форме и отменяются одним шагом.
    let q = e.s.create(*b"QUST", "UiJob").unwrap();
    let word = e.s.create(*b"KYWD", "UiWord").unwrap();
    e.s.edit(q, &[EOp::Add("ReferenceAlias".into()), EOp::Set("ReferenceAlias[0].AliasID".into(), EVal::Val(Val::Int(4))), EOp::Set("ReferenceAlias[0].AliasName".into(), EVal::Val(Val::Str("Hero".into())))]).unwrap();
    e.s.edit(q, &[EOp::AddScript("Scripts".into(), "MyJob".into())]).unwrap();
    e.manager.open = false;
    e.go(fk_app::Mode::Table);
    e.open(q);
    steps(&mut h, 3);
    click(&mut h, "Заполнить свойства");
    settle(&mut h);
    let said = ed(&mut h).msg.clone().unwrap();
    assert!(!said.1 && said.0.starts_with("Заполнено свойств: 2") && said.0.contains("Alias_Hero → Hero"), "{said:?}");
    assert_eq!(ed(&mut h).s.form_of(q, "Scripts.Script[0].Property[0].Form"), Some(word));
    // Алиас называют свойство скрипта и ничего больше.
    ed(&mut h).alias_seek(q, 4, "Hero");
    let at = std::time::Instant::now();
    while ed(&mut h).alias_uses.as_ref().unwrap().list.is_none() { assert!(at.elapsed().as_secs() < 20); std::thread::sleep(std::time::Duration::from_millis(5)); steps(&mut h, 1); }
    steps(&mut h, 2);
    let uses = ed(&mut h).alias_uses.as_ref().unwrap().list.clone().unwrap();
    assert!(uses.len() == 1 && uses[0].0 == q && uses[0].1.contains("Alias_Hero"), "{uses:?}");
    ed(&mut h).alias_uses = None;

    // Переименование: сначала видно, что изменится; на диск до сохранения не пишется ничего.
    ed(&mut h).manager.name = "myjob".into();
    ed(&mut h).open_manager(Page::Rename);
    ed(&mut h).manager.name = "MyJob".into();
    steps(&mut h, 2);
    assert!(h.query_all_by_label("Переименовать").last().is_some_and(|n| n.accesskit_node().is_disabled()), "до поиска переименовать нельзя");
    ed(&mut h).find_script();
    managed(&mut h);
    let u = &ed(&mut h).manager.used.as_ref().unwrap().1;
    assert_eq!((u.0.iter().map(|x| x.0).collect::<Vec<_>>(), u.1.clone()), (vec![q], vec!["Helper".to_string()]));
    ed(&mut h).manager.to = "Helper".into();
    ed(&mut h).rename_script();
    assert!(ed(&mut h).manager.said.as_ref().unwrap().1, "занятое имя не берём");
    ed(&mut h).manager.to = "MyNewJob".into();
    ed(&mut h).rename_script();
    managed(&mut h);
    let e = ed(&mut h);
    assert!(!e.manager.said.as_ref().unwrap().1, "{:?}", e.manager.said);
    assert_eq!(e.s.script_users("MyNewJob").len(), 1);
    let text = |e: &Editor, n: &str| e.code.docs.iter().find(|d| d.name == n).unwrap().text.clone();
    assert!(text(e, "MyNewJob").starts_with("ScriptName MyNewJob extends Quest"));
    // Комментарий остаётся как был.
    assert!(text(e, "Helper").contains("MyNewJob.Go() ; MyJob"));
    assert!(!src.join("MyNewJob.psc").exists() && pex("MyJob").is_file());
    e.save(false);
    settle(&mut h);
    managed(&mut h);
    assert!(!failed(&mut h), "{:?}", ed(&mut h).msg);
    assert!(src.join("MyNewJob.psc").is_file() && pex("MyNewJob").is_file());
    ed(&mut h).s.undo();
    assert_eq!(ed(&mut h).s.script_users("MyJob").len(), 1);
}

#[test]
fn dialog_graph_dims_what_will_not_be_said() {
    let (_t, mut h) = harness();
    isolate();
    steps(&mut h, 3);
    let (a, b) = talk(ed(&mut h));
    let e = ed(&mut h);
    let q = e.s.resolve("TalkQuest").unwrap();
    let boris = e.s.create(*b"NPC_", "Boris").unwrap();
    e.s.edit(q, &[EOp::Add("Stages".into()), EOp::Set("Stages[0].StageIndex.StageIndex".into(), EVal::Val(Val::Int(10)))]).unwrap();
    e.s.edit(b, &[EOp::Add("Conditions".into()), EOp::Set("Conditions[0].Condition.Function".into(), EVal::Val(Val::Int(58))), EOp::Set("Conditions[0].Condition.Param1".into(), EVal::Form(Some(q))), EOp::Set("Conditions[0].Condition.Value".into(), EVal::Val(Val::F32(50.0)))]).unwrap();
    e.open_quest(a);
    steps(&mut h, 4);
    assert!(h.query_by_label_contains("прозвучат").is_none(), "без отбора ничего не гаснет");
    ed(&mut h).qw.graph.stage = Some(10);
    steps(&mut h, 3);
    assert!(h.query_by_label("прозвучат 1 из 2").is_some());
    assert_eq!(ed(&mut h).qw.graph.mute.1.keys().copied().collect::<Vec<_>>(), [b]);
    // Борис не скажет реплику Анны; список людей собирается в фоне.
    ed(&mut h).qw.graph.who = Some(boris);
    let t = std::time::Instant::now();
    while ed(&mut h).qw.graph.mute.1.len() < 2 { assert!(t.elapsed().as_secs() < 20, "говорящий не учтён"); std::thread::sleep(std::time::Duration::from_millis(5)); steps(&mut h, 1); }
    steps(&mut h, 1);
    assert!(h.query_by_label("прозвучат 0 из 2").is_some());
    click(&mut h, "Говорит любой");
    ed(&mut h).qw.graph.stage = None;
    steps(&mut h, 2);
    assert!(ed(&mut h).qw.graph.mute.1.is_empty());
}

#[test]
fn an_empty_voice_pane_says_what_to_do() {
    let (_t, mut h) = harness();
    steps(&mut h, 3);
    ed(&mut h).go(fk_app::Mode::Voice);
    let t = std::time::Instant::now();
    while h.query_by_label_contains("В вашем плагине пока нет реплик").is_none() {
        assert!(t.elapsed().as_secs() < 20, "подсказки нет");
        std::thread::sleep(std::time::Duration::from_millis(10));
        steps(&mut h, 1);
    }
    click(&mut h, "Показать все реплики");
    assert!(h.query_by_label("В загруженных плагинах нет реплик.").is_some());
    // Реплики есть, но ничего не выбрано; после выбора подсказка уступает место голосам.
    talk(ed(&mut h));
    let t = std::time::Instant::now();
    while h.query_by_label("Меня зовут Анна").is_none() { assert!(t.elapsed().as_secs() < 20); std::thread::sleep(std::time::Duration::from_millis(10)); steps(&mut h, 1); }
    assert!(h.query_by_label_contains("Щёлкните реплику").is_some());
    click(&mut h, "Меня зовут Анна");
    assert!(h.query_by_label_contains("Щёлкните реплику").is_none() && h.query_by_label("● Записать").is_some());
    // Кнопки под итогом идут подряд, ни одна не выталкивает остальные вниз.
    let wide = h.ctx.content_rect().size();
    for x in [500.0, 700.0, 900.0, 1100.0] {
        h.set_size(egui::vec2(x, 900.0));
        steps(&mut h, 4);
        let y = ["Записи из папки…", "Губы всем", "Выгрузить…"].map(|n| h.get_by_label(n).rect());
        // В конце строки кнопка не сжимается в столбик букв: ей место на следующей.
        assert!(y.iter().all(|r| r.height() < 30.0) && y[2].top() - y[0].top() < 60.0, "ширина {x}: {y:?}");
    }
    h.set_size(wide);
    steps(&mut h, 4);
    assert!(h.query_by_label_contains("новая запись заменит").is_none(), "реплика своя");
    // Отбор, под который ничего не подходит.
    ed(&mut h).voice.q = "такого текста нет".into();
    steps(&mut h, 3);
    assert!(h.query_by_label("Под эти условия отбора не подходит ни одна реплика.").is_some());
}

/// Низкая панель, как у окна под другими окнами: голоса реплики не ложатся поверх списка.
#[test]
fn a_low_voice_pane_keeps_the_list_and_the_line_apart() {
    let (_t, mut h) = harness();
    steps(&mut h, 3);
    talk(ed(&mut h));
    ed(&mut h).go(fk_app::Mode::Voice);
    let t = std::time::Instant::now();
    while h.query_by_label("Меня зовут Анна").is_none() { assert!(t.elapsed().as_secs() < 20); std::thread::sleep(std::time::Duration::from_millis(10)); steps(&mut h, 1); }
    click(&mut h, "Меня зовут Анна");
    for height in [900.0, 380.0, 300.0, 700.0] {
        h.set_size([1050.0, height].into());
        steps(&mut h, 4);
        let head = h.get_by_label("Озвучено").rect();
        let name = h.get_by_label("Копировать имя").rect();
        assert!(name.top() > head.bottom() + 24.0, "высота {height}: заголовок списка до {}, реплика от {}", head.bottom(), name.top());
        // В совсем низкой панели до кнопок можно докрутить.
        h.get_by_label("● Записать").scroll_to_me();
        steps(&mut h, 12);
        let b = h.get_by_label("● Записать").rect();
        assert!(b.top() > head.bottom() + 24.0 && b.bottom() <= height, "высота {height}: кнопка {b:?}");
    }
}

#[test]
fn a_chest_shows_what_drops_from_it() {
    let (_t, mut h) = harness();
    steps(&mut h, 3);
    let int = |p: &str, v: i64| EOp::Set(p.into(), EVal::Val(Val::Int(v)));
    let form = |p: &str, k: Key| EOp::Set(p.into(), EVal::Form(Some(k)));
    let s = &mut ed(&mut h).s;
    let (a, b) = (s.resolve("AlphaSword").unwrap(), s.resolve("BetaSword").unwrap());
    let l = s.create(*b"LVLI", "UiList").unwrap();
    for (i, (k, lv)) in [(a, 1), (b, 30)].into_iter().enumerate() { s.edit(l, &[EOp::Add("Entries".into()), int(&format!("Entries[{i}].Entry.Level"), lv), form(&format!("Entries[{i}].Entry.Item"), k), int(&format!("Entries[{i}].Entry.Count"), 1)]).unwrap(); }
    s.edit(l, &[int("Flags", 1), int("ChanceNone", 40)]).unwrap();
    let c = s.create(*b"CONT", "UiChest").unwrap();
    s.edit(c, &[EOp::Add("Items".into()), form("Items[0].Item.Item", l), int("Items[0].Item.Count", 2), EOp::Set("Data.Weight".into(), EVal::Val(Val::F32(200.0)))]).unwrap();
    s.edit(a, &[int("Game.Value", 50), EOp::Set("Game.Weight".into(), EVal::Val(Val::F32(9.0)))]).unwrap();
    ed(&mut h).open(c);
    steps(&mut h, 3);
    click(&mut h, "Что выпадет");
    steps(&mut h, 10);
    // На двадцатом уровне доступен один меч: два одинаковых с вероятностью 60%.
    assert!(h.query_by_label("60%").is_some() && h.query_by_label("1,20").is_some() && h.query_by_label("Ничего не выпадет: 40%").is_some());
    assert!(h.query_by_label_contains("в среднем 10.8 и 60 · вмещает 200").is_some(), "два меча с шансом 60%: 1,2 · 9 и 1,2 · 50");
    ed(&mut h).loot.level = 40;
    steps(&mut h, 3);
    assert_eq!(h.query_all_by_label("30%").count(), 2);
    // Меч, другой меч или ничего: за сорок бросков выпадает каждое.
    let mut seen = [false; 3];
    for _ in 0..40 {
        click(&mut h, "Бросить");
        for (n, t) in ["Пример: AlphaSword ×2", "Пример: BetaSword ×2", "Пример: ничего"].iter().enumerate() { seen[n] |= h.query_by_label(t).is_some(); }
    }
    assert_eq!(seen, [true; 3]);
}

/// Настройку движка можно найти, даже если записи для неё ещё нет: в таблице её не видно.
#[test]
fn engine_settings_are_found_when_creating_one() {
    use eframe::egui::{Event, Key as K, Modifiers};
    let (_t, mut h) = harness();
    let have = ed(&mut h).s.create(*b"GMST", "fJumpHeightMin").unwrap();
    ed(&mut h).open(have);
    steps(&mut h, 3);
    let ask = |h: &mut Harness<'static, fk_app::App>, t: &str| {
        h.key_press_modifiers(Modifiers::COMMAND, K::N);
        steps(h, 3);
        h.event(Event::Text(t.into()));
        steps(h, 3);
    };
    ask(&mut h, "LootWeight");
    assert!(h.query_by_label_contains("Настройки движка: 1.").is_some());
    h.get_by_label_contains("fSpecialLootWeighting").click();
    steps(&mut h, 3);
    click(&mut h, "Создать");
    let k = ed(&mut h).s.resolve("fSpecialLootWeighting").unwrap();
    assert_eq!((ed(&mut h).current, ed(&mut h).s.f32_at(k, "Value")), (Some(k), Some(4.0)));
    // Запись уже есть — открывается она.
    ask(&mut h, "JumpHeightMin");
    h.get_by_label("fJumpHeightMin 64").click();
    steps(&mut h, 3);
    assert!(ed(&mut h).current == Some(have) && h.query_by_label("Создать").is_none());
    ask(&mut h, "fNobodyKnowsThis");
    assert!(h.query_by_label("Движок настройки с таким именем не знает").is_some());
}

#[test]
fn spell_lists_ask_for_a_skill() {
    let (_t, mut h) = harness();
    let int = |p: &str, v: i64| EOp::Set(p.into(), EVal::Val(Val::Int(v)));
    let s = &mut ed(&mut h).s;
    let (spells, loot) = (s.create(*b"LVSP", "UiSpells").unwrap(), s.create(*b"LVLI", "UiSpecial").unwrap());
    s.edit(loot, &[int("Flags", 8)]).unwrap();
    ed(&mut h).open(spells);
    steps(&mut h, 3);
    click(&mut h, "Что выпадет");
    steps(&mut h, 10);
    assert!(h.query_by_label("Уровень игрока").is_none() && h.query_all_by_label("Навык магии у NPC").count() > 0);
    ed(&mut h).open(loot);
    steps(&mut h, 10);
    assert!(h.query_all_by_label("Уровень игрока").count() > 0 && h.query_by_label_contains("Особая добыча: уровень игра берёт случайный").is_some());
}

#[test]
fn stale_prices_are_shown_and_recalculated() {
    let (_t, mut h) = harness();
    steps(&mut h, 3);
    let int = |p: &str, v: i64| EOp::Set(p.into(), EVal::Val(Val::Int(v)));
    let real = |p: &str, v: f32| EOp::Set(p.into(), EVal::Val(Val::F32(v)));
    let s = &mut ed(&mut h).s;
    let fire = s.create(*b"MGEF", "UiFire").unwrap();
    s.edit(fire, &[real("Data.BaseCost", 1.2)]).unwrap();
    let k = s.create(*b"SPEL", "UiBolt").unwrap();
    s.edit(k, &[EOp::Add("Effects".into()), EOp::Set("Effects[0].Effect".into(), EVal::Form(Some(fire))), real("Effects[0].Data.Magnitude", 15.0), int("Data.Flags", 0), int("Data.CastType", 1), int("Data.Cost", 4)]).unwrap();
    ed(&mut h).open(k);
    steps(&mut h, 3);
    assert!(h.query_by_label_contains("записано 4, по расчёту 23").is_some());
    click(&mut h, "Пересчитать");
    assert!(h.query_by_label("записанные числа верны").is_some());
    ed(&mut h).s.undo();
    steps(&mut h, 3);
    ed(&mut h).sel = [k].into_iter().collect();
    ed(&mut h).recount();
    settle(&mut h);
    assert!(ed(&mut h).s.auto(k).iter().all(|x| x.have == x.want));
    // Добыча зоны считается в фоне.
    let z = ed(&mut h).s.create(*b"ECZN", "UiZone").unwrap();
    ed(&mut h).open(z);
    steps(&mut h, 3);
    click(&mut h, "Посчитать");
    let t = std::time::Instant::now();
    while h.query_by_label("К этой зоне не отнесена ни одна ячейка.").is_none() { assert!(t.elapsed().as_secs() < 20); std::thread::sleep(std::time::Duration::from_millis(5)); steps(&mut h, 1); }
}

/// Выбрать пункт меню. В его подписи есть и место для клавиши, поэтому ищем по вхождению.
fn menu(h: &mut Harness<'static, fk_app::App>, top: &str, item: &str) {
    click(h, top);
    h.get_by_label_contains(item).click();
    steps(h, 3);
}
/// Протянуть мышью из одного места в другое.
fn drag(h: &mut Harness<'static, fk_app::App>, a: eframe::egui::Pos2, b: eframe::egui::Pos2) {
    use eframe::egui::{Event, Modifiers, PointerButton};
    h.event(Event::PointerMoved(a));
    h.run_steps(1);
    h.event(Event::PointerButton { pos: a, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.run_steps(2);
    for i in 1..=5 { h.event(Event::PointerMoved(a + (b - a) * (i as f32 / 5.0))); h.run_steps(1); }
    h.event(Event::PointerButton { pos: b, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    steps(h, 3);
}
fn at(h: &Harness<'static, fk_app::App>, n: &str) -> eframe::egui::Pos2 {
    h.get_by_label(n).rect().center()
}

#[test]
fn a_perk_tree_is_drawn_and_edited_with_the_mouse() {
    let (_t, mut h) = harness();
    let e = ed(&mut h);
    let skill = e.s.create(*b"AVIF", "UiSkill").unwrap();
    let p: Vec<Key> = ["PerkOne", "PerkTwo", "PerkThree"].iter().map(|n| e.s.create(*b"PERK", n).unwrap()).collect();
    let mut v = vec![];
    for (i, k) in p.iter().enumerate() { fk_core::stars::add(&mut v, *k, [i as f32, i as f32], skill).unwrap(); }
    e.s.set_stars(skill, "дерево", &v).unwrap();
    menu(&mut h, "Игра", "Навыки и перки…");
    h.run_steps(5);
    assert_eq!(ed(&mut h).stars.skill, Some(skill), "навык с деревом открыт сразу");
    let tree = |h: &mut Harness<'static, fk_app::App>| ed(h).s.stars(skill).unwrap();
    // Сдвиг: перк встал на шаг сетки, остальные на месте.
    let (a, b) = (at(&h, "Перк: PerkTwo"), at(&h, "Перк: PerkThree"));
    drag(&mut h, a, eframe::egui::pos2(a.x, b.y));
    let t = tree(&mut h);
    assert_eq!((t[2].at(), t[1].at(), ed(&mut h).stars.cur), ([1.0, 2.0], [0.0, 0.0], Some(2)));
    // Линия от первого ко второму; обратная не проводится: было бы кольцо.
    let (a, b) = (at(&h, "Линия от: PerkOne"), at(&h, "Перк: PerkTwo"));
    drag(&mut h, a, b);
    assert_eq!(tree(&mut h)[1].links, [2]);
    let (a, b) = (at(&h, "Линия от: PerkTwo"), at(&h, "Перк: PerkOne"));
    drag(&mut h, a, b);
    assert!(tree(&mut h)[2].links.is_empty() && failed(&mut h));
    // Линия сама ничего не требует: предложенное условие ложится в перк.
    click(&mut h, "Перк: PerkTwo");
    click(&mut h, "Потребовать «PerkOne»");
    assert_eq!(ed(&mut h).s.perk_needs(p[1]), [fk_core::stars::Need::Perk(p[0])]);
    // Новый перк встаёт над выбранным и соединяется с ним.
    click(&mut h, "+ Новый перк…");
    h.get_by_label("EditorID").type_text("PerkFour");
    h.run_steps(2);
    click(&mut h, "Создать");
    let t = tree(&mut h);
    let four = ed(&mut h).s.resolve("PerkFour").unwrap();
    assert_eq!((t[4].perk, t[4].at(), t[2].links.clone()), (Some(four), [1.0, 3.0], vec![4]));
    click(&mut h, "Перк: PerkTwo");
    // Другой перк в том же узле: место и линии прежние.
    let was = tree(&mut h)[2].clone();
    let other = ed(&mut h).s.create(*b"PERK", "PerkSpare").unwrap();
    steps(&mut h, 2);
    click(&mut h, "Другой перк…");
    // Окно выбора встаёт на место не с первого кадра.
    steps(&mut h, 5);
    h.query_all_by_label_contains("PerkSpare").last().unwrap().click();
    steps(&mut h, 2);
    click(&mut h, "Выбрать");
    let now = tree(&mut h)[2].clone();
    assert_eq!(now, fk_core::stars::Star { perk: Some(other), ..was });
    ed(&mut h).s.undo();
    steps(&mut h, 2);
    click(&mut h, "Навык: UiSkill");
    assert!(ed(&mut h).picker.as_ref().is_some_and(|p| p.sigs == [*b"AVIF"]));
    click(&mut h, "Отмена");
    ed(&mut h).s.undo();
    steps(&mut h, 2);
    click(&mut h, "Убрать из дерева");
    let t = tree(&mut h);
    assert!(t.len() == 4 && t[1].links.is_empty());
    for _ in 0..8 { ed(&mut h).s.undo(); }
    h.run_steps(3);
}

#[test]
fn idles_are_ordered_by_dragging() {
    let (_t, mut h) = harness();
    let e = ed(&mut h);
    let act = e.s.create(*b"AACT", "UiAction").unwrap();
    let mut last = None;
    let v: Vec<Key> = ["IdleA", "IdleB", "IdleC"].iter().map(|n| { let k = e.s.sprout(*b"IDLE", n, Some(act), last).unwrap(); last = Some(k); k }).collect();
    menu(&mut h, "Игра", "Анимации…");
    h.run_steps(5);
    let line = |h: &mut Harness<'static, fk_app::App>, up: Key| ed(h).s.grove(*b"IDLE").of(Some(up)).to_vec();
    // Второй щелчок по выбранной ветви раскрывает её.
    click(&mut h, "Ветвь: UiAction");
    click(&mut h, "Ветвь: UiAction");
    let c = h.get_by_label("Ветвь: IdleC").rect();
    let a = h.get_by_label("Ветвь: IdleA").rect();
    drag(&mut h, c.center(), a.center_top() + eframe::egui::vec2(0.0, 2.0));
    assert_eq!(line(&mut h, act), [v[2], v[0], v[1]]);
    // Копия встаёт сразу за оригиналом, и порядок остаётся ясным.
    click(&mut h, "Ветвь: IdleA");
    click(&mut h, "Дублировать");
    let twin = ed(&mut h).s.resolve("IdleACopy01").unwrap();
    assert_eq!((line(&mut h, act), ed(&mut h).s.grove(*b"IDLE").odd.len()), (vec![v[2], v[0], twin, v[1]], 0));
    ed(&mut h).s.undo();
    steps(&mut h, 2);
    // На середину строки — внутрь неё.
    let (b, a) = (at(&h, "Ветвь: IdleB"), at(&h, "Ветвь: IdleA"));
    drag(&mut h, b, a);
    assert_eq!((line(&mut h, act), line(&mut h, v[0])), (vec![v[2], v[0]], vec![v[1]]));
    click(&mut h, "Ветвь: IdleA");
    click(&mut h, "▲");
    assert_eq!(line(&mut h, act), [v[0], v[2]]);
    click(&mut h, "По порядку (Sequence)");
    click(&mut h, "Повторять бесконечно");
    assert_eq!((ed(&mut h).s.int_at(v[0], "DataUnused.Flags"), ed(&mut h).s.int_at(v[0], "DataUnused.LoopingSecondsBoth255Forever.Max")), (Some(2), Some(255)));
    click(&mut h, "+ Рядом…");
    h.get_by_label("EditorID").type_text("IdleNew");
    h.run_steps(2);
    click(&mut h, "Создать");
    let n = ed(&mut h).s.resolve("IdleNew").unwrap();
    assert_eq!((line(&mut h, act), ed(&mut h).boughs.cur), (vec![v[0], n, v[2]], Some(n)));
    // Пути камеры — то же окно, но со списком кадров.
    let cam = ed(&mut h).s.create(*b"CAMS", "UiShot").unwrap();
    let path = ed(&mut h).s.sprout(*b"CPTH", "UiPath", None, None).unwrap();
    ed(&mut h).s.edit(path, &[EOp::Add("CameraShots".into()), EOp::Set("CameraShots[0]".into(), EVal::Form(Some(cam)))]).unwrap();
    ed(&mut h).open_boughs(*b"CPTH", Some(path));
    h.run_steps(5);
    click(&mut h, "Нужны кадры камеры");
    click(&mut h, "По списку кадров");
    assert_eq!(ed(&mut h).s.int_at(path, "CameraZoom"), Some(130));
    click(&mut h, "Убрать кадр: UiShot");
    assert_eq!(ed(&mut h).s.form_of(path, "CameraShots[0]"), None);
}

#[test]
fn a_default_object_is_chosen_from_the_table() {
    let (_t, mut h) = harness();
    let e = ed(&mut h);
    e.s.create(*b"DOBJ", "UiDefaults").unwrap();
    let coin = e.s.create(*b"MISC", "UiCoin").unwrap();
    menu(&mut h, "Игра", "Объекты по умолчанию…");
    ed(&mut h).basics.find = "gold".into();
    h.run_steps(5);
    click(&mut h, "Выбрать: Gold");
    ed(&mut h).picker.as_mut().unwrap().q = "UiCoin".into();
    h.run_steps(3);
    h.key_press(eframe::egui::Key::Enter);
    h.run_steps(5);
    let gold = |h: &mut Harness<'static, fk_app::App>| ed(h).s.basics().into_iter().find(|b| b.title == "Gold").unwrap().key;
    assert_eq!(gold(&mut h), Some(coin));
    click(&mut h, "Убрать: Gold");
    assert_eq!(gold(&mut h), None);
}

#[test]
fn a_screen_effect_is_edited_on_the_timeline() {
    let (_t, mut h) = harness();
    let k = ed(&mut h).s.create(*b"IMAD", "UiFlash").unwrap();
    menu(&mut h, "Игра", "Эффекты экрана…");
    h.run_steps(5);
    assert_eq!(ed(&mut h).screens.cur, Some(k));
    let lane = |h: &mut Harness<'static, fk_app::App>, i: usize| ed(h).s.show(k).unwrap().lanes[i].clone();
    // Двойной щелчок по дорожке ставит ключ, и он сразу выбран.
    let r = h.get_by_label("Дорожка: Размытие").rect();
    let p = r.left_center() + eframe::egui::vec2(r.width() * 0.25, 0.0);
    double(&mut h, p);
    let l = lane(&mut h, fk_core::screen::BLUR);
    assert!(l.len() == 3 && (l[1].0 - 0.25).abs() < 0.01, "{l:?}");
    assert_eq!(ed(&mut h).screens.pick, Some((fk_core::screen::BLUR, 1)));
    // Ключ тянется, но соседа не перескакивает.
    let a = at(&h, "Ключ 2: Размытие");
    drag(&mut h, a, eframe::egui::pos2(r.left() + r.width() * 0.5, a.y));
    assert!((lane(&mut h, fk_core::screen::BLUR)[1].0 - 0.5).abs() < 0.01);
    let a = at(&h, "Ключ 2: Размытие");
    drag(&mut h, a, eframe::egui::pos2(r.right() + 40.0, a.y));
    let l = lane(&mut h, fk_core::screen::BLUR);
    assert!(l[1].0 < 1.0 && l[2].0 == 1.0, "{l:?}");
    click(&mut h, "Убрать ключ");
    assert_eq!(lane(&mut h, fk_core::screen::BLUR).len(), 2);
    click(&mut h, "Меняется со временем");
    assert!(!ed(&mut h).s.show(k).unwrap().moves);
    click(&mut h, "Меняется со временем");
    click(&mut h, "Показать эффект");
    h.run_steps(4);
    assert!(ed(&mut h).screens.time > 0.0 && ed(&mut h).screens.play);
}
/// Двойной щелчок в точке: два нажатия без пауз между ними.
fn double(h: &mut Harness<'static, fk_app::App>, p: eframe::egui::Pos2) {
    use eframe::egui::{Event, Modifiers, PointerButton};
    // Кадр пробы длится четверть секунды, а каждое нажатие идёт в своём кадре: обычного срока двойному щелчку не хватает.
    h.ctx.options_mut(|o| o.input_options.max_double_click_delay = 2.0);
    h.event(Event::PointerMoved(p));
    // Пауза после прошлого щелчка: иначе egui сочтёт их тройным.
    h.run_steps(18);
    for pressed in [true, false, true, false] { h.event(Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }); }
    steps(h, 3);
}

#[test]
fn weather_colours_are_copied_and_clouds_switched() {
    let (_t, mut h) = harness();
    let k = ed(&mut h).s.create(*b"WTHR", "UiWeather").unwrap();
    menu(&mut h, "Игра", "Погода…");
    h.run_steps(5);
    let color = |h: &mut Harness<'static, fk_app::App>, p: &str| { let (_, d) = ed(h).s.decode_winner(k).unwrap(); match fk_core::tree::find(&d.nodes, p).unwrap_or_else(|| panic!("нет {p}")).val() { Some(Val::Bytes(b)) => b.clone(), x => panic!("{x:?}") } };
    ed(&mut h).s.edit(k, &[EOp::Set("WeatherColors.SkyUpper.Day".into(), EVal::Val(Val::Bytes(vec![10, 20, 30, 0])))]).unwrap();
    h.run_steps(3);
    let right = |h: &mut Harness<'static, fk_app::App>, n: &str| { h.get_by_label(n).click_secondary(); steps(h, 3); };
    right(&mut h, "Небо: верх: День");
    click(&mut h, "Повторить на всю строку");
    assert_eq!((color(&mut h, "WeatherColors.SkyUpper.Sunrise"), color(&mut h, "WeatherColors.SkyUpper.Night")), (vec![10, 20, 30, 0], vec![10, 20, 30, 0]));
    right(&mut h, "Небо: верх: Ночь");
    click(&mut h, "Скопировать строку");
    right(&mut h, "Горизонт: День");
    click(&mut h, "Вставить строку");
    assert_eq!(color(&mut h, "WeatherColors.Horizon.Sunset"), vec![10, 20, 30, 0]);
    // Новая погода: облака выключены и стоят на месте.
    ed(&mut h).skies.page = fk_app::skies::Page::Clouds;
    h.run_steps(3);
    let int = |h: &mut Harness<'static, fk_app::App>, p: &str| ed(h).s.int_at(k, p);
    assert_eq!((int(&mut h, "DisabledCloudLayers"), int(&mut h, "XSpeeds[0]"), int(&mut h, "YSpeeds[31]")), (Some(0xFFFF_FFFF), Some(127), Some(127)));
    click(&mut h, "Слой облаков 0");
    assert_eq!(int(&mut h, "DisabledCloudLayers"), Some(0xFFFF_FFFE));
    h.get_by_label("Текстура слоя 0").click();
    h.run_steps(2);
    h.get_by_label("Текстура слоя 0").type_text("sky\\clouds.dds");
    h.run_steps(2);
    h.key_press(eframe::egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(ed(&mut h).s.weather(k).unwrap().layers(), [(0, "sky\\clouds.dds".to_string())]);
    ed(&mut h).skies.page = fk_app::skies::Page::Sides;
    h.run_steps(3);
    ed(&mut h).s.edit(k, &[EOp::Set("WeatherColors.Ambient.Day".into(), EVal::Val(Val::Bytes(vec![90, 80, 70, 0])))]).unwrap();
    h.run_steps(3);
    click(&mut h, "Взять из рассеянного света");
    assert_eq!(color(&mut h, "DirectionalAmbientLightingColors.Day.Directional.Z2"), vec![90, 80, 70, 0]);
    for p in [fk_app::skies::Page::Air, fk_app::skies::Page::Colors] { ed(&mut h).skies.page = p; steps(&mut h, 3); }
}

#[test]
fn records_without_a_model_are_shown_too() {
    use fk_app::flat::Flat;
    let (_t, mut h) = harness();
    let calls: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
    let c = calls.clone();
    ed(&mut h).preview.start = Some(Box::new(move || Ok(Box::new(Fake(c)))));
    let text = |t: &str| EVal::Val(Val::Str(t.into()));
    let f = |x: f32| EVal::Val(Val::F32(x));
    let wait = |h: &mut Harness<'static, fk_app::App>, n: &str| {
        let t = std::time::Instant::now();
        while h.query_by_label(n).is_none() {
            steps(h, 1);
            assert!(t.elapsed().as_secs() < 20, "нет «{n}»");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    // Блик: источник света двигается мышью, потерянная текстура названа.
    let e = ed(&mut h);
    let lens = e.s.create(*b"LENS", "UiLens").unwrap();
    e.s.edit(lens, &[EOp::Add("LensFlareSprites".into()), EOp::Add("LensFlareSprites".into())]).unwrap();
    e.s.edit(lens, &[EOp::Set("LensFlareSprites[0].Texture".into(), text("ring.dds")), EOp::Set("LensFlareSprites[1].Texture".into(), text("lost_x.dds"))]).unwrap();
    for i in 0..2 { e.s.edit(lens, &[EOp::Set(format!("LensFlareSprites[{i}].LensFlareData.Width"), f(0.2)), EOp::Set(format!("LensFlareSprites[{i}].LensFlareData.Height"), f(0.2)), EOp::Set(format!("LensFlareSprites[{i}].LensFlareData.Opacity"), f(1.0))]).unwrap(); }
    e.open(lens);
    wait(&mut h, "нет файлов: 1");
    assert!(matches!(&ed(&mut h).preview.flat, Some(Flat::Lens(v)) if v.len() == 2 && v[0].size == [0.2; 2]));
    let r = h.get_by_label("Просмотр записи").rect();
    let (a, b) = (r.center(), r.left_top() + r.size() * 0.75);
    drag(&mut h, a, b);
    let s = ed(&mut h).preview.sun;
    assert!((s[0] - 0.75).abs() < 0.02 && (s[1] - 0.75).abs() < 0.02, "{s:?}");
    // Осадки идут сами по кнопке.
    let rain = ed(&mut h).s.create(*b"SPGD", "UiRain").unwrap();
    ed(&mut h).open(rain);
    wait(&mut h, "Сначала");
    // Размера области у новой записи нет, как и у старых записей игры: частицы не должны закрыть всё окно.
    assert!(matches!(&ed(&mut h).preview.flat, Some(Flat::Storm(s)) if s.tiles == [1, 1] && s.area == 740.0));
    ed(&mut h).preview.play = true;
    h.run_steps(3);
    assert!(ed(&mut h).preview.time > 0.0);
    click(&mut h, "Стоп");
    // Набор текстур, шейдер эффекта, вода, Image Space.
    let set = ed(&mut h).s.create(*b"TXST", "UiSet").unwrap();
    ed(&mut h).s.edit(set, &[EOp::Set("Diffuse".into(), text("a.dds")), EOp::Set("NormalGloss".into(), text("a_n.dds"))]).unwrap();
    ed(&mut h).open(set);
    wait(&mut h, "текстуры набора");
    assert!(matches!(&ed(&mut h).preview.flat, Some(Flat::Sheet(v)) if v.len() == 2));
    let shader = ed(&mut h).s.create(*b"EFSH", "UiShader").unwrap();
    ed(&mut h).open(shader);
    wait(&mut h, "заливка и край по времени на пробной фигуре · частицы и прорехи не показаны");
    let water = ed(&mut h).s.create(*b"WATR", "UiWater").unwrap();
    ed(&mut h).open(water);
    let t = std::time::Instant::now();
    while !calls.lock().unwrap().iter().any(|c| c.starts_with("water ")) { steps(&mut h, 1); assert!(t.elapsed().as_secs() < 20); }
    assert!(ed(&mut h).preview.flat.is_none());
    let look = ed(&mut h).s.create(*b"IMGS", "UiLook").unwrap();
    ed(&mut h).open(look);
    wait(&mut h, "Как меняет картинку");
}

/// Поле с числом не правит запись одним своим показом. В игре есть перки со сдвигом 3,16, а egui подрезает число до пределов поля.
#[test]
fn looking_at_a_record_does_not_change_it() {
    let (_t, mut h) = harness();
    let e = ed(&mut h);
    let skill = e.s.create(*b"AVIF", "UiFar").unwrap();
    let perk = e.s.create(*b"PERK", "FarPerk").unwrap();
    let mut v = vec![];
    fk_core::stars::add(&mut v, perk, [0.0, 0.0], skill).unwrap();
    (v[1].grid, v[1].shift) = ([1, 4], [-3.16, 2.2]);
    v[0].need = 0x4C55_4600;
    e.s.set_stars(skill, "дерево", &v).unwrap();
    let f = |x: f32| EVal::Val(Val::F32(x));
    let sky = e.s.create(*b"WTHR", "UiThick").unwrap();
    e.s.edit(sky, &[EOp::Set("CloudAlphas[0].Day".into(), f(1.5))]).unwrap();
    let flash = e.s.create(*b"IMAD", "UiStrong").unwrap();
    e.s.set_lane(flash, fk_core::screen::FADE, &[(0.0, [1.0, 1.0, 1.0, 2.0]), (1.0, [0.0; 4])]).unwrap();
    let was = e.s.revision;
    let same = |h: &mut Harness<'static, fk_app::App>, what: &str| { let e = ed(h); assert!(e.s.revision == was && e.msg.as_ref().is_none_or(|m| !m.1), "{what}: запись изменилась от показа, {:?}", e.msg) };

    menu(&mut h, "Игра", "Навыки и перки…");
    h.run_steps(4);
    click(&mut h, "Перк: FarPerk");
    h.run_steps(4);
    assert_eq!(ed(&mut h).stars.cur, Some(1));
    same(&mut h, "дерево перков");
    assert!(h.query_by_label("Нужен предыдущий перк").is_some());
    // У корня предыдущего нет, и мусор в его поле не трогается.
    ed(&mut h).stars.cur = Some(0);
    h.run_steps(3);
    assert!(h.query_by_label("Нужен предыдущий перк").is_none());
    same(&mut h, "корень");
    ed(&mut h).stars.open = false;

    menu(&mut h, "Игра", "Погода…");
    ed(&mut h).skies.page = fk_app::skies::Page::Clouds;
    h.run_steps(4);
    assert!(h.query_by_label("Непрозрачность 0: День").is_some());
    same(&mut h, "погода");
    ed(&mut h).skies.open = false;

    menu(&mut h, "Игра", "Эффекты экрана…");
    ed(&mut h).screens.cur = Some(flash);
    ed(&mut h).screens.pick = Some((fk_core::screen::FADE, 0));
    h.run_steps(4);
    assert!(h.query_by_label("Сила цвета").is_some());
    same(&mut h, "эффект экрана");
}

/// Квадратиков вместо букв и значков нет: ни в наших текстах, ни в окошке выбора цвета самого egui.
#[test]
fn every_letter_and_icon_has_a_glyph() {
    use eframe::egui::{FontFamily, FontId};
    let (_t, mut h) = harness();
    h.run_steps(2);
    let mut all: Vec<char> = include_str!("../../fk-lang/en.txt").chars().chain("📋◀▶↺↶✕●■⚠→←↑↓".chars()).filter(|c| !c.is_control()).collect();
    all.sort_unstable();
    all.dedup();
    for f in [FontFamily::Proportional, FontFamily::Monospace] {
        let lost: String = h.ctx.fonts_mut(|x| all.iter().filter(|c| !x.has_glyph(&FontId::new(14.0, f.clone()), **c)).collect());
        assert!(lost.is_empty(), "{f:?}: {lost}");
    }
    // Окошко выбора цвета открывается: в тестах потерянный значок роняет программу.
    let k = ed(&mut h).s.create(*b"WTHR", "UiSky").unwrap();
    menu(&mut h, "Игра", "Погода…");
    ed(&mut h).skies.cur = Some(k);
    h.run_steps(4);
    click(&mut h, "Небо: верх: День");
    h.run_steps(3);
    h.get_by_label("📋");
}

/// Своя клавиша для подсказок в скрипте действует, прежняя — нет; подсказки у стрелок истории называют назначенные клавиши.
#[test]
fn changed_keys_reach_the_script_and_the_record() {
    use eframe::egui::{Key as K, Modifiers};
    use fk_app::drive::Style;
    use fk_app::keys::{Chord, Cmd};
    isolate();
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("Source").join("Scripts");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Mine.psc"), "ScriptName Mine\n\nFunction Go()\n\t\nEndFunction\nFunction Gone()\nEndFunction\n").unwrap();
    let mut s = Session::load(t.path(), &[], ActiveSpec::New { name: "Code.esp".into(), light: false, version: 1.7 }, "russian").unwrap();
    let v: Vec<Key> = ["One", "Two", "Three"].iter().map(|n| s.create(*b"KYWD", n).unwrap()).collect();
    let mut app = fk_app::App::new(Some(t.path().display().to_string()), None, None);
    app.screen = Screen::Edit(Box::new(editor(s)));
    let mut h = Harness::builder().with_size([1500.0, 900.0]).with_accessibility_check(false).build_ui_state(|ui, a: &mut fk_app::App| a.draw(ui), app);
    let style = ed(&mut h).world.handling.keys;
    assert!(matches!(style, Style::Modern | Style::Ck));
    ed(&mut h).keymap = Default::default();
    ed(&mut h).open_script("Mine", Some(4));
    steps(&mut h, 4);
    h.get_by_label("Код Papyrus").type_text("Go");
    steps(&mut h, 3);
    let ask = |h: &mut Harness<'static, fk_app::App>, k: K| {
        // Esc закрывает список, а курсор остаётся в поле: можно сразу печатать дальше или просить подсказку снова.
        if ed(h).code.assist.open { h.key_press(K::Escape); steps(h, 2) }
        assert!(!ed(h).code.assist.open);
        h.key_press_modifiers(Modifiers::COMMAND, k); steps(h, 3);
        ed(h).code.assist.open
    };
    assert!(ask(&mut h, K::Space), "обычная клавиша открывает список");
    for (c, k) in [(Cmd::Suggest, "Ctrl+J"), (Cmd::Back, "Alt+B"), (Cmd::Forward, "Alt+N")] { ed(&mut h).keymap.set(style, c, Chord::parse(k)); }
    assert!(!ask(&mut h, K::Space), "прежняя клавиша не действует");
    assert!(ask(&mut h, K::J), "новая открывает список");
    h.key_press(K::Escape);
    steps(&mut h, 2);
    // Посередине истории действуют обе стрелки.
    for k in v { ed(&mut h).open(k); steps(&mut h, 2); }
    ed(&mut h).show_pane(fk_app::Pane::Record);
    steps(&mut h, 2);
    click(&mut h, "◀");
    for (b, want) in [("◀", "Назад по истории (Alt+B)"), ("▶", "Вперёд по истории (Alt+N)")] {
        h.get_by_label(b).hover();
        h.run_steps(8);
        assert!(h.query_all_by_label_contains(want).next().is_some(), "у «{b}» нет подсказки «{want}»");
    }
}

/// У 13 из 20 деревьев игры в месте корня лежит мусор вроде 1 291 848 012: дерево всё равно должно быть видно целиком.
#[test]
fn a_tree_is_seen_even_if_its_root_is_far_away() {
    let (_t, mut h) = harness();
    let e = ed(&mut h);
    let skill = e.s.create(*b"AVIF", "UiAlchemy").unwrap();
    let mut v = vec![];
    // Дерево размером с те, что бывают в модах: 39 узлов.
    for i in 0..38u32 {
        let k = e.s.create(*b"PERK", &format!("Leaf{i:02}")).unwrap();
        fk_core::stars::add(&mut v, k, [(i % 6) as f32, (i / 6) as f32], skill).unwrap();
        if i > 0 { fk_core::stars::link(&mut v, i, i + 1, true).unwrap() }
    }
    v[0].grid = [1_291_848_012, 1_936_421_473];
    e.s.set_stars(skill, "дерево", &v).unwrap();
    menu(&mut h, "Игра", "Навыки и перки…");
    h.run_steps(5);
    let all: Vec<eframe::egui::Rect> = (0..38).map(|i| h.get_by_label(&format!("Перк: Leaf{i:02}")).rect()).collect();
    assert!(all.iter().all(|r| r.width() > 5.0 && r.center().y > 60.0 && r.center().x > 180.0 && r.center().x < 1500.0 && r.center().y < 900.0), "{all:?}");
    assert!((all[1].center() - all[0].center()).length() > 20.0 && (all[6].center() - all[0].center()).length() > 20.0, "перки не слиплись");
    // Корень нарисован под первым перком, и сдвинуть его нельзя: в игре его не видно.
    let root = h.get_by_label("Перк: корень").rect().center();
    assert!((root.x - all[0].center().x).abs() < 2.0 && root.y > all[0].center().y);
    drag(&mut h, root, root + eframe::egui::vec2(60.0, -40.0));
    assert_eq!(ed(&mut h).s.stars(skill).unwrap(), v, "мусор корня остался как был");
    // Новый перк от корня встаёт у дерева, а не за миллиард клеток от него.
    ed(&mut h).stars.cur = Some(0);
    h.run_steps(3);
    assert!(h.query_by_label("Столбец").is_none(), "места у корня нет");
    click(&mut h, "+ Новый перк…");
    h.get_by_label("EditorID").type_text("LeafNew");
    h.run_steps(2);
    click(&mut h, "Создать");
    let t = ed(&mut h).s.stars(skill).unwrap();
    let at = t.last().unwrap().at();
    assert!(t.len() == 40 && at.iter().all(|x| (-1.0..12.0).contains(x)), "{at:?}");
}

/// Кадр камеры: галочка ставит вид на путь камеры, время ведёт её по нему, взгляд всё время на человеке. Запись не меняется.
#[test]
fn a_camera_shot_is_seen_from_the_camera() {
    let (_t, mut h) = harness();
    ed(&mut h).preview.start = Some(Box::new(move || Ok(Box::new(Fake(Default::default())))));
    let k = ed(&mut h).s.create(*b"CAMS", "Shot").unwrap();
    ed(&mut h).s.edit(k, &[EOp::Add("Model".into()), EOp::Set("Model".into(), EVal::Val(Val::Str("cam.nif".into())))]).unwrap();
    ed(&mut h).open(k);
    let rev = ed(&mut h).s.revision;
    let wait = |h: &mut Harness<'static, fk_app::App>, f: &dyn Fn(&mut Editor) -> bool| {
        let t = std::time::Instant::now();
        while !f(ed(h)) { steps(h, 1); assert!(t.elapsed().as_secs() < 20, "просмотр не ответил"); std::thread::sleep(std::time::Duration::from_millis(4)) }
        steps(h, 2);
    };
    wait(&mut h, &|e| matches!(&e.preview.info, Some(Ok(i)) if i.way.is_some()) && e.preview.cam.is_some());
    assert_eq!(ed(&mut h).preview.cam.unwrap().distance, 10.0, "сначала вид на путь со стороны");
    click(&mut h, "Из самой камеры");
    wait(&mut h, &|e| e.preview.time > 0.2);
    ed(&mut h).preview.play = false;
    let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 0.5);
    for (time, at) in [(0.0, [0.0, -200.0, 90.0]), (1.0, [100.0, -100.0, 90.0]), (2.0, [200.0, 0.0, 90.0])] {
        ed(&mut h).preview.time = time;
        steps(&mut h, 2);
        let c = ed(&mut h).preview.cam.unwrap();
        assert!(near(c.eye(), at) && c.target == [0.0, 0.0, 90.0], "{time}: {:?}", c.eye());
    }
    click(&mut h, "Из самой камеры");
    wait(&mut h, &|e| e.preview.cam.is_some_and(|c| c.distance == 10.0));
    assert_eq!(ed(&mut h).s.revision, rev);
}

/// Меню «⋮» у элемента списка: порядок, копия, вставка в другую запись. В CK это правая кнопка в списке условий.
#[test]
fn list_items_have_a_menu() {
    let (_t, mut h) = harness();
    steps(&mut h, 2);
    let e = ed(&mut h);
    let words: Vec<Key> = ["WordA", "WordB", "WordC"].iter().map(|n| e.s.create(*b"KYWD", n).unwrap()).collect();
    let (a, b) = (e.s.resolve("AlphaSword").unwrap(), e.s.resolve("BetaSword").unwrap());
    for w in &words { e.s.bulk_list(&[a], "Keywords", *w, true).unwrap(); }
    let of = |h: &mut Harness<'static, fk_app::App>, k: Key| -> Vec<String> {
        let e = ed(h);
        let (p, d) = e.s.decode_winner(k).unwrap();
        fk_core::tree::find(&d.nodes, "Keywords").map_or(vec![], |n| n.children.iter().filter_map(|c| if let Some(Val::Form(f)) = c.val() { e.s.global(p, *f).map(|k| e.s.row(k).unwrap().edid.to_string()) } else { None }).collect())
    };
    ed(&mut h).open(a);
    steps(&mut h, 3);
    click(&mut h, "Действия с элементом 1");
    click(&mut h, "В конец");
    assert_eq!(of(&mut h, a), ["WordB", "WordC", "WordA"]);
    click(&mut h, "Действия с элементом 3");
    click(&mut h, "Выше");
    assert_eq!(of(&mut h, a), ["WordB", "WordA", "WordC"]);
    click(&mut h, "Действия с элементом 1");
    click(&mut h, "Копировать весь список (3)");
    assert_eq!(ed(&mut h).clips.len(), 3);
    ed(&mut h).open(b);
    let kw = ed(&mut h).s.resolve("UiKeyword").unwrap();
    ed(&mut h).s.bulk_list(&[b], "Keywords", kw, true).unwrap();
    steps(&mut h, 3);
    click(&mut h, "Вставить (3)");
    assert_eq!(of(&mut h, b), ["UiKeyword", "WordB", "WordA", "WordC"]);
    ed(&mut h).s.undo();
    assert_eq!(of(&mut h, b), ["UiKeyword"], "вставка отменяется одним разом");
    // Несколько записей сразу из окна выбора.
    let n = words.clone();
    let mut p = fk_app::Picker::new(fk_app::Target::List(b, "Keywords".into(), 1, String::new()), &[*b"KYWD"]);
    p.more = n;
    ed(&mut h).picker = Some(p);
    steps(&mut h, 3);
    click(&mut h, "Добавить отмеченные (3)");
    assert_eq!(of(&mut h, b), ["UiKeyword", "WordA", "WordB", "WordC"]);
}

/// Пустой раздел, а за ним длинный: список открывается с начала. Предложенное имя выделено, и набранное его заменяет.
#[test]
fn lists_open_at_the_top_and_suggested_names_are_replaced() {
    let (_t, mut h) = harness();
    for i in 0..200 { ed(&mut h).s.create(*b"MISC", &format!("Thing{i:03}")).unwrap(); }
    steps(&mut h, 2);
    let armor = h.query_all_by_label_contains("Броня").next().unwrap();
    armor.click();
    // Список считается в фоне, до готовности на экране остаётся прежний.
    let wait = |h: &mut Harness<'static, fk_app::App>, what: &str, f: &dyn Fn(&mut Harness<'static, fk_app::App>) -> bool| {
        let t = std::time::Instant::now();
        while !f(h) { assert!(t.elapsed().as_secs() < 20, "не дождались: {what}"); std::thread::sleep(std::time::Duration::from_millis(5)); steps(h, 1); }
    };
    wait(&mut h, "пустой раздел", &|h| ed(h).view.is_empty());
    h.query_all_by_label_contains("Разное").next().unwrap().click();
    wait(&mut h, "длинный раздел", &|h| ed(h).view.len() == 200);
    steps(&mut h, 20);
    assert!(h.query_by_label("Thing000").is_some() && h.query_by_label("Thing199").is_none());

    // Имя квеста набрано, следом открыто окно ветки: курсор не должен остаться в середине нового имени.
    click(&mut h, "Квест");
    click(&mut h, "+ Квест");
    h.input_mut().events.push(egui::Event::Text("UiQuest".into()));
    steps(&mut h, 2);
    h.key_press(egui::Key::Enter);
    steps(&mut h, 3);
    let q = ed(&mut h).s.resolve("UiQuest").unwrap();
    click(&mut h, "Диалоги (0)");
    click(&mut h, "+ Ветка");
    h.input_mut().events.push(egui::Event::Text("UiTalk".into()));
    steps(&mut h, 2);
    h.key_press(egui::Key::Enter);
    steps(&mut h, 3);
    let e = ed(&mut h);
    assert!(e.s.resolve("UiTalk").is_ok(), "{:?}", e.s.rows.iter().filter(|r| r.sig == *b"DLBR").map(|r| r.edid.to_string()).collect::<Vec<_>>());
    let _ = q;
}

/// Выбрали модель: CK сразу пишет список её текстур и границы, если их ещё нет.
#[test]
fn choosing_a_model_fills_what_ck_fills() {
    let (t, mut h) = harness();
    let dir = t.path().join("Meshes/My");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Slab.nif"), head::slab()).unwrap();
    steps(&mut h, 2);
    let k = ed(&mut h).s.create(*b"MISC", "UiSlab").unwrap();
    ed(&mut h).s.edit(k, &[EOp::Add("Model".into())]).unwrap();
    ed(&mut h).open(k);
    ed(&mut h).choose_file(k, "Model", "");
    let t0 = std::time::Instant::now();
    while h.query_by_label("my\\slab.nif").is_none() { assert!(t0.elapsed().as_secs() < 20); std::thread::sleep(std::time::Duration::from_millis(5)); steps(&mut h, 1); }
    click(&mut h, "my\\slab.nif");
    click(&mut h, "Выбрать");
    let e = ed(&mut h);
    let (_, d) = e.s.decode_winner(k).unwrap();
    let val = |p: &str| fk_core::tree::find(&d.nodes, p).unwrap().val().cloned();
    assert_eq!(val("Model"), Some(Val::Str("my\\slab.nif".into())));
    assert!(matches!(val("ModelInfo"), Some(Val::Bytes(b)) if fk_model::modt::Info::read(&b).is_some_and(|i| !i.textures.is_empty())));
    let b = fk_model::modt::bounds(&head::slab()).unwrap().unwrap();
    for (i, x) in ["X", "Y", "Z"].iter().enumerate() { for n in 0..2 { assert_eq!(val(&format!("Bounds.{x}{}", n + 1)), Some(Val::Int(b[n][i] as i64))) } }
    assert!(b[1][0] != 0);
    e.s.undo().unwrap();
    let (_, d) = e.s.decode_winner(k).unwrap();
    assert_eq!(fk_core::tree::find(&d.nodes, "Bounds.X2").unwrap().val(), Some(&Val::Int(0)), "отмена одна на всё");
    // То же, если путь набрать в поле: данные появляются, когда из поля вышли, а отмена всё равно одна.
    let field = |h: &mut Harness<'static, fk_app::App>, p: &str| fk_core::tree::find(&ed(h).s.decode_winner(k).unwrap().1.nodes, p).unwrap().val().cloned();
    ed(&mut h).files.forget();
    steps(&mut h, 2);
    // Так же подписан и заголовок поля.
    use egui_kittest::kittest::NodeT;
    let input = |h: &Harness<'static, fk_app::App>| h.query_all_by_label("Модель").find(|n| n.accesskit_node().role() == eframe::egui::accesskit::Role::TextInput).unwrap().rect().center();
    let p = input(&h);
    drag(&mut h, p, p);
    h.event(eframe::egui::Event::Text("My/Slab.nif".into()));
    steps(&mut h, 2);
    assert_eq!((field(&mut h, "Model"), field(&mut h, "Bounds.X2")), (Some(Val::Str("My/Slab.nif".into())), Some(Val::Int(0))), "пока печатают, ничего не заполняется");
    h.key_press(eframe::egui::Key::Enter);
    let t0 = std::time::Instant::now();
    while field(&mut h, "Bounds.X2") == Some(Val::Int(0)) { assert!(t0.elapsed().as_secs() < 20, "габариты не появились"); std::thread::sleep(std::time::Duration::from_millis(5)); steps(&mut h, 1); }
    assert!(matches!(field(&mut h, "ModelInfo"), Some(Val::Bytes(b)) if !b.is_empty()));
    ed(&mut h).s.undo().unwrap();
    assert_eq!((field(&mut h, "Model"), field(&mut h, "Bounds.X2")), (Some(Val::Str(String::new())), Some(Val::Int(0))), "отмена убирает и путь, и заполненное");
}

/// Кнопка «…» у пути: список файлов папки Data, картинка рядом, в поле — путь от папки текстур.
#[test]
fn a_file_is_chosen_from_the_data_folder() {
    let (t, mut h) = harness();
    let dir = t.path().join("Textures/Icons");
    std::fs::create_dir_all(&dir).unwrap();
    for (n, c) in [("Red.dds", [200, 10, 10, 255]), ("Blue.dds", [10, 10, 200, 255])] { std::fs::write(dir.join(n), fk_model::dds::write(vec![c; 64], 8, 1, false)).unwrap(); }
    steps(&mut h, 2);
    let k = ed(&mut h).s.create(*b"MISC", "UiCup").unwrap();
    ed(&mut h).s.edit(k, &[EOp::Add("Icon".into()), EOp::Set("Icon".into(), EVal::Val(Val::Str("Icons\\Blue.dds".into())))]).unwrap();
    ed(&mut h).open(k);
    let wait = |h: &mut Harness<'static, fk_app::App>, what: &str, f: &dyn Fn(&mut Harness<'static, fk_app::App>) -> bool| {
        let t = std::time::Instant::now();
        while !f(h) { assert!(t.elapsed().as_secs() < 20, "не дождались: {what}"); std::thread::sleep(std::time::Duration::from_millis(5)); steps(h, 1); }
    };
    wait(&mut h, "картинка у поля", &|h| matches!(ed(h).files.thumb("textures\\icons\\blue.dds"), Some(fk_app::files::Thumb::Got(_, [8, 8]))));
    h.query_all_by_label_contains("Выбрать файл: ").next().unwrap();
    ed(&mut h).choose_file(k, "Icon", "Icons\\Blue.dds");
    wait(&mut h, "список файлов", &|h| h.query_by_label("icons\\red.dds").is_some());
    assert!(ed(&mut h).files.open());
    click(&mut h, "icons\\red.dds");
    click(&mut h, "Выбрать");
    assert!(!ed(&mut h).files.open());
    let (_, d) = ed(&mut h).s.decode_winner(k).unwrap();
    assert_eq!(fk_core::tree::find(&d.nodes, "Icon").unwrap().val().unwrap(), &Val::Str("icons\\red.dds".into()));
}

/// Карточки над полями: дальние модели по имени, текстуры форм, текст магии, свет и удары.
#[test]
fn cards_do_what_the_buttons_of_ck_windows_do() {
    let (t, mut h) = harness();
    let put = |p: &str| { let f = t.path().join(p); std::fs::create_dir_all(f.parent().unwrap()).unwrap(); std::fs::write(f, head::slab()).unwrap(); };
    for p in ["meshes/my/cup.nif", "meshes/lod/my/cup_lod_0.nif", "meshes/lod/my/cup_lod_2.nif"] { put(p) }
    steps(&mut h, 2);
    let text = |v: &str| EVal::Val(Val::Str(v.into()));
    let wait = |h: &mut Harness<'static, fk_app::App>, what: &str, f: &dyn Fn(&mut Harness<'static, fk_app::App>) -> bool| {
        let t = std::time::Instant::now();
        while !f(h) { assert!(t.elapsed().as_secs() < 20, "не дождались: {what}"); std::thread::sleep(std::time::Duration::from_millis(5)); steps(h, 1); }
    };
    let cup = ed(&mut h).s.create(*b"STAT", "UiCup").unwrap();
    ed(&mut h).s.edit(cup, &[EOp::Set("Model".into(), text("My\\Cup.nif"))]).unwrap();
    ed(&mut h).open(cup);
    steps(&mut h, 3);
    click(&mut h, "Подобрать");
    wait(&mut h, "дальние модели", &|h| ed(h).s.far_of(cup)[0] == "lod\\my\\cup_lod_0.nif");
    assert_eq!(ed(&mut h).s.far_of(cup)[1..3], ["lod\\my\\cup_lod_2.nif", "lod\\my\\cup_lod_2.nif"]);
    assert!(ed(&mut h).s.active.records[&cup].h.flags & 1 << 15 != 0, "флаг «Has Distant LOD»");
    // Подпись рядом сменилась, и кнопка сдвинулась: щёлкаем по новому месту.
    steps(&mut h, 2);
    click(&mut h, "Нулевую — на все");
    assert_eq!(ed(&mut h).s.far_of(cup)[2], "lod\\my\\cup_lod_0.nif");
    // Форма модели получает другой набор текстур.
    click(&mut h, "Текстуры форм модели");
    wait(&mut h, "формы", &|h| h.query_by_label("Текстуры формы Slab").is_some());
    let set = ed(&mut h).s.create(*b"TXST", "UiSet").unwrap();
    click(&mut h, "Текстуры формы Slab");
    ed(&mut h).picker.as_mut().expect("окно выбора").q = "UiSet".into();
    steps(&mut h, 2);
    h.key_press(eframe::egui::Key::Enter);
    steps(&mut h, 3);
    assert_eq!(ed(&mut h).s.swaps(cup, "ModelTextures"), [("Slab".to_string(), 0, Some(set))]);
    // Текст магии: числа подставлены, скрытый эффект назван.
    let e = ed(&mut h);
    let (hurt, dark) = (e.s.create(*b"MGEF", "UiHurt").unwrap(), e.s.create(*b"MGEF", "UiDark").unwrap());
    e.s.edit(hurt, &[EOp::Set("Description".into(), text("Урон <mag> в течение <dur> с."))]).unwrap();
    e.s.edit(dark, &[EOp::Set("Data.Flags".into(), EVal::Val(Val::Int(1 << 15)))]).unwrap();
    let sp = e.s.create(*b"SPEL", "UiSpell").unwrap();
    for (i, m) in [hurt, dark].into_iter().enumerate() { e.s.edit(sp, &[EOp::Add("Effects".into()), EOp::Set(format!("Effects[{i}].Effect"), EVal::Form(Some(m))), EOp::Set(format!("Effects[{i}].Data.Magnitude"), EVal::Val(Val::F32(12.0))), EOp::Set(format!("Effects[{i}].Data.Duration"), EVal::Val(Val::Int(5)))]).unwrap(); }
    e.open(sp);
    steps(&mut h, 3);
    assert!(h.query_by_label("Урон 12 в течение 5 с.").is_some() && h.query_by_label("[UiDark: скрыт]").is_some());
    // Метки музыки заменяют прежние.
    let m = ed(&mut h).s.create(*b"MUST", "UiTrack").unwrap();
    assert_eq!((ed(&mut h).set_cues(m, &[1.0, 2.5]).unwrap(), ed(&mut h).set_cues(m, &[3.0]).unwrap(), ed(&mut h).set_cues(m, &[]).unwrap()), (2, 1, 0));
    let (_, d) = ed(&mut h).s.decode_winner(m).unwrap();
    assert_eq!(fk_core::tree::find(&d.nodes, "CuePoints").unwrap().children.iter().map(|c| c.val().unwrap().clone()).collect::<Vec<_>>(), [Val::F32(3.0)]);
    // У остальных записей кнопки на месте.
    for (sig, label) in [(b"IPDS", "Дополнить из набора…"), (b"LGTM", "Взять свет из ячейки…"), (b"MUST", "Метки из файла .wav…")] {
        let k = ed(&mut h).s.create(*sig, &format!("UiCard{}", fk_core::sig_str(*sig))).unwrap();
        ed(&mut h).open(k);
        steps(&mut h, 3);
        assert!(h.query_by_label(label).is_some(), "{label}");
    }
}

/// Открытая программа, в которой ничего не происходит, не должна рисовать кадр за кадром.
#[test]
fn nothing_is_redrawn_while_nothing_happens() {
    let (_t, mut h) = harness();
    settle(&mut h);
    h.run_steps(30);
    let asks = (0..20).filter(|_| { h.step(); h.output().viewport_output.values().any(|v| v.repaint_delay < std::time::Duration::from_millis(100)) }).count();
    assert_eq!(asks, 0, "{:?}", h.ctx.repaint_causes().iter().map(|c| c.to_string()).collect::<Vec<_>>());
}

/// Раскрыть список с этой подписью и выбрать строку.
fn choose(h: &mut Harness<'static, fk_app::App>, list: &str, item: &str) {
    h.query_all_by_label(list).last().unwrap_or_else(|| panic!("нет списка «{list}»")).click();
    steps(h, 3);
    h.query_all_by_label(item).last().unwrap_or_else(|| panic!("в списке «{list}» нет «{item}»")).click();
    steps(h, 3);
}

#[test]
fn player_alias_is_selected_in_fill_menu() {
    let (t, mut h) = harness();
    let mut master = fk_core::plugin::Header::new(false, 1.7);
    master.h.flags = 1;
    let mut bytes = vec![];
    master.write(&mut bytes);
    std::fs::write(t.path().join("Skyrim.esm"), bytes).unwrap();
    let mut s = Session::load(t.path(), &["Skyrim.esm".into()], ActiveSpec::New { name: "Ui.esp".into(), light: true, version: 1.7 }, "russian").unwrap();
    let q = s.create(*b"QUST", "PlayerQuest").unwrap();
    s.edit(q, &[EOp::Add("ReferenceAlias".into())]).unwrap();
    *ed(&mut h) = editor(s);
    ed(&mut h).open_quest(q);
    steps(&mut h, 3);
    click(&mut h, "Алиасы");
    assert!(h.query_all_by_label("Игрок").next().is_none());
    choose(&mut h, "Как заполняется", "Игрок");
    assert_eq!(ed(&mut h).s.form_of(q, "ReferenceAlias[0].Reference"), Some(key(0, 0x14)));
    assert_eq!(h.query_all_by_label("Как заполняется").last().unwrap().value().as_deref(), Some("Игрок"));
    choose(&mut h, "Как заполняется", "Конкретный объект");
    assert_eq!(ed(&mut h).s.form_of(q, "ReferenceAlias[0].Reference"), None);
    assert_eq!(h.query_all_by_label("Как заполняется").last().unwrap().value().as_deref(), Some("Конкретный объект"));
}

/// Алиас заполняется одним из способов CK, а номера алиасов, стадий и участников события показаны именами.
#[test]
fn an_alias_is_filled_the_way_ck_offers() {
    use fk_core::alias::{fill_of, Fill};
    let (_t, mut h) = harness();
    let e = ed(&mut h);
    let q = e.s.create(*b"QUST", "FillQuest").unwrap();
    let text = |p: &str, t: &str| EOp::Set(p.into(), EVal::Val(Val::Str(t.into())));
    let num = |p: &str, v: i64| EOp::Set(p.into(), EVal::Val(Val::Int(v)));
    e.s.edit(q, &[EOp::Add("ReferenceAlias".into()), text("ReferenceAlias[0].AliasName", "Hero"), EOp::Add("ReferenceAlias".into()), text("ReferenceAlias[1].AliasName", "Villain"),
        EOp::Add("LocationAlias".into()), text("LocationAlias[0].AliasName", "Cave")]).unwrap();
    e.open_quest(q);
    steps(&mut h, 2);
    click(&mut h, "Алиасы");
    let fill = |h: &mut Harness<'static, fk_app::App>, at: &str| {
        let (_, d) = ed(h).s.decode_winner(q).unwrap();
        fill_of(fk_core::tree::find(&d.nodes, at).unwrap(), at.starts_with("Loc"))
    };
    assert_eq!(fill(&mut h, "ReferenceAlias[0]"), Fill::Empty);
    choose(&mut h, "Как заполняется", "Уникальный NPC");
    assert_eq!(fill(&mut h, "ReferenceAlias[0]"), Fill::Unique);
    // Предмет создаётся у другого алиаса, а не у самого себя.
    choose(&mut h, "Как заполняется", "Создать предмет или NPC");
    assert_eq!((fill(&mut h, "ReferenceAlias[0]"), ed(&mut h).s.int_at(q, "ReferenceAlias[0].Alias3.Alias")), (Fill::Create, Some(1)));
    assert_eq!(h.query_all_by_label("Алиас").last().unwrap().value().as_deref(), Some("Villain"), "в поле имя, а не номер");
    // «Найти подходящее» без условий в записи не видно, но выбранное не сбрасывается.
    choose(&mut h, "Как заполняется", "Найти подходящее");
    assert_eq!(fill(&mut h, "ReferenceAlias[0]"), Fill::Empty);
    assert!(h.query_all_by_label("Участник события").count() > 0 && h.query_all_by_label("у квеста не выбрано событие").count() == 1);
    choose(&mut h, "Связан с алиасом", "Villain");
    assert_eq!((ed(&mut h).s.int_at(q, "ReferenceAlias[0].Alias4"), ed(&mut h).s.int_at(q, "ReferenceAlias[0].NearType")), (Some(1), Some(0)));
    // Событие квеста — и участник становится доступен. Само событие в алиасе то же, что у квеста.
    let script = u32::from_le_bytes(*b"SCPT") as i64;
    ed(&mut h).s.edit(q, &[num("Event", script)]).unwrap();
    steps(&mut h, 3);
    choose(&mut h, "Участник события", "Location 1");
    assert_eq!((ed(&mut h).s.int_at(q, "ReferenceAlias[0].Event"), ed(&mut h).s.int_at(q, "ReferenceAlias[0].Data")), (Some(script), Some(0x314C)));
    // Условие называет алиас и стадию по имени.
    let e = ed(&mut h);
    let func = |n: &str| fk_core::schema::schema().cond_funcs.iter().find(|f| f.name == n).unwrap().id as i64;
    e.s.edit(q, &[EOp::Add("Stages".into()), num("Stages[0].StageIndex.StageIndex", 30), EOp::Add("Stages[0].LogEntries".into()), text("Stages[0].LogEntries[0].LogEntry", "Meet the villain"),
        EOp::Add("ReferenceAlias[0].MatchConditions".into()), num("ReferenceAlias[0].MatchConditions[0].Condition.Function", func("GetStageDone")),
        EOp::Set("ReferenceAlias[0].MatchConditions[0].Condition.Param1".into(), EVal::Form(Some(q))), num("ReferenceAlias[0].MatchConditions[0].Condition.Param2", 30)]).unwrap();
    steps(&mut h, 3);
    assert!(h.query_all_by_label_contains("30 · Meet the villain").count() > 0);
}

/// Менеджер сюжетов: узлы создаются, переставляются мышью и кнопками, квесты внутри узла — по порядку.
#[test]
fn story_nodes_are_ordered_and_moved_with_the_mouse() {
    let (_t, mut h) = harness();
    let e = ed(&mut h);
    let ev = e.s.create(*b"SMEN", "UiEvent").unwrap();
    let other = e.s.create(*b"SMEN", "UiOther").unwrap();
    let branch = e.s.new_story_node(*b"SMBN", "UiBranch", ev).unwrap();
    let [a, b] = ["NodeA", "NodeB"].map(|n| e.s.new_story_node(*b"SMQN", n, branch).unwrap());
    let quests: Vec<Key> = ["StoryOne", "StoryTwo"].iter().map(|n| e.s.create(*b"QUST", n).unwrap()).collect();
    for (i, q) in quests.iter().enumerate() { e.s.edit(a, &[EOp::Add("Quests".into()), EOp::Set(format!("Quests[{i}].Quest"), EVal::Form(Some(*q)))]).unwrap(); }
    steps(&mut h, 2);
    click(&mut h, "Менеджер сюжетов");
    steps(&mut h, 2);
    let line = |h: &mut Harness<'static, fk_app::App>, up: Key| ed(h).s.grove(*b"SMEN").of(Some(up)).to_vec();
    click(&mut h, "Раскрыть всё");
    assert!(h.query_all_by_label("Ветвь: StoryTwo").count() == 1, "квесты видны внутри узла");
    // Узел квестов на середину другого: внутрь он не ложится, только рядом.
    let (x, y) = (at(&h, "Ветвь: NodeB"), h.get_by_label("Ветвь: NodeA").rect().center_top() + eframe::egui::vec2(0.0, 3.0));
    drag(&mut h, x, y);
    assert_eq!(line(&mut h, branch), [b, a]);
    let (x, y) = (at(&h, "Ветвь: UiBranch"), at(&h, "Ветвь: UiOther"));
    drag(&mut h, x, y);
    assert_eq!((line(&mut h, ev), line(&mut h, other)), (vec![], vec![branch]));
    // Свойства и порядок квестов — рядом с деревом.
    click(&mut h, "Раскрыть всё");
    click(&mut h, "Ветвь: NodeA");
    click(&mut h, "Раньше: StoryTwo");
    assert_eq!(ed(&mut h).s.story_quests(a), [quests[1], quests[0]]);
    click(&mut h, "▲");
    assert_eq!(line(&mut h, branch), [a, b]);
    click(&mut h, "Свернуть всё");
    assert_eq!(h.query_all_by_label("Ветвь: NodeA").count(), 0);
    // Поиск находит узел по его квесту и раскрывает ветви до него.
    h.get_by_label("Найти в дереве").click();
    h.run_steps(2);
    h.get_by_label("Найти в дереве").type_text("storyone");
    steps(&mut h, 3);
    assert_eq!((h.query_all_by_label("Ветвь: NodeA").count(), h.query_all_by_label("Ветвь: NodeB").count()), (1, 0));
}

/// Кнопки «Quest Data» CK: сборка всех скриптов квеста, его код одним списком и выгрузка реплик.
#[test]
fn a_quest_is_built_listed_and_exported_as_a_whole() {
    use fk_core::fragments::Slot;
    let (t, mut h) = harness();
    let src = t.path().join("Source/Scripts");
    std::fs::create_dir_all(&src).unwrap();
    for (n, x) in [("Form", "ScriptName Form Hidden\n"), ("Quest", "ScriptName Quest extends Form Hidden\nBool Function SetStage(Int aiStage) native\n"), ("TopicInfo", "ScriptName TopicInfo extends Form Hidden\n"), ("Actor", "ScriptName Actor extends ObjectReference Hidden\n"), ("ObjectReference", "ScriptName ObjectReference extends Form Hidden\n")] {
        std::fs::write(src.join(format!("{n}.psc")), x).unwrap();
    }
    steps(&mut h, 3);
    click(&mut h, "Скрипты");
    click(&mut h, "Обновить");
    settle(&mut h);
    let e = ed(&mut h);
    let q = e.s.create(*b"QUST", "WholeQuest").unwrap();
    let topic = e.s.new_topic(q, "WholeTopic", None).unwrap();
    let info = e.s.ordered_infos(topic)[0];
    e.s.edit(info, &[EOp::Set("Responses[0].ResponseText".into(), EVal::Val(Val::Str("Hello there".into())))]).unwrap();
    e.s.edit(q, &[EOp::Add("Stages".into()), EOp::Set("Stages[0].StageIndex.StageIndex".into(), EVal::Val(Val::Int(40))), EOp::Add("Stages[0].LogEntries".into())]).unwrap();
    let body = |s: &str, t: &str, f: &str| format!(";BEGIN FRAGMENT CODE - Do not edit anything between this and the end comment\n;NEXT FRAGMENT INDEX 1\nScriptname {s} Extends {t} Hidden\n\n;BEGIN FRAGMENT Fragment_0\nFunction Fragment_0({})\n;BEGIN CODE\n{f}\n;END CODE\nEndFunction\n;END FRAGMENT\n\n;END FRAGMENT CODE - Do not edit anything between this and the begin comment\n", if t == "Quest" { "" } else { "ObjectReference akSpeakerRef" });
    for (k, slot, name, text) in [(q, Slot::Stage(40, 0), "QF_Whole", "SetStage(50)"), (info, Slot::End, "TIF_Whole", "Quest q")] {
        std::fs::write(src.join(format!("{name}.psc")), body(name, if k == q { "Quest" } else { "TopicInfo" }, text)).unwrap();
        ed(&mut h).s.set_fragment(k, slot, name, Some("Fragment_0")).unwrap();
    }
    ed(&mut h).open_quest(q);
    steps(&mut h, 2);
    click(&mut h, "Данные");
    assert!(h.query_all_by_label_contains("Ответов: 1").count() == 1);
    // Реплики квеста уходят таблицей: заголовок и одна строка.
    let to = t.path().join("whole.txt");
    ed(&mut h).export_quest(q, false, to.clone());
    settle(&mut h);
    for _ in 0..200 { if to.is_file() { break } std::thread::sleep(std::time::Duration::from_millis(10)); steps(&mut h, 1); }
    let table = std::fs::read_to_string(&to).unwrap();
    assert!(table.lines().count() == 2 && table.contains("Hello there"), "{table}");
    click(&mut h, "Скрипты квеста");
    for _ in 0..200 { if h.query_all_by_label("TIF_Whole").count() > 0 { break } std::thread::sleep(std::time::Duration::from_millis(10)); steps(&mut h, 1); }
    // Код виден сразу, без открытия каждой стадии и реплики.
    assert!(h.query_all_by_label("SetStage(50)").count() == 1 && h.query_all_by_label("Quest q").count() == 1);
    h.query_all_by_label("Найти в коде").last().unwrap().click();
    h.run_steps(2);
    h.query_all_by_label("Найти в коде").last().unwrap().type_text("setstage");
    steps(&mut h, 3);
    assert_eq!((h.query_all_by_label("SetStage(50)").count(), h.query_all_by_label("Quest q").count()), (1, 0));
    click(&mut h, "Данные");
    click(&mut h, "Собрать скрипты квеста");
    for _ in 0..400 { if t.path().join("Scripts/TIF_Whole.pex").is_file() && t.path().join("Scripts/QF_Whole.pex").is_file() { break } std::thread::sleep(std::time::Duration::from_millis(10)); steps(&mut h, 1); }
    assert!(t.path().join("Scripts/TIF_Whole.pex").is_file() && t.path().join("Scripts/QF_Whole.pex").is_file(), "{:?}", ed(&mut h).manager.said);
}

/// Окно условий под графом: словами, вместе с предками, и «что если функция вернёт столько-то».
#[test]
fn what_if_answers_dim_responses() {
    let (_t, mut h) = harness();
    let e = ed(&mut h);
    let q = e.s.create(*b"QUST", "AskQuest").unwrap();
    let first = e.s.new_topic(q, "AskFirst", None).unwrap();
    let second = e.s.new_topic(q, "AskSecond", None).unwrap();
    let lone = e.s.new_topic(q, "AskLone", None).unwrap();
    let [a, b] = [first, second].map(|t| e.s.ordered_infos(t)[0]);
    e.s.link_topic(a, second, true).unwrap();
    let guild = e.s.create(*b"FACT", "AskGuild").unwrap();
    let func = fk_core::schema::schema().cond_funcs.iter().find(|f| f.name == "GetInFaction").unwrap().id as i64;
    e.s.edit(b, &[EOp::Add("Conditions".into()), EOp::Set("Conditions[0].Condition.Function".into(), EVal::Val(Val::Int(func))), EOp::Set("Conditions[0].Condition.Param1".into(), EVal::Form(Some(guild))), EOp::Set("Conditions[0].Condition.Value".into(), EVal::Val(Val::F32(1.0)))]).unwrap();
    e.open_quest(q);
    steps(&mut h, 2);
    h.query_all_by_label_contains("Диалоги (").next().unwrap().click();
    steps(&mut h, 3);
    let topics = |h: &mut Harness<'static, fk_app::App>| h.query_all_by_label_contains("Тема: ").count();
    assert_eq!(topics(&mut h), 3);
    // Вокруг выбранной темы остаётся только её разговор.
    click(&mut h, "Тема: AskFirst");
    click(&mut h, "Вокруг темы");
    assert_eq!(topics(&mut h), 2);
    click(&mut h, "Вокруг темы");
    click(&mut h, "Условия");
    settle(&mut h);
    let line = "GetInFaction(AskGuild) = 1";
    assert_eq!(h.query_all_by_label_contains(line).count(), 0, "у выбранной темы условий нет");
    // Панель стоит на месте: от кадра к кадру не растёт.
    let p = at(&h, "И продолжений");
    h.run_steps(5);
    assert_eq!(at(&h, "И продолжений"), p);
    click(&mut h, "И продолжений");
    assert_eq!(h.query_all_by_label_contains(line).count(), 1);
    // Не член гильдии — реплика гаснет; член — звучит.
    click(&mut h, "Допустить: GetInFaction(AskGuild)");
    assert!(ed(&mut h).qw.graph.mute.1.is_empty());
    *ed(&mut h).qw.graph.forced.values_mut().next().unwrap() = 0.0;
    steps(&mut h, 3);
    assert_eq!(ed(&mut h).qw.graph.mute.1.keys().copied().collect::<Vec<_>>(), [b]);
    click(&mut h, "Без пустых");
    assert_eq!(topics(&mut h), 2, "тема, где говорить нечего, спрятана");
    click(&mut h, "Забыть предположения");
    assert!(ed(&mut h).qw.graph.mute.1.is_empty() && topics(&mut h) == 3);
    let _ = lone;
}

/// Отбор тем при выборе связи — три галочки окна CK «Select topic».
#[test]
fn topics_are_picked_with_the_filters_of_ck() {
    let (_t, mut h) = harness();
    let e = ed(&mut h);
    let q = e.s.create(*b"QUST", "PickQuest").unwrap();
    let other = e.s.create(*b"QUST", "PickOther").unwrap();
    let (branch, start) = e.s.new_branch(q, "PickBranch").unwrap();
    e.s.edit(branch, &[EOp::Set("Flags".into(), EVal::Val(Val::Int(1)))]).unwrap();
    let reply = e.s.new_topic(q, "PickReply", Some(branch)).unwrap();
    let hello = e.s.new_topic(q, "PickHello", None).unwrap();
    e.s.edit(hello, &[EOp::Set("Data.Category".into(), EVal::Val(Val::Int(3)))]).unwrap();
    e.s.new_topic(other, "PickFar", None).unwrap();
    let info = e.s.ordered_infos(reply)[0];
    e.open_quest(info);
    e.open(info);
    steps(&mut h, 3);
    click(&mut h, "+ Связь");
    let name = ed(&mut h).s.row(start).unwrap().edid.to_string();
    // В окне выбора имя темы стоит само по себе, в графе — после слова «Тема».
    let seen = |h: &mut Harness<'static, fk_app::App>| -> Vec<bool> { [name.as_str(), "PickReply", "PickHello", "PickFar"].iter().map(|n| h.query_all_by_label(n).count() > 0).collect() };
    assert_eq!(seen(&mut h), [true; 4]);
    click(&mut h, "Этот квест");
    assert_eq!(seen(&mut h)[1..], [true, true, false]);
    click(&mut h, "Этот вид диалога");
    assert_eq!(seen(&mut h)[1..], [true, false, false]);
    click(&mut h, "Начала веток");
    assert_eq!(seen(&mut h), [true, false, false, false]);
}

/// Сцена: таблица «что прерывает», сразу всем, и сами слова на полосках.
#[test]
fn a_scene_shows_words_and_sets_behaviour_for_everyone() {
    let (_t, mut h) = harness();
    let e = ed(&mut h);
    let q = e.s.create(*b"QUST", "ActQuest").unwrap();
    let text = |p: &str, t: &str| EOp::Set(p.into(), EVal::Val(Val::Str(t.into())));
    let num = |p: &str, v: i64| EOp::Set(p.into(), EVal::Val(Val::Int(v)));
    e.s.edit(q, &[EOp::Add("ReferenceAlias".into()), text("ReferenceAlias[0].AliasName", "Hero"), EOp::Add("ReferenceAlias".into()), text("ReferenceAlias[1].AliasName", "Villain")]).unwrap();
    let sc = e.s.new_scene(q, "ActScene").unwrap();
    let base = e.s.quest_parts(q, None).scenes.len();
    assert_eq!(base, 1);
    let topic = e.s.new_topic(q, "ActTopic", None).unwrap();
    let info = e.s.ordered_infos(topic)[0];
    e.s.edit(info, &[text("Responses[0].ResponseText", "Prepare yourself")]).unwrap();
    e.s.edit(sc, &[EOp::Add("Actors".into()), num("Actors[0].ActorID", 0), EOp::Add("Actors".into()), num("Actors[1].ActorID", 1)]).unwrap();
    if e.s.int_at(sc, "Phases[0].EditorWidth").is_none() { e.s.edit(sc, &[EOp::Add("Phases".into())]).unwrap(); }
    e.s.add_action(sc, 0, 0, 0).unwrap();
    e.s.edit(sc, &[EOp::Set("Actions[0].Topic".into(), EVal::Form(Some(topic)))]).unwrap();
    e.open_quest(sc);
    steps(&mut h, 3);
    assert_eq!(ed(&mut h).s.int_at(sc, "Actors[0].BehaviourFlags"), Some(26), "как у новых актёров в CK");
    choose(&mut h, "Бой: Villain", "пауза");
    assert_eq!((ed(&mut h).s.int_at(sc, "Actors[0].BehaviourFlags"), ed(&mut h).s.int_at(sc, "Actors[1].BehaviourFlags")), (Some(26), Some(22)));
    choose(&mut h, "Видит бой: всем", "конец");
    assert_eq!((ed(&mut h).s.int_at(sc, "Actors[0].BehaviourFlags"), ed(&mut h).s.int_at(sc, "Actors[1].BehaviourFlags")), (Some(154), Some(150)));
    click(&mut h, "Необязателен: Hero");
    assert_eq!(ed(&mut h).s.int_at(sc, "Actors[0].Flags"), Some(2));
    click(&mut h, "Весь текст");
    assert_eq!(ed(&mut h).s.int_at(sc, "Flags").unwrap_or(0) & 4, 4);
    assert!(h.query_all_by_label_contains("Prepare yourself").count() > 0);
}

/// Папки внутри типа и «только изменённые» — дерево и галочка окна Object Window.
#[test]
fn types_open_into_folders() {
    let t = tempfile::tempdir().unwrap();
    isolate();
    // Мастер с тремя записями и активный плагин, где правлена одна.
    let text = |p: &str, v: &str| EOp::Set(p.into(), EVal::Val(Val::Str(v.into())));
    let mut s = Session::load(t.path(), &[], ActiveSpec::New { name: "Base.esm".into(), light: false, version: 1.7 }, "russian").unwrap();
    for (n, m) in [("WallA", "Architecture\\Whiterun\\WallA.nif"), ("WallB", "Architecture\\Riften\\WallB.nif"), ("Barrel", "Clutter\\Barrel.nif")] {
        let k = s.create(*b"WEAP", n).unwrap();
        s.edit(k, &[text("Model", m)]).unwrap();
    }
    s.save(&t.path().join("backups"), true).unwrap();
    let mut s = Session::load(t.path(), &["Base.esm".to_string()], ActiveSpec::New { name: "Mine.esp".into(), light: false, version: 1.7 }, "russian").unwrap();
    let a = s.resolve("WallA").unwrap();
    s.edit(a, &[EOp::Set("Game.Damage".into(), EVal::Val(Val::Int(5)))]).unwrap();
    let mut app = fk_app::App::new(Some(t.path().display().to_string()), None, None);
    app.screen = Screen::Edit(Box::new(editor(s)));
    let mut h = Harness::builder().with_size([1500.0, 1400.0]).with_accessibility_check(false).build_ui_state(|ui, a: &mut fk_app::App| a.draw(ui), app);
    steps(&mut h, 3);
    ed(&mut h).scope = fk_app::Scope::Sig(*b"WEAP");
    rows(&mut h, 3);
    // Стрелка рядом с типом раскрывает папки, щелчок по папке оставляет её записи.
    let label = fk_core::schema::schema().get(*b"WEAP").unwrap().label;
    let row = h.query_all_by_label_contains(label).next().unwrap_or_else(|| panic!("нет типа «{label}» в дереве")).rect();
    let tip = eframe::egui::pos2(row.left() - 10.0, row.center().y);
    h.hover_at(tip); h.run_steps(1); h.drag_at(tip); h.run_steps(1); h.drop_at(tip); steps(&mut h, 4);
    h.query_all_by_label_contains("Clutter").next().expect("папки не раскрылись").click();
    rows(&mut h, 1);
    h.query_all_by_label_contains("Architecture").next().unwrap().click();
    rows(&mut h, 2);
    click(&mut h, "только изменённые");
    rows(&mut h, 1);
    let e = ed(&mut h);
    assert_eq!(e.view.iter().map(|&i| e.s.rows[i as usize].key).collect::<Vec<_>>(), [a]);
    click(&mut h, "только изменённые");
    h.query_all_by_label_contains("architecture ✕").next().unwrap().click();
    settle(&mut h);
    assert_eq!(ed(&mut h).view.len(), 3);
}

/// Настройки вида в «Просмотре» доходят до рисования: каркас, ветер, пол, свет, толчок, картинка фона.
#[test]
fn view_settings_reach_the_painter() {
    use eframe::egui::{self, vec2, PointerButton};
    use fk_app::preview::{Info, Look, Painter, Style, Want};
    struct Eye(std::sync::Arc<std::sync::Mutex<Vec<Look>>>, std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl Painter for Eye {
        fn load(&mut self, w: &Want) -> Result<Info, String> {
            self.1.lock().unwrap().push(w.level);
            let home = fk_render::camera::Camera { target: [0.0; 3], distance: 100.0, yaw: 0.0, pitch: 0.2, fov: 0.8, radius: 30.0 };
            Ok(Info { solid: "ящик".into(), falls: true, live: true, shapes: 1, levels: Some([12, 8, 6]), ..fk_app::preview::blank(home) })
        }
        fn frame(&mut self, l: &Look) -> Result<Vec<u8>, String> {
            self.0.lock().unwrap().push(l.clone());
            Ok(vec![90; (l.size.0 * l.size.1 * 4) as usize])
        }
    }
    let (t, mut h) = harness();
    std::fs::create_dir_all(t.path().join("textures/sky")).unwrap();
    std::fs::write(t.path().join("textures/sky/dawn.dds"), b"dds").unwrap();
    let seen: std::sync::Arc<std::sync::Mutex<Vec<Look>>> = Default::default();
    let details: std::sync::Arc<std::sync::Mutex<Vec<u8>>> = Default::default();
    let (s, d) = (seen.clone(), details.clone());
    ed(&mut h).preview.start = Some(Box::new(move || Ok(Box::new(Eye(s, d)))));
    let k = ed(&mut h).s.resolve("AlphaSword").unwrap();
    ed(&mut h).s.edit(k, &[EOp::Set("Model".into(), EVal::Val(Val::Str("sword.nif".into())))]).unwrap();
    ed(&mut h).open(k);
    // Дождаться кадра, который отвечает условию.
    let until = |h: &mut Harness<'static, fk_app::App>, what: &str, f: &dyn Fn(&Look) -> bool| {
        let t = std::time::Instant::now();
        while !seen.lock().unwrap().last().is_some_and(f) { assert!(t.elapsed().as_secs() < 20, "{what}: {:?}", seen.lock().unwrap().last()); std::thread::sleep(std::time::Duration::from_millis(5)); steps(h, 1); }
    };
    until(&mut h, "первый кадр", &|l| l.style == Style::Solid && l.sun.is_none() && l.wind[0] == 0.0 && l.scene.is_none());
    // Щелчки в меню «Вид» самой панели просмотра: такое же имя есть и у меню программы.
    let menu = |h: &mut Harness<'static, fk_app::App>| { h.query_all_by_label("Вид").last().unwrap().click(); steps(h, 3); };
    menu(&mut h);
    click(&mut h, "Каркас");
    until(&mut h, "каркас", &|l| l.style == Style::Wire);
    // Уровень детализации, встроенный в модель: просьба перечитать доходит до того, кто рисует.
    if h.query_by_label("издали (6)").is_none() { menu(&mut h) }
    click(&mut h, "издали (6)");
    let t0 = std::time::Instant::now();
    while details.lock().unwrap().last() != Some(&2) { assert!(t0.elapsed().as_secs() < 20, "уровень не дошёл"); std::thread::sleep(std::time::Duration::from_millis(5)); steps(&mut h, 1) }
    let p = &mut ed(&mut h).preview;
    (p.wind, p.floor, p.level) = ([0.5, 90.0], true, -12.0);
    until(&mut h, "ветер и пол", &|l| l.wind[0] == 0.5 && (l.wind[1] - std::f32::consts::FRAC_PI_2).abs() < 1e-3 && l.floor && l.level == -12.0);
    // Картинка фона выбирается в том же окне, что и файлы записей.
    menu(&mut h);
    if h.query_by_label("Картинка фона").is_none() { menu(&mut h) }
    click(&mut h, "Картинка фона");
    let t0 = std::time::Instant::now();
    while h.query_all_by_label_contains("dawn.dds").count() == 0 { assert!(t0.elapsed().as_secs() < 20, "нет списка картинок"); std::thread::sleep(std::time::Duration::from_millis(5)); steps(&mut h, 1); }
    h.query_all_by_label_contains("dawn.dds").next().unwrap().click();
    steps(&mut h, 2);
    click(&mut h, "Выбрать");
    until(&mut h, "картинка фона", &|l| l.scene.as_deref() == Some("textures\\sky\\dawn.dds"));
    // Ctrl и мышь поворачивают свет, а камера стоит.
    let cam = seen.lock().unwrap().last().unwrap().cam;
    let at = h.get_by_label("Просмотр модели").rect().center();
    let ctrl = egui::Modifiers::COMMAND;
    h.event(egui::Event::PointerMoved(at));
    steps(&mut h, 1);
    h.event_modifiers(egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: ctrl }, ctrl);
    steps(&mut h, 1);
    h.event_modifiers(egui::Event::PointerMoved(at + vec2(60.0, -20.0)), ctrl);
    steps(&mut h, 1);
    h.event_modifiers(egui::Event::PointerButton { pos: at + vec2(60.0, -20.0), button: PointerButton::Primary, pressed: false, modifiers: ctrl }, ctrl);
    until(&mut h, "свет", &|l| l.sun.is_some());
    assert_eq!(seen.lock().unwrap().last().unwrap().cam, cam);
    // Толчок падающей модели летит от камеры к середине.
    click(&mut h, "Падение");
    click(&mut h, "Толкнуть");
    until(&mut h, "толчок", &|l| l.kicks.len() == 1);
    let k = seen.lock().unwrap().last().unwrap().kicks[0];
    assert!((0..3).all(|i| (k.from[i] + k.way[i] - cam.target[i]).abs() < 0.1) && k.speed == 6.0, "{k:?}");
    click(&mut h, "Без толчков");
    until(&mut h, "без толчков", &|l| l.kicks.is_empty());
}

/// Esc закрывает окно, которое впереди, затем предыдущее. Из поля ввода сначала выходит, а щелчок мимо окон отдаёт клавишу миру.
#[test]
fn esc_closes_the_window_in_front() {
    use eframe::egui::Key as K;
    let (_t, mut h) = harness();
    steps(&mut h, 3);
    // Щелчок в точку экрана.
    let poke = |h: &mut Harness<'static, fk_app::App>, p: eframe::egui::Pos2| drag(h, p, p);
    let esc = |h: &mut Harness<'static, fk_app::App>| { h.key_press(K::Escape); steps(h, 3) };
    menu(&mut h, "Игра", "Погода…");
    menu(&mut h, "Игра", "Объекты по умолчанию…");
    let open = |h: &mut Harness<'static, fk_app::App>| (ed(h).skies.open, ed(h).basics.open);
    assert_eq!(open(&mut h), (true, true));
    // Ввод в поле: первое нажатие выходит из него, окно на месте.
    let field = at(&h, "Назначение или запись");
    poke(&mut h, field);
    assert!(h.ctx.egui_wants_keyboard_input(), "поле не взяло ввод");
    esc(&mut h);
    assert!(open(&mut h) == (true, true) && !h.ctx.egui_wants_keyboard_input(), "первое нажатие только выходит из поля");
    esc(&mut h);
    assert_eq!(open(&mut h), (true, false), "закрылось последнее открытое");
    // Меню поверх окна закрывается первым.
    click(&mut h, "Игра");
    esc(&mut h);
    assert_eq!(open(&mut h), (true, false));
    // Щелчок мимо окон: клавиша не его.
    poke(&mut h, eframe::egui::pos2(1495.0, 895.0));
    steps(&mut h, 2);
    esc(&mut h);
    assert_eq!(open(&mut h), (true, false), "окно закрылось, хотя щёлкнули мимо него");
    // Щелчок по окну возвращает его вперёд.
    let title = h.query_all_by_label("Погода").map(|n| n.rect().center()).max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
    poke(&mut h, title);
    steps(&mut h, 2);
    esc(&mut h);
    assert_eq!(open(&mut h), (false, false));
}

/// Перед удалением видно, кто пользуется записью; щелчок ведёт к нему и ничего не удаляет.
#[test]
fn deletion_names_those_who_use_the_record() {
    let (_t, mut h) = harness();
    let e = ed(&mut h);
    let gem = e.s.create(*b"MISC", "UiGem").unwrap();
    let box_ = e.s.create(*b"CONT", "UiBox").unwrap();
    e.s.edit(box_, &[EOp::Add("Items".into()), EOp::Set("Items[0].Item.Item".into(), EVal::Form(Some(gem)))]).unwrap();
    // Среди удаляемых список и сундук, который им пользуется: он уходит вместе и в счёт не идёт.
    for (pick, users) in [(vec![gem], 1), (vec![gem, box_], 0)] {
        ed(&mut h).sel = pick.into_iter().collect();
        ed(&mut h).current = Some(gem);
        steps(&mut h, 2);
        h.key_press(eframe::egui::Key::Delete);
        steps(&mut h, 3);
        assert!(h.query_by_label("Удалить из плагина?").is_some());
        assert_eq!(h.query_all_by_label_contains("→ UiGem").count(), users);
        if users == 0 { click(&mut h, "Отмена") } else {
            h.query_all_by_label_contains("→ UiGem").next().unwrap().click();
            steps(&mut h, 3);
            assert_eq!(ed(&mut h).current, Some(box_));
        }
        assert!(h.query_by_label("Удалить из плагина?").is_none() && ed(&mut h).s.exists(gem));
    }
}

/// «Object Window Layout»: вид записей можно спрятать, покрасить и сохранить всё это под именем.
#[test]
fn the_record_list_is_laid_out_to_taste() {
    let (_t, mut h) = harness();
    steps(&mut h, 3);
    let shown = |h: &Harness<'static, fk_app::App>| h.query_all_by_label_contains("Оружие").count();
    let before = shown(&h);
    assert!(before > 0);
    menu(&mut h, "Вид", "Цвета и видимость…");
    let open = shown(&h);
    click(&mut h, "Скрыть: Оружие");
    // В самом окне настроек строка осталась, из списка слева вид ушёл.
    assert_eq!(shown(&h), open - before + 1, "к строке окна прибавилась кнопка «Как обычно»");
    let e = ed(&mut h);
    let paint = fk_app::kinds::Kind { color: Some([10, 200, 30]), hidden: false };
    let mut k = e.kinds.clone();
    k.set(*b"ARMO", paint);
    e.kinds = k;
    let field = at(&h, "Имя шаблона");
    drag(&mut h, field, field);
    h.event(eframe::egui::Event::Text("Мой".into()));
    steps(&mut h, 2);
    click(&mut h, "Сохранить шаблон");
    choose(&mut h, "Шаблон", "обычный");
    assert_eq!((ed(&mut h).kinds.of(*b"WEAP").hidden, ed(&mut h).kinds.color(*b"ARMO")), (false, None));
    choose(&mut h, "Шаблон", "Мой");
    assert!(ed(&mut h).kinds.of(*b"WEAP").hidden && ed(&mut h).kinds.of(*b"ARMO") == paint);
    click(&mut h, "Как обычно: Оружие");
    assert!(!ed(&mut h).kinds.of(*b"WEAP").hidden);
    h.key_press(eframe::egui::Key::Escape);
    steps(&mut h, 3);
    assert_eq!(shown(&h), before, "окно закрыто, вид снова в списке");
}

/// «Collision Layer Search»: слой ищут по тому, с чем он сталкивается и с чем нет.
#[test]
fn a_collision_layer_is_found_by_what_it_hits() {
    let (_t, mut h) = harness();
    let s = &mut ed(&mut h).s;
    let v = ["LayFloor", "LayActor", "LayGhost"].map(|n| s.create(*b"COLL", n).unwrap());
    // Актёр сталкивается с полом и с собой, призрак — только с полом.
    for (k, hits) in [(v[1], vec![v[0], v[1]]), (v[2], vec![v[0]])] {
        for (i, to) in hits.into_iter().enumerate() { s.edit(k, &[EOp::Add("CollidesWith".into()), EOp::Set(format!("CollidesWith[{i}]"), EVal::Form(Some(to)))]).unwrap(); }
    }
    ed(&mut h).open(v[0]);
    steps(&mut h, 3);
    click(&mut h, "Найти слой по столкновениям");
    click(&mut h, "LayFloor: да");
    assert!(h.query_by_label("Подходят: 2").is_some());
    click(&mut h, "LayActor: нет");
    assert!(h.query_by_label("Подходят: 1").is_some());
    h.query_all_by_label("LayGhost").last().unwrap().click();
    steps(&mut h, 3);
    assert_eq!(ed(&mut h).current, Some(v[2]));
    // Второй щелчок по той же пометке снимает её.
    click(&mut h, "LayActor: нет");
    assert!(h.query_by_label("Подходят: 2").is_some());
}

/// Всплывающие меню окон диалога, сцены и квеста: перенос реплики, общая реплика, вставка фазы, копия действия и алиаса.
#[test]
fn conversations_are_rearranged_from_the_menus() {
    let (_t, mut h) = harness();
    let word = |p: &str, v: &str| EOp::Set(p.into(), EVal::Val(Val::Str(v.into())));
    let s = &mut ed(&mut h).s;
    let (one, two) = (s.create(*b"QUST", "UiOne").unwrap(), s.create(*b"QUST", "UiTwo").unwrap());
    s.edit(one, &[EOp::Add("ReferenceAlias".into()), word("ReferenceAlias[0].AliasName", "Hero")]).unwrap();
    let (a, b) = (s.new_topic(one, "UiTopicA", None).unwrap(), s.new_topic(two, "UiTopicB", None).unwrap());
    let line = s.children(a)[0];
    s.edit(line, &[word("Responses[0].ResponseText", "Привет")]).unwrap();
    let sc = s.new_scene(one, "UiScene").unwrap();
    s.edit(sc, &[EOp::Add("Actors".into()), EOp::Set("Actors[0].ActorID".into(), EVal::Val(Val::Int(0)))]).unwrap();
    s.add_action(sc, 2, 0, 0).unwrap();
    s.seal();
    let pick = |h: &mut Harness<'static, fk_app::App>, item: &str, what: &str| {
        click(h, "Перенести и скопировать");
        click(h, item);
        h.query_all_by_label_contains(what).last().unwrap_or_else(|| panic!("нет «{what}»")).click();
        steps(h, 2);
        click(h, "Выбрать");
        steps(h, 2);
    };
    ed(&mut h).open(line);
    steps(&mut h, 3);
    pick(&mut h, "Реплику — в другую тему…", "UiTopicB");
    let e = ed(&mut h);
    assert_eq!((e.s.parent(line).unwrap().0, e.s.children(a).len(), e.s.children(b).len(), e.current), (b, 0, 2, Some(line)));
    assert!(e.msg.as_ref().is_some_and(|m| !m.1 && m.0.contains("Записей: 1")));
    click(&mut h, "Перенести и скопировать");
    click(&mut h, "Сделать общей репликой");
    assert!(ed(&mut h).s.form_of(line, "SharedInfo").is_some());
    // Тема уходит в другой квест прямо из своей карточки.
    ed(&mut h).open(b);
    steps(&mut h, 3);
    pick(&mut h, "В другой квест…", "UiOne");
    assert_eq!(ed(&mut h).s.quest_of(b), Some(one));
    // Сцена: фаза перед первой, действие копируется и вставляется.
    ed(&mut h).open_quest(sc);
    steps(&mut h, 4);
    h.query_all_by_label_contains("Фаза 1").next().unwrap().click();
    steps(&mut h, 2);
    click(&mut h, "+ Фаза перед 1");
    let at = |h: &mut Harness<'static, fk_app::App>, p: &str| ed(h).s.int_at(sc, p);
    assert_eq!((at(&mut h, "Actions[0].StartPhase"), at(&mut h, "Actions[0].EndPhase")), (Some(1), Some(1)));
    h.query_all_by_label_contains("Действие 1:").next().unwrap().click();
    steps(&mut h, 2);
    click(&mut h, "Копировать действие");
    click(&mut h, "Вставить действие");
    assert_eq!((at(&mut h, "Actions[1].Type"), at(&mut h, "Actions[1].Index"), at(&mut h, "Actions[1].StartPhase")), (Some(2), Some(2), Some(1)));
    // Алиас: копия под своим номером и порядок.
    ed(&mut h).open_quest(one);
    steps(&mut h, 3);
    h.query_all_by_label("Алиасы").next().unwrap().click();
    steps(&mut h, 3);
    click(&mut h, "Дублировать");
    assert_eq!(ed(&mut h).s.aliases(one), [(0, "Hero".to_string(), false), (1, "HeroCopy01".to_string(), false)]);
    click(&mut h, "Выше");
    assert_eq!(ed(&mut h).s.text_at(one, "ReferenceAlias[0].AliasName"), "HeroCopy01");
}

/// Список замечаний и список ошибок скрипта копируются: их пересылают и ищут по ним.
#[test]
fn lists_of_mistakes_are_copied() {
    isolate();
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("Source/Scripts");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Broken.psc"), "ScriptName Broken\n\nFunction Go()\n\tInt i = Nothing()\nEndFunction\n").unwrap();
    let s = Session::load(t.path(), &[], ActiveSpec::New { name: "Lists.esp".into(), light: false, version: 1.7 }, "russian").unwrap();
    let mut app = fk_app::App::new(Some(t.path().display().to_string()), None, None);
    app.screen = Screen::Edit(Box::new(editor(s)));
    let mut h = Harness::builder().with_size([1500.0, 900.0]).with_accessibility_check(false).build_ui_state(|ui, a: &mut fk_app::App| a.draw(ui), app);
    let copied = |h: &mut Harness<'static, fk_app::App>, f: &mut dyn FnMut(&mut Harness<'static, fk_app::App>)| {
        f(h);
        h.run_steps(1);
        h.output().platform_output.commands.iter().find_map(|c| if let eframe::egui::OutputCommand::CopyText(t) = c { Some(t.clone()) } else { None })
    };
    // Ссылка в никуда — ошибка проверки.
    let e = ed(&mut h);
    let gem = e.s.create(*b"MISC", "UiGem").unwrap();
    let list = e.s.create(*b"FLST", "UiList").unwrap();
    e.s.edit(list, &[EOp::Add("Forms".into()), EOp::Set("Forms[0]".into(), EVal::Form(Some(gem)))]).unwrap();
    e.s.remove(&[gem]).unwrap();
    h.key_press(eframe::egui::Key::F5);
    let t0 = std::time::Instant::now();
    while h.query_by_label("Копировать список").is_none() { assert!(t0.elapsed().as_secs() < 20, "проверка не закончилась"); std::thread::sleep(std::time::Duration::from_millis(5)); steps(&mut h, 1); }
    let text = copied(&mut h, &mut |h| h.get_by_label("Копировать список").click()).expect("ничего не скопировано");
    assert!(text.lines().any(|l| l.starts_with("Ошибка\tUiList [FLST:")), "{text}");
    steps(&mut h, 2);
    ed(&mut h).open_script("Broken", None);
    steps(&mut h, 40);
    let t0 = std::time::Instant::now();
    while ed(&mut h).code.docs.iter().all(|d| d.diags.is_empty()) { assert!(t0.elapsed().as_secs() < 20, "ошибок нет"); std::thread::sleep(std::time::Duration::from_millis(20)); steps(&mut h, 1); }
    steps(&mut h, 2);
    let text = copied(&mut h, &mut |h| h.query_all_by_label("Копировать список").last().unwrap().click()).expect("ничего не скопировано");
    assert!(text.starts_with("Broken.psc(4,"), "{text}");
}

/// «Add Script Property»: новое свойство попадает в исходник, в .pex и в запись; незаданные видны вместе со значением из скрипта.
#[test]
fn a_new_property_goes_to_the_source_and_the_record() {
    isolate();
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("Source/Scripts");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(t.path().join("Scripts")).unwrap();
    for (n, x) in [("Form", "ScriptName Form Hidden\n"), ("Quest", "ScriptName Quest extends Form Hidden\n"), ("Mine", "ScriptName Mine extends Quest\nInt Property Speed = 9 Auto\nFloat Property Rest = 2.5 Auto\n")] { std::fs::write(dir.join(format!("{n}.psc")), x).unwrap() }
    let names: Vec<String> = ["Form", "Quest", "Mine"].iter().map(|n| n.to_string()).collect();
    for b in fk_core::scripts::build_all(t.path(), None, &[], &names, &|| true) { std::fs::write(t.path().join(format!("Scripts/{}.pex", b.name)), b.pex.unwrap()).unwrap() }
    let mut s = Session::load(t.path(), &[], ActiveSpec::New { name: "Prop.esp".into(), light: false, version: 1.7 }, "russian").unwrap();
    let glob = s.create(*b"ACTI", "Scripted").unwrap();
    s.edit(glob, &[EOp::AddScript("Scripts".into(), "Mine".into())]).unwrap();
    let mut app = fk_app::App::new(Some(t.path().display().to_string()), None, None);
    app.screen = Screen::Edit(Box::new(editor(s)));
    let mut h = Harness::builder().with_size([1500.0, 1400.0]).with_accessibility_check(false).build_ui_state(|ui, a: &mut fk_app::App| a.draw(ui), app);
    steps(&mut h, 3);
    ed(&mut h).open(glob);
    let t0 = std::time::Instant::now();
    while h.query_by_label("Не заданы: 2").is_none() { assert!(t0.elapsed().as_secs() < 20, "свойства скрипта не показаны"); std::thread::sleep(std::time::Duration::from_millis(5)); steps(&mut h, 1); }
    h.get_by_label("Не заданы: 2").click();
    steps(&mut h, 12);
    assert!(h.query_by_label("Int = 9").is_some() && h.query_by_label("Float = 2.5").is_some());
    // «Задать»: своё значение начинается со значения скрипта, а не с нуля.
    h.get_by_label("Задать: Speed").click();
    steps(&mut h, 4);
    let value = |h: &mut Harness<'static, fk_app::App>, n: &str| { let (_, d) = ed(h).s.decode_winner(glob).unwrap(); fk_core::tree::find(&d.nodes, "Scripts.Script[0]").unwrap().children.iter().find(|c| c.label == n).and_then(|c| c.val().cloned()) };
    assert_eq!(value(&mut h, "Speed"), Some(Val::Int(9)));
    // Окно скриптов со своей пустой второй колонкой не сжимает её в окне свойств.
    h.get_by_label("+ Скрипт").click();
    steps(&mut h, 6);
    h.key_press(eframe::egui::Key::Escape);
    steps(&mut h, 4);
    h.get_by_label("+ Свойство").click();
    steps(&mut h, 6);
    let wide = h.query_all_by_label("Float = 2.5").map(|n| n.rect().width()).fold(0.0, f32::max);
    let shown = h.query_all_by_label("Float = 2.5").count();
    assert!(shown == 2 && h.query_all_by_label("Float = 2.5").all(|n| n.rect().width() > 50.0), "тип свойства не виден: строк {shown}, самая широкая {wide}");
    h.get_by_label("Новое свойство в самом скрипте").click();
    steps(&mut h, 12);
    for (field, text) in [("Тип нового свойства", "Int"), ("Имя нового свойства", "Turns"), ("Начальное значение", "12"), ("Описание нового свойства", "Сколько раз")] {
        h.get_by_label(field).click();
        steps(&mut h, 2);
        h.get_by_label(field).type_text(text);
        steps(&mut h, 2);
    }
    h.get_by_label("Conditional").click();
    steps(&mut h, 2);
    h.get_by_label("Добавить в скрипт").click();
    steps(&mut h, 4);
    assert!(ed(&mut h).script.is_none(), "{:?}", ed(&mut h).script.as_ref().and_then(|d| d.note.clone()));
    let text = std::fs::read_to_string(dir.join("Mine.psc")).unwrap();
    assert!(text.starts_with("ScriptName Mine extends Quest Conditional\r\n") && text.ends_with("Int Property Turns = 12 Auto Conditional\r\n{Сколько раз}\r\n"), "{text}");
    let made = fk_core::pex::parse(&std::fs::read(t.path().join("Scripts/Mine.pex")).unwrap()).unwrap();
    assert_eq!(made.props.last().map(|p| (p.name.as_str(), p.default_text())), Some(("Turns", "12".into())));
    assert_eq!(value(&mut h, "Turns"), Some(Val::Int(12)));
}

/// «Play» описания звука: случайный файл записи, её громкость и петля; «Presets» и «Play» помещения (Reverb Settings).
#[test]
fn a_sound_descriptor_is_auditioned_and_a_room_is_tried() {
    use fk_model::sound::Pcm;
    isolate();
    let t = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(t.path().join("Sound/fx")).unwrap();
    for i in 0..3 { std::fs::write(t.path().join(format!("Sound/fx/hit{i}.wav")), Pcm { rate: 22_050, channels: 1, data: (0..11_025).map(|n| ((n % 100) * 100) as i16).collect() }.wav()).unwrap() }
    let mut s = Session::load(t.path(), &[], ActiveSpec::New { name: "Snd.esp".into(), light: false, version: 1.7 }, "russian").unwrap();
    let k = s.create(*b"SNDR", "HitSound").unwrap();
    let ops: Vec<EOp> = (0..3).flat_map(|i| [EOp::Add("Sounds".into()), EOp::Set(format!("Sounds[{i}]"), EVal::Val(Val::Str(format!("fx\\hit{i}.wav"))))]).chain([
        EOp::Set("Values2.StaticAttenuationDb".into(), EVal::Val(Val::Div(12.0))), EOp::Set("Values2.FrequencyShift".into(), EVal::Val(Val::Int(20))), EOp::Set("Values.Looping".into(), EVal::Val(Val::Int(8)))]).collect();
    s.edit(k, &ops).unwrap();
    let old = s.create(*b"SOUN", "OldHit").unwrap();
    let room = s.create(*b"REVB", "MyCave").unwrap();
    let mut app = fk_app::App::new(Some(t.path().display().to_string()), None, None);
    app.screen = Screen::Edit(Box::new(editor(s)));
    let mut h = Harness::builder().with_size([1500.0, 900.0]).with_accessibility_check(false).build_ui_state(|ui, a: &mut fk_app::App| a.draw(ui), app);
    steps(&mut h, 3);
    let wait = |h: &mut Harness<'static, fk_app::App>, what: &str, f: &dyn Fn(&fk_app::sound::Now) -> bool| {
        let t0 = std::time::Instant::now();
        while !f(&ed(h).audio().now()) { assert!(t0.elapsed().as_secs() < 20, "{what}: {:?}", ed(h).audio().now()); std::thread::sleep(std::time::Duration::from_millis(5)); steps(h, 1); }
    };
    ed(&mut h).open(k);
    steps(&mut h, 3);
    // Без динамиков (сервер сборки, Wine) играть не на чем: программа обязана это сказать, а числа помещения проверяются всё равно.
    let mute = fk_app::sound::speakers() == 0;
    if mute {
        click(&mut h, "Проиграть");
        wait(&mut h, "об ошибке не сказано", &|n| n.error.is_some() && n.what.is_none());
        steps(&mut h, 2);
        let e = ed(&mut h).audio().now().error.unwrap();
        assert!(h.query_by_label(&e).is_some(), "ошибка не видна в окне: {e}");
    }
    let mut heard = std::collections::HashSet::new();
    for _ in 0..if mute { 0 } else { 40 } {
        click(&mut h, "Проиграть");
        wait(&mut h, "звук не пошёл", &|n| n.len > 0.0);
        let n = ed(&mut h).audio().now();
        // Полсекунды, на пятую часть быстрее, повторяется минуту.
        assert!((n.len - 60.0).abs() < 0.5, "{n:?}");
        steps(&mut h, 2);
        assert!(h.query_all_by_label_contains("громкость -12.0 дБ · частота +20% · петля").count() == 1);
        heard.insert(n.what.unwrap());
        click(&mut h, "Стоп");
        wait(&mut h, "звук не остановился", &|n| n.what.is_none());
        if heard.len() == 3 { break }
    }
    assert!(mute || heard.len() == 3, "звучат все файлы записи: {heard:?}");
    // Старая запись SOUN ведёт к описанию, и играет оно, а не голый файл.
    let e = ed(&mut h);
    let at = e.s.decode_winner(old).unwrap().1.nodes.iter().find(|n| matches!(n.val(), Some(Val::Form(_)))).map(|n| n.key.to_string()).unwrap_or("SoundDescriptor".into());
    e.s.edit(old, &[EOp::Set(at, EVal::Form(Some(k)))]).unwrap();
    e.audition(old, None);
    if !mute { wait(&mut h, "SOUN", &|n| n.len > 50.0); }
    // Помещение: готовый набор одним шагом, и звук в нём длиннее на хвост.
    let e = ed(&mut h);
    e.s.edit(k, &[EOp::Set("Values.Looping".into(), EVal::Val(Val::Int(0)))]).unwrap();
    let steps0 = e.s.history().count();
    let cave = fk_model::echo::presets().into_iter().find(|p| p.0 == "Cave").unwrap();
    e.take_preset(room, &cave).unwrap();
    assert_eq!(e.s.history().count(), steps0 + 1);
    let r = e.room(room);
    assert_eq!((r.decay, r.high, r.hf, r.room, r.early, r.late, r.early_at, r.late_at), (2.91, 1.3, 5000.0, -10.0, -6.0, -3.0, 0.015, 0.022));
    if mute { return }
    // Прежний звук ещё играет: без остановки ниже измерили бы его.
    e.audio().stop();
    wait(&mut h, "звук не остановился", &|n| n.what.is_none());
    ed(&mut h).audition(k, Some(r));
    wait(&mut h, "помещение", &|n| n.len > 0.0 && n.what.is_some());
    let n = ed(&mut h).audio().now();
    assert!((n.len - (0.5 / 1.2 + 2.91 + 0.037)).abs() < 0.05, "{n:?}");
    ed(&mut h).open(room);
    steps(&mut h, 3);
    click(&mut h, "Щелчок");
    wait(&mut h, "щелчок", &|n| n.what.as_deref() == Some("reverb test") && n.len > 2.9);
}

#[test]
fn alias_group_created_and_deleted_in_tree() {
    let (_t, mut h) = harness();
    steps(&mut h, 3);
    let q = ed(&mut h).s.create(*b"QUST", "EmptyQuest").unwrap();
    ed(&mut h).open_quest(q);
    steps(&mut h, 3);
    click(&mut h, "Алиасы");
    click(&mut h, "+ Группа");
    click(&mut h, "Базовое имя");
    h.get_by_label("Базовое имя").type_text("Guard");
    steps(&mut h, 3);
    assert_eq!(h.get_by_label("Базовое имя").value().as_deref(), Some("Guard"));
    click(&mut h, "Создать");
    assert_eq!(ed(&mut h).s.aliases(q).len(), 2);
    click(&mut h, "Удалить группу");
    click(&mut h, "Отмена");
    assert_eq!(ed(&mut h).s.aliases(q).len(), 2);
    click(&mut h, "Удалить группу");
    click(&mut h, "Удалить");
    assert!(ed(&mut h).s.aliases(q).is_empty());
    ed(&mut h).s.undo().unwrap();
    assert_eq!(ed(&mut h).s.aliases(q)[0].1, "Guard00");
}

/// NPC, который в игре один: других квест в роли не берёт.
fn person(s: &mut Session, name: &str) -> Key {
    let k = s.create(*b"NPC_", name).unwrap();
    let f = s.int_at(k, "Config.Flags").unwrap();
    s.edit(k, &[EOp::Set("Config.Flags".into(), EVal::Val(Val::Int(f | 0x20)))]).unwrap();
    k
}
/// Выбрать запись в общем окне выбора.
fn take(h: &mut Harness<'static, fk_app::App>, name: &str) {
    steps(h, 2);
    h.event(eframe::egui::Event::Text(name.into()));
    steps(h, 2);
    h.key_press(eframe::egui::Key::Enter);
    steps(h, 3);
}
/// Квест «принеси» целиком через окно: заготовка, правка разговора, узел от верёвочки, прогон, отмена и сохранение.
#[test]
fn story_tab_builds_a_quest_from_a_template() {
    use eframe::egui::{Event, Key as K, Modifiers};
    use fk_core::plot::{Kind, Spot};
    let (t, mut h) = harness();
    let src = t.path().join("Source/Scripts");
    std::fs::create_dir_all(&src).unwrap();
    for (n, x) in [
        ("Form", "ScriptName Form Hidden\n"), ("Quest", "ScriptName Quest extends Form Hidden\nBool Function SetStage(Int a) native\nFunction CompleteAllObjectives() native\nFunction SetObjectiveDisplayed(Int a, Bool b = true, Bool c = false) native\nFunction SetObjectiveCompleted(Int a, Bool b = true) native\n"),
        ("Alias", "ScriptName Alias Hidden\nQuest Function GetOwningQuest() native\n"), ("ReferenceAlias", "ScriptName ReferenceAlias extends Alias Hidden\nObjectReference Function GetReference() native\n"), ("LocationAlias", "ScriptName LocationAlias extends Alias Hidden\n"),
        ("TopicInfo", "ScriptName TopicInfo extends Form Hidden\nQuest Function GetOwningQuest() native\n"), ("ObjectReference", "ScriptName ObjectReference extends Form Hidden\nFunction AddItem(Form a, Int b = 1, Bool c = false) native\nFunction RemoveItem(Form a, Int b = 1, Bool c = false, ObjectReference d = None) native\n"),
        ("Actor", "ScriptName Actor extends ObjectReference Hidden\n"), ("Game", "ScriptName Game Hidden\nActor Function GetPlayer() global native\n"),
    ] { std::fs::write(src.join(format!("{n}.psc")), x).unwrap(); }
    steps(&mut h, 2);
    let (smith, chest) = { let s = &mut ed(&mut h).s; let v = (person(s, "SmithNpc"), person(s, "ThiefNpc")); s.edit(v.0, &[EOp::Set("Name".into(), EVal::Val(Val::Str("Кузнец".into())))]).unwrap(); v };
    let sword = ed(&mut h).s.resolve("AlphaSword").unwrap();
    click(&mut h, "Скрипты");
    click(&mut h, "Обновить");
    settle(&mut h);
    click(&mut h, "Квест");
    click(&mut h, "Заготовка…");
    // Запись выбирают в общем окне выбора.
    for (what, name) in [("Кто даёт задание", "SmithNpc"), ("Что принести", "AlphaSword"), ("Где лежит", "ThiefNpc")] {
        h.query_all_by_label(what).last().unwrap().click();
        steps(&mut h, 2);
        h.event(Event::Text(name.into()));
        steps(&mut h, 2);
        h.key_press(K::Enter);
        steps(&mut h, 3);
    }
    click(&mut h, "Создать квест");
    assert!(!failed(&mut h), "{:?}", ed(&mut h).msg.as_ref().map(|m| &m.0));
    let q = ed(&mut h).s.resolve("MyQuest01").unwrap();
    assert_eq!(ed(&mut h).qw.key, Some(q));
    let look = |h: &mut Harness<'static, fk_app::App>| { let t = std::time::Instant::now(); loop { steps(h, 2); let d = ed(h).drawing(q); if ed(h).plot_ready() { if let Some(d) = d { return d } } assert!(t.elapsed().as_secs() < 20, "схема не построилась"); std::thread::sleep(std::time::Duration::from_millis(5)); } };
    let d = look(&mut h);
    assert!(d.troubles.is_empty(), "{:?}", d.troubles);
    let count = |d: &fk_app::plot::Drawing, k: Kind| d.plot.nodes.iter().filter(|n| n.kind() == k).count();
    assert_eq!([Kind::Talk, Kind::Wait, Kind::Step, Kind::End].map(|k| count(&d, k)), [2, 1, 2, 1]);
    let _ = (smith, chest, sword);
    // Разговор: слова меняются, запись остаётся.
    look(&mut h);
    h.query_all_by_label("Узел: Кузнец").next().or_else(|| h.query_all_by_label("Узел: SmithNpc").next()).expect("узел разговора").click();
    steps(&mut h, 3);
    let Some(Spot::Talk(root)) = ed(&mut h).qw.plot.sel.clone() else { panic!("{:?}", ed(&mut h).qw.plot.sel) };
    let before = ed(&mut h).s.talk_infos(root);
    {
        let t = ed(&mut h).qw.plot.talk.as_mut().unwrap();
        assert!(t.text.contains("согласен"), "{}", t.text);
        t.text = t.text.replace("Возьмёшься?", "Поможешь мне?").replace("  → конец", "  → подумает  → конец");
        t.focus = true;
    }
    steps(&mut h, 2);
    h.key_press_modifiers(Modifiers::COMMAND, K::Enter);
    steps(&mut h, 3);
    assert!(!failed(&mut h), "{:?}", ed(&mut h).msg.as_ref().map(|m| &m.0));
    assert_eq!(ed(&mut h).s.talk_infos(root), before);
    assert!(before.iter().any(|(_, i)| ed(&mut h).s.lines(*i)[0].text.ends_with("Поможешь мне?")));
    // Имя, которого не было, стало стадией, и лист показывает его же.
    let d = look(&mut h);
    let new = d.plot.nodes.iter().find(|n| n.title == "подумает").expect("новая стадия").spot().clone();
    assert!(ed(&mut h).qw.plot.talk.as_ref().unwrap().text.contains("→ подумает"));
    assert!(d.troubles.iter().any(|t| t.spot == new));
    // Ошибка в листе ничего не портит и ждёт исправления.
    let step = ed(&mut h).s.position();
    ed(&mut h).qw.plot.talk.as_mut().unwrap().text += "\n    > Ещё\n        Никто: Эй";
    steps(&mut h, 2);
    assert!(h.query_all_by_label_contains("говорящего «Никто» нет").count() > 0);
    click(&mut h, "Записать");
    assert!(failed(&mut h) && ed(&mut h).s.position() == step);
    let t0 = ed(&mut h).qw.plot.talk.as_mut().unwrap();
    t0.text = t0.text.replace("\n    > Ещё\n        Никто: Эй", "");
    // Узел, который вырос из верёвочки, отменяется вместе с ней.
    ed(&mut h).add_node(q, fk_core::plot::New::End(false), eframe::egui::pos2(900.0, 300.0), Some((new.clone(), None, 0)));
    let d = look(&mut h);
    assert_eq!(count(&d, Kind::End), 2);
    assert!(d.troubles.iter().all(|t| t.spot != new), "{:?}", d.troubles);
    h.key_press_modifiers(Modifiers::COMMAND, K::Z);
    steps(&mut h, 3);
    assert_eq!(count(&look(&mut h), Kind::End), 1);
    // Прогон до награды.
    look(&mut h);
    click(&mut h, "Прогон");
    for x in ["Возьмусь", "Игрок взял", "Всё сделано"] {
        let b = h.query_all_by_label_contains(x).next().unwrap_or_else(|| panic!("нет «{x}»"));
        b.click();
        steps(&mut h, 2);
    }
    assert!(h.query_all_by_label("Квест пройден").count() == 1);
    click(&mut h, "Закончить");
    // Сохранение: скрипты собраны, расположение лежит рядом с исходниками.
    ed(&mut h).save(false);
    settle(&mut h);
    assert!(!failed(&mut h), "{:?}", ed(&mut h).msg.as_ref().map(|m| &m.0));
    let made: Vec<String> = std::fs::read_dir(t.path().join("Scripts")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert!(made.iter().any(|n| n.starts_with("QF_MyQuest01")) && made.iter().filter(|n| n.starts_with("TIF_")).count() == 3, "{made:?}");
    let places = std::fs::read_to_string(src.join("Ui.esp.plot.txt")).unwrap();
    assert!(places.contains("согласен") && places.contains("подумает"), "{places}");
}

/// Квест с нуля одними людьми, предметами и местами. Слова «алиас» на вкладке «Сюжет» нет нигде.
#[test]
fn a_quest_from_scratch_never_mentions_aliases() {
    use fk_core::plot::{Cause, New, Spot};
    let (_t, mut h) = harness();
    steps(&mut h, 2);
    { let s = &mut ed(&mut h).s; person(s, "SmithNpc"); person(s, "ThiefNpc"); s.create(*b"NPC_", "AnyGuard").unwrap(); }
    click(&mut h, "Квест");
    let quest = |h: &mut Harness<'static, fk_app::App>, n: &str| {
        click(h, "+ Квест");
        h.event(eframe::egui::Event::Text(n.into()));
        steps(h, 1);
        h.key_press(eframe::egui::Key::Enter);
        steps(h, 3);
        ed(h).s.resolve(n).unwrap()
    };
    let ready = |h: &mut Harness<'static, fk_app::App>, q: Key| { let t = std::time::Instant::now(); loop { steps(h, 2); let d = ed(h).drawing(q); if ed(h).plot_ready() { if let Some(d) = d { return d } } assert!(t.elapsed().as_secs() < 20); std::thread::sleep(std::time::Duration::from_millis(5)); } };
    let clean = |h: &mut Harness<'static, fk_app::App>, at: &str| {
        // Вкладка «Алиасы» рядом осталась: она для тех, кому нужны тонкости.
assert_eq!(h.query_all_by_label_contains("лиас").count(), h.query_all_by_label("Алиасы").count(), "{at}: на вкладке всплыл алиас");
    };
    let q = quest(&mut h, "ScratchQuest");
    let at = |x: f32| eframe::egui::pos2(x, 0.0);
    ed(&mut h).add_node(q, New::Talk, at(300.0), Some((Spot::Start, None, 0)));
    ready(&mut h, q);
    clean(&mut h, "разговор");
    click(&mut h, "Персонаж…");
    take(&mut h, "SmithNpc");
    let talk = ed(&mut h).qw.plot.sel.clone().unwrap();
    ed(&mut h).add_node(q, New::Step, at(600.0), Some((talk, None, 0)));
    let step = ed(&mut h).qw.plot.sel.clone().unwrap();
    ed(&mut h).add_node(q, New::Wait(Cause::Taken), at(900.0), Some((step.clone(), None, 0)));
    ready(&mut h, q);
    clean(&mut h, "ожидание");
    assert!(h.query_all_by_label("не выбрано").count() > 0);
    // Предмет — и сразу вопрос, где он лежит.
    click(&mut h, "Предмет…");
    take(&mut h, "AlphaSword");
    assert!(h.query_all_by_label_contains("Где лежит «").count() == 1);
    click(&mut h, "У персонажа…");
    take(&mut h, "ThiefNpc");
    assert!(!failed(&mut h), "{:?}", ed(&mut h).msg.as_ref().map(|m| &m.0));
    let d = ready(&mut h, q);
    let Some(Spot::Wait(a, _)) = ed(&mut h).qw.plot.sel.clone() else { panic!() };
    assert!(d.plot.wires.iter().any(|w| w.from == step && matches!(w.to, Spot::Wait(b, _) if b == a)), "{:?}", d.plot.wires);
    assert_eq!(ed(&mut h).s.roles(q).into_iter().map(|r| r.1).collect::<Vec<_>>(), ["ThiefNpc", "AlphaSword"]);
    clean(&mut h, "предмет выбран");
    // Другой NPC: обычного стражника программа не берёт и говорит об этом словами.
    click(&mut h, "Другое");
    click(&mut h, "Персонаж…");
    take(&mut h, "AnyGuard");
    assert!(failed(&mut h) && ed(&mut h).msg.as_ref().unwrap().0.contains("может быть много"), "{:?}", ed(&mut h).msg.as_ref().map(|m| &m.0));
    // Цель: маркер встал сам и виден рядом.
    ed(&mut h).qw.plot.sel = Some(step.clone());
    ready(&mut h, q);
    click(&mut h, "Новая цель");
    h.event(eframe::egui::Event::Text("Вернуть меч".into()));
    steps(&mut h, 1);
    h.key_press(eframe::egui::Key::Enter);
    ready(&mut h, q);
    assert!(h.query_all_by_label("Маркер: AlphaSword").count() == 1);
    clean(&mut h, "шаг");
    // Имя стадии, ещё не записанное в файл, переживает создание другого квеста.
    let Spot::Stage(n) = step else { panic!() };
    ed(&mut h).name_for_view(q, &[(n, "взял дело".into())]);
    quest(&mut h, "NextQuest");
    ed(&mut h).open_quest(q);
    assert!(ready(&mut h, q).plot.nodes.iter().any(|x| x.title == "взял дело"));
}
