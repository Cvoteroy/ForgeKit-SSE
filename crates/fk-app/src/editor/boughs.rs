//! Окна «Анимации» и «Пути камеры»: дерево записей, порядок соседей и главные поля. В CK это «Animations…» и «Camera Paths…».
use super::*;
use eframe::egui::{vec2, Color32, Sense, Stroke};
use fk_core::boughs::{family, fits, Grove};
use fk_core::tree::Val;

#[derive(Default)]
pub struct Boughs {
    /// Что открыто: `IDLE` или `CPTH`.
    pub open: Option<Sig>,
    made: Option<((Sig, u64), Grove)>,
    /// Развёрнутые ветви.
    wide: HashSet<Key>,
    pub cur: Option<Key>,
    pub find: String,
    /// Какую запись тащат.
    drag: Option<Key>,
    /// Прокрутить к выбранной.
    show: bool,
    seen: bool,
}
/// Строка дерева: запись, глубина, есть ли дети.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Row {
    key: Key,
    deep: usize,
    kids: bool,
    /// Квест внутри узла менеджера сюжетов: у него нет своего места в дереве, порядок хранит узел.
    guest: bool,
}
impl Boughs {
    /// Дерево на сейчас: строится заново после каждой правки. Вернуть его нужно через `keep`.
    pub(super) fn fresh(&mut self, s: &Session) -> Grove {
        let Some(sig) = self.open else { return Grove::default() };
        let rev = s.revision;
        if self.made.as_ref().is_none_or(|m| m.0 != (sig, rev)) { self.made = Some(((sig, rev), s.grove(sig))) }
        self.cur = self.cur.filter(|k| s.exists(*k));
        let g = std::mem::take(&mut self.made.as_mut().unwrap().1);
        if self.show { if let Some(k) = self.cur { self.wide.extend(g.trail(k)) } }
        g
    }
    pub(super) fn keep(&mut self, g: Grove) {
        if let Some(m) = &mut self.made { m.1 = g }
    }
    /// Показывается впервые.
    pub(super) fn first(&mut self) -> bool {
        !std::mem::replace(&mut self.seen, true)
    }
    pub(super) fn expand(&mut self, v: impl Iterator<Item = Key>) {
        self.wide.extend(v);
    }
    pub(super) fn collapse(&mut self) {
        self.wide.clear();
    }
    /// Выбрать запись и прокрутить к ней.
    pub(super) fn point(&mut self, k: Key) {
        (self.cur, self.show) = (Some(k), true);
    }
}
pub(super) enum Do {
    Twin(Key),
    Move(Key, Option<Key>, Option<Key>),
    New(Option<Key>, Option<Key>),
    Open(Key),
    Edit(Key, Vec<EOp>),
    Shot(Key, usize),
    Remove(Key),
}
fn name(s: &Session, k: Key) -> String {
    s.row(k).filter(|r| !r.edid.is_empty()).map_or_else(|| s.form_id(k), |r| r.edid.to_string())
}
/// Видимые строки. При поиске ветви с находками раскрыты сами.
fn rows(s: &Session, g: &Grove, roots: &[Key], wide: &HashSet<Key>, words: &str) -> Vec<Row> {
    let fit = |k: &Key| s.row(*k).is_some_and(|r| r.lower.contains(words));
    let guests = |k: Key| if s.sig_of(k) == Some(*b"SMQN") { s.story_quests(k) } else { vec![] };
    let hits: Option<HashSet<Key>> = (!words.is_empty()).then(|| {
        let mut v: HashSet<Key> = HashSet::new();
        for k in g.kin.keys().chain(roots) {
            if fit(k) || guests(*k).iter().any(fit) { v.insert(*k); v.extend(g.trail(*k)); }
        }
        v
    });
    let mut out = vec![];
    let mut stack: Vec<(Key, usize)> = roots.iter().rev().map(|k| (*k, 0)).collect();
    while let Some((k, deep)) = stack.pop() {
        if hits.as_ref().is_some_and(|h| !h.contains(&k)) { continue }
        let (kids, inner) = (g.of(Some(k)), guests(k));
        out.push(Row { key: k, deep, kids: !kids.is_empty() || !inner.is_empty(), guest: false });
        // Кольцо из родителей до корня не дотягивается, но глубину всё же ограничим.
        if deep < 60 && (wide.contains(&k) || hits.is_some()) {
            out.extend(inner.into_iter().map(|q| Row { key: q, deep: deep + 1, kids: false, guest: true }));
            stack.extend(kids.iter().rev().map(|k| (*k, deep + 1)));
        }
    }
    out
}

impl Editor {
    pub fn open_boughs(&mut self, sig: Sig, at: Option<Key>) {
        if self.boughs.open != Some(sig) { self.boughs = Boughs { open: Some(sig), ..Default::default() } }
        if at.is_some() { (self.boughs.cur, self.boughs.show) = (at, true) }
    }
    pub(super) fn boughs_window(&mut self, ctx: &egui::Context) {
        let Some(sig) = self.boughs.open else { return };
        let mut w = std::mem::take(&mut self.boughs);
        let g = w.fresh(&self.s);
        // Корни: действия, под которыми что-то есть, затем записи без родителя.
        let mut roots: Vec<Key> = g.kids.keys().flatten().copied().filter(|k| self.s.sig_of(*k) != Some(sig)).collect();
        roots.sort_by_cached_key(|k| name(&self.s, *k).to_lowercase());
        roots.extend(g.of(None));
        let (mut open, mut act) = (true, None);
        let room = ctx.content_rect();
        let title = if sig == *b"IDLE" { t!("Анимации") } else { t!("Пути камеры") };
        crate::windows::window(ctx, title, egui::Id::unique(("boughs", sig)), &mut open).default_size([room.width().min(980.0) - 40.0, room.height().min(760.0) - 60.0]).default_pos(room.min + vec2(40.0, 40.0)).show(ctx, |ui| {
            egui::Panel::right("bough").resizable(true).default_size(330.0).show(ui, |ui| egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| match w.cur {
                Some(k) if self.s.sig_of(k) == Some(sig) => self.bough_card(ui, k, &g, &mut act),
                Some(k) => { ui.strong(name(&self.s, k)); ui.weak(t!("Действие движка: под ним стоят анимации, которые на него отвечают")); if ui.button(t!("Открыть запись")).clicked() { act = Some(Do::Open(k)) } }
                None => { ui.weak(t!("Выберите запись в дереве")); }
            }));
            self.bough_bar(ui, sig, &mut w, &g, &mut act);
            self.bough_tree(ui, sig, &mut w, &g, &roots, &mut act);
        });
        w.keep(g);
        w.open = open.then_some(sig);
        self.boughs = w;
        match act {
            Some(Do::Move(k, up, after)) => {
                let r = self.s.graft(k, up, after);
                self.done(r, |_| None);
                (self.boughs.cur, self.boughs.show) = (Some(k), true);
            }
            Some(Do::Twin(k)) => { let r = self.s.duplicate(&[k]); if let Some(v) = self.done(r, |_| None) { (self.boughs.cur, self.boughs.show) = (v.first().copied(), true) } }
            Some(Do::New(up, after)) => self.ask = Some(Ask::new(AskKind::Bough(sig, up, after), String::new())),
            Some(Do::Open(k)) => self.open(k),
            Some(Do::Edit(k, ops)) => { let r = self.s.edit(k, &ops); self.done(r, |_| None); }
            Some(Do::Shot(k, i)) => self.picker = Some(Picker::new(Target::List(k, "CameraShots".into(), i, String::new()), &[*b"CAMS"])),
            Some(Do::Remove(k)) => self.confirm = Some(Confirm::Remove(vec![k])),
            None => {}
        }
    }
    pub(super) fn bough_bar(&mut self, ui: &mut Ui, sig: Sig, w: &mut Boughs, g: &Grove, act: &mut Option<Do>) {
        // События менеджера сюжетов места в дереве не меняют.
        let story = sig == *b"SMEN";
        let cur = w.cur.filter(|k| self.s.sig_of(*k).is_some_and(|s| if story { fits(s, *b"SMEN") } else { s == sig }));
        ui.horizontal_wrapped(|ui| {
            named(ui.add(egui::TextEdit::singleline(&mut w.find).hint_text(t!("Найти в дереве")).desired_width(190.0)), t!("Найти в дереве"));
            // У менеджера сюжетов свои кнопки: новое бывает двух видов.
            if !story {
                if ui.button(t!("+ Рядом…")).on_hover_text(t!("Новая запись сразу после выбранной")).clicked() { *act = Some(match cur { Some(k) => Do::New(g.parent(k), Some(k)), None => Do::New(None, g.of(None).last().copied()) }) }
                // Под действие анимацию ставят так же, как под другую анимацию.
                if ui.add_enabled(w.cur.is_some(), egui::Button::new(t!("+ Внутрь…"))).on_hover_text(t!("Новая запись внутри выбранной, последней")).clicked() { *act = Some(Do::New(w.cur, g.of(w.cur).last().copied())) }
            }
            if !story && ui.add_enabled(cur.is_some(), egui::Button::new(t!("Дублировать"))).on_hover_text(t!("Копия встаёт сразу за выбранной записью")).clicked() { *act = cur.map(Do::Twin) }
            let [up, down] = cur.map_or([None; 2], |k| g.beside(k));
            let before = up.and_then(|u| g.beside(u)[0]);
            if ui.add_enabled(up.is_some(), egui::Button::new("▲")).on_hover_text(t!("Поставить раньше")).clicked() { *act = Some(Do::Move(cur.unwrap(), g.parent(cur.unwrap()), before)) }
            if ui.add_enabled(down.is_some(), egui::Button::new("▼")).on_hover_text(t!("Поставить позже")).clicked() { *act = Some(Do::Move(cur.unwrap(), g.parent(cur.unwrap()), down)) }
            let kids = cur.is_some_and(|k| !g.of(Some(k)).is_empty());
            if ui.add_enabled(cur.is_some() && !kids, egui::Button::new(t!("Удалить…"))).on_hover_text(if kids { t!("Сначала перенесите то, что внутри") } else { t!("Удалить запись из активного плагина; соседи сомкнутся") }).clicked() { *act = cur.map(Do::Remove) }
            if !g.odd.is_empty() {
                let r = ui.add(egui::Label::new(RichText::new(tf!("неясный порядок: {}", g.odd.len())).color(ACCENT)).sense(Sense::click()));
                let first: Vec<String> = { let mut v: Vec<_> = g.odd.iter().collect(); v.sort(); v.into_iter().take(15).map(|(k, t)| format!("{}: {t}", name(&self.s, *k))).collect() };
                r.on_hover_text(first.join("\n"));
            }
        });
        ui.weak(if story { t!("игра идёт по дереву сверху вниз и запускает первый подходящий квест · строку можно перетащить") } else if sig == *b"IDLE" { t!("игра идёт сверху вниз и берёт первую запись, условия которой верны · строку можно перетащить") } else { t!("сверху вниз, первая запись с верными условиями · строку можно перетащить") });
    }
    pub(super) fn bough_tree(&mut self, ui: &mut Ui, sig: Sig, w: &mut Boughs, g: &Grove, roots: &[Key], act: &mut Option<Do>) {
        const H: f32 = 21.0;
        let v = &rows(&self.s, g, roots, &w.wide, &w.find.trim().to_lowercase());
        let mut area = egui::ScrollArea::both().auto_shrink(false);
        if std::mem::take(&mut w.show) {
            if let Some(i) = v.iter().position(|r| Some(r.key) == w.cur) { area = area.vertical_scroll_offset((i as f32 * (H + ui.spacing().item_spacing.y) - 120.0).max(0.0)) }
        }
        area.show_rows(ui, H, v.len(), |ui, range| {
            ui.set_min_width(ui.available_width());
            for r in &v[range] {
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), H), Sense::click_and_drag());
                let n = name(&self.s, r.key);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tf!("Ветвь: {n}")));
                let x = rect.left() + 6.0 + r.deep as f32 * 18.0;
                let p = ui.painter_at(rect);
                if w.cur == Some(r.key) { p.rect_filled(rect, 2.0, Color32::from_rgb(70, 60, 40)); } else if resp.hovered() { p.rect_filled(rect, 2.0, Color32::from_gray(45)); }
                let (what, moved) = (self.s.sig_of(r.key).unwrap_or_default(), w.drag.and_then(|d| self.s.sig_of(d)).unwrap_or_default());
                let own = family(sig).contains(&what) && what != *b"SMEN";
                if r.kids {
                    let on = w.wide.contains(&r.key) || !w.find.trim().is_empty();
                    p.text(rect.left_center() + vec2(x - rect.left(), 0.0), egui::Align2::LEFT_CENTER, if on { "▼" } else { "▶" }, egui::FontId::proportional(10.0), Color32::from_gray(150));
                }
                let color = if r.guest { Color32::from_gray(160) } else if !own { Color32::from_rgb(150, 180, 220) } else if self.s.active.records.contains_key(&r.key) { OKC } else { Color32::from_gray(220) };
                let t = p.layout_no_wrap(n.clone(), egui::FontId::proportional(14.0), color);
                let end = x + 16.0 + t.size().x;
                p.galley(egui::pos2(x + 16.0, rect.center().y - t.size().y / 2.0), t, color);
                let mut note = String::new();
                if own {
                    let c = self.conditions_of(r.key);
                    if c > 0 { note = tf!("условий: {c}") }
                    if sig == *b"IDLE" { let e = self.s.text_at(r.key, "AnimationEvent"); if !e.is_empty() { note = format!("{e}  {note}") } }
                    if what == *b"SMQN" { let n = self.s.story_quests(r.key).len(); note = format!("{}  {note}", tf!("квестов: {n}")) }
                } else if what == *b"AACT" { note = tf!("анимаций: {}", g.of(Some(r.key)).len()) }
                p.text(egui::pos2(end + 12.0, rect.center().y), egui::Align2::LEFT_CENTER, note, egui::FontId::proportional(12.0), Color32::from_gray(130));
                let resp = match g.odd.get(&r.key) {
                    Some(t) => { p.text(rect.right_center() - vec2(8.0, 0.0), egui::Align2::RIGHT_CENTER, "!", egui::FontId::proportional(14.0), ACCENT); resp.on_hover_text(t) }
                    None => resp,
                };
                if resp.clicked() {
                    let arrow = resp.interact_pointer_pos().is_some_and(|p| p.x < x + 14.0);
                    if r.kids && (arrow || w.cur == Some(r.key)) && !w.wide.remove(&r.key) { w.wide.insert(r.key); }
                    w.cur = Some(r.key);
                }
                if resp.double_clicked() { *act = Some(Do::Open(r.key)) }
                if r.guest { continue }
                if own && resp.drag_started() { w.drag = Some(r.key); w.cur = Some(r.key) }
                // Куда ляжет строка: верхняя четверть — перед этой, нижняя — после, середина — внутрь.
                let Some(d) = w.drag else { continue };
                let Some(q) = ui.input(|i| i.pointer.latest_pos()).filter(|q| rect.contains(*q) && d != r.key) else { continue };
                let k = (q.y - rect.top()) / H;
                // Внутрь узла квестов другой узел не ложится, а рядом с событием стоять нельзя.
                let into = fits(moved, what);
                if !own && !into { continue }
                let part = if !own { 1 } else if !into { if k < 0.5 { 0 } else { 2 } } else if k < 0.25 { 0 } else if k > 0.75 { 2 } else { 1 };
                match part {
                    1 => { p.rect_stroke(rect.shrink(1.0), 2.0, Stroke::new(1.5, ACCENT), egui::StrokeKind::Inside); }
                    _ => { let y = if part == 0 { rect.top() + 1.0 } else { rect.bottom() - 1.0 }; p.line_segment([egui::pos2(x, y), egui::pos2(rect.right(), y)], Stroke::new(2.0, ACCENT)); }
                }
                if ui.input(|i| i.pointer.any_released()) {
                    let up = g.parent(r.key);
                    *act = Some(match part {
                        0 => Do::Move(d, up, g.beside(r.key)[0].filter(|b| *b != d).or_else(|| g.beside(r.key)[0].and_then(|b| g.beside(b)[0]))),
                        2 => Do::Move(d, up, Some(r.key)),
                        _ => Do::Move(d, Some(r.key), g.of(Some(r.key)).iter().rev().copied().find(|x| *x != d)),
                    });
                }
            }
            if v.is_empty() { ui.weak(if w.find.is_empty() { t!("В загруженных плагинах таких записей нет") } else { t!("Ничего не найдено") }); }
        });
        if ui.input(|i| i.pointer.any_released()) { w.drag = None }
    }
    fn conditions_of(&self, k: Key) -> usize {
        let mut n = 0;
        self.s.peek(k, &mut |s, _| { n += (s == *b"CTDA") as usize; true });
        n
    }
    fn bough_card(&mut self, ui: &mut Ui, k: Key, g: &Grove, act: &mut Option<Do>) {
        ui.strong(name(&self.s, k));
        ui.weak(self.s.describe(k));
        if ui.button(t!("Открыть запись")).on_hover_text(t!("Условия и остальные поля")).clicked() { *act = Some(Do::Open(k)) }
        if let Some(t) = g.odd.get(&k) { ui.add(egui::Label::new(RichText::new(t).color(ACCENT)).wrap()); }
        ui.separator();
        let int = |x: i64| EVal::Val(Val::Int(x));
        if self.s.sig_of(k) == Some(*b"CPTH") {
            let zoom = self.s.int_at(k, "CameraZoom").unwrap_or(0);
            ui.strong(t!("Приближение камеры"));
            // Старший бит — «кадры не обязательны».
            for (n, t) in [(0, t!("Обычное")), (1, t!("Выключить")), (2, t!("По списку кадров"))] {
                if ui.radio(zoom & 0x7F == n, t).clicked() { *act = Some(Do::Edit(k, vec![EOp::Set("CameraZoom".into(), int(zoom & 0x80 | n))])) }
            }
            let mut must = zoom & 0x80 == 0;
            if ui.checkbox(&mut must, t!("Нужны кадры камеры")).on_hover_text(t!("Must have Camera Shots")).changed() { *act = Some(Do::Edit(k, vec![EOp::Set("CameraZoom".into(), int(zoom & 0x7F | if must { 0 } else { 0x80 }))])) }
            ui.separator();
            ui.strong(t!("Кадры камеры"));
            let mut shots = vec![];
            while let Some(f) = self.s.form_of(k, &format!("CameraShots[{}]", shots.len())) { shots.push(f) }
            let n = shots.len();
            for (i, f) in shots.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.weak(format!("{}", i + 1));
                    let t = name(&self.s, *f);
                    if ui.link(&t).clicked() { *act = Some(Do::Open(*f)) }
                    let set = |i: usize, f: Key| EOp::Set(format!("CameraShots[{i}]"), EVal::Form(Some(f)));
                    if named(ui.add_enabled(i > 0, egui::Button::new("▲").small()), &tf!("Раньше: {t}")).clicked() { *act = Some(Do::Edit(k, vec![set(i - 1, *f), set(i, shots[i - 1])])) }
                    if named(ui.add_enabled(i + 1 < n, egui::Button::new("▼").small()), &tf!("Позже: {t}")).clicked() { *act = Some(Do::Edit(k, vec![set(i + 1, *f), set(i, shots[i + 1])])) }
                    if named(ui.small_button("✕"), &tf!("Убрать кадр: {t}")).clicked() { *act = Some(Do::Edit(k, vec![EOp::Remove(format!("CameraShots[{i}]"))])) }
                });
            }
            if ui.button(t!("+ Кадр…")).clicked() { *act = Some(Do::Shot(k, n)) }
            return;
        }
        let get = |s: &Session, f: &str| s.int_at(k, &format!("DataUnused.{f}")).unwrap_or(0);
        let path = |f: &str| format!("DataUnused.{f}");
        egui::Grid::new("idle").num_columns(2).show(ui, |ui| {
            for (t, f) in [(t!("Событие анимации"), "AnimationEvent"), (t!("Файл поведения"), "FileName")] {
                ui.label(t);
                let was = self.s.text_at(k, f);
                let id = egui::Id::unique(("bough text", k, f));
                let mut now = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| was.clone());
                let r = named(ui.add(egui::TextEdit::singleline(&mut now).desired_width(180.0)), t);
                if r.lost_focus() {
                    ui.data_mut(|d| d.remove::<String>(id));
                    if now != was { *act = Some(Do::Edit(k, vec![EOp::Set(f.into(), EVal::Val(Val::Str(now)))])) }
                } else if r.has_focus() { ui.data_mut(|d| d.insert_temp(id, now)); }
                ui.end_row();
            }
        });
        let flags = get(&self.s, "Flags");
        for (b, t) in [(1, t!("По порядку (Sequence)")), (2, t!("Не атаковать (No attacking)")), (3, t!("Блок (Blocking)"))] {
            let mut on = flags >> b & 1 != 0;
            if ui.checkbox(&mut on, t).changed() { *act = Some(Do::Edit(k, vec![EOp::Set(path("Flags"), int(flags ^ 1 << b))])) }
        }
        let (min, max) = ("LoopingSecondsBoth255Forever.Min", "LoopingSecondsBoth255Forever.Max");
        let (mut a, mut b) = (get(&self.s, min), get(&self.s, max));
        let mut ever = a == 255 && b == 255;
        if ui.checkbox(&mut ever, t!("Повторять бесконечно")).changed() { let x = if ever { 255 } else { 0 }; *act = Some(Do::Edit(k, vec![EOp::Set(path(min), int(x)), EOp::Set(path(max), int(x))])) }
        if !ever {
            ui.horizontal(|ui| {
                ui.label(t!("Повторять, секунд"));
                if named(ui.add(egui::DragValue::new(&mut a).range(0..=254).clamp_existing_to_range(false)), t!("Наименьшее время")).changed() { *act = Some(Do::Edit(k, vec![EOp::Set(path(min), int(a))])) }
                ui.label("—");
                if named(ui.add(egui::DragValue::new(&mut b).range(0..=254).clamp_existing_to_range(false)), t!("Наибольшее время")).changed() { *act = Some(Do::Edit(k, vec![EOp::Set(path(max), int(b))])) }
            });
        }
        let mut delay = get(&self.s, "ReplayDelay");
        ui.horizontal(|ui| {
            ui.label(t!("Пауза перед повтором"));
            if named(ui.add(egui::DragValue::new(&mut delay).range(0..=65535)), t!("Пауза перед повтором")).changed() { *act = Some(Do::Edit(k, vec![EOp::Set(path("ReplayDelay"), int(delay))])) }
        });
        ui.weak(tf!("условий: {}", self.conditions_of(k)));
    }
}
