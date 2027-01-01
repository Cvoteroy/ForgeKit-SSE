//! Горячие клавиши: каждая нажимается через настоящую обработку событий egui.
use eframe::egui::{self, Key as K, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use fk_app::{Editor, Mode, Screen};
use fk_core::session::*;

type H = Harness<'static, fk_app::App>;
const CTRL: Modifiers = Modifiers::COMMAND;
const SHIFT: Modifiers = Modifiers::SHIFT;
const BOTH: Modifiers = Modifiers { shift: true, ..Modifiers::COMMAND };

/// Настройки у тестов общие, поэтому они идут по одному.
fn start() -> (std::sync::MutexGuard<'static, ()>, tempfile::TempDir, H) {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    static DIR: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    DIR.get_or_init(|| {
        let t = tempfile::tempdir().unwrap();
        unsafe { std::env::set_var("APPDATA", t.path()) };
        t
    });
    let t = tempfile::tempdir().unwrap();
    let mut s = Session::load(t.path(), &[], ActiveSpec::New { name: "Ui.esp".into(), light: true, version: 1.7 }, "russian").unwrap();
    for n in ["AlphaSword", "BetaSword", "GammaAxe"] { s.create(*b"WEAP", n).unwrap(); }
    s.create(*b"QUST", "UiQuest").unwrap();
    let mut app = fk_app::App::new(Some(t.path().display().to_string()), None, None);
    let mut e = Editor::new(s);
    e.dock = fk_app::Dock::in_memory();
    e.preview.start = Some(Box::new(|| Err("в этом тесте не нужен".into())));
    app.screen = Screen::Edit(Box::new(e));
    let mut h = Harness::builder().with_size([1500.0, 900.0]).with_accessibility_check(false).build_ui_state(|ui, a: &mut fk_app::App| a.draw(ui), app);
    ready(&mut h);
    (one, t, h)
}
/// Дождаться фоновой работы: таблица собирается в другом потоке.
fn ready(h: &mut H) {
    let t = std::time::Instant::now();
    h.run_steps(3);
    while ed(h).busy() {
        assert!(t.elapsed().as_secs() < 20, "работа в фоне не закончилась");
        std::thread::sleep(std::time::Duration::from_millis(5));
        h.run_steps(1);
    }
    h.run_steps(3);
}
fn ed(h: &mut H) -> &mut Editor {
    match &mut h.state_mut().screen { Screen::Edit(e) => e, _ => panic!("не редактор") }
}
fn press(h: &mut H, m: Modifiers, k: K) {
    h.key_press_modifiers(m, k);
    ready(h);
}
fn kind(h: &mut H, t: &str) {
    h.event(egui::Event::Text(t.into()));
    ready(h);
}
fn name(h: &mut H) -> String {
    let e = ed(h);
    e.current.and_then(|k| e.s.row(k)).map(|r| r.edid.to_string()).unwrap_or_default()
}
fn chosen(h: &mut H) -> Vec<String> {
    let e = ed(h);
    let mut v: Vec<String> = e.sel.iter().filter_map(|k| e.s.row(*k)).map(|r| r.edid.to_string()).collect();
    v.sort();
    v
}

#[test]
fn records_are_reached_and_renamed_without_the_mouse() {
    let (_one, _t, mut h) = start();
    // Ctrl+P: найти и перейти, даже если показан другой тип.
    press(&mut h, CTRL, K::P);
    kind(&mut h, "Gamma");
    press(&mut h, Modifiers::NONE, K::Enter);
    assert_eq!(name(&mut h), "GammaAxe");
    // Список команд выполняет то же, что клавиша.
    press(&mut h, BOTH, K::P);
    kind(&mut h, "дублировать зап");
    press(&mut h, Modifiers::NONE, K::Enter);
    assert!(ed(&mut h).s.resolve("GammaAxeCopy01").is_ok());
    assert!(h.query_by_label("Список команд").is_none());
    press(&mut h, CTRL, K::Z);
    assert!(ed(&mut h).s.resolve("GammaAxeCopy01").is_err());
    // Esc закрывает его, ничего не сделав.
    press(&mut h, BOTH, K::P);
    assert!(h.query_by_label("Список команд").is_some());
    press(&mut h, Modifiers::NONE, K::Escape);
    assert!(h.query_by_label("Список команд").is_none());

    // Боковые кнопки мыши ходят по истории.
    h.get_by_label("AlphaSword").click();
    ready(&mut h);
    let side = |h: &mut H, button| {
        for pressed in [true, false] { h.event(egui::Event::PointerButton { pos: egui::pos2(700.0, 5.0), button, pressed, modifiers: Modifiers::NONE }); }
        ready(h);
    };
    side(&mut h, egui::PointerButton::Extra1);
    assert_eq!(name(&mut h), "GammaAxe");
    side(&mut h, egui::PointerButton::Extra2);
    assert_eq!(name(&mut h), "AlphaSword");

    press(&mut h, CTRL, K::P);
    kind(&mut h, "GammaAxe");
    press(&mut h, Modifiers::NONE, K::Enter);
    let k = ed(&mut h).current.unwrap();
    press(&mut h, Modifiers::NONE, K::F2);
    kind(&mut h, "BetaSword");
    h.get_by_label("Переименовать").click();
    ready(&mut h);
    assert_eq!(ed(&mut h).s.row(k).unwrap().edid.to_string(), "GammaAxe", "имя занято");
    press(&mut h, Modifiers::NONE, K::Escape);
    press(&mut h, Modifiers::NONE, K::F2);
    kind(&mut h, "DeltaAxe");
    h.get_by_label("Переименовать").click();
    ready(&mut h);
    assert_eq!((ed(&mut h).s.row(k).unwrap().edid.to_string(), name(&mut h)), ("DeltaAxe".into(), "DeltaAxe".into()));
}

#[test]
fn the_table_is_walked_and_copied_from_the_keyboard() {
    let (_one, _t, mut h) = start();
    h.get_by_label("AlphaSword").click();
    ready(&mut h);
    press(&mut h, Modifiers::NONE, K::End);
    assert_eq!(chosen(&mut h), ["GammaAxe"]);
    press(&mut h, Modifiers::NONE, K::Home);
    assert_eq!(chosen(&mut h), ["AlphaSword"]);
    press(&mut h, SHIFT, K::ArrowDown);
    assert_eq!((chosen(&mut h), name(&mut h)), (vec!["AlphaSword".to_string(), "BetaSword".into()], "BetaSword".into()));
    press(&mut h, SHIFT, K::End);
    assert_eq!(chosen(&mut h).len(), 3);
    press(&mut h, SHIFT, K::Home);
    assert_eq!(chosen(&mut h), ["AlphaSword"], "выделение тянется от прежнего начала");
    press(&mut h, SHIFT, K::PageDown);
    h.event(egui::Event::Copy);
    h.run_steps(1);
    let t = h.output().platform_output.commands.iter().find_map(|c| if let egui::OutputCommand::CopyText(t) = c { Some(t.clone()) } else { None });
    assert_eq!(t.as_deref(), Some("AlphaSword\r\nBetaSword\r\nGammaAxe"));
    // В поле поиска стрелки и копирование принадлежат ему.
    press(&mut h, CTRL, K::F);
    press(&mut h, Modifiers::NONE, K::Home);
    assert_eq!(chosen(&mut h).len(), 3);
}

#[test]
fn tabs_windows_and_size() {
    let (_one, _t, mut h) = start();
    let shown = |h: &mut H, t: &str| h.query_all_by_label(t).count() > 0;
    let first = ed(&mut h).mode;
    press(&mut h, CTRL, K::Tab);
    assert!(first == Mode::Table && ed(&mut h).mode == Mode::Quest);
    press(&mut h, BOTH, K::Tab);
    assert!(ed(&mut h).mode == Mode::Table);
    // Таблицу закрыть нельзя, квест — можно, и он возвращается.
    press(&mut h, CTRL, K::W);
    assert!(shown(&mut h, "Таблица"));
    press(&mut h, CTRL, K::Num2);
    press(&mut h, CTRL, K::W);
    assert!(!shown(&mut h, "Квест") && ed(&mut h).mode == Mode::Table);
    press(&mut h, BOTH, K::T);
    assert!(shown(&mut h, "Квест") && ed(&mut h).mode == Mode::Quest);
    // Окно впереди закрывается раньше панели, а удержанная клавиша не закрывает всё подряд.
    press(&mut h, CTRL, K::Comma);
    assert!(ed(&mut h).options);
    for _ in 0..3 {
        h.event(egui::Event::Key { key: K::W, physical_key: None, pressed: true, repeat: false, modifiers: CTRL });
        h.run_steps(2);
    }
    h.event(egui::Event::Key { key: K::W, physical_key: None, pressed: false, repeat: false, modifiers: CTRL });
    ready(&mut h);
    assert!(!ed(&mut h).options && shown(&mut h, "Квест"));

    for k in [K::Plus, K::Equals] { press(&mut h, CTRL, k); }
    assert!((h.ctx.zoom_factor() - 1.2).abs() < 1e-3, "{}", h.ctx.zoom_factor());
    press(&mut h, CTRL, K::Minus);
    assert!((h.ctx.zoom_factor() - 1.1).abs() < 1e-3);
    press(&mut h, CTRL, K::Num0);
    assert_eq!(h.ctx.zoom_factor(), 1.0);
}

#[test]
fn scripts_are_searched_and_edited_by_lines() {
    let (_one, _t, mut h) = start();
    let before = ed(&mut h).s.active.records.len();
    h.query_all_by_label("Скрипты").next().unwrap().click();
    ready(&mut h);
    h.get_by_label("+ Скрипт").click();
    ready(&mut h);
    kind(&mut h, "UiScript");
    h.get_by_label("Создать").click();
    ready(&mut h);
    ed(&mut h).code.docs[0].text = "ScriptName UiScript\nFunction One()\n\tTwo()\nEndFunction\nFunction Two()\nEndFunction\n".into();
    ready(&mut h);
    let id = egui::Id::unique(("codetext", &"UiScript".to_string()));
    let sel = |h: &mut H| { let r = egui::text_edit::TextEditState::load(&h.ctx, id).unwrap().cursor.char_range().unwrap(); let (a, b): (usize, usize) = (r.primary.index.into(), r.secondary.index.into()); (a.min(b), a.max(b)) };
    let at = |h: &mut H, n: usize| {
        let mut st = egui::text_edit::TextEditState::load(&h.ctx, id).unwrap_or_default();
        st.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(n))));
        st.store(&h.ctx, id);
        h.ctx.memory_mut(|m| m.request_focus(id));
        h.run_steps(2);
    };
    let text = |h: &mut H| ed(h).code.docs[0].text.clone();
    at(&mut h, 0);
    press(&mut h, CTRL, K::F);
    kind(&mut h, "two");
    // Enter ищет дальше и из поля не уходит: второй Enter ничего в коде не портит.
    let was = text(&mut h);
    press(&mut h, Modifiers::NONE, K::Enter);
    press(&mut h, Modifiers::NONE, K::Enter);
    assert_eq!(text(&mut h), was);
    // F3 возвращает в код, и найденное там выделено.
    press(&mut h, SHIFT, K::F3);
    let one = sel(&mut h);
    press(&mut h, Modifiers::NONE, K::F3);
    let two = sel(&mut h);
    assert_eq!((&was[one.0..one.1], &was[two.0..two.1], one.0 < two.0), ("Two", "Two", true));
    press(&mut h, Modifiers::NONE, K::F3);
    assert_eq!(sel(&mut h), one, "по кругу");
    // Одна замена и переход к следующему.
    press(&mut h, CTRL, K::H);
    h.query_all_by_label("Заменить на").last().unwrap().focus();
    h.run_steps(2);
    kind(&mut h, "Second");
    h.get_by_label("Заменить").click();
    ready(&mut h);
    assert_eq!((text(&mut h).find("\tSecond()").is_some(), text(&mut h).contains("Function Two()")), (true, true));
    h.get_by_label("Заменить всё").click();
    ready(&mut h);
    assert_eq!(text(&mut h).matches("Second()").count(), 2);
    // Замена отменяется, как обычный набор.
    at(&mut h, 0);
    press(&mut h, CTRL, K::Z);
    assert!(text(&mut h).contains("Two()"), "{}", text(&mut h));
    press(&mut h, CTRL, K::Y);
    assert_eq!(text(&mut h), was.replace("Two", "Second"));
    // Строка 3 — к ней ведёт Ctrl+G, от неё к объявлению — F12.
    press(&mut h, CTRL, K::G);
    kind(&mut h, "3");
    press(&mut h, Modifiers::NONE, K::Enter);
    let line = |h: &mut H| { let n = sel(h).0; text(h)[..n].matches('\n').count() + 1 };
    assert_eq!(line(&mut h), 3);
    let n = sel(&mut h).0 + 2;
    at(&mut h, n);
    press(&mut h, Modifiers::NONE, K::F12);
    assert_eq!(line(&mut h), 5);
    // Правка строк; Ctrl+D здесь повторяет строку, а не запись таблицы.
    at(&mut h, n);
    press(&mut h, CTRL, K::D);
    assert_eq!(text(&mut h).matches("\tSecond()\n").count(), 2);
    press(&mut h, BOTH, K::K);
    press(&mut h, CTRL, K::Slash);
    assert!(text(&mut h).contains("\n; EndFunction\n") || text(&mut h).contains("\t; Second()"), "{}", text(&mut h));
    press(&mut h, CTRL, K::Slash);
    assert_eq!(text(&mut h).matches(';').count(), 0);
    press(&mut h, Modifiers::ALT, K::ArrowUp);
    assert_ne!(text(&mut h), was.replace("Two", "Second"));
    press(&mut h, Modifiers::ALT, K::ArrowDown);
    assert_eq!(text(&mut h), was.replace("Two", "Second"));
    assert_eq!(ed(&mut h).s.active.records.len(), before);
    // Скрипт закрывается вместо панели; изменённый сначала спросит.
    press(&mut h, CTRL, K::W);
    assert!(h.query_by_label("Скрипт не сохранён").is_some());
    h.get_by_label("Закрыть без сохранения").click();
    ready(&mut h);
    assert!(ed(&mut h).code.docs.is_empty() && h.query_all_by_label("Скрипты").count() > 0);
}
