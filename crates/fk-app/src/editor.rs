//! Главное окно: дерево типов, таблица записей, форма, сравнение, ссылки, проверка.
pub mod alias;
pub mod assist;
pub mod basics;
mod bodies;
pub mod boughs;
pub mod cards;
mod cells;
pub mod checks;
mod code;
pub mod copies;
pub mod faces;
pub mod files;
pub mod flat;
pub mod lod;
mod loot;
pub mod deeds;
pub mod manager;
pub mod pack;
pub mod crops;
pub mod dock;
pub mod drive;
pub mod keys;
pub mod kinds;
mod graph;
mod launcher;
pub mod layers;
pub mod pile;
pub mod plot;
pub mod hunt;
mod palette;
pub mod proctree;
mod quest;
mod refs;
mod scene;
pub mod screen;
pub mod skies;
pub mod stars;
mod story;
pub mod story_text;
pub mod texts;
pub mod voice;
pub mod landmode;
pub mod navgen;
pub mod navmode;
pub mod navprops;
pub mod regions;
pub mod wide;
mod flowmode;
pub mod relief;
mod options;
pub mod tools;
mod typing;
pub mod view;
pub mod work;
pub mod world;

use crate::dialogs::{engine_settings, BulkAct, BulkDlg, Create, Picker, ScriptAct, ScriptDlg, Target};
use crate::form::{Act, Form};
use crate::{named, ACCENT, ERR, OKC};
use eframe::egui::{self, Key as K, Modifiers, RichText, Ui};
use egui_extras::{Column, TableBuilder};
use fk_core::pex::Library;
use fk_core::plugin::RecHeader;
use fk_core::query::{cells, columns, Cell, Query};
use fk_core::schema::{schema, RecordDef};
use fk_core::session::*;
use fk_core::tree::{self, Decoded};
use fk_core::{env, sig_str, Sig};
use dock::Pane;
use keys::Cmd;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

const CATS: [&str; 8] = ["Предметы", "Персонажи", "Магия", "Квесты и диалоги", "Мир", "Эффекты и вид", "Звук", "Служебные"];
/// Раздел для типов, которых в схеме нет. Разделы сравниваются по этим строкам, переводятся только при показе.
const OTHER: &str = "Прочее";
/// Место нового окна: ниже меню и вкладок. Без него egui ставит окно в самый угол, поверх меню.
fn below_menu(ctx: &egui::Context) -> egui::Pos2 {
    ctx.content_rect().left_top() + egui::vec2(60.0, 120.0)
}
/// Начать ввод в поле с готовым текстом: он выделен целиком, и набранное его заменяет. Без этого курсор остаётся там, где стоял
/// в прошлом окне, и новое имя вставляется в середину предложенного.
fn begin(ui: &Ui, r: &egui::Response, text: &str) {
    use egui::text::{CCursor, CCursorRange};
    let mut st = egui::TextEdit::load_state(ui.ctx(), r.id).unwrap_or_default();
    st.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(text.chars().count()))));
    st.store(ui.ctx(), r.id);
    r.request_focus();
}
/// Наибольший размер боковой части панели: основной достаётся `keep` точек, а когда места мало — половина.
/// Иначе в тесной панели части ложатся друг на друга.
fn side(room: f32, keep: f32) -> f32 {
    (room - keep).max(room * 0.5).max(1.0)
}

/// Папка дерева вместе с вложенными.
fn branch(ui: &mut Ui, b: &fk_core::folders::Branch, cur: Option<&str>, pick: &mut dyn FnMut(String)) {
    let mut line = |ui: &mut Ui| {
        let r = ui.add(egui::Button::selectable(cur == Some(b.path.as_str()), &b.name).right_text(RichText::new(b.count.to_string()).weak()).min_size([ui.available_width(), 19.0].into()));
        if r.clicked() { pick(b.path.clone()) }
    };
    if b.kids.is_empty() { ui.horizontal(|ui| { ui.add_space(18.0); line(ui) }); return }
    let id = ui.make_persistent_id(("folder", &b.path));
    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false).show_header(ui, line).body(|ui| for k in b.kids.values() { branch(ui, k, cur, pick) });
}
/// Живут внутри ячеек и тем: открываются на вкладке «Содержимое».
const HIDDEN_TYPES: &[&[u8; 4]] = &[b"REFR", b"ACHR", b"PGRE", b"PMIS", b"PARW", b"PBEA", b"PFLA", b"PCON", b"PBAR", b"PHZD", b"LAND", b"NAVM", b"NAVI", b"INFO"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Scope {
    All,
    Cat(&'static str),
    Sig(Sig),
}

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Fields,
    Compare,
    Refs,
    Nested,
}

enum RefState {
    Building(Receiver<Refs>),
    Ready(Arc<Refs>),
}

fn id_warn() -> &'static str {
    t!("Файлы с FormID в имени (FaceGen, озвучка .fuz) и сохранения игры со старыми номерами нужно обновить отдельно.")
}

/// Что показано в середине окна.
#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Mode {
    Table,
    Quest,
    Scripts,
    Story,
    World,
    Voice,
}

/// Запрос имени для новой записи или скрипта.
struct Ask {
    kind: AskKind,
    text: String,
    /// Родительский скрипт.
    ext: String,
    err: Option<String>,
    focus: bool,
}
#[derive(Clone, Copy)]
enum AskKind {
    Quest,
    Branch(Key),
    Topic(Key, Option<Key>),
    Scene(Key),
    Package(Key),
    Story(Sig, Key),
    /// Новая ячейка или копия этой.
    Cell(Option<Key>),
    World,
    Region,
    /// Новая анимация или путь камеры: родитель и предыдущая.
    Bough(Sig, Option<Key>, Option<Key>),
    Weather,
    /// Новый эффект экрана.
    Screen,
    /// Другой EditorID этой записи.
    Rename(Key),
    /// Новый перк в дерево навыка.
    Perk(Key, [f32; 2]),
    Script,
}
impl Ask {
    fn new(kind: AskKind, text: String) -> Ask {
        Ask { kind, text, ext: "Quest".into(), err: None, focus: true }
    }
}

enum Confirm {
    /// Файл изменён другой программой.
    Overwrite,
    Close,
    Back,
    Remove(Vec<Key>),
    /// Закрыть вкладку скрипта без сохранения.
    CloseDoc(String),
}

struct Meta {
    author: String,
    desc: String,
    light: bool,
    err: Option<String>,
}

type Cached = (Key, u64, u16, RecHeader, Arc<Result<Decoded, String>>, &'static RecordDef);
type ViewKey = (String, Scope, u64, (usize, bool), usize);

pub struct Editor {
    pub s: Session,
    pub query: String,
    pub scope: Scope,
    sort: (usize, bool),
    pub view: Vec<u32>,
    view_key: Option<ViewKey>,
    /// Выбранная папка типа: строчными буквами, части через `\`.
    folder: Option<String>,
    folders: HashMap<Sig, (u64, fk_core::folders::Folders)>,
    /// Показывать только записи активного плагина: «Show edited forms only» в CK.
    pub edited: bool,
    cells: HashMap<Key, Vec<Cell>>,
    cells_rev: (Scope, u64),
    counts: (u64, HashMap<Sig, usize>),
    pub sel: HashSet<Key>,
    anchor: usize,
    pub current: Option<Key>,
    back: Vec<Key>,
    fwd: Vec<Key>,
    scroll_to: Option<usize>,
    tab: Tab,
    show_empty: bool,
    field_filter: String,
    refs: RefState,
    ref_cache: Option<(Key, u64, Vec<Key>)>,
    pub loot: loot::LootView,
    pub deeds: Option<deeds::Deeds>,
    pub pile: Option<pile::Pile>,
    pub checks: checks::Checks,
    pub keymap: keys::Keys,
    pub maps: relief::Maps,
    pub wide: wide::Wide,
    pub stars: stars::Stars,
    pub boughs: boughs::Boughs,
    pub basics: basics::Basics,
    pub screens: screen::Screens,
    pub skies: skies::Skies,
    pub general: options::General,
    /// Цвета и видимость видов записей.
    pub kinds: kinds::Kinds,
    cmp_cache: Option<(Key, u64, Vec<(String, Vec<Option<String>>)>, bool)>,
    cmp_diff: bool,
    pub picker: Option<Picker>,
    pub files: files::Files,
    pub cards: cards::Cards,
    /// Скопированные элементы списков.
    pub clips: Vec<fk_core::clip::Clip>,
    pub procs: proctree::ProcTree,
    ref_picker: Option<refs::RefPicker>,
    names: refs::Names,
    create: Option<Create>,
    bulk: Option<BulkDlg>,
    pub script: Option<ScriptDlg>,
    pub manager: manager::Manager,
    pub alias_uses: Option<manager::AliasUses>,
    lib: Option<Arc<Library>>,
    lib_rx: Option<Receiver<(Arc<Library>, code::Sources)>>,
    pub mode: Mode,
    ask: Option<Ask>,
    pub qw: quest::QuestWin,
    pub code: code::Code,
    story: boughs::Boughs,
    decs: (u64, HashMap<Key, Cached>),
    nested: Option<(Key, u64, String, Vec<(Key, String)>)>,
    nested_q: String,
    meta: Option<Meta>,
    /// Смена ObjectID: запись, введённый номер, ошибка.
    renum: Option<(Key, String, Option<String>)>,
    confirm: Option<Confirm>,
    /// Поле, в котором только что набирали путь к модели.
    typed_model: Option<(Key, String)>,
    /// Что удаляется, на какую ревизию посчитано, сколько своих и всего, и кто на это ссылается.
    losing: Option<(Vec<Key>, u64, usize, usize, Vec<(Key, Key)>)>,
    help: bool,
    pub options: bool,
    pub copies: copies::Copies,
    pub pack: pack::Pack,
    pub faces: faces::Faces,
    pub lod: lod::Lod,
    pub voice: voice::VoiceWin,
    pub texts: texts::Texts,
    audio: Option<crate::sound::Audio>,
    /// Звуки игры и модов; читаются тем потоком, которому понадобились первым.
    sounds: voice::Sounds,
    pub issues: Option<Vec<Issue>>,
    pub msg: Option<(String, bool, Instant)>,
    focus_search: bool,
    launcher: Option<launcher::Launcher>,
    closed: Vec<dock::Closed>,
    last_edit: Instant,
    pub dock: dock::Dock,
    pub preview: view::Preview,
    pub world: world::World,
    pub cells_view: cells::Cells,
    pub palette: palette::Palette,
    pub work: work::Work,
    /// Язык текстов: нужен, чтобы восстановить сеанс после сбоя.
    pub lang: String,
    /// К какой записи прокрутить таблицу, когда список будет готов.
    show: Option<Key>,
    quit: bool,
    leave: bool,
    pub form_width: f32,
}

impl Editor {
    pub fn new(s: Session) -> Editor {
        let (tx, rx) = channel();
        let base = s.base.clone();
        std::thread::spawn(move || tx.send(Refs::build(&base)));
        let msg = (!s.warnings.is_empty()).then(|| (s.warnings.join("; "), true, Instant::now()));
        let mut e = Editor {
            dock: Default::default(), preview: Default::default(), world: Default::default(), cells_view: Default::default(), palette: Default::default(), work: Default::default(), lang: "russian".into(), show: None,
            s, query: String::new(), scope: Scope::Cat(CATS[0]), sort: (0, false), view: vec![], view_key: None, folder: None, folders: HashMap::new(), edited: false,
            cells: HashMap::new(), cells_rev: (Scope::All, 0), counts: (u64::MAX, HashMap::new()), sel: HashSet::new(), anchor: 0, current: None,
            back: vec![], fwd: vec![], scroll_to: None, tab: Tab::Fields, show_empty: false, field_filter: String::new(),
            kinds: kinds::Kinds::load(), launcher: None, closed: vec![],
            files: Default::default(), cards: Default::default(), clips: vec![], refs: RefState::Building(rx), ref_cache: None, loot: Default::default(), deeds: None, pile: None, checks: Default::default(), keymap: keys::Keys::load(), maps: Default::default(), wide: Default::default(), stars: Default::default(), boughs: Default::default(), basics: Default::default(), screens: Default::default(), skies: Default::default(), general: Default::default(), cmp_cache: None, cmp_diff: true, picker: None, procs: Default::default(), ref_picker: None, names: Default::default(), create: None, bulk: None, renum: None, script: None, manager: Default::default(), alias_uses: None, lib: None, lib_rx: None, mode: Mode::Table, ask: None, qw: Default::default(), code: Default::default(), story: Default::default(), decs: (0, HashMap::new()), nested: None, nested_q: String::new(), meta: None,
            confirm: None, typed_model: None, losing: None, help: false, options: false, copies: Default::default(), pack: Default::default(), faces: Default::default(), lod: Default::default(), voice: Default::default(), texts: Default::default(), audio: None, sounds: Default::default(), issues: None, msg, focus_search: false, last_edit: Instant::now(), quit: false, leave: false, form_width: 0.0,
        };
        e.s.rules = options::load();
        e.world.handling = drive::Handling::load();
        e.general = options::General::load();
        e.work.copy_every = Duration::from_secs(e.general.copy as u64);
        e.scan_lib();
        e.log_opened();
        e
    }
    /// Перечитать собранные скрипты в фоне; до готовности работает прежний список.
    fn scan_lib(&mut self) {
        let (tx, rx) = channel();
        let data = self.data();
        // Список исходников готовим там же: на Windows чтение папки с 14 тысячами скриптов заметно.
        std::thread::spawn(move || {
            let lib = Arc::new(Library::scan(&data));
            let env = code::Sources::new(&data, &lib);
            tx.send((lib, env))
        });
        self.lib_rx = Some(rx);
    }
    /// Сменить язык окна. Подписи полей лежат в готовых разборах записей, поэтому они строятся заново.
    pub fn set_language(&mut self, l: fk_lang::Lang) {
        fk_lang::set(l);
        self.decs = (0, HashMap::new());
        (self.cmp_cache, self.nested, self.ref_cache, self.issues, self.msg) = (None, None, None, None, None);
        self.cells.clear();
        self.view_key = None;
        self.qw.forget();
        self.dock.translate();
    }
    fn dirty(&self) -> bool {
        self.s.dirty() || self.code.dirty() || self.world.flow.unsaved() > 0
    }

    fn say(&mut self, t: impl Into<String>, err: bool) {
        self.msg = Some((t.into(), err, Instant::now()));
    }
    fn done<T>(&mut self, r: anyhow::Result<T>, ok: impl FnOnce(&T) -> Option<String>) -> Option<T> {
        self.last_edit = Instant::now();
        match r {
            Ok(v) => {
                if let Some(t) = ok(&v) {
                    self.say(t, false);
                }
                Some(v)
            }
            Err(e) => {
                self.say(format!("{e:#}"), true);
                None
            }
        }
    }

    pub fn open(&mut self, k: Key) {
        if self.current == Some(k) {
            return;
        }
        self.s.seal();
        self.back.extend(self.current);
        self.fwd.clear();
        self.current = Some(k);
    }
    /// Перейти к записи и показать её в таблице.
    fn goto(&mut self, k: Key) {
        self.open(k);
        self.sel = HashSet::from([k]);
        if let Some(sig) = self.s.row(k).map(|r| r.sig) {
            let shown = match self.scope {
                Scope::All => true,
                Scope::Sig(s) => s == sig,
                Scope::Cat(c) => schema().get_or_common(sig).category == c,
            };
            if !shown {
                self.scope = Scope::Sig(sig);
                self.query.clear();
            }
            // Папка и «только изменённые» не должны прятать запись, к которой перешли.
            let lost = self.folder.as_ref().is_some_and(|f| !self.s.folder(k).is_some_and(|x| { let x = x.to_lowercase(); x == *f || x.starts_with(&format!("{f}\\")) }));
            if lost || !shown { self.folder = None }
            if self.edited && !self.s.active.records.contains_key(&k) { self.edited = false }
        }
        self.show = Some(k);
        self.refresh_view();
    }

    fn cols(&self) -> &'static [(&'static str, &'static str)] {
        match self.scope {
            Scope::Sig(s) => columns(s),
            _ => &[],
        }
    }

    fn selected(&self) -> Vec<Key> {
        // В других окнах выбрана ровно одна запись.
        if self.mode != Mode::Table {
            return self.current.into_iter().collect();
        }
        // В порядке таблицы, чтобы дубликаты и отчёты шли предсказуемо.
        let mut v: Vec<Key> = self.view.iter().map(|&i| self.s.rows[i as usize].key).filter(|k| self.sel.contains(k)).collect();
        if v.is_empty() {
            v.extend(self.current);
        }
        v
    }

    fn undo(&mut self, redo: bool) {
        self.last_edit = Instant::now() - Duration::from_secs(1);
        let undone = self.s.position();
        let r = if redo { self.s.redo() } else { self.s.undo() };
        if r.is_some() {
            // Код фрагмента живёт в исходнике скрипта: возвращаем его вместе с записью.
            self.replay_fragment(if redo { self.s.position() } else { undone }, redo);
        }
        if let Some(l) = r {
            self.say(format!("{}: {l}", if redo { t!("Повторено") } else { t!("Отменено") }), false);
        }
        if self.current.is_some_and(|k| !self.s.exists(k)) {
            self.current = None;
        }
        self.sel.retain(|k| self.s.exists(*k));
    }
    fn take_over(&mut self, k: Vec<Key>) {
        let n = k.len();
        self.run(t!("Перенос записей"), n, move |s| s.make_override(&k), move |e, r| {
            e.done(r, |_| Some(tf!("Перенесено записей: {n}")));
        });
    }
    fn duplicate(&mut self) {
        let k = self.selected();
        if k.is_empty() {
            return;
        }
        let r = self.s.duplicate(&k);
        if let Some(v) = self.done(r, |v| Some(tf!("Создано копий: {}", v.len()))) {
            self.goto(v[0]);
            self.sel = v.into_iter().collect();
        }
    }
    fn start_create(&mut self) {
        let sig = match self.scope {
            Scope::Sig(s) if no_create(s).is_none() => s,
            _ => self.current.and_then(|k| self.s.sig_of(k)).filter(|s| no_create(*s).is_none()).unwrap_or(*b"WEAP"),
        };
        let basis = self.current.filter(|k| self.s.sig_of(*k) == Some(*b"RACE")).or_else(|| self.s.resolve("NordRace").ok());
        self.create = Some(Create { sig, type_search: None, basis, heads: true, edid: String::new(), focus: true, err: None });
    }
    fn start_bulk(&mut self) {
        let k = self.selected();
        if !k.is_empty() {
            self.bulk = Some(BulkDlg::new(&self.s, k));
        }
    }
    fn start_renum(&mut self) {
        let Some(k) = self.current else { return };
        if key_plugin(k) == self.s.active.idx {
            self.renum = Some((k, format!("{:06X}", key_id(k)), None));
        } else {
            self.say(t!("FormID можно менять только у собственных записей активного плагина"), true);
        }
    }
    fn ask_remove(&mut self) {
        let k: Vec<Key> = self.selected().into_iter().filter(|k| self.s.active.records.contains_key(k)).collect();
        if k.is_empty() {
            self.say(t!("Выбранных записей нет в активном плагине — удалять нечего"), true);
        } else {
            self.confirm = Some(Confirm::Remove(k));
        }
    }
    /// Возвращает `true`, если нужно вернуться на стартовый экран.
    pub fn ui(&mut self, ui: &mut Ui) -> bool {
        self.general.paint(ui.ctx());
        let ctx = ui.ctx().clone();
        if (ctx.zoom_factor() - self.general.zoom).abs() > 1e-3 { ctx.set_zoom_factor(self.general.zoom) }
        if let RefState::Building(rx) = &self.refs {
            if let Ok(r) = rx.try_recv() {
                self.refs = RefState::Ready(Arc::new(r));
                self.ref_cache = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }
        if let Some((l, src)) = self.lib_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.lib = Some(l);
            self.lib_rx = None;
            self.code.set_sources(src);
        }
        if self.work.ctx.is_none() {
            self.work.ctx = Some(ctx.clone());
        }
        self.poll_work();
        if self.dirty() {
            ctx.request_repaint_after(Duration::from_secs(5));
        }
        self.listen_keys(&ctx);
        self.keys(&ctx);
        self.refresh_view();
        if self.view_key.as_ref().is_some_and(|k| k.2 != self.s.revision) {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.dirty() && !self.quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm = Some(Confirm::Close);
        }

        egui::Panel::top("menu").show(ui, |ui| self.menu(ui));
        egui::Panel::bottom("status").show(ui, |ui| self.status(ui));
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| self.dock_ui(ui));
        self.dialogs(&ctx);
        self.leave
    }

    fn table_pane(&mut self, ui: &mut Ui) {
        egui::Panel::left("tree").resizable(true).default_size(215.0).max_size(side(ui.available_width(), 260.0)).show(ui, |ui| self.tree(ui));
        self.table(ui);
    }
    fn record_pane(&mut self, ui: &mut Ui) {
        // Содержимое не должно раздвигать панель: ширину задаёт только пользователь.
        let r = ui.available_rect_before_wrap();
        self.form_width = r.width();
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r));
        c.set_clip_rect(r.intersect(ui.clip_rect()));
        self.record(&mut c);
        ui.allocate_rect(r, egui::Sense::hover());
    }

    fn modal(&self) -> bool {
        self.launcher.is_some() || self.picker.is_some() || self.ref_picker.is_some() || self.create.is_some() || self.bulk.is_some() || self.script.is_some() || self.renum.is_some() || self.meta.is_some() || self.ask.is_some() || self.confirm.is_some() || self.heavy()
    }

    fn keys(&mut self, ctx: &egui::Context) {
        self.world.drop_flight(ctx);
        // Пока камера летит, клавиши её.
        if self.modal() || self.world.flying() {
            return;
        }
        // У окна мира свои клавиши: он сам решает, что делать с Ctrl+D, Del и F5.
        let world = self.dock.is(dock::Pane::World) || self.dock.is(dock::Pane::Cells);
        // Код бывает и в поле фрагмента: клавиши там его, а не таблицы.
        let in_code = self.mode == Mode::Scripts || ctx.memory(|m| m.focused()).is_some_and(|f| ctx.data(|d| d.get_temp::<bool>(f).is_some()));
        let place = if !world { if in_code { keys::zone::CODE } else { keys::zone::TABLE } } else { match self.world.tool {
            world::Tool::Objects => keys::zone::WORLD,
            world::Tool::Land => keys::zone::LAND,
            world::Tool::Nav => keys::zone::NAV,
            world::Tool::Region => keys::zone::REGION,
        } };
        let keys = self.bound();
        let hit = |c: Cmd| if c.def().zones == keys::zone::APP { keys.hit_app(ctx, c, place) } else { keys.hit(ctx, c) };
        // В коде отмена относится к тексту, а не к плагину.
        if !in_code {
            if hit(Cmd::Redo) && !self.maps.step(false) && !(self.flowing() && self.world.flow.step(false)) {
                self.undo(true);
            }
            if hit(Cmd::Undo) && !self.maps.step(true) && !(self.flowing() && self.world.flow.step(true)) {
                self.undo(false);
            }
        }
        if hit(Cmd::Texts) {
            self.open_texts(texts::Page::Find);
        }
        self.app_keys(ctx, &hit, place);
        if hit(Cmd::Save) {
            self.save(false);
        }
        if !world && hit(Cmd::Search) {
            self.focus_search = true;
        }
        if place == keys::zone::TABLE {
            if hit(Cmd::Rename) {
                self.start_rename();
            }
            if hit(Cmd::Users) && self.current.is_some() {
                self.tab = Tab::Refs;
                self.show_pane(Pane::Record);
            }
            if hit(Cmd::Duplicate) {
                self.duplicate();
            }
            if hit(Cmd::Faces) {
                self.make_selected_faces();
            }
            if hit(Cmd::Create) {
                self.start_create();
            }
            if hit(Cmd::Bulk) {
                self.start_bulk();
            }
        }
        for (c, m) in [(Cmd::ToTable, Mode::Table), (Cmd::ToQuest, Mode::Quest), (Cmd::ToScripts, Mode::Scripts), (Cmd::ToStory, Mode::Story), (Cmd::ToVoice, Mode::Voice)] {
            if hit(c) {
                self.go(m);
            }
        }
        if hit(Cmd::ToWorld) {
            self.go_world();
        }
        if !world && hit(Cmd::Validate) {
            self.validate();
        }
        if hit(Cmd::Help) {
            self.help = !self.help;
        }
        if ctx.egui_wants_keyboard_input() || self.mode == Mode::Scripts || world {
            return;
        }
        if hit(Cmd::Remove) {
            self.ask_remove();
        }
        if self.mode != Mode::Table {
            return;
        }
        if hit(Cmd::SelectAll) {
            self.sel = self.view.iter().map(|&i| self.s.rows[i as usize].key).collect();
        }
        // Копирование система присылает своим событием. Из формы и списков справа копируют текст, поэтому только в самой таблице.
        if self.dock.is(Pane::Table) && !self.sel.is_empty() && ctx.input_mut(|i| { let n = i.events.len(); i.events.retain(|e| !matches!(e, egui::Event::Copy)); i.events.len() < n }) {
            let v: Vec<&str> = self.view.iter().map(|&i| &self.s.rows[i as usize]).filter(|r| self.sel.contains(&r.key)).map(|r| &*r.edid).collect();
            ctx.copy_text(v.join("\r\n"));
            self.say(tf!("Скопировано EditorID: {}", v.len()), false);
        }
        const PAGE: i64 = 20;
        const FAR: i64 = i64::MAX / 2;
        for (k, step) in [(K::ArrowDown, 1), (K::ArrowUp, -1), (K::PageDown, PAGE), (K::PageUp, -PAGE), (K::End, FAR), (K::Home, -FAR)] {
            for more in [true, false] {
                if ctx.input_mut(|i| i.consume_key(if more { Modifiers::SHIFT } else { Modifiers::NONE }, k)) { self.walk(step, more) }
            }
        }
    }
    /// Пройти по таблице на `step` строк; `more` — растянуть выделение от прежнего места.
    fn walk(&mut self, step: i64, more: bool) {
        if self.view.is_empty() { return }
        let key = |e: &Editor, at: usize| e.s.rows[e.view[at] as usize].key;
        let was = (0..self.view.len()).find(|i| Some(key(self, *i)) == self.current);
        let last = self.view.len() as i64 - 1;
        // Без текущей записи стрелка встаёт на первую, а «в конец» — на последнюю.
        let at = was.map_or(if step > last { last } else { 0 }, |p| p as i64 + step).clamp(0, last) as usize;
        if !more { self.anchor = at }
        let from = self.anchor.min(self.view.len() - 1);
        let k = key(self, at);
        self.open(k);
        self.sel = (from.min(at)..=from.max(at)).map(|i| key(self, i)).collect();
        self.scroll_to = Some(at);
    }
    /// Команды всей программы, которых ждут от любого окна.
    fn app_keys(&mut self, ctx: &egui::Context, hit: &dyn Fn(Cmd) -> bool, place: u8) {
        // Удержанная клавиша не должна закрыть всё подряд.
        let held = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, repeat: true, .. })));
        if hit(Cmd::Launch) { self.open_launcher(ctx, place) }
        if hit(Cmd::Go) { self.picker = Some(Picker::new(Target::Go, &[])) }
        if hit(Cmd::CloseTab) && !held { self.close_tab(ctx) }
        if hit(Cmd::Reopen) { self.reopen() }
        // Кнопки «назад» и «вперёд» на мыши — та же история, что и Alt+стрелки.
        for (c, b, back) in [(Cmd::Back, egui::PointerButton::Extra1, true), (Cmd::Forward, egui::PointerButton::Extra2, false)] {
            if hit(c) || ctx.input(|i| i.pointer.button_pressed(b)) { self.nav(back) }
        }
        if hit(Cmd::NextTab) { self.cycle(1) }
        if hit(Cmd::PrevTab) { self.cycle(-1) }
        if hit(Cmd::OpenPlugins) { self.ask_leave() }
        if hit(Cmd::Options) { self.options = true }
        if hit(Cmd::KeyList) { self.keymap.open = true }
        if hit(Cmd::Lod) { self.open_lod() }
        if hit(Cmd::Pack) { self.open_pack() }
        if hit(Cmd::Copies) { self.copies = copies::Copies::opened() }
        if hit(Cmd::FullScreen) {
            let on = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!on));
        }
        let z = self.general.zoom;
        for (c, to) in [(Cmd::Bigger, z + 0.1), (Cmd::Smaller, z - 0.1), (Cmd::Normal, 1.0)] {
            if !hit(c) { continue }
            self.general.zoom = ((to * 10.0).round() / 10.0).clamp(0.5, 3.0);
            if let Err(e) = self.general.save() { self.say(tf!("Настройки действуют, но не записались: {e}"), true) }
        }
    }
    /// Вернуться к выбору плагинов; несохранённое сначала спросит.
    fn ask_leave(&mut self) {
        if self.dirty() { self.confirm = Some(Confirm::Back) } else { self.leave = true }
    }
    fn start_rename(&mut self) {
        let Some(k) = self.current else { return };
        self.ask = Some(Ask::new(AskKind::Rename(k), self.s.row(k).map(|r| r.edid.to_string()).unwrap_or_default()));
    }

    fn nav(&mut self, back: bool) {
        let (a, b) = if back { (&mut self.back, &mut self.fwd) } else { (&mut self.fwd, &mut self.back) };
        while let Some(k) = a.pop() {
            if self.s.exists(k) {
                b.extend(self.current);
                self.current = Some(k);
                self.sel = HashSet::from([k]);
                self.s.seal();
                return;
            }
        }
    }

    fn menu(&mut self, ui: &mut Ui) {
        let keys = self.bound();
        egui::MenuBar::new().ui(ui, |ui| {
            let item = |ui: &mut Ui, on: bool, t: &str, k: &str| ui.add_enabled(on, egui::Button::new(t).shortcut_text(k)).clicked();
            let any = !self.sel.is_empty() || self.current.is_some();
            ui.menu_button(t!("Файл"), |ui| {
                if item(ui, true, t!("Сохранить"), &keys.text(Cmd::Save)) {
                    self.save(false);
                }
                if item(ui, true, t!("Свойства плагина…"), "") {
                    let h = &self.s.active.header;
                    self.meta = Some(Meta { author: h.text(b"CNAM"), desc: h.text(b"SNAM"), light: is_light(self.s.active_name(), h.h.flags), err: None });
                }
                if item(ui, true, t!("Сжать FormID для ESL"), "") {
                    let n = self.s.active.records.len();
                    self.run(t!("Смена FormID"), n, |s| s.compact(), |e, r| {
                        e.done(r, |n| Some(if *n == 0 { t!("Все FormID уже в диапазоне ESL").into() } else { tf!("Сменили FormID записей: {n}. {}", id_warn()) }));
                        e.current = e.current.filter(|k| e.s.exists(*k));
                    });
                }
                if item(ui, true, t!("Тексты и выгрузки…"), &keys.text(Cmd::Texts)) {
                    self.open_texts(texts::Page::Find);
                }
                if item(ui, true, t!("Дальняя земля (LOD)…"), &keys.text(Cmd::Lod)) {
                    self.open_lod();
                }
                if item(ui, true, t!("Упаковать мод в архив…"), &keys.text(Cmd::Pack)) {
                    self.open_pack();
                }
                if item(ui, true, t!("Резервные копии…"), &keys.text(Cmd::Copies)) {
                    self.copies = copies::Copies::opened();
                }
                ui.separator();
                if item(ui, true, t!("Открыть другие плагины…"), &keys.text(Cmd::OpenPlugins)) {
                    self.ask_leave();
                }
                if item(ui, true, t!("Выход"), "") {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button(t!("Правка"), |ui| {
                let (u, r) = (self.s.undo_label().map(String::from), self.s.redo_label().map(String::from));
                if item(ui, u.is_some(), &tf!("Отменить: {}", u.as_deref().unwrap_or("—")), &keys.text(Cmd::Undo)) {
                    self.undo(false);
                }
                if item(ui, r.is_some(), &tf!("Повторить: {}", r.as_deref().unwrap_or("—")), &keys.text(Cmd::Redo)) {
                    self.undo(true);
                }
                ui.separator();
                if item(ui, any, t!("Массовая правка…"), &keys.text(Cmd::Bulk)) {
                    self.start_bulk();
                }
                ui.separator();
                if item(ui, true, t!("Настройки…"), &keys.text(Cmd::Options)) {
                    self.options = true;
                }
                if item(ui, true, t!("Клавиши…"), &keys.text(Cmd::KeyList)) {
                    self.keymap.open = true;
                }
            });
            ui.menu_button(t!("Запись"), |ui| {
                if item(ui, true, t!("Создать…"), &keys.text(Cmd::Create)) {
                    self.start_create();
                }
                if item(ui, self.current.is_some(), t!("Переименовать…"), &keys.text(Cmd::Rename)) {
                    self.start_rename();
                }
                if item(ui, any, t!("Дублировать"), &keys.text(Cmd::Duplicate)) {
                    self.duplicate();
                }
                if item(ui, any, t!("Пересчитать цены и характеристики"), "") {
                    self.recount();
                }
                if item(ui, true, t!("Обновить тон кожи"), "") {
                    self.retone();
                }
                if item(ui, any, t!("Перенести в активный плагин"), "") {
                    let k = self.selected();
                    self.take_over(k);
                }
                if item(ui, self.current.is_some(), t!("Изменить FormID (ObjectID)…"), "") {
                    self.start_renum();
                }
                ui.separator();
                if item(ui, any, t!("Создать лица выбранных NPC"), &keys.text(Cmd::Faces)) {
                    self.make_selected_faces();
                }
                if item(ui, true, t!("Лица NPC (FaceGen)…"), "") {
                    self.open_faces();
                }
                if item(ui, true, t!("Скрипты мода…"), "") {
                    self.open_manager(manager::Page::Build);
                }
                ui.separator();
                if item(ui, any, t!("Удалить из активного плагина…"), &keys.text(Cmd::Remove)) {
                    self.ask_remove();
                }
            });
            ui.menu_button(t!("Мир"), |ui| {
                if item(ui, true, t!("Открыть окно мира"), &keys.text(Cmd::ToWorld)) { self.go_world() }
                ui.separator();
                if item(ui, true, t!("Карта высот…"), "") { self.open_relief() }
                for p in wide::Page::ALL { if item(ui, true, &format!("{}…", p.title()), "") { self.open_wide(p) } }
                if item(ui, true, t!("Дальняя земля (LOD)…"), "") { self.open_lod() }
                ui.separator();
                let r = ui.button(t!("Пересобрать списки локаций")).on_hover_text(t!("При сохранении списки обновляются только там, где что-то меняли. Здесь — у всего активного плагина: пригодится модам, сделанным раньше"));
                if r.clicked() {
                    let r = self.s.tend_locations(true);
                    self.done(r, |n| Some(if *n == 0 { t!("Списки локаций уже в порядке").into() } else { tf!("Списки локаций пересобраны, изменено записей: {n}") }));
                }
            });
            ui.menu_button(t!("Игра"), |ui| {
                if item(ui, true, t!("Навыки и перки…"), "") { self.open_stars(None) }
                if item(ui, true, t!("Анимации…"), "") { self.open_boughs(*b"IDLE", None) }
                if item(ui, true, t!("Пути камеры…"), "") { self.open_boughs(*b"CPTH", None) }
                if item(ui, true, t!("Объекты по умолчанию…"), "") { self.basics.open = true }
                ui.separator();
                if item(ui, true, t!("Лицо и мимика"), "") { self.open_mimics() }
                if item(ui, true, t!("Погода…"), "") { self.open_skies(None) }
                if item(ui, true, t!("Эффекты экрана…"), "") { self.open_screen(None) }
            });
            ui.menu_button(t!("Вид"), |ui| self.view_menu(ui));
            ui.menu_button(t!("Проверить"), |ui| {
                if item(ui, true, t!("Активный плагин"), &keys.text(Cmd::Validate)) {
                    self.validate();
                }
                ui.separator();
                for c in checks::Check::ALL {
                    if item(ui, c.fits(self), c.title(), "") {
                        self.start_check(c);
                    }
                }
            });
            if ui.button(t!("Справка")).clicked() {
                self.help = true;
            }
            ui.separator();
            let n = self.s.active_name().to_string();
            ui.label(RichText::new(if self.dirty() { format!("● {n}") } else { n }).color(ACCENT).strong())
                .on_hover_text(tf!("Активный плагин. Записей: {}\nМастера: {}", self.s.active.records.len(), self.s.active.header.masters.join(", ")));
            if let Some(l) = self.s.text_lang() {
                ui.weak(tf!("тексты: {l}")).on_hover_text(t!("Плагин хранит тексты в файлах строк. Правится этот язык, переводы на другие сохраняются."));
            }
            ui.add_enabled_ui(self.dirty(), |ui| {
                if ui.button(t!("Сохранить")).clicked() {
                    self.save(false);
                }
            });
        });
    }

    fn status(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if let Some(t) = self.work.label() {
                ui.spinner();
                ui.label(t);
                ui.separator();
            }
            ui.label(tf!("Найдено: {}", self.view.len()));
            ui.separator();
            ui.label(tf!("Выбрано: {}", self.sel.len()));
            ui.separator();
            if let Some((t, e, _)) = &self.msg {
                ui.add(egui::Label::new(RichText::new(t).color(if *e { ERR } else { OKC })).truncate()).on_hover_text(t);
            }
        });
    }

    fn tree(&mut self, ui: &mut Ui) {
        if self.counts.0 != self.s.revision {
            let mut m = HashMap::new();
            for r in self.s.rows.iter().filter(|r| r.alive) {
                *m.entry(r.sig).or_insert(0) += 1;
            }
            self.counts = (self.s.revision, m);
        }
        let mut pick: Option<Scope> = None;
        let mut inside: Option<String> = None;
        let mut look = self.kinds.clone();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.add_space(4.0);
            let row = |ui: &mut Ui, on: bool, t: RichText, n: usize| ui.add(egui::Button::selectable(on, t).right_text(RichText::new(n.to_string()).weak()).min_size([ui.available_width(), 20.0].into()));
            let line = |ui: &mut Ui, on: bool, t: RichText, n: usize| row(ui, on, t, n).clicked();
            // Правая кнопка: свой цвет и видимость этого вида.
            let mut menu = |r: egui::Response, d: &'static RecordDef| {
                r.context_menu(|ui| {
                    if ui.button(t!("Скрыть этот вид")).clicked() { let k = look.of(d.sig); look.set(d.sig, kinds::Kind { hidden: true, ..k }); ui.close() }
                    if ui.button(t!("Цвета и видимость…")).clicked() { look.open = true; ui.close() }
                });
                r.clicked()
            };
            let paint = |s: Sig, t: RichText| match self.kinds.color(s) { Some(c) => t.color(c), None => t };
            let c = &self.counts.1;
            if line(ui, self.scope == Scope::All, RichText::new(t!("Все записи")).strong(), c.values().sum()) {
                pick = Some(Scope::All);
            }
            for (ci, cat) in CATS.iter().enumerate() {
                ui.add_space(4.0);
                let defs = || schema().records.iter().filter(|r| r.category == *cat && !HIDDEN_TYPES.contains(&&r.sig) && !self.kinds.of(r.sig).hidden);
                if defs().next().is_none() { continue }
                let n: usize = defs().map(|r| c.get(&r.sig).copied().unwrap_or(0)).sum();
                let id = ui.make_persistent_id(("cat", cat));
                egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, ci < 3)
                    .show_header(ui, |ui| {
                        if line(ui, self.scope == Scope::Cat(cat), RichText::new(fk_lang::tr(cat)).strong(), n) {
                            pick = Some(Scope::Cat(cat));
                        }
                    })
                    .body_unindented(|ui| {
                        for r in defs() {
                            let n = c.get(&r.sig).copied().unwrap_or(0);
                            let on = self.scope == Scope::Sig(r.sig) && self.folder.is_none();
                            if n == 0 || !fk_core::folders::grouped(r.sig) {
                                let t = paint(r.sig, RichText::new(format!("      {}", r.label)));
                                let x = row(ui, on, if n == 0 { t.weak() } else { t }, n);
                                if menu(x, r) { pick = Some(Scope::Sig(r.sig)) }
                                continue;
                            }
                            // Внутри типа — папки, как в Object Window. Читаются, когда их раскрывают.
                            let id = ui.make_persistent_id(("folders", r.sig));
                            let st = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
                            if st.is_open() && self.folders.get(&r.sig).is_none_or(|f| f.0 != self.s.revision) {
                                let f = self.s.folders(r.sig, self.folders.get(&r.sig).map(|f| &f.1));
                                self.folders.insert(r.sig, (self.s.revision, f));
                            }
                            st.show_header(ui, |ui| { let x = row(ui, on, paint(r.sig, RichText::new(&*r.label)), n); if menu(x, r) { pick = Some(Scope::Sig(r.sig)) } }).body(|ui| {
                                let Some((_, f)) = self.folders.get(&r.sig) else { return };
                                let cur = self.folder.as_deref().filter(|_| self.scope == Scope::Sig(r.sig));
                                for b in f.root.kids.values() { branch(ui, b, cur, &mut |p| { pick = Some(Scope::Sig(r.sig)); inside = Some(p) }) }
                                if f.root.kids.is_empty() { ui.weak(t!("папок нет")); }
                            });
                        }
                    });
            }
            ui.add_space(6.0);
            let mut other: Vec<(Sig, usize)> = c.iter().filter(|(s, _)| !schema().supported(**s)).map(|(a, b)| (*a, *b)).collect();
            other.sort();
            if !other.is_empty() {
                if line(ui, self.scope == Scope::Cat(OTHER), RichText::new(t!("Прочее (просмотр)")).strong(), other.iter().map(|x| x.1).sum()) {
                    pick = Some(Scope::Cat(OTHER));
                }
                ui.collapsing(t!("По типам"), |ui| {
                    for (s, n) in other {
                        if line(ui, self.scope == Scope::Sig(s), RichText::new(sig_str(s)), n) {
                            pick = Some(Scope::Sig(s));
                        }
                    }
                });
            }
        });
        if look != self.kinds { self.set_kinds(look) }
        if let Some(p) = pick {
            self.scope = p;
            self.folder = inside;
            if self.sort.0 >= 4 {
                self.sort = (0, false);
            }
            self.scroll_to = Some(0);
        }
    }

    fn table(&mut self, ui: &mut Ui) {
        // Справа налево: поле поиска занимает то, что осталось от галочки и крестика.
        ui.horizontal(|ui| ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.checkbox(&mut self.edited, t!("только изменённые")).on_hover_text(t!("Записи активного плагина: новые и изменённые. В CK: Show edited forms only"));
            if ui.button("✕").on_hover_text(t!("Очистить поиск")).clicked() {
                self.query.clear();
            }
            let r = ui.add(egui::TextEdit::singleline(&mut self.query).id(egui::Id::unique("search")).hint_text(t!("Поиск: слова, damage>=10, kw:sword, mod:имя, is:edited")).desired_width(ui.available_width()));
            r.on_hover_text(t!("Слова ищутся в EditorID, имени и FormID.\ntype:WEAP или тип:оружие — тип записи\ndamage>=10, вес<5, race=nord — значение поля\nkw:silver — ключевое слово\nmod:Dawnguard — плагин\nis:edited, is:new, is:conflict\n-слово — исключить\n\"два слова\" — точная фраза"));
            if std::mem::take(&mut self.focus_search) {
                ui.memory_mut(|m| m.request_focus(egui::Id::unique("search")));
            }
        }));
        if let Some(f) = self.folder.clone() {
            if ui.button(format!("📁 {f} ✕")).on_hover_text(t!("Показать весь тип, а не одну папку")).clicked() { self.folder = None }
        }
        let cols = self.cols();
        // Порядок столбцов: свойства типа сразу после имени. Номера: 0–4 общие, 5+ — свойства.
        let mut heads: Vec<(usize, &str, f32)> = vec![(0, "EditorID", 190.0), (1, t!("Имя"), 180.0)];
        heads.extend(cols.iter().enumerate().map(|(i, x)| (i + 5, fk_lang::tr(x.1), 66.0)));
        heads.extend([(2, "FormID", 74.0), (3, t!("Плагин"), 120.0)]);
        if !matches!(self.scope, Scope::Sig(_)) {
            heads.insert(2, (4, t!("Тип"), 48.0));
        }
        let mut sort = self.sort;
        let (mut click, mut ctx_act) = (None, None);
        egui::ScrollArea::horizontal().auto_shrink(false).show(ui, |ui| {
            let mut t = TableBuilder::new(ui).id_salt(("rows", format!("{:?}", self.scope))).striped(true).sense(egui::Sense::click_and_drag()).resizable(true).auto_shrink(false);
            for (_, _, w) in &heads {
                t = t.column(Column::initial(*w).at_least(30.0).clip(true));
            }
            // Список ещё пуст — подождать: egui_extras в пустой таблице считает строку номер −1 и уходит в самый низ.
            if let Some(r) = self.scroll_to.take_if(|_| !self.view.is_empty()) {
                t = t.scroll_to_row(r, Some(egui::Align::Center));
            }
            t.header(22.0, |mut h| {
                for (i, n, _) in &heads {
                    h.col(|ui| {
                        let arrow = if sort.0 != *i { "" } else if sort.1 { " ▼" } else { " ▲" };
                        if ui.add(egui::Button::new(RichText::new(format!("{n}{arrow}")).strong()).frame(false)).clicked() {
                            sort = (*i, sort.0 == *i && !sort.1);
                        }
                    });
                }
            })
            .body(|b| {
                b.rows(20.0, self.view.len(), |mut row| {
                    let at = row.index();
                    let r = &self.s.rows[self.view[at] as usize];
                    let k = r.key;
                    row.set_selected(self.sel.contains(&k));
                    let color = |t: RichText| match (r.alive, r.active, r.versions > 1) {
                        (false, ..) => t.strikethrough().weak(),
                        (_, true, true) => t.color(ACCENT),
                        (_, true, false) => t.color(OKC),
                        _ => t,
                    };
                    let mut txt = |t: RichText| {
                        row.col(|ui| {
                            ui.add(egui::Label::new(t).selectable(false).truncate());
                        });
                    };
                    let cells = if cols.is_empty() { None } else { Some(self.cells.entry(k).or_insert_with(|| cells(&self.s, k, cols))) };
                    for (c, ..) in &heads {
                        txt(match c {
                            0 => color(RichText::new(&*r.edid)),
                            1 => RichText::new(&*r.name),
                            2 => RichText::new(self.s.form_id(k)).monospace().weak(),
                            3 => RichText::new(&self.s.plugin(r.plugin).name).weak(),
                            4 => { let t = RichText::new(sig_str(r.sig)).monospace(); match self.kinds.color(r.sig) { Some(c) => t.color(c), None => t.weak() } }
                            c => RichText::new(cells.as_ref().map_or("", |x| x[c - 5].text())),
                        });
                    }
                    let resp = row.response();
                    // Запись можно утащить в окно мира; если она среди выбранных, едут все.
                    if fk_core::place::placed_as(r.sig).is_some() && r.alive {
                        let all: Vec<Key> = if self.sel.contains(&k) { self.view.iter().map(|&i| &self.s.rows[i as usize]).filter(|r| self.sel.contains(&r.key) && fk_core::place::placed_as(r.sig).is_some()).map(|r| r.key).collect() } else { vec![k] };
                        resp.dnd_set_drag_payload(all);
                    }
                    if resp.clicked() || resp.secondary_clicked() {
                        click = Some((at, k, resp.secondary_clicked()));
                    }
                    resp.context_menu(|ui| {
                        for (i, t) in [t!("Дублировать"), t!("Массовая правка…"), t!("Перенести в активный плагин"), t!("Удалить из активного плагина…"), t!("Копировать EditorID"), t!("Копировать FormID"), t!("Поставить в окне мира")].iter().enumerate() {
                            if ui.button(*t).clicked() {
                                ctx_act = Some((i, k));
                                ui.close();
                            }
                        }
                    });
                });
            });
        });
        self.sort = sort;
        if let Some((at, k, right)) = click {
            let m = ui.input(|i| i.modifiers);
            if right {
                if !self.sel.contains(&k) {
                    self.sel = HashSet::from([k]);
                    self.open(k);
                }
            } else if m.shift {
                let (a, b) = (self.anchor.min(at), self.anchor.max(at));
                if !m.command {
                    self.sel.clear();
                }
                self.sel.extend(self.view[a..=b.min(self.view.len() - 1)].iter().map(|&i| self.s.rows[i as usize].key));
            } else if m.command {
                if !self.sel.remove(&k) {
                    self.sel.insert(k);
                }
                self.anchor = at;
            } else {
                self.sel = HashSet::from([k]);
                self.anchor = at;
                self.open(k);
            }
            ui.memory_mut(|m| if let Some(f) = m.focused() { m.surrender_focus(f) });
        }
        match ctx_act {
            Some((0, _)) => self.duplicate(),
            Some((1, _)) => self.start_bulk(),
            Some((2, _)) => {
                let k = self.selected();
                self.take_over(k);
            }
            Some((3, _)) => self.ask_remove(),
            Some((4, k)) => ui.ctx().copy_text(self.s.row(k).map(|r| r.edid.to_string()).unwrap_or_default()),
            Some((5, k)) => ui.ctx().copy_text(self.s.form_id(k)),
            Some(_) => {
                let k: Vec<Key> = self.selected().into_iter().filter(|k| self.s.sig_of(*k).and_then(fk_core::place::placed_as).is_some()).collect();
                self.place_new(&k, None);
            }
            None => {}
        }
    }

    /// Разобранная запись из победившего плагина; хранится до следующей правки.
    fn decoded(&mut self, k: Key) -> Option<Cached> {
        if self.decs.0 != self.s.revision {
            self.decs = (self.s.revision, HashMap::new());
        }
        if !self.decs.1.contains_key(&k) {
            let p = *self.s.versions(k).last()?;
            let sig = self.s.sig_of(k)?;
            let r = match self.s.decode(k, p) {
                Ok((d, h, dec)) => (k, self.s.revision, p, h, Arc::new(Ok(dec)), d),
                Err(e) => (k, self.s.revision, p, RecHeader { sig, flags: 0, form_id: 0, vcs: 0, version: 0, unk: 0 }, Arc::new(Err(format!("{e:#}"))), schema().get_or_common(sig)),
            };
            self.decs.1.insert(k, r);
        }
        self.decs.1.get(&k).cloned()
    }

    fn record(&mut self, ui: &mut Ui) {
        let Some((k, _, p, h, dec, def)) = self.current.and_then(|k| self.decoded(k)) else {
            let keys = self.bound();
            let v: Vec<String> = [(Cmd::Create, t!("создать")), (Cmd::Search, t!("поиск")), (Cmd::Help, t!("справка"))].iter().filter(|x| !keys.of(x.0).is_empty()).map(|x| format!("{} — {}", keys.text(x.0), x.1)).collect();
            ui.centered_and_justified(|ui| ui.weak(format!("{}\n\n{}", t!("Выберите запись в таблице"), v.join(" · "))));
            return;
        };
        let editable = schema().editable(h.sig);
        let mine = p == self.s.active.idx;
        let keys = self.bound();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(!self.back.is_empty(), egui::Button::new("◀").small()).on_hover_text(keys.tip(t!("Назад по истории"), Cmd::Back)).clicked() {
                self.nav(true);
            }
            if ui.add_enabled(!self.fwd.is_empty(), egui::Button::new("▶").small()).on_hover_text(keys.tip(t!("Вперёд по истории"), Cmd::Forward)).clicked() {
                self.nav(false);
            }
            let r = self.s.row(k);
            let t = r.map(|r| if r.edid.is_empty() { r.name.to_string() } else { r.edid.to_string() }).filter(|t| !t.is_empty()).unwrap_or_else(|| self.s.describe_nested(k));
            ui.add(egui::Label::new(RichText::new(t).heading()).truncate());
        });
        ui.horizontal_wrapped(|ui| {
            ui.weak(if editable { def.label.to_string() } else { sig_str(h.sig) });
            let own = key_plugin(k) == self.s.active.idx;
            if own && ui.button(RichText::new(self.s.form_id(k)).monospace()).on_hover_text(t!("Изменить ObjectID")).clicked() {
                self.start_renum();
            } else if !own {
                ui.monospace(self.s.form_id(k));
            }
            if !editable {
                ui.colored_label(ACCENT, t!("тип доступен только для просмотра"));
            } else if mine && key_plugin(k) == p {
                ui.colored_label(OKC, tf!("новая запись {}", self.s.plugin(p).name));
            } else if mine {
                ui.colored_label(ACCENT, tf!("изменена в {}, оригинал — {}", self.s.plugin(p).name, self.s.plugin(key_plugin(k)).name));
            } else {
                ui.weak(tf!("из {} · правка создаст копию в {}", self.s.plugin(p).name, self.s.active_name()));
            }
        });
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.tab, Tab::Fields, t!("Поля"));
            ui.selectable_value(&mut self.tab, Tab::Compare, tf!("Сравнение ({})", self.s.versions(k).len()));
            ui.selectable_value(&mut self.tab, Tab::Refs, t!("Где используется"));
            if matches!(&h.sig, b"DIAL" | b"CELL" | b"WRLD") {
                ui.selectable_value(&mut self.tab, Tab::Nested, t!("Содержимое"));
            } else if self.tab == Tab::Nested {
                self.tab = Tab::Fields;
            }
        });
        if let Some((p, _)) = self.s.parent(k) {
            let mut go = false;
            ui.horizontal(|ui| {
                ui.weak(t!("внутри:"));
                go = ui.link(self.s.describe(p)).clicked();
            });
            if go {
                self.goto(p);
                self.tab = Tab::Nested;
                return;
            }
        }
        ui.separator();
        match self.tab {
            Tab::Fields => match &*dec {
                Err(e) => {
                    ui.colored_label(ERR, e);
                }
                Ok(d) => {
                    let mut part = None;
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.field_filter).hint_text(t!("Найти поле")).desired_width(200.0));
                        ui.checkbox(&mut self.show_empty, t!("пустые поля")).on_hover_text(t!("Показать поля, которых в записи нет, и добавить их кнопкой +"));
                        if editable {
                            part = crate::form::missing(ui, d);
                        }
                    });
                    if let Some(hf) = schema().flags_of(h.sig, self.s.placed(k).and_then(|p| self.s.sig_of(p.base?))).filter(|_| editable) {
                        let on: Vec<&str> = hf.items.iter().filter(|(b, _)| h.flags >> b & 1 != 0).map(|x| x.1.as_str()).collect();
                        let t = tf!("Флаги записи: {}", if on.is_empty() { t!("нет").into() } else { on.join(", ") });
                        ui.collapsing(t, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for (b, n) in &hf.items {
                                    let mut x = h.flags >> b & 1 != 0;
                                    if ui.checkbox(&mut x, n).changed() {
                                        let r = self.s.set_record_flag(k, 1 << b, x);
                                        self.done(r, |_| None);
                                    }
                                }
                            });
                        });
                    }
                    let mut acts: Vec<Act> = part.into_iter().collect();
                    egui::ScrollArea::vertical().id_salt(k).auto_shrink(false).show(ui, |ui| {
                        let names = self.extras(ui, k, h.sig);
                        ui.add_enabled_ui(editable, |ui| {
                            let mut f = Form { s: &self.s, plugin: p, show_empty: self.show_empty && editable, filter: &self.field_filter, acts: vec![], fixed: false, room: false, names, sig: h.sig, key: k, lib: self.lib.as_deref(), files: &self.files, clips: &self.clips, len: 0 };
                            f.show(ui, d);
                            acts.extend(f.acts);
                            ui.add_space(30.0);
                        });
                    });
                    self.apply_acts(k, acts);
                }
            },
            Tab::Compare => self.compare(ui, k),
            Tab::Refs => self.refs_ui(ui, k),
            Tab::Nested => self.nested_ui(ui, k, h.sig),
        }
    }

    /// Выполнить то, о чём попросила форма записи.
    fn apply_acts(&mut self, k: Key, acts: Vec<Act>) {
        for a in acts {
            match a {
                Act::Op(o) => {
                    let phase = match &o[..] {
                        [EOp::Remove(p)] => p.strip_prefix("Phases[").and_then(|p| p.strip_suffix(']')).and_then(|p| p.parse::<usize>().ok()),
                        _ => None,
                    };
                    // Набранный путь к модели: её данные заполнятся, когда ввод закончится.
                    if let [EOp::Set(p, EVal::Val(tree::Val::Str(_)))] = &o[..] {
                        if self.s.sig_of(k).and_then(|s| files::place(s, p)).is_some_and(|x| x == files::MODEL) { self.typed_model = Some((k, p.clone())) }
                    }
                    let r = match phase {
                        Some(i) if self.s.sig_of(k) == Some(*b"SCEN") => self.s.remove_phase(k, i),
                        _ => self.s.edit(k, &o),
                    };
                    self.done(r, |_| None);
                }
                Act::Go(k) => {
                    if self.mode == Mode::Table { self.goto(k) } else { self.open(k) }
                }
                Act::Script(p) => match &self.lib {
                    Some(l) => self.script = Some(ScriptDlg::script(k, p, l)),
                    _ => self.say(t!("Список скриптов ещё читается, повторите через пару секунд"), false),
                },
                Act::Prop(p, name, have) => match &self.lib {
                    Some(l) => self.script = Some(ScriptDlg::prop(k, p, name, have, l, self.s.active_name())),
                    _ => self.say(t!("Список скриптов ещё читается, повторите через пару секунд"), false),
                },
                Act::Source(n) => self.open_script(&n, None),
                Act::Give(at, p) => {
                    let r = self.s.give_prop(k, &at, &p.name, p.code(), &p.init);
                    self.done(r, |_| None);
                }
                Act::Fill => self.fill_scripts(k),
                Act::Listen(p) => self.listen(&p),
                Act::Hear(k) => self.audition(k, None),
                Act::File(p, now) => self.choose_file(k, &p, &now),
                Act::Thumb(p) => self.want_thumb(&p),
                Act::Copy(p) => self.copy_items(k, &[p]),
                Act::CopyAll(list) => {
                    let n = self.s.decode_winner(k).ok().and_then(|(_, d)| tree::find(&d.nodes, &list).map(|n| n.children.len())).unwrap_or(0);
                    self.copy_items(k, &(0..n).map(|i| format!("{list}[{i}]")).collect::<Vec<_>>());
                }
                Act::Twin(p) => {
                    let (list, i) = p.strip_suffix(']').and_then(|p| p.rsplit_once('[')).map(|(l, i)| (l.to_string(), i.parse::<usize>().unwrap_or(0))).unwrap_or_default();
                    let loose = self.s.sig_of(k).is_some_and(|s| fk_core::clip::loose(s, &list));
                    let r = if loose { self.s.lift(k, &p).and_then(|c| self.s.lay(k, &list, i + 1, &[c])) } else { self.s.twin_part(k, &list, i).map(|_| ()) };
                    self.done(r, |_| None);
                }
                Act::Paste(list, at) => {
                    let c = self.clips.clone();
                    let r = self.s.lay(k, &list, at, &c);
                    self.done(r, |_| Some(tf!("Вставлено: {}", c.len())));
                }
                Act::Pick { path, sigs, add } => {
                    let t = match add {
                        Some((l, i, tail)) => Target::List(k, l, i, tail),
                        None => Target::Field(k, path),
                    };
                    if refs::wants_ref(sigs) { self.pick_ref(t, None) } else { self.picker = Some(Picker::new(t, sigs)) }
                }
            }
        }
    }

    /// Запомнить элементы списка, чтобы вставить их в эту же запись или в другую.
    fn copy_items(&mut self, k: Key, paths: &[String]) {
        let r = paths.iter().map(|p| self.s.lift(k, p)).collect::<anyhow::Result<Vec<_>>>();
        if let Some(c) = self.done(r, |c| Some(tf!("Скопировано: {}. Вставить — кнопкой у такого же списка этой или другой записи", c.len()))) { self.clips = c }
    }
    /// То, чего нет в самих полях: переход в окно квеста, шаблон пакета, код фрагментов.
    fn extras(&mut self, ui: &mut Ui, k: Key, sig: Sig) -> Vec<String> {
        use fk_core::fragments::Slot;
        let mut names = vec![];
        self.ref_card(ui, k);
        if sig == *b"PERK" {
            self.perk_choices(ui, k);
        }
        if sig == *b"RACE" {
            self.phoneme_card(ui, k);
            self.tint_card(ui, k);
        }
        if sig == *b"IMGS" {
            self.grade_card(ui, k);
        }
        if sig == *b"BPTD" {
            self.bones_card(ui, k);
        }
        self.cards(ui, k, sig);
        // Записи, у которых есть своё окно с картинкой.
        let window = match &sig { b"AVIF" => t!("Показать дерево перков"), b"IDLE" => t!("Показать в дереве анимаций"), b"CPTH" => t!("Показать в дереве путей камеры"), b"DOBJ" => t!("Показать таблицей"), b"WTHR" => t!("Показать таблицей по времени суток"), b"IMAD" => t!("Показать на шкале времени"), _ => "" };
        if !window.is_empty() && ui.button(window).clicked() {
            match &sig { b"AVIF" => self.open_stars(Some(k)), b"DOBJ" => self.basics.open = true, b"WTHR" => self.open_skies(Some(k)), b"IMAD" => self.open_screen(Some(k)), _ => self.open_boughs(sig, Some(k)) }
        }
        if matches!(&sig, b"LVLI" | b"LVLN" | b"LVSP" | b"CONT" | b"OTFT" | b"NPC_") {
            self.loot_card(ui, k);
        }
        if sig == *b"ECZN" {
            self.haul_card(ui, k);
        }
        if matches!(&sig, b"SPEL" | b"SCRL" | b"ENCH" | b"ALCH" | b"INGR" | b"NPC_") {
            self.auto_card(ui, k, true);
        }
        if !matches!(&sig, b"QUST" | b"DIAL" | b"INFO" | b"DLBR" | b"SCEN" | b"PACK") {
            return names;
        }
        ui.horizontal_wrapped(|ui| {
            if (self.mode != Mode::Quest || self.qw.key != self.s.quest_of(k)) && self.s.quest_of(k).is_some() && ui.button(t!("Открыть в окне квеста")).clicked() {
                self.open_quest(k);
            }
            if sig == *b"INFO" && self.mode != Mode::Voice && ui.button(t!("Озвучка")).on_hover_text(t!("Голоса и файлы этой реплики: прослушать, записать, создать губы")).clicked() {
                self.open_voice(Some(k));
            }
            self.send_menu(ui, k, sig);
            if sig == *b"PACK" {
                let t = self.s.form_of(k, "Counter.PackageTemplate");
                ui.label(tf!("Шаблон: {}", t.and_then(|t| self.s.row(t)).map_or(t!("не задан").into(), |r| r.edid.to_string())));
                if ui.button(t!("Выбрать шаблон…")).on_hover_text(t!("Входные данные пакета заменятся данными шаблона")).clicked() {
                    self.picker = Some(Picker::new(Target::Template(k), &[*b"PACK"]));
                }
                if let Some(t) = t {
                    let inputs = self.s.template_inputs(t);
                    if let Some((_, _, _, _, dec, _)) = self.decoded(k) {
                        if let Ok(d) = &*dec {
                            let ix = tree::find(&d.nodes, "PackageData.Indexes").map(|n| n.children.iter().filter_map(|c| if let Some(tree::Val::Int(i)) = c.val() { Some(*i as u8) } else { None }).collect::<Vec<_>>()).unwrap_or_default();
                            names = ix.iter().map(|i| inputs.iter().find(|x| x.0 == *i).map_or(String::new(), |x| x.1.clone())).collect();
                        }
                    }
                }
            }
        });
        if sig == *b"PACK" {
            self.proc_tree(ui, k);
        }
        let slots: &[(Slot, &str)] = match &sig {
            b"INFO" => &[(Slot::Begin, t!("При начале реплики")), (Slot::End, t!("При завершении реплики"))],
            b"PACK" => &[(Slot::Begin, t!("При начале пакета")), (Slot::End, t!("При завершении пакета")), (Slot::Change, t!("При смене пакета"))],
            _ => &[],
        };
        if !slots.is_empty() {
            egui::CollapsingHeader::new(t!("Код Papyrus")).default_open(true).show(ui, |ui| {
                for (s, t) in slots {
                    self.fragment_box(ui, k, *s, t);
                }
                for e in self.s.fragments(k).unwrap_or_default().into_iter().filter(|e| matches!(e.slot, Slot::Lost(_))) {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(ERR, tf!("Фрагмент {} записан без флага: игра его не выполнит.", e.func));
                        for (s, t) in [(Slot::Begin, t!("Включить при начале")), (Slot::End, t!("Включить при завершении"))] {
                            if ui.button(t).clicked() {
                                let r = self.s.wake_fragment(k, e.slot, s);
                                self.done(r, |_| None);
                            }
                        }
                    });
                }
            });
        }
        names
    }

    fn compare(&mut self, ui: &mut Ui, k: Key) {
        let vers = self.s.versions(k);
        if self.cmp_cache.as_ref().is_none_or(|c| (c.0, c.1, c.3) != (k, self.s.revision, self.cmp_diff)) {
            let mut rows: Vec<(String, Vec<Option<String>>)> = vec![];
            let mut at: HashMap<String, usize> = HashMap::new();
            for (vi, &p) in vers.iter().enumerate() {
                let Ok((_, _, d)) = self.s.decode(k, p) else { continue };
                tree::leaves(&d.nodes, &mut |path, n| {
                    let t = match &n.kind {
                        tree::Kind::Leaf(ty, v) => self.s.fmt_val(p, ty, v),
                        tree::Kind::Opaque(_) => n.label.to_string(),
                        _ => return,
                    };
                    let i = *at.entry(path.to_string()).or_insert_with(|| {
                        rows.push((path.to_string(), vec![None; vers.len()]));
                        rows.len() - 1
                    });
                    rows[i].1[vi] = Some(t);
                });
            }
            if self.cmp_diff && vers.len() > 1 {
                rows.retain(|r| r.1.windows(2).any(|w| w[0] != w[1]));
            }
            self.cmp_cache = Some((k, self.s.revision, rows, self.cmp_diff));
        }
        ui.checkbox(&mut self.cmp_diff, t!("только различия"));
        let rows = &self.cmp_cache.as_ref().unwrap().2;
        if rows.is_empty() {
            ui.weak(t!("Различий нет."));
            return;
        }
        egui::ScrollArea::horizontal().auto_shrink(false).show(ui, |ui| {
            let mut t = TableBuilder::new(ui).id_salt(("cmp", k)).striped(true).resizable(true).auto_shrink(false).column(Column::initial(190.0).clip(true));
            for _ in &vers {
                t = t.column(Column::initial(180.0).clip(true));
            }
            t.header(22.0, |mut h| {
                h.col(|ui| {
                    ui.strong(t!("Поле"));
                });
                for &p in &vers {
                    h.col(|ui| {
                        ui.label(RichText::new(&self.s.plugin(p).name).strong().color(if p == self.s.active.idx { ACCENT } else { ui.visuals().text_color() }));
                    });
                }
            })
            .body(|b| {
                b.rows(20.0, rows.len(), |mut r| {
                    let (path, v) = &rows[r.index()];
                    r.col(|ui| {
                        ui.add(egui::Label::new(path).truncate());
                    });
                    for (i, x) in v.iter().enumerate() {
                        r.col(|ui| {
                            let t = RichText::new(x.as_deref().unwrap_or(t!("нет"))).color(if i > 0 && v[i] != v[i - 1] { ACCENT } else { ui.visuals().text_color() });
                            ui.add(egui::Label::new(t).truncate());
                        });
                    }
                });
            });
        });
    }

    fn refs_ui(&mut self, ui: &mut Ui, k: Key) {
        let RefState::Ready(refs) = &self.refs else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(t!("Индекс ссылок ещё строится…"));
            });
            return;
        };
        if self.ref_cache.as_ref().is_none_or(|c| (c.0, c.1) != (k, self.s.revision)) {
            let mut v: Vec<Key> = refs.of(k).iter().map(|x| x.1).filter(|x| !self.s.active.records.contains_key(x)).collect();
            v.extend(self.s.active_refs(k));
            v.sort_unstable();
            v.dedup();
            self.ref_cache = Some((k, self.s.revision, v));
        }
        let v = &self.ref_cache.as_ref().unwrap().2;
        let shown: Vec<Key> = v.iter().copied().filter(|x| self.s.row(*x).is_some()).collect();
        ui.label(tf!("Ссылаются записей: {}. Размещено в мире и диалогах: {}.", shown.len(), v.len() - shown.len()));
        ui.weak(t!("У типов из раздела «Прочее» учитываются только скрипты, условия и ключевые слова."));
        let mut go = None;
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, 20.0, shown.len(), |ui, r| {
            for &x in &shown[r] {
                if ui.link(self.s.describe(x)).clicked() {
                    go = Some(x);
                }
            }
        });
        if let Some(g) = go {
            self.goto(g);
        }
    }

    fn nested_ui(&mut self, ui: &mut Ui, k: Key, sig: Sig) {
        let mut act = None;
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.nested_q).hint_text(t!("Фильтр")).desired_width(220.0));
            if sig == *b"DIAL" && ui.button(t!("+ Реплика")).clicked() {
                act = Some(None);
            }
        });
        let stale = self.nested.as_ref().is_none_or(|n| (n.0, n.1, &n.2) != (k, self.s.revision, &self.nested_q));
        if stale {
            let q = self.nested_q.to_lowercase();
            let all = self.s.children(k);
            let v: Vec<(Key, String)> = all.par_iter().map(|&c| (c, self.s.describe_nested(c))).filter(|x| q.is_empty() || x.1.to_lowercase().contains(&q)).collect();
            self.nested = Some((k, self.s.revision, self.nested_q.clone(), v));
        }
        let v = &self.nested.as_ref().unwrap().3;
        ui.weak(tf!("Записей: {}", v.len()));
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, 20.0, v.len(), |ui, r| {
            for (c, t) in &v[r] {
                let mine = self.s.active.records.contains_key(c);
                let t = RichText::new(t).color(if !mine { ui.visuals().text_color() } else if key_plugin(*c) == self.s.active.idx { OKC } else { ACCENT });
                if ui.add(egui::Label::new(t).truncate().sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    act = Some(Some(*c));
                }
            }
        });
        match act {
            Some(None) => {
                let r = self.s.create_info(k);
                if let Some(i) = self.done(r, |_| Some(t!("Реплика создана").into())) {
                    self.open(i);
                    self.tab = Tab::Fields;
                }
            }
            Some(Some(c)) => {
                self.open(c);
                self.tab = if self.s.sig_of(c) == Some(*b"CELL") { Tab::Nested } else { Tab::Fields };
            }
            None => {}
        }
    }

    fn issues_ui(&mut self, ui: &mut Ui) {
        let mut again = false;
        let Some(v) = self.issues.take() else {
            if ui.button(t!("Проверить плагин")).clicked() {
                self.validate();
            }
            return;
        };
        let mut go = None;
        ui.horizontal(|ui| {
            let n = |s| v.iter().filter(|i| i.sev == s).count();
            ui.strong(tf!("Проверка: ошибок {}, предупреждений {}, сведений {}", n(Severity::Error), n(Severity::Warn), n(Severity::Info)));
            again = ui.small_button(t!("Проверить снова")).clicked();
            if !v.is_empty() && ui.small_button(t!("Копировать список")).on_hover_text(t!("С табуляцией: вставляется в Excel")).clicked() {
                let row = |i: &Issue| { let s = match i.sev { Severity::Error => t!("Ошибка"), Severity::Warn => t!("Внимание"), Severity::Info => t!("Сведения") }; format!("{s}\t{}\t{}", i.key.map_or(String::new(), |k| self.s.describe(k)), i.text.replace(['\t', '\n', '\r'], " ")) };
                ui.ctx().copy_text(v.iter().map(row).collect::<Vec<_>>().join("\r\n"));
            }
        });
        if v.is_empty() {
            ui.colored_label(OKC, t!("Замечаний нет."));
        }
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, 20.0, v.len(), |ui, r| {
            for i in &v[r] {
                ui.horizontal(|ui| {
                    let (c, t) = match i.sev {
                        Severity::Error => (ERR, t!("Ошибка")),
                        Severity::Warn => (ACCENT, t!("Внимание")),
                        Severity::Info => (egui::Color32::GRAY, t!("Сведения")),
                    };
                    ui.colored_label(c, t);
                    if let Some(k) = i.key {
                        if ui.link(self.s.describe(k)).clicked() {
                            go = Some(k);
                        }
                    }
                    ui.label(&i.text);
                });
            }
        });
        self.issues = Some(v);
        if again {
            self.validate();
        }
        if let Some(k) = go {
            self.goto(k);
        }
    }

    fn ask_ui(&mut self, ctx: &egui::Context) {
        let Some(mut a) = self.ask.take() else { return };
        let title = match a.kind {
            AskKind::Quest => t!("Новый квест"),
            AskKind::Branch(_) => t!("Новая ветка диалога"),
            AskKind::Topic(..) => t!("Новая тема"),
            AskKind::Scene(_) => t!("Новая сцена"),
            AskKind::Package(_) => t!("Новый пакет ИИ"),
            AskKind::Story(..) => t!("Новый узел"),
            AskKind::Cell(None) => t!("Новая внутренняя ячейка"),
            AskKind::Cell(_) => t!("Копия ячейки"),
            AskKind::World => t!("Новый мир"),
            AskKind::Region => t!("Новый регион"),
            AskKind::Perk(..) => t!("Новый перк"),
            AskKind::Weather => t!("Новая погода"),
            AskKind::Screen => t!("Новый эффект экрана"),
            AskKind::Bough(s, ..) if s == *b"IDLE" => t!("Новая анимация"),
            AskKind::Bough(..) => t!("Новый путь камеры"),
            AskKind::Script => t!("Новый скрипт"),
            AskKind::Rename(_) => t!("Переименовать запись"),
        };
        let script = matches!(a.kind, AskKind::Script);
        let (mut open, mut go) = (true, false);
        crate::windows::window(ctx, title, egui::Id::unique("ask"), &mut open).collapsible(false).resizable(false).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            egui::Grid::new("ask").num_columns(2).show(ui, |ui| {
                ui.label(if script { t!("Имя:") } else { "EditorID:" });
                let r = named(ui.add(egui::TextEdit::singleline(&mut a.text).desired_width(300.0)), if script { t!("Имя") } else { "EditorID" });
                go = r.lost_focus() && ui.input(|i| i.key_pressed(K::Enter));
                if std::mem::take(&mut a.focus) {
                    begin(ui, &r, &a.text);
                }
                ui.end_row();
                if script {
                    ui.label(t!("Наследует:"));
                    named(ui.add(egui::TextEdit::singleline(&mut a.ext).desired_width(300.0)), t!("Наследует"));
                    ui.end_row();
                }
            });
            if let Some(e) = &a.err {
                ui.colored_label(ERR, e);
            }
            go |= ui.button(if matches!(a.kind, AskKind::Rename(_)) { t!("Переименовать") } else { t!("Создать") }).clicked();
        });
        if !open || ctx.input(|i| i.key_pressed(K::Escape)) {
            return;
        }
        if !go {
            self.ask = Some(a);
            return;
        }
        let name = a.text.trim().to_string();
        // Что открыть после создания.
        let r: anyhow::Result<Option<Key>> = match a.kind {
            AskKind::Quest => self.s.create(*b"QUST", &name).map(|k| {
                // Расположение и имена стадий прежних квестов ещё не записаны: их нельзя терять.
                self.other_quest(Some(k));
                self.qw.tab = quest::QTab::Plot;
                Some(k)
            }),
            AskKind::Branch(q) => self.s.new_branch(q, &name).map(|(_, t)| {
                self.qw.graph.focus = Some(t);
                Some(t)
            }),
            AskKind::Topic(q, b) => self.s.new_topic(q, &name, b).map(|t| {
                self.qw.graph.focus = Some(t);
                Some(t)
            }),
            AskKind::Scene(q) => self.s.new_scene(q, &name).map(|k| {
                self.qw.scene = Some(k);
                Some(k)
            }),
            AskKind::Package(q) => self.s.new_package(q, &name).map(Some),
            AskKind::Story(s, p) => self.s.new_story_node(s, &name, p).map(|k| { self.story.point(k); Some(k) }),
            AskKind::Cell(from) => match from { None => self.s.create_cell(&name), Some(c) => self.s.copy_cell(c, &name) }.map(|k| {
                self.open_cell(k, None);
                Some(k)
            }),
            AskKind::Region => self.new_region(&name),
            AskKind::Bough(s, up, after) => self.s.sprout(s, &name, up, after).map(|k| { self.open_boughs(s, Some(k)); Some(k) }),
            AskKind::Weather => self.s.create(*b"WTHR", &name).map(|k| { self.open_skies(Some(k)); Some(k) }),
            AskKind::Screen => self.s.create(*b"IMAD", &name).map(|k| { self.open_screen(Some(k)); Some(k) }),
            AskKind::Perk(skill, at) => self.s.create(*b"PERK", &name).map(|k| { self.add_star(skill, k, at); Some(k) }),
            AskKind::World => self.s.create_world(&name).map(|k| {
                self.cells_view.world = Some(k);
                self.world.open(fk_core::stage::Area::Outside(k, (0, 0)), None);
                Some(k)
            }),
            AskKind::Script => self.new_script(&name, &a.ext).map(|_| None),
            AskKind::Rename(k) => {
                let old = self.s.row(k).map(|r| r.edid.to_string()).unwrap_or_default();
                let mut ops = vec![EOp::Set("EditorID".into(), EVal::Val(tree::Val::Str(name.clone())))];
                if old.is_empty() { ops.insert(0, EOp::Add("EditorID".into())) }
                // Имя прежнее — чужую запись незачем копировать к себе.
                if old == name { Ok(Some(k)) } else { self.s.edit(k, &ops).map(|_| Some(k)) }
            }
        };
        self.last_edit = Instant::now();
        match r {
            Ok(k) => {
                if let Some(k) = k {
                    self.open(k);
                }
            }
            Err(e) => {
                a.err = Some(format!("{e:#}"));
                self.ask = Some(a);
            }
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(mut b) = self.bulk.take() {
            let act = b.ui(ctx, &self.s);
            let show = |mut b: BulkDlg| {
                move |e: &mut Editor, r: anyhow::Result<BulkReport>| match r {
                    Ok(r) => {
                        e.last_edit = Instant::now() - Duration::from_secs(1);
                        let z = e.undo_key();
                        e.say(tf!("Изменено: {}, без изменений: {}. Отмена — {z}", r.changed, r.skipped), false);
                    }
                    Err(x) => {
                        b.err = Some(format!("{x:#}"));
                        e.bulk = Some(b);
                    }
                }
            };
            let n = b.keys.len();
            match act {
                None => self.bulk = Some(b),
                Some(BulkAct::Close) => {}
                Some(BulkAct::Pick(s)) => {
                    self.picker = Some(Picker::new(Target::Bulk, &s));
                    self.bulk = Some(b);
                }
                Some(BulkAct::Apply(p, o)) => {
                    let k = b.keys.clone();
                    self.run(t!("Массовая правка"), n, move |s| s.bulk(&k, &p, &o), show(b));
                }
                Some(BulkAct::List(l, f, add)) => {
                    let k = b.keys.clone();
                    self.run(t!("Массовая правка"), n, move |s| s.bulk_list(&k, &l, f, add), show(b));
                }
            }
        }
        if let Some(mut p) = self.picker.take() {
            if p.about.is_none() { p.about = self.current.or(self.qw.key) }
            // Окно «Select Idle» CK: выбираемое сразу видно, здесь — для записей любого вида.
            let out = p.ui(ctx, &self.s);
            self.preview.peek = if out.is_none() { p.looking(&self.s) } else { None };
            match out {
                None => self.picker = Some(p),
                Some(None) => {}
                Some(Some(k)) => match p.target {
                    // Отмечено несколько: все сразу и одной отменой.
                    Target::List(at, list, i, tail) if !p.more.is_empty() => {
                        let ops: Vec<EOp> = p.more.iter().enumerate().flat_map(|(n, f)| [EOp::Add(list.clone()), EOp::Set(format!("{list}[{}]{tail}", i + n), EVal::Form(Some(*f)))]).collect();
                        let r = self.s.edit(at, &ops);
                        self.done(r, |_| Some(tf!("Добавлено: {}", p.more.len())));
                    }
                    t => self.picked(t, k),
                },
            }
        }
        if self.picker.as_ref().is_some_and(|p| p.world) {
            let t = self.picker.take().unwrap().target;
            self.pick_ref(t, None);
        }
        self.ref_picker_ui(ctx);
        self.mould_window(ctx);
        self.palette_ui(ctx);
        self.ask_ui(ctx);
        if let Some(t) = self.work.heavy_label() {
            egui::Modal::new(egui::Id::unique("heavy")).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(format!("{t}…"));
                });
            });
        }
        if let Some((k, mut t, mut err)) = self.renum.take() {
            let (mut open, mut ok) = (true, false);
            crate::windows::window(ctx, t!("Изменить ObjectID"), egui::Id::unique("renum"), &mut open).collapsible(false).resizable(false).default_width(420.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
                ui.label(self.s.describe(k));
                ui.horizontal(|ui| {
                    ui.label(t!("Новый номер (hex):"));
                    let r = named(ui.add(egui::TextEdit::singleline(&mut t).desired_width(90.0).char_limit(8)), t!("Новый номер"));
                    ok = r.lost_focus() && ui.input(|i| i.key_pressed(K::Enter));
                    if !ok && ui.memory(|m| m.focused().is_none()) {
                        r.request_focus();
                    }
                });
                ui.add(egui::Label::new(RichText::new(tf!("Ссылки внутри плагина обновятся сами. {}", id_warn())).weak()).wrap());
                if let Some(e) = &err {
                    ui.colored_label(ERR, e);
                }
                ok |= ui.button(t!("Изменить")).clicked();
            });
            if ctx.input(|i| i.key_pressed(K::Escape)) {
                open = false;
            }
            if ok {
                let r = u32::from_str_radix(t.trim().trim_start_matches("0x"), 16).map_err(|_| anyhow::anyhow!(tf!("«{t}» — не шестнадцатеричное число"))).and_then(|id| self.s.renumber(&[(k, id)]).map(|_| id));
                match r {
                    Ok(id) => {
                        self.last_edit = Instant::now() - Duration::from_secs(1);
                        self.say(t!("FormID изменён, ссылки обновлены"), false);
                        self.current = None;
                        self.goto(key(self.s.active.idx, id));
                    }
                    Err(e) => {
                        err = Some(format!("{e:#}"));
                        self.renum = Some((k, t, err));
                    }
                }
            } else if open {
                self.renum = Some((k, t, err));
            }
        }
        if let Some(mut d) = self.script.take() {
            let k = d.key;
            match d.ui(ctx) {
                None => self.script = Some(d),
                Some(ScriptAct::Close) => {}
                Some(_) if d.revision.is_some_and(|r| r != self.s.revision) => self.say(t!("Группа изменилась. Повторите действие."), true),
                Some(ScriptAct::Script(n)) => {
                    let ops: Vec<EOp> = d.paths.iter().map(|p| EOp::AddScript(p.clone(), n.clone())).collect();
                    let r = self.s.edit(k, &ops);
                    self.done(r, |_| Some(t!("Скрипт добавлен").into()));
                }
                Some(ScriptAct::Prop(n, t, init)) => {
                    let r = self.s.give_prop_many(k, &d.paths, &n, t, &init);
                    self.done(r, |_| Some(t!("Свойство добавлено").into()));
                }
                Some(ScriptAct::New(p)) => match self.new_prop(k, &d, &p) {
                    Ok(()) => self.say(tf!("Свойство {} добавлено в скрипт и в запись", p.name), false),
                    Err(e) => { d.note = Some(format!("{e:#}")); self.script = Some(d) }
                },
            }
        }
        if let Some(mut c) = self.create.take() {
            let copy = self.bound().aside(Cmd::Duplicate);
            let mut open = true;
            let (mut go, mut known) = (false, None);
            crate::windows::window(ctx, t!("Новая запись"), egui::Id::unique("new record"), &mut open).collapsible(false).resizable(false).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
                egui::Grid::new("cr").num_columns(2).show(ui, |ui| {
                    ui.label(t!("Тип:"));
                    let selected = schema().get(c.sig).map_or("", |d| d.label);
                    let button = named(ui.add_sized([260.0, ui.spacing().interact_size.y],
                        egui::Button::new(selected).right_text("▼")), t!("Тип"));
                    // У ComboBox своя прокрутка, которая после фильтрации ограничивает высоту списка.
                    let popup = egui::Popup::menu(&button).width(button.rect.width())
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                        .show(|ui| {
                        let first = c.type_search.is_none();
                        let query = c.type_search.get_or_insert_with(String::new);
                        let search = named(ui.add(egui::TextEdit::singleline(query).desired_width(240.0)
                            .hint_text(t!("Название или код типа"))), t!("Поиск типа записи"));
                        if first { search.request_focus(); }
                        let words = query.to_lowercase();
                        const LIST_HEIGHT: f32 = 350.0;
                        let mut list = egui::ScrollArea::vertical().min_scrolled_height(LIST_HEIGHT).max_height(LIST_HEIGHT);
                        if search.changed() { list = list.vertical_scroll_offset(0.0); }
                        list.show(ui, |ui| {
                            let mut found = false;
                            for d in schema().records.iter().filter(|d| no_create(d.sig).is_none()) {
                                let label = format!("{} · {}", d.label, sig_str(d.sig));
                                if !words.is_empty() {
                                    let lower = label.to_lowercase();
                                    if !words.split_whitespace().all(|w| lower.contains(w)) { continue; }
                                }
                                found = true;
                                if ui.selectable_label(c.sig == d.sig, label).clicked() {
                                    c.sig = d.sig;
                                    c.focus = true;
                                    ui.close();
                                }
                            }
                            if !found { ui.weak(t!("Ничего не найдено")); }
                        });
                    });
                    if popup.is_none() { c.type_search = None; }
                    ui.end_row();
                    ui.label("EditorID:");
                    let r = ui.add(egui::TextEdit::singleline(&mut c.edid).desired_width(260.0).hint_text(t!("например, MyModSteelSword")));
                    if std::mem::take(&mut c.focus) {
                        begin(ui, &r, &c.edid);
                    }
                    go = r.lost_focus() && ui.input(|i| i.key_pressed(K::Enter));
                    ui.end_row();
                });
                if c.sig == *b"GMST" {
                    ui.weak(t!("Первая буква задаёт тип: f — дробное, i — целое, s — текст, b — да/нет"));
                    known = engine_settings(ui, &mut c.edid);
                }
                if c.sig == *b"RACE" {
                    ui.horizontal(|ui| {
                        ui.label(t!("Основа:"));
                        let r = egui::ComboBox::from_id_salt("basis").width(240.0).height(400.0).selected_text(c.basis.and_then(|k| self.s.row(k)).map_or(t!("пустая раса").into(), |r| r.edid.to_string())).show_ui(ui, |ui| {
                            let mut all: Vec<(Key, String)> = self.s.rows.iter().filter(|r| r.alive && r.sig == *b"RACE").map(|r| (r.key, r.edid.to_string())).collect();
                            all.sort_by_key(|x| x.1.to_lowercase());
                            ui.selectable_value(&mut c.basis, None, t!("пустая раса"));
                            for (k, n) in all { ui.selectable_value(&mut c.basis, Some(k), n); }
                        });
                        named(r.response, t!("Основа расы"));
                    });
                    if c.basis.is_some() {
                        ui.weak(t!("Скелет, движения, фонемы и слоты — от основы, броня подходит та же. Имя, описание, способности и навыки — чистые."));
                        ui.checkbox(&mut c.heads, t!("Разрешить расе причёски, глаза и лица основы")).on_hover_text(t!("Раса добавляется в списки игры, по которым подбираются части головы"));
                    } else {
                        ui.weak(t!("Без скелета, движений и частей тела раса в игре не работает: их нужно задать самим."));
                    }
                }
                ui.weak(tf!("Быстрее бывает продублировать похожую запись{copy}"));
                if let Some(e) = &c.err {
                    ui.colored_label(ERR, e);
                }
                go |= ui.button(t!("Создать")).clicked();
                if c.type_search.is_none() && ui.input(|i| i.key_pressed(K::Escape)) {
                    c.edid.clear();
                    go = false;
                    c.focus = true;
                }
            });
            let esc = std::mem::take(&mut c.focus);
            // У выбранной настройки запись бывает и в файлах игры: тогда нужна она, а не вторая с тем же именем.
            if let Some(k) = known.and_then(|n| self.s.resolve(n).ok()) {
                self.goto(k);
            } else if go {
                let made = match c.basis.filter(|_| c.sig == *b"RACE") {
                    Some(b) => self.s.create_race(c.edid.trim(), b, fk_core::race::RaceWith { heads: c.heads }).map(|(k, n)| (k, if n > 0 { tf!("Раса создана и добавлена в списки частей головы: {n}") } else { t!("Раса создана").into() })),
                    None => self.s.create(c.sig, c.edid.trim()).map(|k| (k, t!("Запись создана").to_string())),
                };
                match made {
                    Ok((k, t)) => {
                        self.say(t, false);
                        self.goto(k);
                    }
                    Err(e) => {
                        c.err = Some(format!("{e:#}"));
                        self.create = Some(c);
                    }
                }
            } else if open && !esc {
                self.create = Some(c);
            }
        }
        if let Some(mut m) = self.meta.take() {
            let (mut open, mut ok) = (true, false);
            crate::windows::window(ctx, t!("Свойства плагина"), egui::Id::unique("plugin props"), &mut open).collapsible(false).resizable(false).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
                egui::Grid::new("mt").num_columns(2).show(ui, |ui| {
                    ui.label(t!("Автор:"));
                    named(ui.add(egui::TextEdit::singleline(&mut m.author).desired_width(360.0)), t!("Автор"));
                    ui.end_row();
                    ui.label(t!("Описание:"));
                    named(ui.add(egui::TextEdit::multiline(&mut m.desc).desired_width(360.0).desired_rows(4)), t!("Описание"));
                    ui.end_row();
                    ui.label(t!("Формат:"));
                    ui.checkbox(&mut m.light, t!("лёгкий плагин (ESL)"));
                    ui.end_row();
                    ui.label(t!("Мастера:"));
                    ui.add(egui::Label::new(self.s.active.header.masters.join(", ")).wrap());
                    ui.end_row();
                });
                if let Some(e) = &m.err {
                    ui.colored_label(ERR, e);
                }
                ok = ui.button(t!("Применить")).clicked();
            });
            if ok {
                match self.s.set_meta(&m.author, &m.desc, m.light) {
                    Ok(()) => self.say(t!("Свойства плагина изменены"), false),
                    Err(e) => {
                        m.err = Some(format!("{e:#}"));
                        self.meta = Some(m);
                    }
                }
            } else if open {
                self.meta = Some(m);
            }
        }
        if let Some(c) = self.confirm.take() {
            let n = self.s.active_name().to_string();
            let mut users: Vec<(Key, Key)> = vec![];
            let (title, text, yes, save) = match &c {
                Confirm::Overwrite => (t!("Файл изменён снаружи"), tf!("{n} изменила другая программа после открытия. Перезаписать её версию? Копия сохранится в папке backups."), t!("Перезаписать"), false),
                Confirm::Close => (t!("Есть несохранённые правки"), tf!("Сохранить изменения в {n}?"), t!("Выйти без сохранения"), true),
                Confirm::CloseDoc(n) => (t!("Скрипт не сохранён"), tf!("Закрыть {n}.psc и потерять правки?"), t!("Закрыть без сохранения"), false),
                Confirm::Back => (t!("Есть несохранённые правки"), tf!("Сохранить изменения в {n}?"), t!("Не сохранять"), true),
                Confirm::Remove(k) => {
                    if self.losing.as_ref().is_none_or(|l| l.0 != *k || l.1 != self.s.revision) {
                        // Вместе с темой уходят её реплики, с ячейкой — объекты.
                        let all = self.s.with_nested(k);
                        let own: rustc_hash::FxHashSet<Key> = all.iter().copied().filter(|k| key_plugin(*k) == self.s.active.idx).collect();
                        let gone: rustc_hash::FxHashSet<Key> = all.iter().copied().collect();
                        let users = self.s.active_users(&own).into_iter().filter(|u| !gone.contains(&u.0)).collect();
                        self.losing = Some((k.clone(), self.s.revision, own.len(), all.len(), users));
                    }
                    let (_, _, own, all, u) = self.losing.as_ref().unwrap();
                    let mut t = tf!("Новых записей будет удалено: {own}. Изменённых вернётся к оригиналу: {}.", all - own);
                    if !u.is_empty() {
                        t += &tf!("\nНа удаляемое ссылаются другие записи: {}. Эти ссылки станут битыми.", u.len());
                    }
                    users = u.clone();
                    (t!("Удалить из плагина?"), t, t!("Удалить"), false)
                }
            };
            let (mut ans, mut look) = (None, None);
            egui::Modal::new(egui::Id::unique("confirm")).show(ctx, |ui| {
                ui.set_max_width(440.0);
                ui.heading(title);
                ui.add_space(6.0);
                ui.label(text);
                // Кто пользуется удаляемым: щелчок ведёт к этой записи, удаление при этом отменяется.
                if !users.is_empty() {
                    egui::ScrollArea::vertical().id_salt("users of the lost").max_height(180.0).show_rows(ui, 18.0, users.len(), |ui, r| for (who, what) in &users[r] {
                        let t = format!("{} → {}", self.s.describe(*who), self.s.row(*what).map_or_else(|| self.s.describe(*what), |r| r.edid.to_string()));
                        if ui.add(egui::Link::new(t)).on_hover_text(t!("Открыть эту запись, ничего не удаляя")).clicked() { look = Some(*who) }
                    });
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if save && ui.button(t!("Сохранить")).clicked() {
                        ans = Some(2);
                    }
                    if ui.button(yes).clicked() {
                        ans = Some(1);
                    }
                    if ui.button(t!("Отмена")).clicked() || ui.input(|i| i.key_pressed(K::Escape)) {
                        ans = Some(0);
                    }
                });
            });
            if let Some(k) = look { self.goto(k); ans = Some(0) }
            match (ans, c) {
                (None, c) => self.confirm = Some(c),
                (Some(0), _) => self.work.after = None,
                (Some(a), c) => {
                    if a == 2 {
                        // Выйдем, когда сохранение закончится удачно.
                        self.work.after = match c {
                            Confirm::Close => Some(work::After::Close),
                            Confirm::Back => Some(work::After::Back),
                            _ => None,
                        };
                        return self.save(false);
                    }
                    match c {
                        Confirm::Overwrite => self.save(true),
                        Confirm::CloseDoc(n) => self.close_doc(&n),
                        Confirm::Close => {
                            self.discard_recovery();
                            self.quit = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        Confirm::Back => {
                            self.discard_recovery();
                            self.leave = true;
                        }
                        Confirm::Remove(k) => {
                            let r = self.s.remove(&k);
                            self.done(r, |n| Some(tf!("Убрано записей: {n}")));
                            self.sel.retain(|k| self.s.exists(*k));
                            if self.current.is_some_and(|k| !self.s.exists(k)) {
                                self.current = None;
                            }
                        }
                    }
                }
            }
        }
        self.fit_typed(ctx);
        self.uses_window(ctx);
        self.kinds_window(ctx);
        self.files_window(ctx);
        self.options_window(ctx);
        self.keys_window(ctx);
        self.checks_window(ctx);
        self.relief_window(ctx);
        self.wide_window(ctx);
        self.recipe_window(ctx);
        self.stars_window(ctx);
        self.boughs_window(ctx);
        self.basics_window(ctx);
        self.screen_window(ctx);
        self.skies_window(ctx);
        self.copies_window(ctx);
        self.pack_window(ctx);
        self.texts_window(ctx);
        self.manager_window(ctx);
        self.faces_window(ctx);
        self.lod_window(ctx);
        self.launcher_ui(ctx);
        if self.help {
            let own = self.keymap.changed(self.world.handling.keys);
            crate::windows::window(ctx, t!("Справка"), egui::Id::unique("help"), &mut self.help).default_pos(below_menu(ctx)).collapsible(false).default_width(560.0).show(ctx, |ui| egui::ScrollArea::vertical().max_height(ctx.content_rect().height() - 120.0).show(ui, |ui| {
                for (h, t) in [
                    (t!("Как это работает"), t!("Исходные файлы не меняются: правка любой записи создаёт её копию в активном плагине. Нужные мастер-файлы добавляются сами. Перед каждым сохранением прежняя версия плагина копируется в папку backups.")),
                    (t!("Цвета"), t!("Зелёный — новая запись активного плагина, жёлтый — изменённая чужая.")),
                    (t!("Поиск"), t!("iron sword · damage>=10 вес<5 · kw:silver · mod:dawnguard · is:edited · -unique")),
                    (t!("Клавиши"), t!("Ctrl+Shift+P все команды по названию · Ctrl+P найти запись и перейти к ней\nCtrl+S сохранить · Ctrl+Z / Ctrl+Y отмена и повтор · Ctrl+F поиск · Ctrl+H или Ctrl+Shift+F тексты всего мода\nCtrl+N создать · F2 переименовать · Ctrl+D дублировать · Del удалить · Ctrl+C скопировать EditorID · Ctrl+B массовая правка · Ctrl+F4 лица NPC · Shift+F12 где используется · F5 проверка\n↑ ↓, PgUp, PgDn, Home, End по таблице, с Shift — выделить; Ctrl/Shift+щелчок, Ctrl+A\nCtrl+1…6 таблица, квест, скрипты, менеджер сюжетов, мир, озвучка · Ctrl+Tab следующая вкладка, Ctrl+W закрыть, Ctrl+Shift+T вернуть · Alt+← → или кнопки мыши — история\nCtrl+O другие плагины · Ctrl+, настройки · Ctrl и +, −, 0 — размер · F11 во весь экран")),
                    (t!("Скрипты и код"), t!("F7 собрать · Ctrl+F найти, F3 и Shift+F3 дальше и назад, Ctrl+H заменить · Ctrl+G к строке · F12 к объявлению\nCtrl+/ комментарий · Alt+↑ ↓ сдвинуть строки, Ctrl+D повторить, Ctrl+Shift+K удалить · Tab и Shift+Tab — отступ выделенного\nCtrl+PgUp, PgDn другой открытый скрипт · подсказки сами или по Ctrl+Space: ↑ ↓ выбрать, Tab или Enter вставить, Esc закрыть")),
                    (t!("Окно мира: камера"), if self.world.handling.modern() { t!("правая кнопка + мышь — смотреть вокруг · правая + WASD — лететь, Q и E вниз и вверх, Shift быстрее, Ctrl медленнее, колесо — скорость · Alt+левая — облёт выбранного или точки под курсором · средняя кнопка или пробел — сдвиг · колесо — к точке под курсором · F или Shift+F к выбранному · T сверху · C следующий вид · 0 без перспективы\nУправление как в CK: «Правка → Настройки»") } else { t!("Shift+мышь облёт · пробел или средняя кнопка — сдвиг · колесо или V+мышь — ближе · Shift+F к выбранному · T сверху · C следующий вид · 0 без перспективы") }),
                    (t!("Окно мира: правка"), if self.world.handling.keys == drive::Style::Modern { t!("щелчок выбрать, Ctrl+щелчок добавить, протянуть по пустому месту — рамка · тянуть выбранное — сдвиг, S+мышь — размер · W, E, R ручки сдвига, поворота, размера · Z, X, C держат ось Z, X, Y · G свои оси · Q сетка, Ctrl+Q угол, Shift+Q сетка от объекта · End на поверхность · стрелки, PgUp, PgDn — шаг · D снять выбор\nCtrl+C, X, V копировать, вырезать, вставить; Ctrl+Shift+V на прежнее место · Ctrl+M перенести · Ctrl+D дублировать · Del удалить · Ctrl+A выбрать всё") } else { t!("щелчок выбрать, Ctrl+щелчок добавить, протянуть по пустому месту — рамка · тянуть выбранное — сдвиг, правой кнопкой — поворот, S+мышь — размер · Z, X, C держат ось Z, X, Y · E, W, 2 ручки сдвига, поворота, размера · G свои оси · Q сетка, Ctrl+Q угол, Shift+Q сетка от объекта · F на поверхность · стрелки, PgUp, PgDn — шаг · D снять выбор\nCtrl+C, X, V копировать, вырезать, вставить; Ctrl+Shift+V на прежнее место · Ctrl+M перенести · Ctrl+D дублировать · Del удалить · Ctrl+A выбрать всё") }),
                    (t!("Навмеш (Ctrl+E)"), t!("ошибки обведены красным, список — Ctrl+F · V точки, G стороны, T треугольники · правая кнопка — новая точка или треугольник от стороны · A создать, Q слить, S повернуть сторону, X разрезать, F на пол или всё связанное, I остальное · P предпочтительный или переход, Shift+P спрыгивание, O вода · R удалить, D снять выбор · W вид, H спрятать, N только средняя ячейка · Ctrl+1 связать границы и двери, Ctrl+2 найти укрытия, Ctrl+F проверка\n«Построить»: навмеш ячейки по столкновениям, вырезать по предмету, упростить · «Проверить путь»: выберите треугольник и нажмите «Начало здесь», потом «Конец здесь»")),
                    (t!("Выпуск мода"), t!("Ctrl+F4 — лица выбранных NPC (FaceGen) · «Файл → Дальняя земля (LOD)» — плитки для дальнего вида · «Файл → Упаковать мод в архив» — нужные файлы, чего не хватает, запись BSA")),
                    (t!("Земля (H)"), t!("левая кнопка — выбранное действие, правая (в современном управлении Shift+левая) — текстура · [ и ] радиус · I взять текстуру под указателем · Esc во время мазка — отменить его")),
                    (t!("Окно мира: вид"), t!("Y небо · 8 трава · 1 прозрачно, скрыто · Alt+1 показать всё · M маркеры · L радиусы света · A свет ячейки · 7 каркас · F4 столкновения · Shift+W вода · B границы ячеек · P движение огня · F5 обновить")),
                    (t!("Числа"), t!("Тяните поле мышью или щёлкните и введите значение.")),
                ] {
                    ui.strong(h);
                    // Ниже перечислены обычные клавиши: свои действуют вместо них.
                    if h == t!("Клавиши") && !own.is_empty() { ui.colored_label(ACCENT, tf!("Вы сменили: {}", own.join(" · "))); }
                    ui.label(t);
                    ui.add_space(6.0);
                }
                ui.weak(tf!("Настройки, копии и автосохранения: {}", env::config_dir().display()));
                ui.weak(t!("Журнал программы — forgekit.log в той же папке."));
            }));
        }
    }
}
