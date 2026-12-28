//! Окно «Эффекты экрана»: дорожки `IMAD` на шкале времени и картинка, на которой эффект видно сразу.
//! В CK это окно «Imagespace Adapters» с кнопкой TEST.
use super::*;
use eframe::egui::{pos2, vec2, Color32, ColorImage, Pos2, Rect, Sense, Stroke, Vec2};
use fk_core::screen::{self, at, lanes, title, Show, Stop, LANES};
use fk_core::sky::Grade;
use fk_core::tree::Val;

/// Ширина и высота картинки для показа.
const SHOT: (usize, usize) = (640, 360);
const ROW: f32 = 26.0;

#[derive(Default)]
pub struct Screens {
    pub open: bool,
    pub cur: Option<Key>,
    find: String,
    made: Option<((Key, u64), Show)>,
    /// Секунды от начала.
    pub time: f32,
    pub play: bool,
    pub all: bool,
    /// Дорожка и ключ на ней.
    pub pick: Option<(usize, usize)>,
    /// Ключ, который тащат: дорожка, номер, новое время.
    drag: Option<(usize, usize, f32)>,
    /// Чистый кадр, для какой минуты он взят и готовая картинка.
    base: Option<(u64, Arc<Vec<u8>>)>,
    shown: Option<egui::TextureHandle>,
    /// Кадр до и после цветокоррекции и для чего он сделан.
    grade: Option<((u64, Grade), [egui::TextureHandle; 2])>,
}
/// Картинка на случай, когда окно мира пусто: небо, солнце, холмы и дорога.
fn sample() -> Vec<u8> {
    let (w, h) = (SHOT.0 as f32, SHOT.1 as f32);
    let mix = |a: [f32; 3], b: [f32; 3], k: f32| -> [f32; 3] { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k.clamp(0.0, 1.0)) };
    let mut v = vec![255u8; SHOT.0 * SHOT.1 * 4];
    v.par_chunks_mut(SHOT.0 * 4).enumerate().for_each(|(y, row)| for (x, p) in row.chunks_exact_mut(4).enumerate() {
        let (u, t) = (x as f32 / w, y as f32 / h);
        let mut c = mix([96.0, 140.0, 196.0], [226.0, 206.0, 178.0], t * 1.7);
        let sun = ((u - 0.72) * w / h).hypot(t - 0.26);
        c = mix(c, [255.0, 244.0, 214.0], if sun < 0.045 { 1.0 } else { (0.20 - sun) * 2.0 });
        for (base, high, f, a, b) in [(0.52, 0.07, 9.0, [120.0, 134.0, 158.0], [96.0, 112.0, 140.0]), (0.62, 0.08, 6.0, [92.0, 112.0, 92.0], [70.0, 90.0, 66.0]), (0.76, 0.05, 4.0, [92.0, 98.0, 52.0], [58.0, 66.0, 34.0])] {
            let edge = base - high * ((u * f + base * 9.0).sin() * 0.6 + (u * f * 2.7).sin() * 0.4);
            if t > edge { c = mix(a, b, (t - edge) * 3.0) }
        }
        // Домик и дорога дают прямые края: по ним видно размытие и двоение.
        if (0.18..0.34).contains(&u) && (0.60..0.80).contains(&t) { c = if (0.23..0.27).contains(&u) && (0.68..0.80).contains(&t) { [52.0, 34.0, 24.0] } else { [150.0, 116.0, 82.0] } }
        if t > 0.60 - (0.12 - (u - 0.26).abs()) * 1.3 && t < 0.60 && (u - 0.26).abs() < 0.11 { c = [112.0, 48.0, 38.0] }
        let road = 0.55 + (t - 0.76) * 0.2;
        if t > 0.77 && (u - road).abs() < (t - 0.72) * 0.35 { c = mix([164.0, 146.0, 112.0], [128.0, 112.0, 84.0], (t - 0.77) * 4.0) }
        for i in 0..3 { p[i] = c[i].clamp(0.0, 255.0) as u8 }
    });
    v
}
/// Уменьшить кадр окна мира до размера показа.
fn shrink(px: &[u8], size: (usize, usize)) -> Vec<u8> {
    // Берём середину с тем же соотношением сторон.
    let k = (size.0 as f32 / SHOT.0 as f32).min(size.1 as f32 / SHOT.1 as f32);
    let off = [(size.0 as f32 - SHOT.0 as f32 * k) / 2.0, (size.1 as f32 - SHOT.1 as f32 * k) / 2.0];
    let mut v = vec![255u8; SHOT.0 * SHOT.1 * 4];
    for y in 0..SHOT.1 {
        for x in 0..SHOT.0 {
            let (sx, sy) = (((off[0] + (x as f32 + 0.5) * k) as usize).min(size.0 - 1), ((off[1] + (y as f32 + 0.5) * k) as usize).min(size.1 - 1));
            let (a, b) = ((y * SHOT.0 + x) * 4, (sy * size.0 + sx) * 4);
            v[a..a + 3].copy_from_slice(&px[b..b + 3]);
        }
    }
    v
}
fn paint_color(c: [f32; 4]) -> Color32 {
    let b = |x: f32| (x.clamp(0.0, 1.0) * 255.0) as u8;
    Color32::from_rgb(b(c[0]), b(c[1]), b(c[2]))
}
enum Do {
    Lane(usize, Vec<Stop>),
    Set(&'static str, Val),
    New,
}

impl Editor {
    pub fn open_screen(&mut self, k: Option<Key>) {
        self.screens.open = true;
        if k.is_some() && k != self.screens.cur { (self.screens.cur, self.screens.time, self.screens.pick) = (k, 0.0, None) }
    }
    /// Image Space: тот же кадр до и после цветокоррекции записи.
    pub(super) fn grade_card(&mut self, ui: &mut Ui, k: Key) {
        let Some(g) = self.s.grade(k) else { return };
        egui::CollapsingHeader::new(t!("Как меняет картинку")).id_salt("grade").default_open(true).show(ui, |ui| {
            let from = self.world.last.as_ref().map_or(0, |l| l.0);
            if self.screens.grade.as_ref().is_none_or(|x| x.0 != (from, g)) {
                let was = self.world.last.as_ref().filter(|l| l.2.len() >= l.1 .0 * l.1 .1 * 4 && l.1 .0 > 8 && l.1 .1 > 8).map_or_else(sample, |l| shrink(&l.2, l.1));
                let mut now = was.clone();
                let calm = Show { moves: false, long: 1.0, lanes: vec![vec![]; LANES], middle: [0.5; 2] }.at(0.0);
                screen::paint(&mut now, SHOT.0, SHOT.1, &calm, &g, [0.5; 2]);
                let load = |n: &str, px: &[u8]| ui.ctx().load_texture(n, ColorImage::from_rgba_unmultiplied([SHOT.0, SHOT.1], px), Default::default());
                self.screens.grade = Some(((from, g), [load("grade was", &was), load("grade now", &now)]));
            }
            let pair = &self.screens.grade.as_ref().unwrap().1;
            // Ширину задаёт панель, а не содержимое: иначе вторая картинка уходит за край.
            let w = ((self.form_width - 60.0) / 2.0).clamp(60.0, 420.0);
            ui.horizontal(|ui| for (t, n) in pair.iter().zip([t!("До"), t!("После")]) {
                ui.vertical(|ui| { ui.weak(n); ui.add(egui::Image::new((t.id(), vec2(w, w * SHOT.1 as f32 / SHOT.0 as f32))).alt_text(n)); });
            });
            ui.weak(t!("Видны насыщенность, яркость, контраст и окраска; HDR и глубина резкости — нет."));
        });
    }
    /// Полка слева: все записи этого типа с поиском. Общая для окон, которые показывают по одной записи.
    pub(super) fn shelf(&self, ui: &mut Ui, sig: Sig, find: &mut String, cur: Option<Key>) -> Option<Key> {
        named(ui.add(egui::TextEdit::singleline(find).hint_text(t!("Найти запись")).desired_width(f32::INFINITY)), t!("Найти запись"));
        let words = find.trim().to_lowercase();
        let v: Vec<&Row> = self.s.rows.iter().filter(|r| r.alive && r.sig == sig && r.lower.contains(&words)).collect();
        let h = ui.text_style_height(&egui::TextStyle::Button) + 2.0 * ui.spacing().button_padding.y;
        let mut out = None;
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, h, v.len(), |ui, rows| for r in &v[rows] {
            let t = RichText::new(&*r.edid);
            if ui.add(egui::Button::selectable(cur == Some(r.key), if r.active { t.color(OKC) } else { t }).truncate()).on_hover_text(self.s.describe(r.key)).clicked() { out = Some(r.key) }
        });
        if v.is_empty() { ui.weak(t!("Записей нет")); }
        out
    }
    pub(super) fn screen_window(&mut self, ctx: &egui::Context) {
        if !self.screens.open { return }
        let mut w = std::mem::take(&mut self.screens);
        w.cur = w.cur.filter(|k| self.s.exists(*k)).or_else(|| self.s.rows.iter().find(|r| r.alive && r.sig == *b"IMAD").map(|r| r.key));
        if let Some(k) = w.cur {
            if w.made.as_ref().is_none_or(|m| m.0 != (k, self.s.revision)) { w.made = self.s.show(k).map(|v| ((k, self.s.revision), v)) }
        } else { w.made = None }
        // Кадр окна мира, если он есть.
        let from = self.world.last.as_ref().map_or(0, |l| l.0);
        if w.base.as_ref().is_none_or(|b| b.0 != from) {
            let px = self.world.last.as_ref().filter(|l| l.2.len() >= l.1 .0 * l.1 .1 * 4 && l.1 .0 > 8 && l.1 .1 > 8).map_or_else(sample, |l| shrink(&l.2, l.1));
            w.base = Some((from, Arc::new(px)));
        }
        let (mut open, mut act) = (true, None);
        let room = ctx.content_rect();
        crate::windows::window(ctx, t!("Эффекты экрана"), egui::Id::unique("screens"), &mut open).default_size([room.width().min(1160.0) - 40.0, room.height().min(860.0) - 60.0]).default_pos(room.min + vec2(50.0, 30.0)).show(ctx, |ui| {
            egui::Panel::left("screen list").resizable(true).default_size(190.0).show(ui, |ui| {
                if ui.button(t!("+ Новый эффект…")).clicked() { act = Some(Do::New) }
                if let Some(k) = self.shelf(ui, *b"IMAD", &mut w.find, w.cur) { (w.cur, w.time, w.pick, w.made) = (Some(k), 0.0, None, None) }
            });
            let Some((_, v)) = w.made.clone() else { ui.centered_and_justified(|ui| ui.weak(t!("Выберите эффект слева"))); return };
            self.screen_head(ui, &mut w, &v, &mut act);
            // Шкала прокручивается сама, картинке остаётся верх.
            let high = (ui.available_height() * 0.52).clamp(120.0, SHOT.1 as f32);
            self.screen_shot(ui, &mut w, &v, high);
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.screen_lanes(ui, &mut w, &v, &mut act));
        });
        w.open = open;
        let cur = w.cur;
        self.screens = w;
        match act {
            Some(Do::New) => self.ask = Some(Ask::new(AskKind::Screen, String::new())),
            Some(Do::Lane(i, v)) => if let Some(k) = cur { let r = self.s.set_lane(k, i, &v); self.done(r, |_| None); },
            Some(Do::Set(p, x)) => if let Some(k) = cur { let r = self.s.edit(k, &[EOp::Set(p.into(), EVal::Val(x))]); self.done(r, |_| None); },
            None => {}
        }
    }
    fn screen_head(&mut self, ui: &mut Ui, w: &mut Screens, v: &Show, act: &mut Option<Do>) {
        let long = v.long.max(0.01);
        if w.play {
            w.time += ui.input(|i| i.stable_dt.min(0.1));
            if w.time > long { if v.moves { w.time %= long } else { w.time = 0.0 } }
            ui.ctx().request_repaint();
        }
        w.time = w.time.clamp(0.0, long);
        ui.horizontal_wrapped(|ui| {
            if named(ui.add_enabled(v.moves, egui::Button::new(if w.play { t!("Стоп") } else { t!("Показать") })), t!("Показать эффект")).on_hover_text(t!("Проиграть на картинке, как TEST в CK")).clicked() { w.play ^= true }
            if named(ui.add_enabled(v.moves, egui::Slider::new(&mut w.time, 0.0..=long).fixed_decimals(2).suffix(t!(" с"))), t!("Время эффекта")).dragged() { w.play = false }
            let mut moves = v.moves;
            if ui.checkbox(&mut moves, t!("Меняется со временем")).on_hover_text(t!("Animatable. Без галочки эффект держится, пока его не снимут, и берётся первый ключ")).changed() { *act = Some(Do::Set("Data.Animatable", Val::Int(moves as i64))) }
            ui.label(t!("Длительность"));
            let mut d = v.long;
            if named(ui.add(egui::DragValue::new(&mut d).range(0.01..=1.0e6).clamp_existing_to_range(false).speed(0.05).suffix(t!(" с"))), t!("Длительность")).changed() { *act = Some(Do::Set("Data.Duration", Val::F32(d))) }
            ui.checkbox(&mut w.all, t!("Все дорожки")).on_hover_text(t!("Показать и те, что ничего не меняют"));
        });
    }
    fn screen_shot(&mut self, ui: &mut Ui, w: &mut Screens, v: &Show, high: f32) {
        let mut px = (*w.base.as_ref().unwrap().1).clone();
        let m = v.at(w.time / v.long.max(0.01));
        screen::paint(&mut px, SHOT.0, SHOT.1, &m, &Grade::default(), v.middle);
        let img = ColorImage::from_rgba_unmultiplied([SHOT.0, SHOT.1], &px);
        let t = match &mut w.shown { Some(t) => { t.set(img, Default::default()); t.id() } None => { let t = ui.ctx().load_texture("screen", img, Default::default()); let id = t.id(); w.shown = Some(t); id } };
        let size = vec2(high * SHOT.0 as f32 / SHOT.1 as f32, high);
        ui.horizontal(|ui| {
            let r = ui.add(egui::Image::new((t, size)).alt_text(t!("Как выглядит эффект")));
            r.on_hover_text(t!("Кадр окна мира; если оно пусто — пробная картинка"));
            ui.vertical(|ui| {
                ui.weak(t!("Размытие и двоение нарисованы похоже, а не точно как в игре. Привыкание глаз, свечение, резкость и размытие в движении на картинке не видны."));
                if let Some((i, n)) = w.pick { if let Some(s) = v.lanes[i].get(n) { ui.strong(title(i)); ui.label(tf!("ключ {} из {}", n + 1, v.lanes[i].len())); ui.weak(tf!("{:.2} с", s.0 * v.long)); } }
            });
        });
    }
    fn screen_lanes(&mut self, ui: &mut Ui, w: &mut Screens, v: &Show, act: &mut Option<Do>) {
        let all = lanes();
        let calm = |i: usize| v.lanes[i].iter().all(|s| if all[i].color { s.1[3] == 0.0 } else { s.1[0] == all[i].rest });
        let now = w.time / v.long.max(0.01);
        let name = 230.0;
        // Правка выбранного ключа.
        if let Some((i, n)) = w.pick.filter(|(i, n)| v.lanes[*i].get(*n).is_some()) {
            let mut l = v.lanes[i].clone();
            let mut s = l[n];
            let (mut changed, mut gone) = (false, false);
            ui.horizontal_wrapped(|ui| {
                ui.strong(title(i));
                let mut sec = s.0 * v.long;
                let (lo, hi) = (if n > 0 { l[n - 1].0 + 1e-4 } else { 0.0 }, l.get(n + 1).map_or(1.0, |x| x.0 - 1e-4));
                if named(ui.add(egui::DragValue::new(&mut sec).speed(0.01).suffix(t!(" с")).max_decimals(3)), t!("Время ключа")).changed() { s.0 = (sec / v.long.max(0.01)).clamp(lo, hi.max(lo)); changed = true }
                if all[i].color {
                    let mut c = [s.1[0], s.1[1], s.1[2]];
                    if named(ui.color_edit_button_rgb(&mut c), t!("Цвет ключа")).changed() { s.1[..3].copy_from_slice(&c); changed = true }
                    changed |= named(ui.add(egui::Slider::new(&mut s.1[3], 0.0..=1.0).clamping(egui::SliderClamping::Edits).text(t!("сила"))), t!("Сила цвета")).changed();
                } else { changed |= named(ui.add(egui::DragValue::new(&mut s.1[0]).speed(0.01).max_decimals(3)), t!("Значение ключа")).changed() }
                gone = ui.add_enabled(l.len() > 1, egui::Button::new(t!("Убрать ключ"))).clicked();
            });
            if gone { l.remove(n); w.pick = None; *act = Some(Do::Lane(i, l)) } else if changed { l[n] = s; *act = Some(Do::Lane(i, l)) }
        } else { ui.weak(t!("Щёлкните ключ, чтобы изменить его; двойной щелчок по дорожке ставит новый")); }
        let shown: Vec<usize> = (0..LANES).filter(|i| w.all || !calm(*i) || *i < 3 || w.pick.is_some_and(|p| p.0 == *i)).collect();
        for i in shown {
            let l = &v.lanes[i];
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
            let g = ui.painter_at(rect);
            g.text(rect.left_center() + vec2(4.0, 0.0), egui::Align2::LEFT_CENTER, title(i), egui::FontId::proportional(13.0), if calm(i) { Color32::from_gray(130) } else { Color32::from_gray(220) });
            let track = Rect::from_min_max(pos2(rect.left() + name, rect.top() + 3.0), pos2(rect.right() - 76.0, rect.bottom() - 3.0));
            if track.width() < 40.0 { continue }
            let x = |t: f32| track.left() + t.clamp(0.0, 1.0) * track.width();
            let time = |p: Pos2| ((p.x - track.left()) / track.width()).clamp(0.0, 1.0);
            let r = ui.interact(track, ui.scope_id().with(("lane", i)), Sense::click());
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tf!("Дорожка: {}", title(i))));
            g.rect_filled(track, 3.0, Color32::from_gray(38));
            if all[i].color {
                // Цвет дорожки виден прямо на ней, сила — высотой полосы.
                let n = 48;
                for k in 0..n {
                    let c = at(l, (k as f32 + 0.5) / n as f32).unwrap_or_default();
                    let (a, b) = (x(k as f32 / n as f32), x((k + 1) as f32 / n as f32));
                    let top = track.bottom() - track.height() * c[3].clamp(0.0, 1.0);
                    g.rect_filled(Rect::from_min_max(pos2(a, top), pos2(b + 0.5, track.bottom())), 0.0, paint_color(c));
                }
            } else if let (Some(lo), Some(hi)) = (l.iter().map(|s| s.1[0]).chain([all[i].rest]).reduce(f32::min), l.iter().map(|s| s.1[0]).chain([all[i].rest]).reduce(f32::max)) {
                let y = |q: f32| if hi - lo < 1e-6 { track.center().y } else { track.bottom() - 3.0 - (q - lo) / (hi - lo) * (track.height() - 6.0) };
                let pts: Vec<Pos2> = std::iter::once(pos2(track.left(), y(l[0].1[0]))).chain(l.iter().map(|s| pos2(x(s.0), y(s.1[0])))).chain(std::iter::once(pos2(track.right(), y(l[l.len() - 1].1[0])))).collect();
                g.add(egui::Shape::line(pts, Stroke::new(1.5, Color32::from_rgb(110, 150, 200))));
            }
            if v.moves { g.line_segment([pos2(x(now), track.top()), pos2(x(now), track.bottom())], Stroke::new(1.0, Color32::from_gray(200))); }
            let value = at(l, if v.moves { now } else { 0.0 }).unwrap_or_default();
            g.text(pos2(track.right() + 8.0, rect.center().y), egui::Align2::LEFT_CENTER, format!("{:.2}", if all[i].color { value[3] } else { value[0] }), egui::FontId::monospace(12.0), Color32::from_gray(170));
            for (n, s) in l.iter().enumerate() {
                let t = match w.drag { Some((a, b, t)) if (a, b) == (i, n) => t, _ => s.0 };
                let p = pos2(x(t), track.center().y);
                let kr = ui.interact(Rect::from_center_size(p, Vec2::splat(13.0)), ui.scope_id().with(("stop", i, n)), Sense::click_and_drag());
                kr.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tf!("Ключ {}: {}", n + 1, title(i))));
                let on = w.pick == Some((i, n));
                let d = if on || kr.hovered() { 6.0 } else { 4.5 };
                g.add(egui::Shape::convex_polygon(vec![p - vec2(0.0, d), p + vec2(d, 0.0), p + vec2(0.0, d), p - vec2(d, 0.0)], if on { ACCENT } else { Color32::from_gray(230) }, Stroke::new(1.0, Color32::from_gray(20))));
                if kr.clicked() { (w.pick, w.play, w.time) = (Some((i, n)), false, s.0 * v.long) }
                if kr.drag_started() { w.pick = Some((i, n)); w.drag = Some((i, n, s.0)); w.play = false }
                if kr.dragged() {
                    if let Some(q) = kr.interact_pointer_pos() {
                        // Соседей перескочить нельзя: порядок ключей задаёт смысл дорожки.
                        let (lo, hi) = (if n > 0 { l[n - 1].0 + 1e-3 } else { 0.0 }, l.get(n + 1).map_or(1.0, |x| x.0 - 1e-3));
                        let t = time(q).clamp(lo, hi.max(lo));
                        w.drag = Some((i, n, t));
                        w.time = t * v.long;
                    }
                }
                if kr.drag_stopped() { if let Some((_, _, t)) = w.drag.take() { let mut l = l.clone(); l[n].0 = t; *act = Some(Do::Lane(i, l)) } }
            }
            if r.double_clicked() {
                if let Some(q) = r.interact_pointer_pos() {
                    let t = time(q);
                    if l.iter().all(|s| (s.0 - t).abs() > 1e-3) {
                        let mut l = l.clone();
                        let n = l.iter().take_while(|s| s.0 < t).count();
                        l.insert(n, (t, at(&l, t).unwrap_or([all[i].rest; 4])));
                        w.pick = Some((i, n));
                        *act = Some(Do::Lane(i, l));
                    }
                }
            } else if r.clicked() { if let Some(q) = r.interact_pointer_pos() { (w.time, w.play) = (time(q) * v.long, false) } }
        }
    }
}
