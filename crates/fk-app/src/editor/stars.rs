//! Окно «Навыки и перки»: дерево перков навыка на сетке. В CK это «Actor Values…» и кнопка «Perk Tree».
use super::*;
use eframe::egui::{vec2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use fk_core::stars::{self, find, Flaw, Need, Skill, Star};

/// Клетка сетки на экране при обычном масштабе.
const CELL: f32 = 120.0;
/// Шаг, с которым перк становится внутри клетки.
const STEP: f32 = 0.1;

type Made = ((Key, u64), Result<Vec<Star>, String>, Vec<Flaw>);
pub struct Stars {
    pub open: bool,
    pub skill: Option<Key>,
    find: String,
    list: Option<(u64, Vec<Skill>)>,
    made: Option<Made>,
    /// Выбранный узел.
    pub cur: Option<u32>,
    pan: Vec2,
    zoom: f32,
    fit: bool,
    pub mirror: bool,
    drag: Option<(u32, [f32; 2])>,
    wire: Option<u32>,
    /// Где щёлкнули правой кнопкой.
    spot: [f32; 2],
}
/// Дальше этого от начала сетки перков не бывает: у игры и крупных модов до одиннадцатой клетки.
const FAR: f32 = 64.0;
/// Где узел стоит на картинке. Своё место корня не читается: игра его не показывает, и в 13 из 20 её деревьев там мусор
/// вроде 1 291 848 012. Корень рисуется под теми перками, к которым от него идут линии.
fn seat(v: &[Star], s: &Star) -> [f32; 2] {
    if s.perk.is_some() || v.first().is_none_or(|r| r.index != s.index) { return s.at() }
    let sane = |s: &&Star| s.perk.is_some() && s.at().iter().all(|x| x.abs() <= FAR);
    let near: Vec<[f32; 2]> = v.iter().filter(sane).filter(|x| s.links.contains(&x.index)).map(|x| x.at()).collect();
    let near = if near.is_empty() { v.iter().filter(sane).map(|x| x.at()).collect() } else { near };
    if near.is_empty() { return [0.0; 2] }
    [near.iter().map(|p| p[0]).sum::<f32>() / near.len() as f32, near.iter().map(|p| p[1]).fold(f32::MAX, f32::min) - 1.0]
}
impl Default for Stars {
    fn default() -> Stars {
        Stars { open: false, skill: None, find: String::new(), list: None, made: None, cur: None, pan: Vec2::ZERO, zoom: 1.0, fit: true, mirror: false, drag: None, wire: None, spot: [0.0; 2] }
    }
}
/// Что сделать после кадра.
enum Do {
    Open(Key),
    Write(String, Vec<Star>),
    Pick([f32; 2]),
    /// Другой перк и другой связанный навык узла.
    Swap(u32),
    Kin(u32),
    New([f32; 2]),
    Require(Key, Key),
}

impl Editor {
    pub fn open_stars(&mut self, skill: Option<Key>) {
        self.stars.open = true;
        if skill.is_some() && skill != self.stars.skill { (self.stars.skill, self.stars.cur, self.stars.fit) = (skill, None, true) }
    }
    fn perk_name(&self, k: Key) -> String {
        self.s.row(k).map_or_else(|| self.s.describe(k), |r| if r.name.is_empty() { r.edid.to_string() } else { r.name.to_string() })
    }
    /// Поставить перк в дерево и соединить с выбранным.
    pub(super) fn add_star(&mut self, skill: Key, perk: Key, at: [f32; 2]) {
        let r = self.s.stars(skill).and_then(|mut v| {
            let i = stars::add(&mut v, perk, at, skill)?;
            if let Some(c) = self.stars.cur.filter(|c| find(&v, *c).is_some() && v.len() > 2) { stars::link(&mut v, c, i, true)? }
            self.s.set_stars(skill, t!("добавить перк"), &v).map(|_| i)
        });
        if let Some(i) = self.done(r, |_| None) { self.stars.cur = Some(i) }
    }
    /// Поправить один узел дерева.
    pub(super) fn alter_star(&mut self, skill: Key, index: u32, what: &str, f: impl FnOnce(&mut Star)) {
        let r = self.s.stars(skill).and_then(|mut v| {
            f(v.iter_mut().find(|s| s.index == index).ok_or_else(|| anyhow::anyhow!(t!("такого узла в дереве нет")))?);
            self.s.set_stars(skill, what, &v)
        });
        self.done(r, |_| None);
    }
    pub(super) fn stars_window(&mut self, ctx: &egui::Context) {
        if !self.stars.open { return }
        let mut w = std::mem::take(&mut self.stars);
        let rev = self.s.revision;
        if w.list.as_ref().is_none_or(|l| l.0 != rev) { w.list = Some((rev, self.s.skills())) }
        if w.skill.is_none_or(|k| !self.s.exists(k)) { w.skill = w.list.as_ref().and_then(|l| l.1.first()).filter(|s| s.stars > 0).map(|s| s.key) }
        if let Some(k) = w.skill.filter(|k| w.made.as_ref().is_none_or(|m| m.0 != (*k, rev))) {
            let v = self.s.stars(k).map_err(|e| format!("{e:#}"));
            let flaws = v.as_ref().map_or(vec![], |v| self.s.star_flaws(v));
            w.made = Some(((k, rev), v, flaws));
        }
        let (mut open, mut act) = (true, None);
        let room = ctx.content_rect();
        crate::windows::window(ctx, t!("Навыки и перки"), egui::Id::unique("stars"), &mut open).default_size([room.width().min(1200.0) - 40.0, room.height().min(820.0) - 60.0]).default_pos(room.min + vec2(20.0, 30.0)).show(ctx, |ui| {
            egui::Panel::left("skills").resizable(true).default_size(200.0).min_size(150.0).show(ui, |ui| self.skill_list(ui, &mut w));
            let Some(((k, _), v, flaws)) = &w.made else { ui.centered_and_justified(|ui| ui.weak(t!("Выберите навык слева"))); return };
            let (k, flaws) = (*k, flaws.clone());
            let v = match v {
                Ok(v) => v.clone(),
                Err(e) => { ui.colored_label(ERR, tf!("Дерево не прочитано, правка закрыта: {e}")); return }
            };
            egui::Panel::right("star").resizable(true).default_size(250.0).show(ui, |ui| egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.star_card(ui, &mut w, &v, &flaws, &mut act)));
            self.star_bar(ui, k, &mut w, &v, &flaws, &mut act);
            self.star_map(ui, &mut w, &v, &flaws, &mut act);
        });
        w.open = open;
        let skill = w.skill;
        self.stars = w;
        match act {
            Some(Do::Open(k)) => self.open(k),
            Some(Do::Write(what, v)) => if let Some(k) = skill { let r = self.s.set_stars(k, &what, &v); self.done(r, |_| None); },
            Some(Do::Swap(i)) => if let Some(k) = skill { self.picker = Some(Picker::new(Target::StarPerk(k, i), &[*b"PERK"])) },
            Some(Do::Kin(i)) => if let Some(k) = skill { self.picker = Some(Picker::new(Target::StarSkill(k, i), &[*b"AVIF"])) },
            Some(Do::Pick(at)) => if let Some(k) = skill { self.picker = Some(Picker::new(Target::Star(k, at), &[*b"PERK"])) },
            Some(Do::New(at)) => if let Some(k) = skill { self.ask = Some(Ask::new(AskKind::Perk(k, at), String::new())) },
            Some(Do::Require(perk, up)) => { let r = self.s.require_perk(perk, up); self.done(r, |_| Some(t!("Условие добавлено").into())); }
            None => {}
        }
    }
    fn skill_list(&mut self, ui: &mut Ui, w: &mut Stars) {
        named(ui.add(egui::TextEdit::singleline(&mut w.find).hint_text(t!("Найти навык")).desired_width(f32::INFINITY)), t!("Найти навык"));
        let words = w.find.to_lowercase();
        let list = w.list.as_ref().map_or(&[][..], |l| &l.1);
        let v: Vec<&Skill> = list.iter().filter(|s| s.name.to_lowercase().contains(&words) || s.edid.to_lowercase().contains(&words)).collect();
        let h = ui.text_style_height(&egui::TextStyle::Button) + 2.0 * ui.spacing().button_padding.y;
        let mut go = None;
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, h, v.len(), |ui, rows| for s in &v[rows] {
            let name = if s.name.is_empty() { &s.edid } else { &s.name };
            // Корень — не перк.
            let t = if s.stars > 0 { format!("{name} · {}", s.stars - 1) } else { name.clone() };
            let t = if s.stars > 0 { RichText::new(t) } else { RichText::new(t).weak() };
            // Одна строка на навык: перенесённая сбивала бы высоту списка.
            if ui.add(egui::Button::selectable(w.skill == Some(s.key), t).truncate()).on_hover_text(tf!("{}\nперков в дереве: {}", s.edid, s.stars.saturating_sub(1))).clicked() { go = Some(s.key) }
        });
        if list.is_empty() { ui.weak(t!("В загруженных плагинах навыков нет: они в Skyrim.esm")); }
        if let Some(k) = go { (w.skill, w.cur, w.fit, w.made) = (Some(k), None, true, None) }
    }
    fn star_bar(&mut self, ui: &mut Ui, k: Key, w: &mut Stars, v: &[Star], flaws: &[Flaw], act: &mut Option<Do>) {
        // Новый перк встаёт над выбранным, а без выбранного — над всем деревом.
        let at = w.cur.and_then(|c| find(v, c)).map_or([0.0, v.iter().skip(1).map(|s| s.at()[1] + 1.0).filter(|y| *y <= FAR).fold(0.0, f32::max)], |s| { let p = seat(v, s); if s.perk.is_none() { [p[0], p[1].max(0.0)] } else { [p[0], p[1] + 1.0] } });
        ui.horizontal_wrapped(|ui| {
            if ui.button(t!("+ Перк…")).on_hover_text(t!("Поставить готовый перк над выбранным и соединить с ним")).clicked() { *act = Some(Do::Pick(at)) }
            if ui.button(t!("+ Новый перк…")).on_hover_text(t!("Создать запись перка и сразу поставить её в дерево")).clicked() { *act = Some(Do::New(at)) }
            if ui.button(t!("Показать всё")).clicked() { w.fit = true }
            ui.checkbox(&mut w.mirror, t!("Зеркально")).on_hover_text(t!("Поменять лево и право на этой картинке. В какую сторону растёт номер столбца на экране игры, мы не знаем; в файле ничего не меняется."));
            if ui.button(t!("Запись навыка")).on_hover_text(t!("Название, описание, формула опыта и остальные поля")).clicked() { *act = Some(Do::Open(k)) }
            let bad = flaws.iter().filter(|f| f.bad).count();
            if !flaws.is_empty() { ui.colored_label(if bad > 0 { ERR } else { ACCENT }, tf!("замечаний: {}", flaws.len())).on_hover_text(flaws.iter().map(|f| f.text.as_str()).collect::<Vec<_>>().join("\n")); }
        });
        ui.weak(t!("тяните перк, чтобы сдвинуть · кружок над перком — новая линия · щелчок по линии убирает её · Shift — без шага"));
    }
    fn star_card(&mut self, ui: &mut Ui, w: &mut Stars, v: &[Star], flaws: &[Flaw], act: &mut Option<Do>) {
        let Some(s) = w.cur.and_then(|c| find(v, c)) else {
            ui.weak(t!("Выберите перк на сетке"));
            for f in flaws {
                let r = ui.add(egui::Label::new(RichText::new(&f.text).color(if f.bad { ERR } else { ACCENT })).wrap().sense(Sense::click()));
                if r.clicked() { w.cur = f.index }
            }
            return;
        };
        let mut new = s.clone();
        let mut what = None;
        match s.perk {
            None => { ui.strong(t!("корень")); ui.weak(t!("Перка здесь нет: отсюда начинаются линии")); }
            Some(p) => {
                if ui.link(RichText::new(self.perk_name(p)).strong()).on_hover_text(t!("Открыть запись")).clicked() { *act = Some(Do::Open(p)) }
                ui.weak(self.s.describe(p));
                let about = self.s.text_at(p, "Description");
                if !about.is_empty() { ui.add(egui::Label::new(about).wrap()); }
                let ranks = self.s.ranks(p);
                for (i, r) in ranks.iter().enumerate() {
                    let needs: Vec<String> = self.s.perk_needs(*r).into_iter().map(|n| match n { Need::Level(_, x) => tf!("уровень {x}"), Need::Perk(k) => self.perk_name(k) }).collect();
                    ui.weak(tf!("ранг {}: {}", i + 1, if needs.is_empty() { t!("без условий").to_string() } else { needs.join(", ") }));
                }
            }
        }
        ui.separator();
        // У корня своего места нет: в игре его не видно.
        if s.perk.is_some() { egui::Grid::new("star at").num_columns(3).show(ui, |ui| {
            for (i, t) in [(0, t!("Столбец")), (1, t!("Ряд"))] {
                ui.label(t);
                if named(ui.add(egui::DragValue::new(&mut new.grid[i]).range(0..=30).clamp_existing_to_range(false)), t).changed() { what = Some(t!("место перка")) }
                let shift = if i == 0 { t!("Сдвиг вбок") } else { t!("Сдвиг вверх") };
                if named(ui.add(egui::DragValue::new(&mut new.shift[i]).speed(0.01).range(-30.0..=30.0).clamp_existing_to_range(false).max_decimals(3)), shift).on_hover_text(shift).changed() { what = Some(t!("место перка")) }
                ui.end_row();
            }
        }); }
        let mut need = new.need != 0;
        // У корня предыдущего нет, а в файлах игры в этом поле у него бывает мусор: 4C554600, 3F800000.
        if s.perk.is_some() && ui.checkbox(&mut need, t!("Нужен предыдущий перк")).on_hover_text(t!("Поле FNAM. В деревьях самой игры оно стоит у всех перков. Что оно меняет, не проверено: получить перк мешают его собственные условия")).changed() { new.need = need as u32; what = Some(t!("нужен предыдущий")) }
        ui.separator();
        ui.strong(t!("Линии отсюда"));
        for l in s.links.clone() {
            ui.horizontal(|ui| {
                let to = find(v, l).map_or(tf!("узел {l}, которого нет"), |x| x.perk.map_or(t!("корень").into(), |p| self.perk_name(p)));
                if ui.link(&to).clicked() { w.cur = Some(l) }
                if named(ui.small_button("✕"), &tf!("Убрать линию: {to}")).clicked() { new.links.retain(|x| *x != l); what = Some(t!("убрать линию")) }
            });
        }
        let free: Vec<(u32, String)> = v.iter().skip(1).filter(|x| x.index != s.index && !s.links.contains(&x.index) && !stars::leads(v, x.index, s.index)).map(|x| (x.index, x.perk.map_or(String::new(), |p| self.perk_name(p)))).collect();
        let mut to = None;
        named(egui::ComboBox::from_id_salt("star link").selected_text(t!("Провести к…")).show_ui(ui, |ui| for (i, n) in &free { if ui.selectable_label(false, n).clicked() { to = Some(*i) } }).response, t!("Провести линию"));
        if let Some(i) = to { new.links.push(i); what = Some(t!("линия")) }
        for f in flaws.iter().filter(|f| f.index == Some(s.index)) { ui.add(egui::Label::new(RichText::new(&f.text).color(if f.bad { ERR } else { ACCENT })).wrap()); }
        // Линия сама ничего не требует: предложить условие.
        let up: Vec<Key> = v.iter().filter(|u| u.links.contains(&s.index)).filter_map(|u| u.perk).collect();
        if let (Some(p), false) = (s.perk, up.is_empty()) {
            let needs = self.s.perk_needs(p);
            for u in up.into_iter().filter(|u| !needs.contains(&Need::Perk(*u))) {
                if ui.button(tf!("Потребовать «{}»", self.perk_name(u))).on_hover_text(t!("Добавить в условия перка «есть предыдущий перк»")).clicked() { *act = Some(Do::Require(p, u)) }
            }
        }
        ui.separator();
        if s.perk.is_some() {
            ui.horizontal_wrapped(|ui| {
                if ui.button(t!("Другой перк…")).on_hover_text(t!("Заменить перк в этом узле. Место и линии останутся. В CK: Change Perk")).clicked() { *act = Some(Do::Swap(s.index)) }
                let kin = s.skill.and_then(|k| self.s.row(k)).map_or(t!("не задан").to_string(), |r| if r.name.is_empty() { r.edid.to_string() } else { r.name.to_string() });
                if ui.button(tf!("Навык: {kin}")).on_hover_text(t!("Связанный навык узла. В CK: Set Associated Skill")).clicked() { *act = Some(Do::Kin(s.index)) }
            });
        }
        if ui.button(t!("Убрать из дерева")).on_hover_text(t!("Сама запись перка останется")).clicked() {
            let mut x = v.to_vec();
            match stars::drop(&mut x, s.index) {
                Ok(()) => { *act = Some(Do::Write(t!("убрать перк").into(), x)); w.cur = None; return }
                Err(e) => self.say(format!("{e:#}"), true),
            }
        }
        if let Some(t) = what {
            let x = v.iter().map(|y| if y.index == new.index { new.clone() } else { y.clone() }).collect();
            *act = Some(Do::Write(t.into(), x));
        }
    }
    fn star_map(&mut self, ui: &mut Ui, w: &mut Stars, v: &[Star], flaws: &[Flaw], act: &mut Option<Do>) {
        let (area, bg) = ui.allocate_exact_size(ui.available_size().max(vec2(80.0, 80.0)), Sense::click_and_drag());
        let side = if w.mirror { -1.0 } else { 1.0 };
        if std::mem::take(&mut w.fit) {
            let pts: Vec<[f32; 2]> = v.iter().map(|s| seat(v, s)).filter(|p| p.iter().all(|x| x.abs() <= FAR)).map(|p| [p[0] * side, p[1]]).chain((v.len() < 2).then_some([0.0, 0.0]).into_iter().chain((v.len() < 2).then_some([4.0 * side, 4.0]))).collect();
            let (lo, hi) = pts.iter().fold(([f32::MAX; 2], [f32::MIN; 2]), |(a, b), p| (std::array::from_fn(|i| a[i].min(p[i])), std::array::from_fn(|i| b[i].max(p[i]))));
            let size = vec2(hi[0] - lo[0] + 1.6, hi[1] - lo[1] + 1.4) * CELL;
            w.zoom = (area.width() / size.x).min(area.height() / size.y).clamp(0.3, 1.4);
            let mid = vec2((lo[0] + hi[0]) / 2.0, -(lo[1] + hi[1]) / 2.0 + 0.15) * CELL * w.zoom;
            w.pan = area.size() / 2.0 - mid;
        }
        if let Some(p) = ui.input(|i| i.pointer.hover_pos()).filter(|p| area.contains(*p) && ui.ui_contains_pointer()) {
            let (z, s) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta().y));
            let z0 = w.zoom;
            w.zoom = (w.zoom * z * (s * 0.002).exp()).clamp(0.2, 3.0);
            let c = p - area.min;
            w.pan = c - (c - w.pan) * (w.zoom / z0);
        }
        if bg.dragged() { w.pan += bg.drag_delta() }
        let (z, pan) = (w.zoom, w.pan);
        let to = move |p: [f32; 2]| area.min + pan + vec2(p[0] * side, -p[1]) * CELL * z;
        let from = move |p: Pos2| -> [f32; 2] { let q = (p - area.min - pan) / (CELL * z); [q.x * side, -q.y] };
        let g = ui.painter_at(area);
        g.rect_filled(area, 0.0, Color32::from_rgb(16, 18, 26));
        // Клетки сетки: перк принадлежит той, в чьей середине стоит.
        let line = Stroke::new(1.0, Color32::from_rgb(38, 44, 58));
        for i in 0..=16 {
            let (a, b) = (to([i as f32 - 0.5, -0.5]), to([i as f32 - 0.5, 15.5]));
            g.line_segment([a, b], line);
            let (a, b) = (to([-0.5, i as f32 - 0.5]), to([15.5, i as f32 - 0.5]));
            g.line_segment([a, b], line);
        }
        let held = w.drag;
        let place = |s: &Star| match held { Some((i, p)) if i == s.index => to(p), _ => to(seat(v, s)) };
        let mut cut = None;
        for s in v {
            for l in &s.links {
                let Some(t) = find(v, *l) else { continue };
                let (a, b) = (place(s), place(t));
                let near = bg.hover_pos().filter(|_| w.drag.is_none() && w.wire.is_none()).is_some_and(|p| { let d = b - a; let k = ((p - a).dot(d) / d.length_sq().max(1.0)).clamp(0.0, 1.0); (a + d * k).distance(p) < 5.0 });
                let c = if near { ERR } else if w.cur == Some(s.index) || w.cur == Some(*l) { ACCENT } else { Color32::from_rgb(120, 140, 175) };
                g.line_segment([a, b], Stroke::new(if near { 3.0 } else { 1.8 }, c));
                if near && bg.clicked() { cut = Some((s.index, *l)) }
            }
        }
        let font = FontId::proportional((13.0 * z).clamp(8.0, 20.0));
        let (mut moved, mut joined, mut menu) = (None, None, None);
        for s in v {
            let p = place(s);
            let r = 10.0 * z.max(0.5);
            let name = s.perk.map_or(t!("корень").to_string(), |k| self.perk_name(k));
            let hit = Rect::from_center_size(p, Vec2::splat(r * 2.4));
            let resp = ui.interact(hit.intersect(area), ui.scope_id().with(("star", s.index)), Sense::click_and_drag());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tf!("Перк: {name}")));
            let ring = flaws.iter().filter(|f| f.index == Some(s.index)).map(|f| f.bad).max();
            let mine = s.perk.is_some_and(|k| self.s.active.records.contains_key(&k));
            let fill = if s.perk.is_none() { Color32::from_gray(90) } else if mine { OKC } else { Color32::from_rgb(205, 215, 235) };
            g.circle_filled(p, r * 1.8, fill.linear_multiply(0.10));
            g.circle(p, r, fill, Stroke::new(if w.cur == Some(s.index) { 3.0 } else { 1.0 }, if w.cur == Some(s.index) { ACCENT } else { Color32::from_gray(30) }));
            if let Some(bad) = ring { g.circle_stroke(p, r + 4.0, Stroke::new(1.5, if bad { ERR } else { ACCENT })); }
            if z > 0.35 { g.text(p + vec2(0.0, r + 4.0), egui::Align2::CENTER_TOP, &name, font.clone(), Color32::from_gray(215)); }
            if resp.clicked() { w.cur = Some(s.index) }
            if resp.double_clicked() { if let Some(k) = s.perk { *act = Some(Do::Open(k)) } }
            if resp.drag_started() { w.cur = Some(s.index); if s.perk.is_some() { w.drag = Some((s.index, s.at())) } }
            if let (true, Some((i, at))) = (resp.dragged(), &mut w.drag) {
                if *i == s.index { let d = resp.drag_delta() / (CELL * z); at[0] += d.x * side; at[1] -= d.y }
            }
            if resp.drag_stopped() {
                if let Some((i, at)) = w.drag.take() {
                    let free = ui.input(|i| i.modifiers.shift);
                    moved = Some((i, at.map(|x| if free { x } else { (x / STEP).round() * STEP })));
                }
            }
            if s.perk.is_some() { resp.on_hover_text(t!("Двойной щелчок открывает запись")).context_menu(|ui| if ui.button(t!("Убрать из дерева")).clicked() { menu = Some(s.index); ui.close() }); }
            // Кружок над перком — начало новой линии.
            let port = p - vec2(0.0, r + 7.0 * z.max(0.5));
            let pr = ui.interact(Rect::from_center_size(port, Vec2::splat(12.0 * z.max(0.6))).intersect(area), ui.scope_id().with(("star port", s.index)), Sense::drag()).on_hover_text(t!("Потяните к другому перку, чтобы провести линию"));
            pr.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tf!("Линия от: {name}")));
            g.circle_filled(port, 3.0 * z.max(0.7), if pr.hovered() || w.wire == Some(s.index) { ACCENT } else { Color32::from_gray(110) });
            if pr.drag_started() { w.wire = Some(s.index) }
            if w.wire == Some(s.index) {
                if let Some(q) = ui.input(|i| i.pointer.latest_pos()) {
                    g.line_segment([port, q], Stroke::new(2.0, ACCENT));
                    if pr.drag_stopped() { joined = v.iter().find(|t| t.index != s.index && place(t).distance(q) < r * 1.6).map(|t| (s.index, t.index)) }
                }
                if pr.drag_stopped() { w.wire = None }
            }
        }
        if v.is_empty() { g.text(area.center(), egui::Align2::CENTER_CENTER, t!("У этого параметра дерева нет. «+ Перк» начнёт новое."), FontId::proportional(15.0), Color32::from_gray(150)); }
        if bg.secondary_clicked() { if let Some(p) = bg.interact_pointer_pos() { w.spot = from(p).map(|x| (x.max(0.0) / STEP).round() * STEP) } }
        let spot = w.spot;
        bg.context_menu(|ui| {
            if ui.button(t!("Поставить перк сюда…")).clicked() { *act = Some(Do::Pick(spot)); ui.close() }
            if ui.button(t!("Новый перк сюда…")).clicked() { *act = Some(Do::New(spot)); ui.close() }
        });
        let mut x = v.to_vec();
        let step = |r: anyhow::Result<()>, t: &str, x: Vec<Star>, me: &mut Editor| match r { Ok(()) => Some(Do::Write(t.into(), x)), Err(e) => { me.say(format!("{e:#}"), true); None } };
        if let Some((i, at)) = moved {
            if let Some(s) = x.iter_mut().find(|s| s.index == i) { s.put(at) }
            if x != v { *act = Some(Do::Write(t!("сдвинуть перк").into(), x)) }
        } else if let Some((a, b)) = cut {
            let r = stars::link(&mut x, a, b, false);
            *act = step(r, t!("убрать линию"), x, self);
        } else if let Some((a, b)) = joined {
            let r = stars::link(&mut x, a, b, true);
            *act = step(r, t!("линия"), x, self);
        } else if let Some(i) = menu {
            let r = stars::drop(&mut x, i);
            *act = step(r, t!("убрать перк"), x, self);
            w.cur = None;
        }
    }
}
