//! Окно «Погода»: цвета и облака таблицей по времени суток, туман, ветер, боковой свет и полоса неба на сутки.
use super::*;
use eframe::egui::{pos2, vec2, Color32, Rect, Sense};
use fk_core::schema::Item;
use fk_core::sky::Climate;
use fk_core::tree::Val;

const TIMES: [&str; 4] = ["Sunrise", "Day", "Sunset", "Night"];
/// Цвета по порядку в записи.
const TONES: [&str; 17] = [
    "SkyUpper", "FogNear", "Unused", "Ambient", "Sunlight", "Sun", "Stars", "SkyLower", "Horizon", "EffectLighting", "CloudLODDiffuse", "CloudLODAmbient", "FogFar", "SkyStatics", "WaterMultiplier", "SunGlare", "MoonGlare",
];
const SIDES: [&str; 6] = ["X", "X2", "Y", "Y2", "Z", "Z2"];

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Page {
    #[default]
    Colors,
    Clouds,
    Air,
    Sides,
}
type Sheet = HashMap<String, Val>;
#[derive(Default)]
pub struct Skies {
    pub open: bool,
    pub cur: Option<Key>,
    find: String,
    pub page: Page,
    made: Option<((Key, u64), Sheet)>,
    /// Скопированный цвет и скопированная строка из четырёх.
    pub copied: Option<Vec<[u8; 4]>>,
}
fn time_name(t: usize) -> &'static str {
    [t!("Рассвет"), t!("День"), t!("Закат"), t!("Ночь")][t]
}
fn tone_name(i: usize) -> &'static str {
    [
        t!("Небо: верх"), t!("Туман: ближний"), t!("не используется"), t!("Рассеянный свет"), t!("Свет солнца или луны"), t!("Солнце"), t!("Звёзды"), t!("Небо: низ"), t!("Горизонт"), t!("Освещение эффектов"),
        t!("Дальние облака: свет"), t!("Дальние облака: тень"), t!("Туман: дальний"), t!("Модели на небе"), t!("Множитель воды"), t!("Блеск солнца"), t!("Блеск луны"),
    ][i]
}
/// Поле с текстурой слоя облаков: подзапись `?0TX`, где первая буква — номер слоя.
fn cloud_field(layer: usize) -> Option<&'static str> {
    let sig = [b'0' + layer as u8, b'0', b'T', b'X'];
    schema().get(*b"WTHR")?.items.iter().find_map(|i| match i { Item::Sub { sig: s, field, .. } if *s == sig => Some(field.key), _ => None })
}
fn rgba(s: &Sheet, p: &str) -> Option<[u8; 4]> {
    match s.get(p)? { Val::Bytes(b) if b.len() == 4 => Some([b[0], b[1], b[2], b[3]]), _ => None }
}
fn num(s: &Sheet, p: &str) -> Option<f32> {
    match s.get(p)? { Val::F32(x) => Some(*x), Val::Int(x) => Some(*x as f32), _ => None }
}
fn set_rgba(p: String, c: [u8; 4]) -> EOp {
    EOp::Set(p, EVal::Val(Val::Bytes(c.to_vec())))
}

impl Editor {
    pub fn open_skies(&mut self, k: Option<Key>) {
        self.skies.open = true;
        if k.is_some() { self.skies.cur = k }
    }
    pub(super) fn skies_window(&mut self, ctx: &egui::Context) {
        if !self.skies.open { return }
        let mut w = std::mem::take(&mut self.skies);
        w.cur = w.cur.filter(|k| self.s.exists(*k)).or_else(|| self.s.rows.iter().find(|r| r.alive && r.sig == *b"WTHR").map(|r| r.key));
        if let Some(k) = w.cur.filter(|k| w.made.as_ref().is_none_or(|m| m.0 != (*k, self.s.revision))) {
            let mut m = Sheet::new();
            if let Ok((_, d)) = self.s.decode_winner(k) { tree::leaves(&d.nodes, &mut |p, n| if let Some(v) = n.val() { m.insert(p.to_string(), v.clone()); }) }
            w.made = Some(((k, self.s.revision), m));
        }
        let (mut open, mut ops, mut new, mut go): (bool, Vec<EOp>, bool, Option<Key>) = (true, vec![], false, None);
        let mut pick = None;
        let room = ctx.content_rect();
        crate::windows::window(ctx, t!("Погода"), egui::Id::unique("skies"), &mut open).default_size([room.width().min(1120.0) - 40.0, room.height().min(820.0) - 60.0]).default_pos(room.min + vec2(70.0, 34.0)).show(ctx, |ui| {
            egui::Panel::left("weather list").resizable(true).default_size(200.0).show(ui, |ui| {
                new = ui.button(t!("+ Новая погода…")).clicked();
                if let Some(k) = self.shelf(ui, *b"WTHR", &mut w.find, w.cur) { (w.cur, w.made) = (Some(k), None) }
            });
            let (Some(k), Some((_, s))) = (w.cur, w.made.as_ref()) else { ui.centered_and_justified(|ui| ui.weak(t!("Выберите погоду слева"))); return };
            ui.horizontal_wrapped(|ui| {
                for (p, t) in [(Page::Colors, t!("Цвета")), (Page::Clouds, t!("Облака")), (Page::Air, t!("Туман, ветер, осадки")), (Page::Sides, t!("Свет с шести сторон"))] { ui.selectable_value(&mut w.page, p, t); }
                ui.separator();
                let on = self.world.weather == Some(k);
                if ui.selectable_label(on, t!("Показать в окне мира")).on_hover_text(t!("Правки видно там сразу. Нужна открытая внешняя ячейка")).clicked() { self.world.weather = if on { None } else { Some(k) }; if !on { self.world.sight.sky = true; self.world.sight.fog = true } }
                if ui.button(t!("Открыть запись")).clicked() { go = Some(k) }
            });
            self.sky_strip(ui, k);
            let copied = &mut w.copied;
            egui::ScrollArea::both().auto_shrink(false).id_salt(("weather page", w.page as u8)).show(ui, |ui| match w.page {
                Page::Colors => {
                    ui.weak(t!("правая кнопка на цвете — скопировать, вставить, повторить на всю строку"));
                    egui::Grid::new("tones").num_columns(5).striped(true).spacing([14.0, 6.0]).show(ui, |ui| {
                        ui.label("");
                        for t in 0..4 { ui.strong(time_name(t)); }
                        ui.end_row();
                        for (i, f) in TONES.iter().enumerate() {
                            let paths: Vec<String> = TIMES.iter().map(|t| format!("WeatherColors.{f}.{t}")).collect();
                            // В старых записях последних цветов нет.
                            if rgba(s, &paths[0]).is_none() { continue }
                            if i == 2 { ui.weak(tone_name(i)) } else { ui.label(tone_name(i)) };
                            swatches(ui, s, &paths, tone_name(i), copied, &mut ops);
                            ui.end_row();
                        }
                    });
                }
                Page::Clouds => {
                    let off = num(s, "DisabledCloudLayers").map_or(0, |x| x as u32);
                    let off = match s.get("DisabledCloudLayers") { Some(Val::Int(x)) => *x as u32, _ => off };
                    egui::Grid::new("clouds").num_columns(12).striped(true).spacing([10.0, 6.0]).show(ui, |ui| {
                        for t in ["", t!("Текстура"), t!("Рассвет"), t!("День"), t!("Закат"), t!("Ночь"), t!("Непрозрачность"), "", "", "", t!("Вбок"), t!("Вдоль")] { ui.strong(t); }
                        ui.end_row();
                        for i in 0..32usize {
                            let Some(field) = cloud_field(i) else { continue };
                            let mut on = off >> i & 1 == 0;
                            if named(ui.checkbox(&mut on, format!("{i}")), &tf!("Слой облаков {i}")).changed() { ops.push(EOp::Set("DisabledCloudLayers".into(), EVal::Val(Val::Int((off ^ 1 << i) as i64)))) }
                            let path = match s.get(field) { Some(Val::Str(t)) => t.clone(), _ => String::new() };
                            let id = egui::Id::unique(("cloud", k, i));
                            let mut now = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| path.clone());
                            let r = named(ui.add(egui::TextEdit::singleline(&mut now).desired_width(210.0).hint_text(t!("нет"))), &tf!("Текстура слоя {i}")).on_hover_text(&path);
                            if r.lost_focus() {
                                ui.data_mut(|d| d.remove::<String>(id));
                                if now != path { ops.push(EOp::Set(field.into(), EVal::Val(Val::Str(now)))) }
                            } else if r.has_focus() { ui.data_mut(|d| d.insert_temp(id, now)); }
                            let paths: Vec<String> = TIMES.iter().map(|t| format!("CloudColors[{i}].{t}")).collect();
                            if rgba(s, &paths[0]).is_some() { swatches(ui, s, &paths, &tf!("Облака {i}"), copied, &mut ops) } else { for _ in 0..4 { ui.label("—"); } }
                            for (t, n) in TIMES.iter().enumerate() {
                                let p = format!("CloudAlphas[{i}].{n}");
                                let mut a = num(s, &p).unwrap_or(1.0);
                                if named(ui.add(egui::DragValue::new(&mut a).range(0.0..=5.0).clamp_existing_to_range(false).speed(0.01).max_decimals(2)), &tf!("Непрозрачность {i}: {}", time_name(t))).changed() { ops.push(EOp::Set(p, EVal::Val(Val::F32(a)))) }
                            }
                            // 127 — слой стоит на месте.
                            for (f, t) in [("XSpeeds", t!("Вбок")), ("YSpeeds", t!("Вдоль"))] {
                                let p = format!("{f}[{i}]");
                                let mut v = num(s, &p).map_or(0, |x| x as i64 - 127);
                                if named(ui.add_enabled(s.contains_key(&p), egui::DragValue::new(&mut v).range(-127..=128)), &tf!("Скорость {i}: {t}")).on_hover_text(t!("0 — слой стоит на месте")).changed() { ops.push(EOp::Set(p, EVal::Val(Val::Int(v + 127)))) }
                            }
                            ui.end_row();
                        }
                    });
                }
                Page::Air => {
                    ui.strong(t!("Туман"));
                    egui::Grid::new("fog").num_columns(5).striped(true).show(ui, |ui| {
                        for t in ["", t!("Начало"), t!("Конец"), t!("Степень"), t!("Предел")] { ui.strong(t); }
                        ui.end_row();
                        for (day, t) in [("Day", t!("День")), ("Night", t!("Ночь"))] {
                            ui.label(t);
                            for (f, n) in [("Near", t!("Начало")), ("Far", t!("Конец")), ("Power", t!("Степень")), ("Max", t!("Предел"))] {
                                let p = format!("FogDistance.{day}{f}");
                                let Some(mut v) = num(s, &p) else { ui.label("—"); continue };
                                let far = matches!(f, "Near" | "Far");
                                if named(ui.add(egui::DragValue::new(&mut v).speed(if far { 50.0 } else { 0.01 }).max_decimals(if far { 0 } else { 3 })), &tf!("Туман, {t}: {n}")).changed() { ops.push(EOp::Set(p, EVal::Val(Val::F32(v)))) }
                            }
                            ui.end_row();
                        }
                    });
                    ui.add_space(8.0);
                    ui.strong(t!("Ветер, солнце, осадки"));
                    egui::Grid::new("wind").num_columns(2).striped(true).show(ui, |ui| {
                        // Числа хранятся байтами; подпись переводит их в привычные единицы.
                        let byte = |ui: &mut Ui, f: &str, t: &str, unit: &dyn Fn(i64) -> String, ops: &mut Vec<EOp>| {
                            let p = format!("Data.{f}");
                            let Some(v) = num(s, &p) else { return };
                            let mut v = v as i64;
                            ui.label(t);
                            ui.horizontal(|ui| {
                                if named(ui.add(egui::Slider::new(&mut v, 0..=255)), t).changed() { ops.push(EOp::Set(p, EVal::Val(Val::Int(v)))) }
                                ui.weak(unit(v));
                            });
                            ui.end_row();
                        };
                        let part = |v: i64| format!("{:.0}%", v as f32 / 2.55);
                        let turn = |v: i64| format!("{:.0}°", v as f32 * 360.0 / 256.0);
                        for (f, t) in [("WindSpeed", t!("Сила ветра")), ("SunGlare", t!("Блеск солнца")), ("SunDamage", t!("Урон от солнца")), ("PrecipitationBeginFadeIn", t!("Осадки: начало")), ("PrecipitationEndFadeOut", t!("Осадки: конец")), ("ThunderLightningBeginFadeIn", t!("Гроза: начало")), ("ThunderLightningEndFadeOut", t!("Гроза: конец")), ("ThunderLightningFrequency", t!("Гроза: частота"))] { byte(ui, f, t, &part, &mut ops) }
                        for (f, t) in [("WindDirection", t!("Направление ветра")), ("WindDirectionRange", t!("Разброс направления"))] { byte(ui, f, t, &turn, &mut ops) }
                        for (f, sig, t) in [("PrecipitationType", *b"SPGD", t!("Осадки")), ("SunGlareLensFlare", *b"LENS", t!("Блик солнца")), ("VisualEffect", *b"RFCT", t!("Эффект на камере"))] {
                            ui.label(t);
                            let now = self.s.form_of(k, f);
                            if named(ui.button(now.and_then(|k| self.s.row(k)).map_or(t!("нет").to_string(), |r| r.edid.to_string())), t).clicked() { pick = Some((f.to_string(), sig)) }
                            ui.end_row();
                        }
                    });
                    ui.add_space(8.0);
                    ui.strong(t!("Image Space и объёмный свет"));
                    egui::Grid::new("looks").num_columns(5).striped(true).show(ui, |ui| {
                        ui.label("");
                        for t in 0..4 { ui.strong(time_name(t)); }
                        ui.end_row();
                        for (f, sig, t) in [("ImageSpaces", *b"IMGS", "Image Space"), ("VolumetricLighting", *b"VOLI", t!("Объёмный свет"))] {
                            ui.label(t);
                            for (i, n) in TIMES.iter().enumerate() {
                                let p = format!("{f}.{n}");
                                let now = self.s.form_of(k, &p).and_then(|k| self.s.row(k)).map_or(t!("нет").to_string(), |r| r.edid.to_string());
                                if named(ui.button(now), &format!("{t}: {}", time_name(i))).clicked() { pick = Some((p, sig)) }
                            }
                            ui.end_row();
                        }
                    });
                }
                Page::Sides => {
                    ui.weak(t!("Рассеянный свет, который предмет получает с каждой стороны: X — восток и запад, Y — север и юг, Z — сверху и снизу"));
                    egui::Grid::new("sides").num_columns(5).striped(true).spacing([14.0, 6.0]).show(ui, |ui| {
                        ui.label("");
                        for t in 0..4 { ui.strong(time_name(t)); }
                        ui.end_row();
                        for (f, t) in SIDES.iter().zip([t!("с востока (X+)"), t!("с запада (X−)"), t!("с севера (Y+)"), t!("с юга (Y−)"), t!("сверху (Z+)"), t!("снизу (Z−)")]).map(|(f, t)| (format!("Directional.{f}"), t)).chain([("Specular".to_string(), t!("блеск"))]) {
                            let paths: Vec<String> = TIMES.iter().map(|x| format!("DirectionalAmbientLightingColors.{x}.{f}")).collect();
                            if rgba(s, &paths[0]).is_none() { continue }
                            ui.label(t);
                            swatches(ui, s, &paths, t, copied, &mut ops);
                            ui.end_row();
                        }
                    });
                    if ui.button(t!("Взять из рассеянного света")).on_hover_text(t!("Все шесть сторон станут цветом «Рассеянный свет» этого времени, как «Set From Ambient» в CK")).clicked() {
                        for x in TIMES { if let Some(c) = rgba(s, &format!("WeatherColors.Ambient.{x}")) { for f in SIDES { ops.push(set_rgba(format!("DirectionalAmbientLightingColors.{x}.Directional.{f}"), c)) } } }
                    }
                }
            });
        });
        w.open = open;
        let cur = w.cur;
        self.skies = w;
        if new { self.ask = Some(Ask::new(AskKind::Weather, String::new())) }
        if let Some(k) = go { self.open(k) }
        if let (Some(k), Some((p, sig))) = (cur, pick) { self.picker = Some(Picker::new(Target::Field(k, p), &[sig])) }
        if let (Some(k), false) = (cur, ops.is_empty()) { let r = self.s.edit(k, &ops); self.done(r, |_| None); }
    }
    /// Сутки одной полосой: небо сверху донизу, солнечный свет и туман по часам.
    fn sky_strip(&self, ui: &mut Ui, k: Key) {
        let Some(w) = self.s.weather(k) else { return };
        let c = Climate::default();
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width().min(1400.0), 74.0), Sense::hover());
        let r = r.on_hover_text(t!("Сутки слева направо: небо от верха до горизонта, под ним солнечный свет и туман. Часы рассвета и заката — обычные; у климата игры могут быть свои"));
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, t!("Небо за сутки")));
        let g = ui.painter_at(rect);
        let n = 96;
        let color = |c: [f32; 3]| { let b = |x: f32| (x.clamp(0.0, 1.0) * 255.0) as u8; Color32::from_rgb(b(c[0]), b(c[1]), b(c[2])) };
        for i in 0..n {
            let a = w.at(&c, (i as f32 + 0.5) * 24.0 / n as f32);
            let x = |i: usize| rect.left() + rect.width() * i as f32 / n as f32;
            let stop = [a.upper, a.lower, a.horizon].map(color);
            let mut m = egui::Mesh::default();
            for (j, c) in stop.iter().enumerate() { for x in [x(i), x(i + 1)] { m.colored_vertex(pos2(x, rect.top() + 22.0 * j as f32), *c); } }
            for j in 0..2u32 { let o = j * 2; m.add_triangle(o, o + 1, o + 2); m.add_triangle(o + 1, o + 3, o + 2); }
            g.add(egui::Shape::mesh(m));
            for (j, c) in [a.sunlight, a.fog[0]].into_iter().enumerate() { g.rect_filled(Rect::from_min_max(pos2(x(i), rect.top() + 46.0 + 8.0 * j as f32), pos2(x(i + 1) + 0.5, rect.top() + 54.0 + 8.0 * j as f32)), 0.0, color(c)); }
        }
        for h in [0, 3, 6, 9, 12, 15, 18, 21] {
            let x = rect.left() + rect.width() * h as f32 / 24.0;
            g.text(pos2(x + 2.0, rect.bottom()), egui::Align2::LEFT_BOTTOM, format!("{h}"), egui::FontId::proportional(10.0), Color32::from_gray(160));
        }
        if self.world.weather == Some(k) { let x = rect.left() + rect.width() * self.world.sight.hour / 24.0; g.line_segment([pos2(x, rect.top()), pos2(x, rect.top() + 62.0)], egui::Stroke::new(1.5, ACCENT)); }
    }
}
/// Четыре цвета строки: рассвет, день, закат, ночь.
fn swatches(ui: &mut Ui, s: &Sheet, paths: &[String], what: &str, copied: &mut Option<Vec<[u8; 4]>>, ops: &mut Vec<EOp>) {
    let row: Vec<[u8; 4]> = paths.iter().map(|p| rgba(s, p).unwrap_or_default()).collect();
    for (t, p) in paths.iter().enumerate() {
        let mut c = [row[t][0], row[t][1], row[t][2]];
        let r = named(ui.color_edit_button_srgb(&mut c), &format!("{what}: {}", time_name(t)));
        if r.changed() { ops.push(set_rgba(p.clone(), [c[0], c[1], c[2], row[t][3]])) }
        let keep = |new: [u8; 4], old: [u8; 4]| [new[0], new[1], new[2], old[3]];
        let r = r.on_hover_text(format!("{}, {}, {}", c[0], c[1], c[2]));
        // Своё имя: окошко выбора цвета уже заняло обычное, и они открывались бы вместе.
        egui::Popup::context_menu(&r).id(r.id.with("swatch menu")).show(|ui| {
            if ui.button(t!("Скопировать цвет")).clicked() { *copied = Some(vec![row[t]]); ui.close() }
            if ui.button(t!("Скопировать строку")).clicked() { *copied = Some(row.clone()); ui.close() }
            if let Some(v) = copied.clone() {
                if v.len() == 1 && ui.button(t!("Вставить цвет")).clicked() { ops.push(set_rgba(p.clone(), keep(v[0], row[t]))); ui.close() }
                if v.len() == 4 && ui.button(t!("Вставить строку")).clicked() { ops.extend(paths.iter().enumerate().map(|(i, p)| set_rgba(p.clone(), keep(v[i], row[i])))); ui.close() }
            }
            if ui.button(t!("Повторить на всю строку")).clicked() { ops.extend(paths.iter().enumerate().map(|(i, p)| set_rgba(p.clone(), keep(row[t], row[i])))); ui.close() }
        });
    }
}
