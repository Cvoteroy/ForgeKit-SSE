//! Окна навмеша из CK: «Triangle Properties», «Edge Cover» и «Set Pathing Test Attributes».
use super::navmode::{NavDo, Part};
use super::world::V3;
use super::*;
use fk_core::cover;
use fk_core::nav::{flag, link, Out};
use fk_core::navpath::{Avoid, Walker};

/// Укрытие, которое ставит окно «Укрытие стороны».
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    pub open: bool,
    pub high: u16,
    pub left: bool,
    pub right: bool,
    /// Бока посчитать по тому, куда поворачивает край: «Compute Side Cover».
    pub auto: bool,
    /// Сторона, с которой прочитаны числа, и правка на тот момент.
    seen: Option<(Key, u16, u16, u64)>,
}
impl Default for Edge {
    fn default() -> Edge {
        Edge { open: false, high: 8, left: false, right: false, auto: true, seen: None }
    }
}
/// Что значит высота укрытия.
pub fn height_name(h: u16) -> String {
    match h {
        0 => t!("нет").into(),
        cover::LEDGE => t!("обрыв").into(),
        4 => t!("64: присев").into(),
        8 => t!("128: стоя").into(),
        15 => t!("240 и выше").into(),
        h => (h * 16).to_string(),
    }
}

impl Editor {
    /// Открытые окна навмеша. `far` — куда смотреть, если попросили показать другой треугольник.
    pub(super) fn nav_props_ui(&mut self, ctx: &egui::Context) {
        self.cover_window(ctx);
        self.triangle_window(ctx);
    }
    /// Окно «Edge Cover»: высота и бока укрытия выбранных сторон.
    fn cover_window(&mut self, ctx: &egui::Context) {
        let mut e = self.world.nav.edge;
        if !e.open { return }
        let n = &self.world.nav;
        let first = n.edges.first().copied().filter(|_| n.part == Part::Edge);
        // У другой стороны свои числа: показываем то, что записано сейчас.
        if let Some((k, a, b)) = first {
            let stamp = Some((k, a, b, self.s.revision));
            if e.seen != stamp {
                let have = n.net(k).and_then(|n| n.d.faces.iter().find_map(|f| (0..3).find(|i| { let (x, y) = (f.v[*i], f.v[(i + 1) % 3]); (x.min(y), x.max(y)) == (a.min(b), a.max(b)) }).map(|i| cover::get(f, i))));
                if let Some((h, s)) = have.filter(|x| x.0 > 0) { (e.high, e.left, e.right, e.auto) = (h, s & cover::PAST_END != 0, s & cover::PAST_START != 0, false) }
                e.seen = stamp;
            }
        }
        let (mut open, mut put) = (true, None);
        crate::windows::window(ctx, t!("Укрытие стороны"), egui::Id::unique("cover side"), &mut open).collapsible(false).resizable(false).default_pos(ctx.content_rect().right_top() + egui::vec2(-330.0, 120.0)).show(ctx, |ui| {
            ui.weak(match n.edges.len() { 0 => t!("Выберите сторону у края навмеша").to_string(), 1 => t!("Выбрана одна сторона").into(), n => tf!("Выбрано сторон: {n}") });
            ui.horizontal(|ui| {
                ui.label(t!("Высота стены"));
                named(egui::ComboBox::from_id_salt("cover high").selected_text(height_name(e.high)).height(420.0).show_ui(ui, |ui| for h in [0, cover::LEDGE].into_iter().chain(cover::LEAST..=15) {
                    ui.selectable_value(&mut e.high, h, height_name(h));
                }).response, t!("Высота стены")).on_hover_text(t!("В единицах игры. От 64 за стеной прячутся присев, от 128 — стоя"));
            });
            let sides = e.high >= cover::LEAST;
            ui.add_enabled_ui(sides, |ui| {
                ui.checkbox(&mut e.auto, t!("Бока — по краю навмеша")).on_hover_text(t!("Выглянуть можно там, где край навмеша сам обходит стену. В CK: Compute Side Cover"));
                ui.add_enabled_ui(!e.auto, |ui| {
                    ui.checkbox(&mut e.left, t!("Выглядывать слева")).on_hover_text(t!("Если стоять лицом к стене. В CK: Left Side Cover"));
                    ui.checkbox(&mut e.right, t!("Выглядывать справа")).on_hover_text(t!("Если стоять лицом к стене. В CK: Right Side Cover"));
                });
            });
            if ui.add_enabled(first.is_some(), egui::Button::new(t!("Поставить"))).clicked() { put = Some(()) }
        });
        e.open = open;
        self.world.nav.edge = e;
        if put.is_some() {
            let sides = if !(e.high >= cover::LEAST) { Some(0) } else if e.auto { None } else { Some(if e.left { cover::PAST_END } else { 0 } | if e.right { cover::PAST_START } else { 0 }) };
            self.nav_do(NavDo::Cover(e.high, sides));
        }
    }
    /// Окно «Triangle Properties»: номер, соседи, признаки и укрытия выбранного треугольника.
    fn triangle_window(&mut self, ctx: &egui::Context) {
        if !self.world.nav.props { return }
        let n = &self.world.nav;
        let one = n.faces.iter().next().copied().filter(|_| n.faces.len() == 1);
        let (mut open, mut go, mut act) = (true, None, None);
        crate::windows::window(ctx, t!("Свойства треугольника"), egui::Id::unique("triangle"), &mut open).collapsible(false).resizable(false).default_pos(ctx.content_rect().right_top() + egui::vec2(-330.0, 120.0)).show(ctx, |ui| {
            let Some((net, (k, i))) = one.and_then(|(k, f)| Some((n.net(k).filter(|n| f < n.d.faces.len())?, (k, f)))) else {
                ui.weak(if n.faces.is_empty() { t!("Выберите треугольник").to_string() } else { tf!("Выбрано треугольников: {}", n.faces.len()) });
                return;
            };
            let (d, f) = (&net.d, &net.d.faces[i]);
            ui.label(tf!("Треугольник №{i}, навмеш {}", self.s.form_id(k)));
            let near = d.beyond();
            for e in 0..3 {
                ui.horizontal(|ui| {
                    ui.weak(tf!("Сосед {}:", e + 1));
                    let (to, text) = match (f.out[e], near[i][e]) {
                        (Some(Out { kind, mesh, tri, own }), _) => {
                            let to = (if own { Some(k) } else { mesh }).filter(|_| tri >= 0).map(|m| (m, tri as usize));
                            let how = match kind { link::PORTAL => t!("через границу"), link::DOWN => t!("спрыгнуть"), _ => t!("запрыгнуть") };
                            (to, to.map_or(t!("оборван").into(), |t| format!("№{} · {} · {how}", t.1, self.s.form_id(t.0))))
                        }
                        (None, Some(t)) => (Some((k, t)), format!("№{t}")),
                        _ => (None, t!("никого").to_string()),
                    };
                    match to { Some(t) => if ui.link(text).clicked() { go = Some(t) }, None => { ui.label(text); } }
                    let (h, s) = cover::get(f, e);
                    if h > 0 { ui.weak(tf!("укрытие {}{}{}", height_name(h), if s & cover::PAST_END != 0 { t!(", слева") } else { "" }, if s & cover::PAST_START != 0 { t!(", справа") } else { "" })); }
                });
            }
            for (bit, t, h) in [(flag::WATER, t!("Вода"), "Water"), (flag::PREFERRED, t!("Предпочтительный"), "Road, Preferred"), (flag::NO_LARGE, t!("Без крупных"), "No Large Creatures"), (flag::OVERLAPPING, t!("Под другим полом"), "Overlapping")] {
                let mut on = f.flags & bit != 0;
                if ui.checkbox(&mut on, t).on_hover_text(h).changed() { act = Some(NavDo::Flag(bit)) }
            }
            let doors = f.doors.len();
            if doors > 0 { ui.weak(tf!("дверей: {doors}")); }
            ui.weak(tf!("уклон {:.0}°", fk_core::navtidy::slope(d.corners(i))));
        });
        self.world.nav.props = open;
        if let Some((k, f)) = go { self.nav_show(k, f) }
        if let Some(a) = act { self.nav_do(a) }
    }
    /// Рост, радиус и места «обходить» для пробы пути. Возвращает, что изменилось.
    pub(super) fn walker_ui(&mut self, ui: &mut Ui, w: &mut Walker) -> bool {
        let was = w.clone();
        ui.horizontal(|ui| {
            named(ui.add(egui::DragValue::new(&mut w.radius).range(0.0..=1000.0).speed(1.0).prefix(t!("радиус "))), t!("Радиус тела")).on_hover_text(t!("Проход, который уже двух радиусов, закрыт. 0 — не проверять. Меряется от края навмеша, а он сам уже отступает от стен"));
            named(ui.add(egui::DragValue::new(&mut w.height).range(0.0..=2000.0).speed(1.0).prefix(t!("рост "))), t!("Рост тела")).on_hover_text(t!("Под потолком ниже роста пройти нельзя. 0 — не проверять"));
            let body = self.world.picked.first().copied().and_then(|k| self.s.body_of(k));
            if ui.add_enabled(body.is_some(), egui::Button::new(t!("Как у выбранного NPC"))).on_disabled_hover_text(t!("Выберите NPC в обычном режиме окна мира")).clicked() { if let Some((r, h)) = body { (w.radius, w.height) = (r, h) } }
        });
        let mut gone = None;
        for (i, a) in w.avoid.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.weak(tf!("обойти {}", i + 1));
                named(ui.add(egui::DragValue::new(&mut a.radius).range(16.0..=4000.0).speed(4.0).prefix(t!("радиус "))), &tf!("Радиус места {}", i + 1));
                named(ui.add(egui::DragValue::new(&mut a.cost).range(0.1..=1000.0).speed(0.1).prefix("×")), &tf!("Цена места {}", i + 1)).on_hover_text(t!("Во сколько раз дороже идти через это место. В CK: Cost factor"));
                if named(ui.small_button("✕"), &tf!("Убрать место {}", i + 1)).clicked() { gone = Some(i) }
            });
        }
        if let Some(i) = gone { w.avoid.remove(i); }
        let on = self.world.nav.calc.shun;
        if ui.selectable_label(on, t!("+ Обойти место")).on_hover_text(t!("Затем щёлкните в окне мира. То же — Ctrl и правая кнопка, пока окно открыто")).clicked() {
            self.world.nav.calc.shun = !on;
            self.world.nav.calc.spot = false;
        }
        *w != was
    }
    /// Поставить место, которое обходят.
    pub fn nav_avoid(&mut self, at: V3) -> anyhow::Result<()> {
        let g = &mut self.world.nav.calc;
        g.walker.avoid.push(Avoid { at, radius: 128.0, cost: 10.0 });
        (g.shun, g.path_open) = (false, true);
        self.nav_path()
    }
}
