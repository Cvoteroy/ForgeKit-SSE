//! Вкладка «Сюжет»: квест схемой на полотне, справа — поля выбранного узла или разговор текстом. В CK такого окна нет.
use super::quest::{short, QTab};
use super::story_text::Sheet as TalkSheet;
use super::*;
use crate::jobs::{Job, Poll};
use eframe::egui::epaint::CubicBezierShape;
use eframe::egui::{pos2, vec2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use fk_core::asks::Who;
use fk_core::deeds::{Deed, Shelf, Step};
use fk_core::plot::{arrange, brief, Cast, Cause, How, Kind, Mould, New, Node, Places, Plot, Run, Spot, Trouble, Wire};
use fk_core::tree::Val;

const W: f32 = 230.0;
const HEAD: f32 = 26.0;
const ROW: f32 = 19.0;
const GAP: (f32, f32) = (80.0, 26.0);
/// Столько строк видно на узле; остальное — в полях справа.
const MOST: usize = 9;

/// Для чего выбирали запись.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Want {
    /// Кто говорит в этом разговоре.
    Speaker(Key),
    /// Кого ждёт выбранный узел: персонаж или объект мира.
    Subject,
    /// Предмет, который создаст сам квест, и где он лежит.
    Item,
    Where,
    /// На ком стоит маркер цели.
    Mark(i64),
    /// Кто нападёт на игрока.
    Attack(i64),
    Give(i64),
    Take(i64),
    Enable(i64),
    Disable(i64),
    Begin(i64),
    Halt(i64),
    /// Предмет в проверке развилки.
    HasItem(i64),
    Giver,
    About,
    Place,
}
/// Откуда тянут верёвочку: узел, ответ разговора и выход развилки.
type Pull = (Spot, Option<Key>, u8);

/// Готовая схема одного состояния квеста.
pub struct Drawing {
    pub plot: Plot,
    pub troubles: Vec<Trouble>,
    auto: HashMap<Spot, (f32, f32)>,
    /// Начинается ли квест сам.
    starts: bool,
}
type Stamp = (Key, u64, Option<Instant>, u64);
/// Окно «Новый квест по заготовке».
pub struct MouldDlg {
    what: Mould,
    edid: String,
    name: String,
    cast: Cast,
    err: Option<String>,
}
struct Menu {
    at: Pos2,
    /// То же место на полотне: туда встанет узел.
    spot: Pos2,
    from: Option<Pull>,
    q: String,
    focus: bool,
}
pub struct PlotWin {
    drawn: Option<(Stamp, Arc<Drawing>)>,
    job: Option<(Stamp, Job<Drawing>)>,
    pub sel: Option<Spot>,
    wire: Option<Wire>,
    pan: Vec2,
    zoom: f32,
    fit: bool,
    /// Квест ещё не показывали.
    fresh: bool,
    pull: Option<Pull>,
    menu: Option<Menu>,
    pub run: Option<Run>,
    pub talk: Option<TalkSheet>,
    pub mould: Option<MouldDlg>,
    /// Показывать номера стадий.
    pub numbers: bool,
    /// Свои расположения и имена; `None` — файл ещё не читали.
    places: Option<Places>,
    /// Меняется вместе с именами: от них зависят подписи.
    named: u64,
    unsaved: bool,
    goal: String,
    /// Предмет выбран, осталось узнать, где он лежит.
    item: Option<(Spot, Key)>,
    /// Разговоры с ошибкой, которые ещё не записаны: ждут, пока к ним вернутся.
    pub drafts: HashMap<Key, String>,
}
impl Default for PlotWin {
    fn default() -> PlotWin {
        PlotWin { drawn: None, job: None, sel: None, wire: None, pan: vec2(30.0, 30.0), zoom: 1.0, fit: true, fresh: true, pull: None, menu: None, run: None, talk: None, mould: None, numbers: false, places: None, named: 0, unsaved: false, goal: String::new(), item: None, drafts: HashMap::new() }
    }
}
impl PlotWin {
    pub(super) fn named_at(&self) -> u64 {
        self.named
    }
    /// Другой квест: расположение и настройки остаются, остальное начинается заново.
    pub fn other(self) -> PlotWin {
        PlotWin { drafts: self.drafts, places: self.places, unsaved: self.unsaved, named: self.named, numbers: self.numbers, ..Default::default() }
    }
}

struct RowOf {
    text: String,
    pull: Option<Pull>,
}
fn color(n: &Node) -> Color32 {
    match n.kind() {
        Kind::Start => Color32::from_rgb(52, 98, 66),
        Kind::Talk => Color32::from_rgb(50, 82, 138),
        Kind::Wait => Color32::from_rgb(134, 98, 38),
        Kind::Fork => Color32::from_rgb(98, 66, 134),
        Kind::Step => Color32::from_rgb(58, 70, 92),
        Kind::Scene => Color32::from_rgb(40, 102, 106),
        Kind::Code => Color32::from_rgb(92, 78, 64),
        Kind::End => if n.end == Some(false) { Color32::from_rgb(132, 56, 56) } else { Color32::from_rgb(38, 112, 66) },
        Kind::AsIs => Color32::from_gray(74),
    }
}
fn sign(k: Kind) -> &'static str {
    match k { Kind::Start => "▶", Kind::Talk => "💬", Kind::Wait => "⏳", Kind::Fork => "◆", Kind::Step => "⚡", Kind::Scene => "🎬", Kind::Code => "≡", Kind::End => "■", Kind::AsIs => "?" }
}
pub fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Start => t!("Начало"), Kind::Talk => t!("Разговор"), Kind::Wait => t!("Ждать"), Kind::Fork => t!("Развилка"), Kind::Step => t!("Шаг"), Kind::Scene => t!("Сцена"), Kind::Code => t!("Свой код"), Kind::End => t!("Конец"), Kind::AsIs => t!("Как есть"),
    }
}
/// Действие словами. Переход к стадии виден верёвочкой, поэтому строки у него нет.
fn told(d: &Deed, goals: &[(i64, String)]) -> Option<String> {
    let goal = |g: &i64| goals.iter().find(|x| x.0 == *g).map_or_else(|| g.to_string(), |x| x.1.clone());
    let bare = |x: &str| x.strip_prefix("Alias_").unwrap_or(x).to_string();
    Some(match d {
        Deed::Stage(_) | Deed::Fork(..) => return None,
        Deed::Show(g) => tf!("цель: {}", goal(g)),
        Deed::Done(g) => tf!("выполнено: {}", goal(g)),
        Deed::Fail(g) => tf!("провалено: {}", goal(g)),
        Deed::AllDone => t!("все цели выполнены").into(),
        Deed::Give(x, n) => tf!("дать: {} × {n}", bare(x)),
        Deed::Take(x, n) => tf!("забрать: {} × {n}", bare(x)),
        Deed::Enable(x) => tf!("включить: {}", bare(x)),
        Deed::Disable(x) => tf!("выключить: {}", bare(x)),
        Deed::Begin(x) => tf!("начать: {x}"),
        Deed::Halt(x) if x.is_empty() => t!("остановить квест").into(),
        Deed::Halt(x) => tf!("остановить: {x}"),
        Deed::Move(a, b) => tf!("переместить: {} → {}", bare(a), bare(b)),
        Deed::Attack(x) => tf!("напасть на игрока: {}", bare(x)),
        Deed::Code(t) => tf!("код: {}", short(t.trim(), 60)),
    })
}
fn rows(n: &Node, goals: &[(i64, String)], starts: bool) -> Vec<RowOf> {
    let line = |t: String| RowOf { text: t, pull: None };
    let mut v = vec![];
    match n.spot() {
        Spot::Start => v.push(line(if starts { t!("вместе с игрой") } else { t!("другим квестом, событием или скриптом") }.into())),
        Spot::Talk(_) => {
            // Единственный ответ на первую же фразу повторил бы её слово в слово.
            if !n.log.is_empty() && !matches!(&n.exits[..], [e] if e.text == n.log) { v.push(line(format!("> {}", n.log))) }
            for e in &n.exits { v.push(RowOf { text: if e.text.is_empty() { "…".into() } else { e.text.clone() }, pull: Some((n.spot().clone(), Some(e.info), 0)) }) }
        }
        Spot::Wait(_, s) => v.push(line(n.cause.map_or_else(|| s.clone(), |c| c.title().into()))),
        Spot::Other(_, s) if !s.is_empty() && *s != n.title => v.push(line(s.clone())),
        Spot::Stage(_) => {
            if !n.log.is_empty() { v.push(line(format!("“{}”", n.log))) }
            for s in &n.steps {
                if let Deed::Fork(t, ..) = &s.deed {
                    v.push(line(t.clone()));
                    for (side, t) in [(1, t!("да")), (2, t!("иначе"))] { v.push(RowOf { text: t.into(), pull: Some((n.spot().clone(), None, side)) }) }
                } else if let Some(t) = told(&s.deed, goals) { v.push(line(t)) }
            }
        }
        _ => {}
    }
    if v.len() > MOST { let more = v.len() - MOST + 1; v.truncate(MOST - 1); v.push(line(tf!("ещё {more}"))) }
    v
}
fn tall(rows: usize) -> f32 {
    HEAD + ROW * rows as f32 + if rows > 0 { 6.0 } else { 0.0 }
}

impl Editor {
    /// Исходники для потока, который строит схему: открытые в редакторе важнее лежащих на диске.
    fn sources(&self) -> (HashMap<String, String>, Vec<std::path::PathBuf>) {
        (self.code.docs.iter().map(|d| (d.name.to_lowercase(), d.text.clone())).collect(), env::source_dirs(&self.data()))
    }
    fn places_file(&self) -> std::path::PathBuf {
        env::source_dirs(&self.data())[0].join(format!("{}.plot.txt", self.s.active_name()))
    }
    fn places(&mut self) -> &mut Places {
        if self.qw.plot.places.is_none() {
            let t = std::fs::read_to_string(self.places_file()).unwrap_or_default();
            self.qw.plot.places = Some(Places::read(&t, &self.s));
        }
        self.qw.plot.places.as_mut().unwrap()
    }
    pub(super) fn stage_titles(&mut self, q: Key) -> Vec<(i64, String)> {
        self.places().quests.get(&q).map(|s| s.list()).unwrap_or_default()
    }
    pub(super) fn name_stages(&mut self, q: Key, v: &[(i64, String)]) {
        if v.is_empty() { return }
        let s = self.places().quests.entry(q).or_default();
        for (n, t) in v { s.names.insert(*n, t.trim().to_string()); }
        (self.qw.plot.named, self.qw.plot.unsaved) = (self.qw.plot.named + 1, true);
    }
    /// То же для стенда, который снимает окно.
    pub fn name_for_view(&mut self, q: Key, v: &[(i64, String)]) {
        self.name_stages(q, v)
    }
    fn put_at(&mut self, q: Key, s: Spot, at: Pos2) {
        self.places().quests.entry(q).or_default().at.insert(s, (at.x, at.y));
        self.qw.plot.unsaved = true;
    }
    /// Записать расположение вместе с плагином. Без этого файла узлы встанут сами, поэтому неудача сохранению не мешает.
    pub(super) fn save_places(&mut self) {
        if !std::mem::take(&mut self.qw.plot.unsaved) { return }
        let (f, Some(p)) = (self.places_file(), &self.qw.plot.places) else { return };
        let t = p.write(&self.s);
        let r = f.parent().map_or(Ok(()), std::fs::create_dir_all).map_err(anyhow::Error::from).and_then(|_| fk_core::plugin::write_atomic(&f, t.as_bytes()));
        if let Err(e) = r { self.qw.plot.unsaved = true; fk_core::log::warn(tf!("Расположение узлов не записалось: {e:#}")) }
    }

    /// Схема квеста. Пока считается новая, видна прежняя.
    pub fn drawing(&mut self, q: Key) -> Option<Arc<Drawing>> {
        let now: Stamp = (q, self.s.revision, self.code.changed(), self.qw.plot.named);
        if let Some((at, j)) = self.qw.plot.job.take() {
            match j.poll() { Poll::Wait => self.qw.plot.job = Some((at, j)), Poll::Ready(d) => self.qw.plot.drawn = Some((at, Arc::new(d))), Poll::Dead => {} }
        }
        if self.qw.plot.drawn.as_ref().is_some_and(|d| d.0 .0 != q) { self.qw.plot.drawn = None }
        if self.qw.plot.drawn.as_ref().is_none_or(|d| d.0 != now) && self.qw.plot.job.as_ref().is_none_or(|j| j.0 != now) {
            let (parts, names) = (self.parts(q), self.stage_titles(q));
            let refs = if let RefState::Ready(r) = &self.refs { Some(r.clone()) } else { None };
            let (s, lib, (open, dirs)) = (self.s.share(), self.lib.clone(), self.sources());
            let job = Job::spawn(&self.work.ctx, move || {
                let load = |n: &str| open.get(&n.to_lowercase()).cloned().or_else(|| dirs.iter().find_map(|d| std::fs::read(d.join(format!("{n}.psc"))).ok()).map(|b| fk_core::papyrus::decode_source(&b)));
                let shelf = Shelf::new(&load, lib.as_deref());
                let plot = s.plot(q, &parts, refs.as_deref(), &names, &shelf);
                // Чужой квест держится и на чужих скриптах: замечания к нему были бы догадками.
                let troubles = if s.active.records.contains_key(&q) { s.troubles(q, &plot) } else { vec![] };
                let starts = s.int_at(q, "General.Flags").unwrap_or(0) & fk_core::quest::START_ENABLED != 0;
                let auto = arrange(&plot, &|n| (W, tall(rows(n, &plot.goals, starts).len())), GAP).into_iter().collect();
                Drawing { plot, troubles, auto, starts }
            });
            // Обычный квест успевает в том же кадре: незачем мигать.
            match job.wait(Duration::from_millis(25)) {
                Poll::Ready(d) => self.qw.plot.drawn = Some((now, Arc::new(d))),
                Poll::Wait => self.qw.plot.job = Some((now, job)),
                Poll::Dead => {}
            }
        }
        self.qw.plot.drawn.as_ref().map(|d| d.1.clone())
    }
    /// Показанная схема соответствует записям: новая уже не считается.
    pub fn plot_ready(&self) -> bool {
        self.qw.plot.job.is_none()
    }
    /// Правка схемы: записи и исходники меняются вместе, ошибка видна в строке состояния.
    fn alter<T>(&mut self, f: impl FnOnce(&mut Session, &mut Shelf) -> anyhow::Result<T>) -> Option<T> {
        let r = self.woven(f);
        self.done(r, |_| None)
    }
    /// Подпись узла: имя, которое дали, журнал или первое действие. Номер — только по просьбе.
    fn title(&self, n: &Node, goals: &[(i64, String)]) -> String {
        let Spot::Stage(num) = n.spot() else { return n.title.clone() };
        let t = if !n.title.is_empty() { n.title.clone() } else if n.kind() == Kind::End { if n.end == Some(false) { t!("Провал").into() } else { t!("Успех").into() } } else { n.steps.iter().find_map(|s| told(&s.deed, goals)).map_or_else(|| kind_name(n.kind()).to_string(), |t| brief(&t)) };
        if self.qw.plot.numbers { format!("{num} · {t}") } else { t }
    }

    pub(super) fn plot_ui(&mut self, ui: &mut Ui, q: Key) {
        let Some(d) = self.drawing(q) else { ui.spinner(); return };
        self.plot_bar(ui, q, &d);
        let room = ui.available_height();
        if self.qw.plot.run.is_none() && !d.troubles.is_empty() {
            egui::Panel::bottom("plot troubles").resizable(true).default_size(74.0).min_size(24.0).max_size(room * 0.4).show(ui, |ui| self.plot_troubles(ui, q, &d));
        }
        let wide = ui.available_width();
        let talk = matches!(self.qw.plot.sel, Some(Spot::Talk(_)));
        if self.qw.plot.sel.is_some() || self.qw.plot.wire.is_some() || self.qw.plot.run.is_some() {
            // У разговора своя ширина: тексту нужно больше места, чем полям.
            egui::Panel::right(("plot side", talk)).resizable(true).default_size(wide * if talk { 0.52 } else { 0.36 }).min_size(160.0).max_size(wide * 0.8).show(ui, |ui| {
                if self.qw.plot.run.is_some() { self.run_ui(ui, &d) } else { self.node_ui(ui, q, &d) }
            });
        }
        self.plot_canvas(ui, q, &d);
        self.node_menu(ui, q);
    }

    fn plot_bar(&mut self, ui: &mut Ui, q: Key, d: &Drawing) {
        ui.horizontal_wrapped(|ui| {
            if ui.button(t!("+ Узел")).on_hover_text(t!("То же — правый щелчок по полотну. Или потяните верёвочку в пустое место")).clicked() {
                let at = ui.next_widget_position() + vec2(0.0, 24.0);
                // Новый узел — правее самого правого.
                let right = d.auto.iter().map(|(s, p)| self.place_of(q, s, *p).x).fold(0.0, f32::max);
                self.qw.plot.menu = Some(Menu { at, spot: pos2(right + W + GAP.0, 0.0), from: None, q: String::new(), focus: true });
            }
            if ui.button(t!("Показать всё")).on_hover_text("F").clicked() { self.qw.plot.fit = true }
            if ui.button(t!("Расставить")).on_hover_text(t!("Забыть сдвинутое руками и расставить узлы слева направо")).clicked() {
                if let Some(s) = self.places().quests.get_mut(&q) { s.at.clear() }
                (self.qw.plot.unsaved, self.qw.plot.fit) = (true, true);
            }
            let on = self.qw.plot.run.is_some();
            if ui.selectable_label(on, t!("Прогон")).on_hover_text(t!("Пройти квест по схеме: что откроется, что запишется в журнал и чем кончится. Бой и чужие скрипты проверяет только игра")).clicked() {
                self.qw.plot.run = if on { None } else { Some(Run::new(&d.plot)) };
            }
            ui.checkbox(&mut self.qw.plot.numbers, t!("Номера")).on_hover_text(t!("Показывать номера стадий. Программа ставит их сама"));
            if d.plot.loose > 0 { ui.weak(tf!("вне схемы тем: {}", d.plot.loose)).on_hover_text(t!("Приветствия, реплики сцен и боя: они на вкладке «Диалоги»")); }
            if self.qw.plot.job.is_some() { ui.spinner(); }
        });
    }
    fn plot_troubles(&mut self, ui: &mut Ui, q: Key, d: &Drawing) {
        let mut close = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| for t in &d.troubles {
            ui.horizontal(|ui| {
                let n = d.plot.node(&t.spot).map_or(String::new(), |n| self.title(n, &d.plot.goals));
                if ui.link(RichText::new(format!("⚠ {n}")).color(ACCENT)).on_hover_text(t!("Показать узел")).clicked() { self.look_at(q, d, &t.spot) }
                if let (Some(x), Spot::Talk(k)) = (t.close, &t.spot) { if ui.small_button(t!("Закрывать")).on_hover_text(t!("Добавить первым репликам условие: после этого исхода разговор больше не предлагать")).clicked() { close = Some((*k, x)) } }
                ui.add(egui::Label::new(&t.text).truncate());
            });
        });
        if let Some((k, x)) = close { let r = self.s.close_talk(q, k, x); self.done(r, |_| None); }
    }
    fn place_of(&self, q: Key, s: &Spot, auto: (f32, f32)) -> Pos2 {
        let p = self.qw.plot.places.as_ref().and_then(|p| p.quests.get(&q)).and_then(|x| x.at.get(s)).copied().unwrap_or(auto);
        pos2(p.0, p.1)
    }
    fn look_at(&mut self, q: Key, d: &Drawing, s: &Spot) {
        self.choose(Some(s.clone()));
        if let Some(a) = d.auto.get(s) { let p = self.place_of(q, s, *a); self.qw.plot.pan = vec2(120.0, 120.0) - p.to_vec2() * self.qw.plot.zoom }
    }
    /// Сменить выбранный узел. Набранный разговор сначала записывается.
    pub(super) fn choose(&mut self, s: Option<Spot>) {
        if self.qw.plot.sel != s { self.flush_talk() }
        if let Some(Spot::Talk(k)) = &s { let k = *k; self.open(k) }
        (self.qw.plot.sel, self.qw.plot.wire, self.qw.plot.goal) = (s, None, String::new());
        self.qw.plot.item = None;
    }

    fn plot_canvas(&mut self, ui: &mut Ui, q: Key, d: &Drawing) {
        let _ = self.places();
        let (area, bg) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let bg = named(bg, t!("Полотно"));
        let over = ui.input(|i| i.pointer.hover_pos()).filter(|p| area.contains(*p) && ui.ui_contains_pointer());
        let look: HashMap<Spot, (Pos2, Vec<RowOf>)> = d.plot.nodes.iter().filter_map(|n| Some((n.spot().clone(), (self.place_of(q, n.spot(), *d.auto.get(n.spot())?), rows(n, &d.plot.goals, d.starts))))).collect();
        let g = &mut self.qw.plot;
        if let Some(p) = over {
            // Колесо приближает к курсору, как в окне мира.
            let (z0, k) = (g.zoom, ui.input(|i| i.zoom_delta() * (i.smooth_scroll_delta().y * 0.0025).exp()));
            g.zoom = (g.zoom * k).clamp(0.15, 2.0);
            let c = p - area.min;
            g.pan = c - (c - g.pan) * (g.zoom / z0);
        }
        if bg.dragged() || over.is_some() && ui.input(|i| i.pointer.middle_down()) { g.pan += ui.input(|i| i.pointer.delta()) }
        let typing = ui.memory(|m| m.focused().is_some());
        if over.is_some() && !typing && ui.input(|i| i.key_pressed(K::F)) { g.fit = true }
        if std::mem::take(&mut g.fit) && !look.is_empty() {
            let all = look.values().fold(Rect::NOTHING, |r, (p, v)| r.union(Rect::from_min_size(*p, vec2(W, tall(v.len())))));
            let k = (area.size() - vec2(40.0, 40.0)) / all.size().max(vec2(1.0, 1.0));
            // Впервые квест открывается так, чтобы слова читались, даже если весь он не влез; «Показать всё» показывает всё.
            let least = if std::mem::take(&mut g.fresh) { 0.8 } else { 0.15 };
            g.zoom = k.x.min(k.y).clamp(least, 1.0);
            let spare = (area.height() - all.height() * g.zoom) * 0.35;
            g.pan = vec2(20.0, spare.max(20.0)) - all.min.to_vec2() * g.zoom;
        }
        let (z, pan) = (g.zoom, g.pan);
        let at = |p: Pos2| area.min + pan + p.to_vec2() * z;
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, Color32::from_gray(21));
        // Сетка точками: видно, что полотно движется.
        let step = 40.0 * z * if z < 0.4 { 4.0 } else { 1.0 };
        let mut y = area.top() + pan.y.rem_euclid(step);
        while y < area.bottom() { let mut x = area.left() + pan.x.rem_euclid(step); while x < area.right() { painter.rect_filled(Rect::from_center_size(pos2(x, y), vec2(1.5, 1.5)), 0.0, Color32::from_gray(42)); x += step } y += step }

        let frame = |s: &Spot| look.get(s).map(|(p, v)| Rect::from_min_size(at(*p), vec2(W, tall(v.len())) * z));
        let port_in = |r: Rect| pos2(r.left(), r.top() + HEAD * 0.5 * z);
        let port_out = |s: &Spot, r: Rect, info: Option<Key>, side: u8| {
            let i = look.get(s).and_then(|x| x.1.iter().position(|x| x.pull.as_ref().is_some_and(|p| p.1 == info && p.2 == side)));
            pos2(r.right(), r.top() + i.map_or(HEAD * 0.5, |i| HEAD + ROW * (i as f32 + 0.5)) * z)
        };
        let bend = |a: Pos2, b: Pos2| { let k = ((b.x - a.x).abs() * 0.5).clamp(36.0 * z, 180.0 * z); [a, a + vec2(k, 0.0), b - vec2(k, 0.0), b] };
        let point = |c: &[Pos2; 4], t: f32| { let u = 1.0 - t; pos2(0.0, 0.0) + (c[0].to_vec2() * (u * u * u) + c[1].to_vec2() * (3.0 * u * u * t) + c[2].to_vec2() * (3.0 * u * t * t) + c[3].to_vec2() * (t * t * t)) };
        let on_node = over.is_some_and(|p| look.keys().any(|s| frame(s).is_some_and(|r| r.expand(8.0 * z).contains(p))));
        let (run, mut hot) = (self.qw.plot.run.clone(), None);
        let ways: Vec<Wire> = run.as_ref().map_or(vec![], |r| r.ways(&d.plot).into_iter().cloned().collect());
        for w in &d.plot.wires {
            let (Some(a), Some(b)) = (frame(&w.from), frame(&w.to)) else { continue };
            let (info, side) = match &w.how { How::Says(i) => (Some(*i), 0), How::Goes(_, s) => (None, *s), _ => (None, 0) };
            let c = bend(port_out(&w.from, a, info, side), port_in(b));
            if !Rect::from_points(&c).intersects(area) { continue }
            let near = over.filter(|_| !on_node && self.qw.plot.pull.is_none()).is_some_and(|p| (0..=24).any(|i| point(&c, i as f32 / 24.0).distance(p) < 7.0));
            if near { hot = Some(w.clone()) }
            let picked = self.qw.plot.wire.as_ref() == Some(w);
            let ink = if picked || near { ACCENT } else if ways.contains(w) { Color32::from_rgb(110, 190, 255) } else if matches!(w.how, How::Opens | How::After) { Color32::from_rgb(96, 112, 138) } else { Color32::from_rgb(130, 148, 178) };
            painter.add(CubicBezierShape::from_points_stroke(c, false, Color32::TRANSPARENT, Stroke::new(if picked || near { 2.6 } else { 1.6 }, ink)));
            painter.circle_filled(c[3], 3.0 * z.max(0.4), ink);
            // Подпись — у линий, чьё начало не подписано строкой узла.
            if z > 0.55 && !w.label.is_empty() && !matches!(w.how, How::Says(_) | How::Goes(..)) { painter.text(point(&c, 0.5), egui::Align2::CENTER_BOTTOM, brief(&w.label), FontId::proportional(11.0 * z), Color32::from_gray(150)); }
        }

        let (mut pick, mut moved, mut start, mut drop, mut enter) = (None, None, None, None, None);
        let font = |s: f32| FontId::proportional((s * z).max(3.0));
        let write = |r: Rect, t: &str, c: Color32, size: f32, pad: f32| if z > 0.28 {
            let g = painter.layout_job(egui::text::LayoutJob { wrap: egui::text::TextWrapping::truncate_at_width((r.width() - pad * z).max(4.0)), ..egui::text::LayoutJob::simple_singleline(t.replace('\n', " "), font(size), c) });
            painter.galley(pos2(r.left() + 8.0 * z, r.center().y - g.size().y / 2.0), g, c);
        };
        for n in &d.plot.nodes {
            let me = n.spot();
            let Some(r) = frame(me) else { continue };
            if !r.expand(12.0).intersects(area) { continue }
            let title = self.title(n, &d.plot.goals);
            let sel = self.qw.plot.sel.as_ref() == Some(me);
            let bad = run.is_none() && d.troubles.iter().any(|t| t.spot == *me && t.close.is_none());
            // В прогоне пройденное яркое, доступное обведено, остальное тускнеет.
            let (lit, open) = match &run { Some(x) => (matches!(me, Spot::Start) || matches!(me, Spot::Stage(n) if x.done.contains(n)), ways.iter().any(|w| w.from == *me)), None => (true, false) };
            let fade = |c: Color32| if lit || open { c } else { c.gamma_multiply(0.4) };
            painter.rect_filled(r.translate(vec2(2.0, 3.0) * z), 6.0 * z, Color32::from_black_alpha(90));
            painter.rect_filled(r, 6.0 * z, Color32::from_gray(35));
            let head = Rect::from_min_size(r.min, vec2(W, HEAD) * z);
            painter.rect_filled(head, 6.0 * z, fade(color(n)));
            let edge = if sel { ACCENT } else if open { Color32::from_rgb(110, 190, 255) } else if bad { Color32::from_rgb(200, 150, 60) } else { Color32::from_gray(66) };
            painter.rect_stroke(r, 6.0 * z, Stroke::new(if sel || open { 2.0 } else { 1.0 }, edge), egui::StrokeKind::Outside);
            write(head, &format!("{}  {title}", sign(n.kind())), fade(Color32::from_gray(238)), 13.0, 24.0);
            let list = &look[me].1;
            for (i, x) in list.iter().enumerate() {
                let rr = Rect::from_min_size(r.min + vec2(0.0, HEAD + 2.0 + ROW * i as f32) * z, vec2(W, ROW) * z);
                write(rr, &x.text, fade(if x.pull.is_some() { Color32::from_gray(215) } else { Color32::from_gray(165) }), 12.0, if x.pull.is_some() { 26.0 } else { 16.0 });
            }
            let hr = ui.interact(r.intersect(area), ui.scope_id().with(("node", me)), Sense::click_and_drag());
            hr.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tf!("Узел: {title}")));
            if hr.clicked() || hr.drag_started() { pick = Some(me.clone()) }
            if hr.double_clicked() { enter = Some(me.clone()) }
            if hr.dragged_by(egui::PointerButton::Primary) { moved = Some((me.clone(), look[me].0 + hr.drag_delta() / z)) }
            hr.on_hover_ui(|ui| {
                ui.strong(format!("{} · {title}", kind_name(n.kind())));
                if !n.log.is_empty() { ui.label(&n.log); }
                for t in d.troubles.iter().filter(|t| t.spot == *me) { ui.colored_label(ACCENT, format!("⚠ {}", t.text)); }
                if n.locked { ui.weak(t!("Код без исходника: виден, но здесь не меняется")); }
            });
            // Кружки: слева вход, справа выходы.
            if !matches!(me, Spot::Start) { painter.circle(port_in(r), 4.0 * z, Color32::from_gray(70), Stroke::new(1.0, Color32::from_gray(120))); }
            let mut outs: Vec<Pull> = list.iter().filter_map(|x| x.pull.clone()).collect();
            if outs.is_empty() || matches!(me, Spot::Stage(_)) && n.kind() != Kind::Fork { outs.push((me.clone(), None, 0)) }
            if matches!(me, Spot::Other(..)) || n.kind() == Kind::End { outs.clear() }
            for (i, p) in outs.into_iter().enumerate() {
                let c = port_out(me, r, p.1, p.2);
                let pr = ui.interact(Rect::from_center_size(c, vec2(18.0, 18.0) * z.max(0.5)), ui.scope_id().with(("port", me, i)), Sense::drag()).on_hover_text(t!("Потяните к другому узлу или в пустое место: там откроется выбор нового узла"));
                let live = pr.hovered() || self.qw.plot.pull.as_ref() == Some(&p);
                painter.circle(c, 4.5 * z, if live { ACCENT } else { Color32::from_gray(110) }, Stroke::new(1.0, Color32::from_gray(30)));
                if pr.drag_started() { start = Some(p.clone()) }
                if self.qw.plot.pull.as_ref() == Some(&p) {
                    if let Some(q) = ui.input(|i| i.pointer.hover_pos()) {
                        painter.add(CubicBezierShape::from_points_stroke(bend(c, q), false, Color32::TRANSPARENT, Stroke::new(2.2, ACCENT)));
                        if pr.drag_stopped() { drop = Some((p.clone(), q)) }
                    }
                    if pr.drag_stopped() { self.qw.plot.pull = None }
                }
            }
        }
        if d.plot.nodes.len() == 1 {
            let t = painter.layout(t!("Правый щелчок — новый узел. Можно потянуть верёвочку от «Начала» и выбрать, что будет первым.").into(), FontId::proportional(14.0), Color32::from_gray(150), (area.width() - 60.0).max(80.0));
            painter.galley(area.center() - t.size() / 2.0, t, Color32::from_gray(150));
        }
        self.small_map(ui, area, d, &look, at);
        if start.is_some() { self.qw.plot.pull = start }
        if let Some((s, p)) = moved { self.put_at(q, s, p) }
        if let Some((from, p)) = drop {
            match look.keys().find(|s| **s != from.0 && frame(s).is_some_and(|r| r.expand(6.0).contains(p))).cloned() {
                Some(to) => { self.flush_talk(); self.alter(|s, x| s.wire(q, &from.0, &to, from.1, from.2, x)); }
                None if frame(&from.0).is_some_and(|r| r.contains(p)) => {}
                None => { let spot = pos2(0.0, 0.0) + (p - area.min - pan) / z - vec2(0.0, HEAD * 0.5); self.qw.plot.menu = Some(Menu { at: p, spot, from: Some(from), q: String::new(), focus: true }) }
            }
        }
        if bg.secondary_clicked() { if let Some(p) = over { self.qw.plot.menu = Some(Menu { at: p, spot: pos2(0.0, 0.0) + (p - area.min - pan) / z, from: None, q: String::new(), focus: true }) } }
        if let Some(s) = pick { self.choose(Some(s)) } else if bg.clicked() { self.choose(None); self.qw.plot.wire = hot }
        if let Some(s) = enter { self.enter(q, &s) }
        if !typing && !self.modal() && over.is_some() && ui.input(|i| i.key_pressed(K::Delete)) { self.erase(q, d) }
    }
    /// Маленькая карта в углу: появляется, когда схема больше окна. Щелчок переносит туда.
    fn small_map(&mut self, ui: &mut Ui, area: Rect, d: &Drawing, look: &HashMap<Spot, (Pos2, Vec<RowOf>)>, at: impl Fn(Pos2) -> Pos2) {
        let all = look.values().fold(Rect::NOTHING, |r, (p, v)| r.union(Rect::from_min_size(*p, vec2(W, tall(v.len())))));
        if d.plot.nodes.len() < 8 || area.width() < 420.0 || area.height() < 260.0 || area.contains_rect(Rect::from_min_max(at(all.min), at(all.max))) { return }
        let k = (170.0 / all.width()).min(110.0 / all.height());
        let size = all.size() * k;
        let map = Rect::from_min_size(area.right_bottom() - size - vec2(12.0, 12.0), size);
        let p = ui.painter_at(area);
        p.rect(map.expand(4.0), 3.0, Color32::from_black_alpha(170), Stroke::new(1.0, Color32::from_gray(70)), egui::StrokeKind::Outside);
        for n in &d.plot.nodes { if let Some((x, v)) = look.get(n.spot()) { p.rect_filled(Rect::from_min_size(map.min + (*x - all.min) * k, (vec2(W, tall(v.len())) * k).max(vec2(2.0, 2.0))), 0.0, color(n)); } }
        let z = self.qw.plot.zoom;
        let seen = Rect::from_min_size(pos2(0.0, 0.0) - self.qw.plot.pan / z, area.size() / z);
        p.rect_stroke(Rect::from_min_max(map.min + (seen.min - all.min) * k, map.min + (seen.max - all.min) * k).intersect(map.expand(4.0)), 0.0, Stroke::new(1.0, Color32::from_gray(200)), egui::StrokeKind::Inside);
        let r = named(ui.interact(map, ui.scope_id().with("small map"), Sense::click_and_drag()), t!("Карта схемы"));
        if let Some(c) = r.interact_pointer_pos().filter(|_| r.clicked() || r.dragged()) { self.qw.plot.pan = area.size() / 2.0 - (all.min + (c - map.min) / k).to_vec2() * z }
    }
    /// Двойной щелчок: туда, где узел правят подробно.
    fn enter(&mut self, q: Key, s: &Spot) {
        match s {
            Spot::Talk(_) => if let Some(t) = &mut self.qw.plot.talk { t.focus = true },
            Spot::Scene(k) => { (self.qw.tab, self.qw.scene) = (QTab::Scenes, Some(*k)); }
            Spot::Other(k, sc) => if sc.is_empty() || *k != q { self.open(*k) } else { self.open_script(&sc.clone(), None) },
            _ => self.details(q, s),
        }
    }
    /// Та же часть квеста на старой вкладке.
    fn details(&mut self, q: Key, s: &Spot) {
        let Ok((_, d)) = self.s.decode_winner(q) else { return };
        let list = |l: &str| tree::find(&d.nodes, l).map(|n| n.children.as_slice()).unwrap_or_default();
        match s {
            Spot::Stage(n) => { let i = list("Stages").iter().position(|x| quest::child(x, "StageIndex").is_some_and(|s| quest::int(s, "StageIndex") == *n)); (self.qw.tab, self.qw.sel) = (QTab::Stages, i.unwrap_or(0)) }
            Spot::Wait(a, _) => { let i = list("ReferenceAlias").iter().position(|x| quest::int(x, "AliasID") == *a); (self.qw.tab, self.qw.sel) = (QTab::Aliases, i.unwrap_or(0)) }
            Spot::Talk(k) => { self.qw.tab = QTab::Dialog; self.qw.graph.focus = Some(*k); }
            Spot::Scene(k) => (self.qw.tab, self.qw.scene) = (QTab::Scenes, Some(*k)),
            Spot::Start => self.qw.tab = QTab::Data,
            Spot::Other(k, _) => { let k = *k; self.open(k) }
        }
    }
    fn erase(&mut self, q: Key, d: &Drawing) {
        if let Some(w) = self.qw.plot.wire.take() { self.alter(|s, x| s.unwire(q, &w, x)); return }
        let Some(me) = self.qw.plot.sel.clone() else { return };
        self.qw.plot.talk = None;
        if self.alter(|s, x| s.drop_node(q, &d.plot, &me, x)).is_some() { self.choose(None) }
    }

    /// Поиск узла там, где отпустили верёвочку или щёлкнули правой кнопкой.
    fn node_menu(&mut self, ui: &mut Ui, q: Key) {
        let Some(mut m) = self.qw.plot.menu.take() else { return };
        let mut all: Vec<(String, New)> = vec![(t!("Разговор").into(), New::Talk), (t!("Шаг: журнал, цели, действия").into(), New::Step), (t!("Развилка").into(), New::Fork), (t!("Сцена").into(), New::Scene), (t!("Конец: успех").into(), New::End(true)), (t!("Конец: провал").into(), New::End(false))];
        all.extend(Cause::ALL.iter().map(|c| (tf!("Ждать: {}", c.title()), New::Wait(*c))));
        let words = m.q.to_lowercase();
        all.retain(|x| x.0.to_lowercase().contains(&words));
        let (mut got, mut gone) = (None, false);
        let r = egui::Area::new(egui::Id::unique("node menu")).order(egui::Order::Foreground).fixed_pos(m.at).constrain(true).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_width(250.0);
                let r = named(ui.add(egui::TextEdit::singleline(&mut m.q).hint_text(t!("Найти узел")).desired_width(f32::INFINITY)), t!("Найти узел"));
                if std::mem::take(&mut m.focus) { r.request_focus() }
                if ui.input(|i| i.key_pressed(K::Enter)) { got = all.first().map(|x| x.1) }
                gone = ui.input(|i| i.key_pressed(K::Escape));
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| for (t, n) in &all {
                    if ui.add(egui::Button::selectable(false, t).min_size([ui.available_width(), 20.0].into())).clicked() { got = Some(*n) }
                });
            });
        });
        // Щелчок мимо закрывает, но не тот, которым меню открыли.
        let out = ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !r.response.rect.contains(p)));
        match got {
            Some(n) => { self.flush_talk(); self.add_node(q, n, m.spot, m.from) }
            None if !gone && !out => self.qw.plot.menu = Some(m),
            None => {}
        }
    }
    /// Поставить узел на полотно и сразу его выбрать.
    pub fn add_node(&mut self, q: Key, what: New, at: Pos2, from: Option<Pull>) {
        let made = self.alter(|s, x| s.grow(q, what, from.as_ref().map(|f| (&f.0, f.1, f.2)), x));
        let Some(me) = made else { return };
        // Номер мог принадлежать удалённой стадии: её имя новой не нужно.
        if let Spot::Stage(n) = me { self.name_stages(q, &[(n, String::new())]) }
        self.put_at(q, me.clone(), at);
        self.choose(Some(me));
    }

    // ───── поля узла ─────

    fn node_ui(&mut self, ui: &mut Ui, q: Key, d: &Drawing) {
        if let Some(w) = self.qw.plot.wire.clone() {
            let name = |s: &Spot| d.plot.node(s).map_or(String::new(), |n| self.title(n, &d.plot.goals));
            let t = format!("{} → {}", name(&w.from), name(&w.to));
            ui.strong(t);
            ui.label(match &w.how {
                How::First => t!("с этой стадии квест начинается"), How::Goes(_, 0) => t!("переход сразу: SetStage в коде стадии"), How::Goes(..) => t!("выход развилки"), How::Opens => t!("разговор открыт, когда стадия пройдена"),
                How::Says(_) => t!("ответ ставит стадию"), How::Begins(_) => t!("начинает сцену"), How::Ends(_) => t!("код сцены или пакета ставит стадию"), How::After => t!("ожидание включается после этой стадии"), How::Then => t!("событие ставит стадию"),
            });
            if !w.label.is_empty() { ui.weak(&w.label); }
            if ui.button(t!("Убрать связь")).on_hover_text("Delete").clicked() { self.erase(q, d) }
            return;
        }
        let Some(n) = self.qw.plot.sel.as_ref().and_then(|s| d.plot.node(s)) else {
            // Узел исчез вместе с отменой.
            if self.qw.plot.job.is_none() { self.choose(None) }
            return;
        };
        let me = n.spot().clone();
        let (mut more, mut kill) = (false, false);
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("{} {}", sign(n.kind()), kind_name(n.kind())));
            more = ui.small_button(t!("Подробно")).on_hover_text(t!("Открыть на старой вкладке, где видны все поля записи")).clicked();
            kill = !matches!(me, Spot::Start | Spot::Other(..)) && ui.small_button(t!("Удалить узел")).on_hover_text("Delete").clicked();
            if n.locked { ui.weak(t!("код без исходника")).on_hover_text(t!("Код без исходника: виден, но здесь не меняется")); }
        });
        if kill { return self.erase(q, d) }
        if more { self.flush_talk(); return self.details(q, &me) }
        ui.separator();
        match &me {
            Spot::Talk(root) => { let root = *root; self.talk_head(ui, q, root); self.talk_ui(ui, q, root) }
            _ => { egui::ScrollArea::vertical().id_salt(("node fields", &me)).auto_shrink(false).show(ui, |ui| match &me {
                Spot::Start => self.start_ui(ui, q, d),
                Spot::Stage(x) => self.stage_ui(ui, q, *x, n, d),
                Spot::Wait(a, sc) => self.wait_ui(ui, q, *a, sc, n),
                Spot::Scene(k) => {
                    ui.label(t!("Действия, фазы и реплики сцены правятся в её редакторе."));
                    let k = *k;
                    if ui.button(t!("Открыть сцену")).clicked() { (self.qw.tab, self.qw.scene) = (QTab::Scenes, Some(k)) }
                }
                Spot::Other(k, sc) => {
                    ui.label(t!("Этот узел меняет стадии квеста, но живёт в другом месте: в скрипте, пакете ИИ или предмете мира. Он показан как есть."));
                    let (k, sc) = (*k, sc.clone());
                    if !sc.is_empty() && ui.button(tf!("Скрипт {sc}")).clicked() { self.open_script(&sc, None) }
                    if k != q && ui.button(t!("Открыть запись")).clicked() { self.open(k) }
                }
                Spot::Talk(_) => {}
            }); }
        }
    }
    fn start_ui(&mut self, ui: &mut Ui, q: Key, d: &Drawing) {
        let mut on = d.starts;
        let free = on || !self.s.by_event(q);
        if ui.add_enabled(free, egui::Checkbox::new(&mut on, t!("Начинается вместе с игрой"))).on_hover_text("Start Game Enabled").on_disabled_hover_text(t!("Квест начинает событие менеджера сюжетов: вместе с игрой он не запускается")).changed() {
            let r = self.s.set_starts(q, on);
            self.done(r, |_| None);
        }
        ui.weak(if d.starts { t!("Файл Seq программа обновит сама при сохранении.") } else { t!("Квест ждёт: его начнёт другой квест, событие менеджера сюжетов или скрипт.") });
        let mut name = self.s.text_at(q, "Name");
        ui.horizontal(|ui| {
            let l = ui.label(t!("Название в журнале"));
            if ui.add(egui::TextEdit::singleline(&mut name).desired_width(f32::INFINITY)).labelled_by(l.id).changed() { let r = self.s.edit(q, &[EOp::Set("Name".into(), EVal::Val(Val::Str(name)))]); self.done(r, |_| None); }
        });
    }
    fn stage_ui(&mut self, ui: &mut Ui, q: Key, x: i64, n: &Node, d: &Drawing) {
        let edit = !n.locked;
        let mut name = n.title.clone();
        ui.horizontal(|ui| {
            let l = ui.label(t!("Имя"));
            let r = ui.add(egui::TextEdit::singleline(&mut name).hint_text(t!("как назвать на схеме и в разговоре")).desired_width(f32::INFINITY)).labelled_by(l.id);
            if r.changed() { self.name_stages(q, &[(x, name.clone())]) }
        });
        let l = ui.label(t!("Запись в журнале"));
        let mut log = n.log.clone();
        if ui.add(egui::TextEdit::multiline(&mut log).desired_rows(2).desired_width(f32::INFINITY)).labelled_by(l.id).changed() { let r = self.s.set_log(q, x, &log); self.done(r, |_| None); }
        ui.horizontal_wrapped(|ui| {
            ui.label(t!("Квест здесь:"));
            for (v, t) in [(None, t!("продолжается")), (Some(true), t!("пройден")), (Some(false), t!("провален"))] {
                if ui.selectable_label(n.end == v, t).clicked() && n.end != v { let r = self.s.set_end(q, x, v); self.done(r, |_| None); }
            }
        });
        ui.separator();
        // Действия по порядку.
        let (mut steps, mut save) = (n.steps.clone(), false);
        let (mut gone, mut swap) = (None, None);
        ui.add_enabled_ui(edit, |ui| for (i, s) in n.steps.iter().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    if named(ui.small_button("✕"), &tf!("Убрать действие {}", i + 1)).clicked() { gone = Some(i) }
                    for (t, to, name) in [("▲", i.checked_sub(1), t!("Выше")), ("▼", (i + 1 < n.steps.len()).then_some(i + 1), t!("Ниже"))] { if named(ui.add_enabled(to.is_some(), egui::Button::new(t).small()), name).clicked() { swap = to.map(|to| (i, to)) } }
                    match &s.deed {
                        Deed::Give(p, k) | Deed::Take(p, k) => {
                            let give = matches!(s.deed, Deed::Give(..));
                            ui.label(if give { tf!("дать: {p}") } else { tf!("забрать: {p}") });
                            let mut k = *k;
                            if named(ui.add(egui::DragValue::new(&mut k).range(1..=100_000).clamp_existing_to_range(false)), t!("Сколько")).changed() { steps[i] = Step::new(if give { Deed::Give(p.clone(), k) } else { Deed::Take(p.clone(), k) }); save = true }
                        }
                        Deed::Show(g) => {
                            ui.label(t!("цель:"));
                            self.mark_menu(ui, q, *g);
                            let mut t = d.plot.goals.iter().find(|x| x.0 == *g).map_or(String::new(), |x| x.1.clone());
                            if named(ui.add(egui::TextEdit::singleline(&mut t).desired_width(f32::INFINITY)), t!("Текст цели")).changed() { self.goal_text(q, *g, t) }
                        }
                        Deed::Stage(to) => { ui.label(tf!("дальше: {}", d.plot.node(&Spot::Stage(*to)).map_or_else(|| to.to_string(), |n| self.title(n, &d.plot.goals)))); }
                        Deed::Fork(..) => { ui.label(t!("проверка:")); }
                        Deed::Code(_) => { ui.label(t!("код:")); }
                        x => { ui.label(told(x, &d.plot.goals).unwrap_or_default()); }
                    }
                });
                match &s.deed {
                    Deed::Fork(t, a, b) => { let mut t = t.clone(); if named(ui.add(egui::TextEdit::singleline(&mut t).code_editor().desired_width(f32::INFINITY)), t!("Проверка на Papyrus")).lost_focus() && t.trim() != "" && !t.contains(';') { let new = Deed::Fork(t, *a, *b); if new != s.deed { steps[i] = Step::new(new); save = true } } self.fork_tools(ui, q, x) }
                    Deed::Code(t) => {
                        // Свой текст поля: действия перечитываются из кода только когда поле отпустили.
                        let id = ui.make_persistent_id("own code");
                        let mut b = ui.data(|m| m.get_temp::<String>(id)).unwrap_or_else(|| t.clone());
                        let r = named(ui.add(egui::TextEdit::multiline(&mut b).code_editor().desired_rows(2).desired_width(f32::INFINITY)), t!("Код Papyrus"));
                        if r.has_focus() { ui.data_mut(|m| m.insert_temp(id, b)); } else { if r.lost_focus() && b != *t { steps[i] = Step::new(Deed::Code(b)); save = true } ui.data_mut(|m| m.remove_temp::<String>(id)); }
                    }
                    _ => {}
                }
            });
        });
        if let Some(i) = gone { steps.remove(i); save = true }
        if let Some((a, b)) = swap { steps.swap(a, b); save = true }
        if save { self.alter(|s, sh| s.set_deeds(q, x, &steps, sh)); }
        if edit { self.deed_menu(ui, q, x, d) }
    }
    /// Маркер цели на компасе: программа ставит его сама, здесь его видно и можно поменять.
    fn mark_menu(&mut self, ui: &mut Ui, q: Key, g: i64) {
        let on = self.s.goal_marks(q, g);
        let name = on.first().map_or(t!("нет").to_string(), |a| self.s.role_title(q, *a)) + if on.len() > 1 { "…" } else { "" };
        let mut to: Option<Option<i64>> = None;
        let r = ui.menu_button(format!("◎ {}", brief(&name)), |ui| {
            for (a, n) in self.s.roles(q) { if ui.selectable_label(on.contains(&a), n).clicked() { to = Some(Some(a)); ui.close() } }
            ui.separator();
            if ui.button(t!("Другой персонаж…")).clicked() { self.picker = Some(Picker::new(Target::Plot(Want::Mark(g)), &[*b"NPC_"])); ui.close() }
            if ui.button(t!("Выбрать в мире…")).clicked() { self.pick_ref(Target::Plot(Want::Mark(g)), None); ui.close() }
            if !on.is_empty() && ui.button(t!("Без маркера")).clicked() { to = Some(None); ui.close() }
        });
        named(r.response, &tf!("Маркер: {name}")).on_hover_text(t!("Куда ведёт маркер на компасе. Встаёт сам, когда цель соединена со следующим узлом"));
        if let Some(x) = to { let r = self.s.mark_goal(q, g, x); self.done(r, |_| None); }
    }
    fn goal_text(&mut self, q: Key, g: i64, t: String) {
        let Ok((_, dec)) = self.s.decode_winner(q) else { return };
        let Some(i) = tree::find(&dec.nodes, "Objectives").and_then(|l| l.children.iter().position(|x| quest::int(x, "ObjectiveIndex") == g)) else { return };
        let r = self.s.edit(q, &[EOp::Set(format!("Objectives[{i}].DisplayText"), EVal::Val(Val::Str(t)))]);
        self.done(r, |_| None);
    }
    fn deed_menu(&mut self, ui: &mut Ui, q: Key, x: i64, d: &Drawing) {
        let (mut want, mut add, mut foe): (Option<(Want, Vec<Sig>)>, Option<Deed>, Option<i64>) = (None, None, None);
        const THINGS: [&[u8; 4]; 12] = [b"MISC", b"WEAP", b"ARMO", b"KEYM", b"BOOK", b"ALCH", b"INGR", b"AMMO", b"SCRL", b"SLGM", b"LVLI", b"LIGH"];
        let roles = self.s.roles(q);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let r = named(ui.add(egui::TextEdit::singleline(&mut self.qw.plot.goal).hint_text(t!("Новая цель: что сделать игроку")).desired_width(ui.available_width() - 74.0)), t!("Новая цель"));
            let go = ui.add_enabled(!self.qw.plot.goal.trim().is_empty(), egui::Button::new(t!("+ Цель"))).on_hover_text(t!("Цель появится на этой стадии. Маркер встанет на того, кого ждёт следующий узел")).clicked() || r.lost_focus() && ui.input(|i| i.key_pressed(K::Enter)) && !self.qw.plot.goal.trim().is_empty();
            if go {
                let t = std::mem::take(&mut self.qw.plot.goal);
                let next = d.plot.wires.iter().find(|w| w.from == Spot::Stage(x) && matches!(w.to, Spot::Wait(..) | Spot::Talk(_))).map(|w| &w.to);
                self.alter(|s, sh| s.add_goal(q, x, t.trim(), next, sh));
            }
        });
        ui.menu_button(t!("+ Действие"), |ui| {
            let mut item = |ui: &mut Ui, t: &str, w: Want, v: &[&[u8; 4]]| if ui.button(t).clicked() { want = Some((w, v.iter().map(|s| **s).collect())); ui.close() };
            item(ui, t!("Дать игроку предмет…"), Want::Give(x), &THINGS);
            item(ui, t!("Забрать у игрока предмет…"), Want::Take(x), &THINGS);
            item(ui, t!("Включить объект мира…"), Want::Enable(x), &[]);
            item(ui, t!("Выключить объект мира…"), Want::Disable(x), &[]);
            item(ui, t!("Начать другой квест…"), Want::Begin(x), &[b"QUST"]);
            item(ui, t!("Остановить другой квест…"), Want::Halt(x), &[b"QUST"]);
            ui.separator();
            ui.menu_button(t!("Цель выполнена"), |ui| {
                if ui.button(t!("все цели")).clicked() { add = Some(Deed::AllDone); ui.close() }
                for (g, t) in &d.plot.goals { if ui.button(brief(t)).clicked() { add = Some(Deed::Done(*g)); ui.close() } }
            });
            ui.menu_button(t!("Цель провалена"), |ui| for (g, t) in &d.plot.goals { if ui.button(brief(t)).clicked() { add = Some(Deed::Fail(*g)); ui.close() } });
            ui.menu_button(t!("Напасть на игрока"), |ui| {
                for (a, n) in &roles { if ui.button(n).clicked() { foe = Some(*a); ui.close() } }
                if !roles.is_empty() { ui.separator(); }
                if ui.button(t!("Другой персонаж…")).clicked() { want = Some((Want::Attack(x), vec![*b"NPC_"])); ui.close() }
                if ui.button(t!("Выбрать в мире…")).clicked() { want = Some((Want::Attack(x), vec![])); ui.close() }
            });
            if ui.button(t!("Остановить этот квест")).clicked() { add = Some(Deed::Halt(String::new())); ui.close() }
            if ui.button(t!("Свой код")).clicked() { add = Some(Deed::Code("; ".into())); ui.close() }
        });
        // Роль уже есть: в коде она зовётся именем своего алиаса.
        if let Some(a) = foe {
            self.alter(|s, sh| {
                let prop = s.fragment_alias_property(q, a)?;
                s.add_deed(q, x, &[], &|_| Deed::Attack(prop.clone()), sh)
            });
        }
        if let Some(a) = add { self.alter(|s, sh| s.add_deed(q, x, &[], &|_| a.clone(), sh)); }
        if let Some((w, v)) = want { if v.is_empty() { self.pick_ref(Target::Plot(w), None) } else { self.picker = Some(Picker::new(Target::Plot(w), &v)) } }
    }
    fn fork_tools(&mut self, ui: &mut Ui, q: Key, x: i64) {
        let mut put: Option<String> = None;
        ui.horizontal_wrapped(|ui| {
            ui.menu_button(t!("Что проверить"), |ui| {
                if ui.button(t!("У игрока есть предмет…")).clicked() { self.picker = Some(Picker::new(Target::Plot(Want::HasItem(x)), &[*b"MISC", *b"WEAP", *b"ARMO", *b"KEYM", *b"BOOK", *b"ALCH", *b"INGR", *b"AMMO"])); ui.close() }
                ui.menu_button(t!("Навык не меньше 50"), |ui| for (n, s) in fk_core::schema::schema().enums.get("Skill").map(|e| e.items.as_slice()).unwrap_or_default().iter().filter(|x| x.0 >= 6) {
                    if ui.button(&**s).clicked() { put = Some(format!("Game.GetPlayer().GetActorValue(\"{}\") >= 50", av(*n))); ui.close() }
                });
                if ui.button(t!("Уровень игрока не меньше 10")).clicked() { put = Some("Game.GetPlayer().GetLevel() >= 10".into()); ui.close() }
                ui.menu_button(t!("Стадия пройдена"), |ui| for (n, t) in self.stage_titles(q) { if ui.button(format!("{n} · {t}")).clicked() { put = Some(format!("GetStageDone({n})")); ui.close() } });
                if ui.button(t!("Случайно, один раз из двух")).clicked() { put = Some("Utility.RandomInt(0, 1) == 0".into()); ui.close() }
            });
            ui.weak(t!("числа можно поправить прямо в строке"));
        });
        if let Some(t) = put { self.alter(|s, sh| s.set_fork(q, x, &[], &|_| t.clone(), sh)); }
    }
    fn wait_ui(&mut self, ui: &mut Ui, q: Key, a: i64, sc: &str, n: &Node) {
        ui.horizontal_wrapped(|ui| {
            ui.label(t!("Чего ждать"));
            let now = n.cause.map_or(t!("своего события"), |c| c.title());
            let r = egui::ComboBox::from_id_salt("cause").selected_text(now).width(220.0).show_ui(ui, |ui| for c in Cause::ALL {
                if ui.selectable_label(n.cause == Some(c), c.title()).clicked() { let r = self.s.set_cause(q, a, sc, c); self.done(r, |_| None); }
            });
            named(r.response, t!("Чего ждать"));
        });
        ui.separator();
        self.subject_ui(ui, q, a, n);
        ui.add_space(6.0);
        ui.weak(t!("Считается, только если предыдущий шаг уже пройден.")).on_hover_text(tf!("Ждёт готовый скрипт игры {sc}: своего кода мод не получает"));
    }
    /// Кого или чего ждёт узел. Роль для этого программа заводит, переносит и убирает сама; тонкости — под «Подробно».
    fn subject_ui(&mut self, ui: &mut Ui, q: Key, a: i64, n: &Node) {
        // Предметы, а последним — NPC.
        const THINGS: [Sig; 9] = [*b"MISC", *b"WEAP", *b"ARMO", *b"KEYM", *b"BOOK", *b"ALCH", *b"INGR", *b"AMMO", *b"NPC_"];
        let me = n.spot().clone();
        let who = self.s.role_of(q, a);
        let title = self.s.role_title(q, a);
        ui.horizontal_wrapped(|ui| {
            ui.label(t!("Кто или что:"));
            match who {
                Some(k) => { if ui.link(RichText::new(&title).strong()).on_hover_text(self.s.describe_nested(k)).clicked() { self.open(k) } }
                None if title.is_empty() => { ui.colored_label(ACCENT, t!("не выбрано")); }
                None => { ui.strong(&title); }
            }
        });
        // Что бывает у такого события, стоит на виду, остальное — под «Другое».
        use Cause::*;
        let all: [(&str, &str, Want); 3] = [(t!("Персонаж…"), t!("NPC, который в игре один"), Want::Subject), (t!("Предмет…"), t!("Квест сам создаст предмет и положит, куда скажете"), Want::Item), (t!("Выбрать в мире…"), t!("Поставленный в игре предмет, сундук, триггер или персонаж"), Want::Subject)];
        let first: &[usize] = match n.cause { Some(Dead | Fight | Hit | Down | Near) => &[0, 2], Some(Taken | Given | Equipped | Read) => &[1, 2], Some(Entered | Opened) => &[2], _ => &[2, 0] };
        let (mut pick, mut role) = (None, None);
        ui.horizontal_wrapped(|ui| {
            for &i in first { if ui.button(all[i].0).on_hover_text(all[i].1).clicked() { pick = Some(i) } }
            ui.menu_button(t!("Другое"), |ui| {
                for i in (0..3).filter(|i| !first.contains(i)) { if ui.button(all[i].0).on_hover_text(all[i].1).clicked() { pick = Some(i); ui.close() } }
                let here: Vec<_> = self.s.roles(q).into_iter().filter(|r| r.0 != a).collect();
                if !here.is_empty() { ui.separator(); ui.weak(t!("уже в квесте")); }
                for (r, n) in here { if ui.button(n).clicked() { role = Some(r); ui.close() } }
            });
        });
        match pick { Some(2) => self.pick_ref(Target::Plot(Want::Subject), None), Some(i) => self.picker = Some(Picker::new(Target::Plot(all[i].2), if i == 0 { &THINGS[8..] } else { &THINGS[..8] })), None => {} }
        if let Some(r) = role { let new = self.alter(|s, x| s.aim_wait_at(q, &me, r, x)); self.moved_to(q, &me, new); return }

        // Предмет без места: спрашиваем сразу, а не ошибкой потом.
        let ask = self.qw.plot.item.as_ref().filter(|i| i.0 == me).map(|i| i.1);
        let near = self.s.role_place(q, a);
        if ask.is_none() && near.is_none() { return }
        let item = ask.or(who);
        ui.horizontal_wrapped(|ui| {
            if let Some(k) = ask { let n = self.s.row(k).map_or(String::new(), |r| if r.name.is_empty() { r.edid.to_string() } else { r.name.to_string() }); ui.colored_label(ACCENT, tf!("Где лежит «{n}» в начале квеста?")); }
            else if let Some(p) = near { ui.label(t!("Лежит у:")); ui.strong(self.s.role_title(q, p)); }
            let mut to = None;
            if ui.button(t!("У персонажа…")).clicked() { to = Some(false) }
            if ui.button(t!("В сундуке или месте…")).on_hover_text(t!("В сундуке предмет будет внутри, у метки или двери — рядом")).clicked() { to = Some(true) }
            if let (Some(k), Some(world)) = (item, to) {
                self.qw.plot.item = Some((me.clone(), k));
                if world { self.pick_ref(Target::Plot(Want::Where), None) } else { self.picker = Some(Picker::new(Target::Plot(Want::Where), &[*b"NPC_"])) }
            }
        });
    }
    /// Узел переехал на другую роль: его место на полотне и выбор переезжают с ним.
    fn moved_to(&mut self, q: Key, old: &Spot, new: Option<Spot>) {
        let Some(new) = new else { return };
        self.qw.plot.item = None;
        if new == *old { return }
        if let Some(p) = self.places().quests.get_mut(&q) { if let Some(at) = p.at.remove(old) { p.at.insert(new.clone(), at); } }
        (self.qw.plot.unsaved, self.qw.plot.sel) = (true, Some(new));
    }
    fn voice_of(&self, q: Key, root: Key) -> Option<Who> {
        self.s.talk_speaker(q, root)
    }
    fn talk_head(&mut self, ui: &mut Ui, q: Key, root: Key) {
        let who = self.voice_of(q, root);
        let name = who.map_or(t!("не выбран").to_string(), |w| match w { Who::Npc(k) => self.s.row(k).map_or(String::new(), |r| if r.name.is_empty() { r.edid.to_string() } else { r.name.to_string() }), Who::Alias(a) => self.s.role_title(q, a) });
        ui.horizontal_wrapped(|ui| {
            ui.label(t!("Говорит:"));
            if who.is_none() { ui.colored_label(ACCENT, name); } else { ui.strong(name); }
            if ui.button(t!("Персонаж…")).on_hover_text(t!("Сменить говорящего во всём разговоре")).clicked() { self.flush_talk(); self.picker = Some(Picker::new(Target::Plot(Want::Speaker(root)), &[*b"NPC_"])) }
            let all = self.s.roles(q);
            if !all.is_empty() { ui.menu_button(t!("Из квеста"), |ui| for (id, n) in &all { if ui.button(n).clicked() { self.flush_talk(); self.alter(|s, x| s.recast_talk(q, root, Who::Alias(*id), x)); ui.close() } }); }
        });
    }

    /// Выбранная запись — туда, для чего её выбирали.
    pub(super) fn plot_picked(&mut self, w: Want, k: Key) {
        match w {
            Want::Giver | Want::About | Want::Place => if let Some(m) = &mut self.qw.plot.mould { match w { Want::Giver => m.cast.giver = Some(k), Want::About => m.cast.about = Some(k), _ => m.cast.place = Some(k) } return },
            _ => {}
        }
        let Some(q) = self.qw.key else { return };
        match w {
            Want::Speaker(root) => { self.alter(|s, x| s.recast_talk(q, root, Who::Npc(k), x)); if let Some(t) = &mut self.qw.plot.talk { t.last = None } }
Want::Subject | Want::Item | Want::Where => {
                let Some(me) = self.qw.plot.sel.clone().filter(|s| matches!(s, Spot::Wait(..))) else { return };
                let (what, place) = match w {
                    Want::Where => match self.qw.plot.item.clone().filter(|i| i.0 == me) { Some(i) => (i.1, Some(k)), None => return },
                    // У прежнего предмета место уже есть: новый ляжет туда же.
                    Want::Item if match &me { Spot::Wait(a, _) => self.s.role_place(q, *a).is_none(), _ => true } => return self.qw.plot.item = Some((me, k)),
                    _ => (k, None),
                };
                let new = self.alter(|s, x| s.aim_wait(q, &me, what, place, x));
                self.moved_to(q, &me, new);
            }
            Want::Mark(g) => { let r = self.s.mark_goal_on(q, g, k); self.done(r, |_| None); }
            Want::Attack(n) => { self.alter(|s, x| s.add_deed_on(q, n, k, &Deed::Attack, x)); }
            Want::Give(n) => { self.alter(|s, x| s.add_deed(q, n, &[k], &|p| Deed::Give(p[0].clone(), 1), x)); }
            Want::Take(n) => { self.alter(|s, x| s.add_deed(q, n, &[k], &|p| Deed::Take(p[0].clone(), 1), x)); }
            Want::Enable(n) => { self.alter(|s, x| s.add_deed(q, n, &[k], &|p| Deed::Enable(p[0].clone()), x)); }
            Want::Disable(n) => { self.alter(|s, x| s.add_deed(q, n, &[k], &|p| Deed::Disable(p[0].clone()), x)); }
            Want::Begin(n) => { self.alter(|s, x| s.add_deed(q, n, &[k], &|p| Deed::Begin(p[0].clone()), x)); }
            Want::Halt(n) => { self.alter(|s, x| s.add_deed(q, n, &[k], &|p| Deed::Halt(p[0].clone()), x)); }
            Want::HasItem(n) => { self.alter(|s, x| s.set_fork(q, n, &[k], &|p| format!("Game.GetPlayer().GetItemCount({}) >= 1", p[0]), x)); }
            Want::Giver | Want::About | Want::Place => {}
        }
    }

    // ───── прогон ─────

    fn run_ui(&mut self, ui: &mut Ui, d: &Drawing) {
        let Some(run) = self.qw.plot.run.clone() else { return };
        ui.horizontal(|ui| {
            ui.strong(t!("Прогон"));
            if ui.button(t!("Сначала")).clicked() { self.qw.plot.run = Some(Run::new(&d.plot)) }
            if ui.button(t!("Закончить")).clicked() { self.qw.plot.run = None }
        });
        ui.separator();
        let ways: Vec<Wire> = run.ways(&d.plot).into_iter().cloned().collect();
        let mut go = None;
        if let Some(e) = run.over { ui.label(RichText::new(if e { t!("Квест пройден") } else { t!("Квест провален") }).strong().color(if e { OKC } else { ERR })); }
        else if run.fork.is_some() { ui.label(t!("Что ответит проверка?")); }
        else if ways.is_empty() { ui.colored_label(ACCENT, t!("Дальше идти некуда: схема здесь обрывается или её продолжает чужой скрипт")); }
        else { ui.label(t!("Что сделает игрок?")); }
        for w in &ways {
            let n = d.plot.node(&w.from);
            let t = match (&w.from, n) {
                (Spot::Stage(_), _) => w.label.clone(),
                (_, Some(n)) => match n.kind() { Kind::Wait => format!("{}: {}", n.title, n.cause.map_or("", |c| c.title())), Kind::Talk => format!("{}: {}", n.title, brief(&w.label)), _ => n.title.clone() },
                _ => w.label.clone(),
            };
            if ui.add(egui::Button::new(t).wrap()).clicked() { go = Some(w.clone()) }
        }
        if let (Some(w), Some(r)) = (go, &mut self.qw.plot.run) { r.go(&d.plot, &w) }
        ui.separator();
        egui::ScrollArea::vertical().auto_shrink(false).stick_to_bottom(true).show(ui, |ui| for (_, t) in &run.story { ui.label(t); });
    }

    // ───── заготовки ─────

    pub(super) fn ask_mould(&mut self) {
        let edid = (1..).map(|i| format!("MyQuest{i:02}")).find(|n| self.s.resolve(n).is_err()).unwrap();
        self.qw.plot.mould = Some(MouldDlg { what: Mould::Fetch, edid, name: t!("Мой квест").into(), cast: Cast { pay: 100, ..Default::default() }, err: None });
    }
    pub(super) fn mould_window(&mut self, ctx: &egui::Context) {
        if self.picker.is_some() || self.ref_picker.is_some() { return }
        let Some(mut m) = self.qw.plot.mould.take() else { return };
        let (mut open, mut make, mut want) = (true, false, None);
        crate::windows::window(ctx, t!("Квест по заготовке"), egui::Id::unique("mould"), &mut open).collapsible(false).resizable(false).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| for x in Mould::ALL { ui.selectable_value(&mut m.what, x, x.title()); });
            ui.weak(match m.what { Mould::Fetch => t!("Взял поручение, нашёл предмет, принёс, получил награду."), Mould::Kill => t!("Взял поручение, убил врага, вернулся за наградой."), Mould::Tell => t!("Взял поручение, поговорил с другим NPC, вернулся."), Mould::Choice => t!("Взял поручение и решил, на чьей ты стороне: два конца.") });
            egui::Grid::new("mould").num_columns(2).show(ui, |ui| {
                for (t, v) in [(t!("Название"), &mut m.name), ("EditorID", &mut m.edid)] { let l = ui.label(t); ui.add(egui::TextEdit::singleline(v).desired_width(280.0)).labelled_by(l.id); ui.end_row(); }
                let mut who = |ui: &mut Ui, t: &str, k: Option<Key>, w: Want| {
                    ui.label(t);
                    ui.horizontal(|ui| {
                        if named(ui.button(k.map_or(t!("Выбрать…").to_string(), |k| self.s.describe_nested(k))), t).clicked() { want = Some((w, false)) }
                        if named(ui.button("🌍"), &tf!("{t}: объект мира")).on_hover_text(t!("Поставленный в игре предмет, сундук, триггер или персонаж")).clicked() { want = Some((w, true)) }
                    });
                    ui.end_row();
                };
                who(ui, t!("Кто даёт задание"), m.cast.giver, Want::Giver);
                who(ui, match m.what { Mould::Fetch => t!("Что принести"), Mould::Kill => t!("Кого убить"), _ => t!("С кем говорить") }, m.cast.about, Want::About);
                if m.what == Mould::Fetch { who(ui, t!("Где лежит"), m.cast.place, Want::Place) }
                let l = ui.label(t!("Награда, золото"));
                ui.add(egui::DragValue::new(&mut m.cast.pay).range(0..=100_000)).labelled_by(l.id);
                ui.end_row();
            });
            if let Some(e) = &m.err { ui.colored_label(ERR, e); }
            ui.horizontal(|ui| { make = ui.button(t!("Создать квест")).clicked(); ui.weak(t!("Слова и узлы потом поменяете на схеме. Всё это — одна отмена")); });
        });
        if let Some((w, world)) = want {
            if world { self.pick_ref(Target::Plot(w), None) } else {
                let v: &[Sig] = match (w, m.what) { (Want::About, Mould::Fetch) => &[*b"MISC", *b"WEAP", *b"ARMO", *b"KEYM", *b"BOOK", *b"ALCH"], _ => &[*b"NPC_"] };
                self.picker = Some(Picker::new(Target::Plot(w), v));
            }
        }
        if make {
            let (what, edid, name, cast) = (m.what, m.edid.trim().to_string(), m.name.trim().to_string(), m.cast);
            match self.woven(|s, x| s.mould(what, &edid, &name, cast, x)) {
                Ok((q, names)) => { self.last_edit = Instant::now(); self.open_quest(q); self.name_stages(q, &names); self.qw.tab = QTab::Plot; (self.qw.plot.fit, self.qw.plot.fresh) = (true, true); return self.say(tf!("Квест {edid} создан"), false) }
                Err(e) => m.err = Some(format!("{e:#}")),
            }
        }
        if open { self.qw.plot.mould = Some(m) }
    }
}
/// Имя навыка для Papyrus: игра знает их под старыми названиями.
fn av(n: i64) -> &'static str {
    match n { 6 => "OneHanded", 7 => "TwoHanded", 8 => "Marksman", 9 => "Block", 10 => "Smithing", 11 => "HeavyArmor", 12 => "LightArmor", 13 => "Pickpocket", 14 => "Lockpicking", 15 => "Sneak", 16 => "Alchemy", 17 => "Speechcraft", 18 => "Alteration", 19 => "Conjuration", 20 => "Destruction", 21 => "Illusion", 22 => "Restoration", _ => "Enchanting" }
}
