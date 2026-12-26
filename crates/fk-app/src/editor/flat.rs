//! Плоский просмотр записей без модели: блик линзы, осадки, набор текстур, шейдер эффекта, Image Space.
//!
//! Блик и осадки собраны по смыслу полей, подписанных в окнах CK. Размеры блика в долях кадра и сложение цветов — предположение.
use super::*;
use eframe::egui::{pos2, vec2, Color32, ColorImage, Mesh, Pos2, Rect, Sense, Vec2};
use fk_core::tree::{Node, Val};

#[derive(Clone, Debug, PartialEq)]
pub struct Sprite {
    pub texture: usize,
    pub tint: [f32; 3],
    /// Доли высоты кадра.
    pub size: [f32; 2],
    /// 0 — на источнике света, 1 — напротив него через середину кадра.
    pub place: f32,
    pub angular: f32,
    pub opacity: f32,
    pub turns: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Storm {
    pub fall: f32,
    pub spin: f32,
    pub size: [f32; 2],
    pub shift: [f32; 2],
    pub turn: f32,
    pub tiles: [u32; 2],
    pub snow: bool,
    pub area: f32,
    pub dense: f32,
}
/// Одна из двух частей шейдера: заливка или край.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Pulse {
    pub color: [f32; 3],
    /// Нарастание, полная сила, спад в секундах.
    pub times: [f32; 3],
    pub full: f32,
    pub stay: f32,
    /// Размах и частота пульса.
    pub wave: [f32; 2],
}
impl Pulse {
    /// Непрозрачность в этот миг: нарастает, держится, спадает до постоянной и пульсирует.
    pub fn at(&self, t: f32) -> f32 {
        let [a, b, c] = self.times.map(|x| x.max(0.0));
        let base = if t < a { self.full * t / a } else if t < a + b { self.full } else if t < a + b + c { self.full + (self.stay - self.full) * (t - a - b) / c } else { self.stay };
        (base + self.wave[0] * (t * self.wave[1] * std::f32::consts::TAU).sin()).clamp(0.0, 1.0)
    }
    fn long(&self) -> f32 { self.times.iter().sum() }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Flat {
    Lens(Vec<Sprite>),
    Storm(Storm),
    /// Подписи картинок.
    Sheet(Vec<String>),
    Shell { fill: Pulse, edge: Pulse, falloff: f32, flow: [f32; 2] },
}
/// Картинка: ширина, высота, точки RGBA.
pub type Picture = (usize, usize, Vec<u8>);

fn val<'a>(n: &'a [Node], p: &str) -> Option<&'a Val> {
    tree::find(n, p)?.val()
}
fn num(n: &[Node], p: &str) -> f32 {
    match val(n, p) { Some(Val::F32(x)) if x.is_finite() => *x, Some(Val::Int(x)) => *x as f32, _ => 0.0 }
}
fn text(n: &[Node], p: &str) -> String {
    match val(n, p) { Some(Val::Str(t)) => t.trim_end_matches('\0').to_string(), _ => String::new() }
}
fn color(n: &[Node], p: &str) -> [f32; 3] {
    match val(n, p) { Some(Val::Bytes(b)) if b.len() >= 3 => [b[0], b[1], b[2]].map(|x| x as f32 / 255.0), _ => [0.0; 3] }
}
/// Что показать для этой записи и какие картинки для этого нужны.
pub fn read(sig: Sig, n: &[Node]) -> Option<(Flat, Vec<String>)> {
    Some(match &sig {
        b"LENS" => {
            let all = tree::find(n, "LensFlareSprites").map_or(&[][..], |x| &x.children);
            let paths: Vec<String> = all.iter().map(|s| text(&s.children, "Texture")).collect();
            let v = all.iter().enumerate().map(|(i, s)| {
                let g = |p: &str| num(&s.children, &format!("LensFlareData.{p}"));
                Sprite { texture: i, tint: ["Red", "Green", "Blue"].map(|c| g(&format!("Tint.{c}"))), size: [g("Width"), g("Height")], place: g("Position"), angular: g("AngularFade"), opacity: g("Opacity"), turns: g("Flags") as i64 & 1 != 0 }
            }).collect();
            (Flat::Lens(v), paths)
        }
        b"SPGD" => {
            let g = |p: &str| num(n, &format!("Data.{p}"));
            let s = Storm {
                fall: g("GravityVelocity"), spin: g("RotationVelocity"), size: [g("ParticleSizeX"), g("ParticleSizeY")], shift: [g("CenterOffsetMin"), g("CenterOffsetMax")], turn: g("InitialRotationRange"),
                tiles: [g("OfSubtexturesX").max(1.0) as u32, g("OfSubtexturesY").max(1.0) as u32], snow: g("Type") != 0.0, area: { let x = g("BoxSize"); if x > 0.0 { x } else { AREA } }, dense: g("ParticleDensity"),
            };
            (Flat::Storm(s), vec![text(n, "ParticleTexture")])
        }
        b"TXST" => {
            let v: Vec<(String, String)> = [("Diffuse", t!("цвет")), ("NormalGloss", t!("рельеф и блеск")), ("EnvironmentMaskSubsurfaceTint", t!("маска отражения или подсветка кожи")), ("GlowDetailMap", t!("свечение или детали")), ("Height", t!("высота")), ("Environment", t!("отражение")), ("Multilayer", t!("второй слой")), ("BacklightMaskSpecular", t!("подсветка сзади или блеск"))]
                .into_iter().map(|(f, t)| (t.to_string(), Some(text(n, f)).filter(|x| !x.is_empty()).unwrap_or_else(|| text(n, &format!("Textures.{f}"))))).filter(|x| !x.1.is_empty()).collect();
            if v.is_empty() { return None }
            let (names, paths) = v.into_iter().unzip();
            (Flat::Sheet(names), paths)
        }
        b"EFSH" => {
            let g = |p: &str| num(n, &format!("DATA.{p}"));
            let part = |a: &str, c: &str| Pulse { color: color(n, &format!("DATA.{c}")), times: ["AlphaFadeInTime", "FullAlphaTime", "AlphaFadeOutTime"].map(|x| g(&format!("{a}{x}"))), full: g(&format!("{a}FullAlphaRatio")), stay: g(&format!("{a}PersistentAlphaRatio")), wave: [g(&format!("{a}AlphaPulseAmplitude")), g(&format!("{a}AlphaPulseFrequency"))] };
            let f = Flat::Shell { fill: part("FillTextureEffect", "FillTextureEffectColorKey1"), edge: part("EdgeEffect", "EdgeEffectColor"), falloff: g("EdgeEffectFallOff"), flow: [g("FillTextureEffectTextureAnimationSpeedU"), g("FillTextureEffectTextureAnimationSpeedV")] };
            (f, vec![text(n, "FillTexture"), text(n, "ParticleShaderTexture")])
        }
        _ => return None,
    })
}
/// Повёрнутый прямоугольник с текстурой.
fn quad(g: &egui::Painter, t: egui::TextureId, mid: Pos2, size: Vec2, turn: f32, uv: Rect, c: Color32) {
    let (s, k) = turn.sin_cos();
    let mut m = Mesh::with_texture(t);
    for (x, y, u, v) in [(-0.5, -0.5, uv.min.x, uv.min.y), (0.5, -0.5, uv.max.x, uv.min.y), (0.5, 0.5, uv.max.x, uv.max.y), (-0.5, 0.5, uv.min.x, uv.max.y)] {
        let p = vec2(x * size.x, y * size.y);
        m.vertices.push(egui::epaint::Vertex { pos: mid + vec2(p.x * k - p.y * s, p.x * s + p.y * k), uv: pos2(u, v), color: c });
    }
    m.indices = vec![0, 1, 2, 0, 2, 3];
    g.add(egui::Shape::mesh(m));
}
const ALL: Rect = Rect { min: Pos2 { x: 0.0, y: 0.0 }, max: Pos2 { x: 1.0, y: 1.0 } };

/// Где и какого размера блики: место света и кадр заданы в точках экрана. Возвращает места, размеры, поворот и непрозрачность.
pub fn flares(v: &[Sprite], light: Pos2, frame: Rect) -> Vec<(Pos2, Vec2, f32, f32)> {
    let way = (frame.center() - light) * 2.0;
    // Чем дальше источник от середины кадра, тем слабее блики с угловым затуханием.
    let off = (frame.center() - light).length() / (frame.size().length() / 2.0);
    v.iter().map(|s| {
        let k = s.opacity.clamp(0.0, 1.0) * (1.0 - s.angular.clamp(0.0, 1.0) * off).clamp(0.0, 1.0);
        (light + way * s.place, vec2(s.size[0], s.size[1]) * frame.height(), if s.turns { way.y.atan2(way.x) } else { 0.0 }, k)
    }).collect()
}
/// Наименьший размер частицы на экране: снежинка в единицу на область в 740 была бы меньше точки, и просмотр казался пустым.
const SPECK: f32 = 5.0;
/// Область для записей без её размера: в игре таких две, а у остальных чаще всего 740 (5 из 16). Что берёт сама игра, неизвестно — предположение.
const AREA: f32 = 740.0;
/// Частицы в этот миг: место в долях области, поворот и номер кусочка текстуры. Одно и то же время даёт одно и то же.
pub fn drops(s: &Storm, time: f32, count: usize) -> Vec<([f32; 2], f32, u32)> {
    let r = |i: usize, k: u32| { let mut x = (i as u32).wrapping_mul(0x9E37_79B9) ^ k.wrapping_mul(0x85EB_CA6B); x ^= x >> 15; x = x.wrapping_mul(0x2C1B_3C6D); x ^= x >> 12; x = x.wrapping_mul(0x297A_2D39); (x ^ x >> 15) as f32 / u32::MAX as f32 };
    let area = s.area.max(1.0);
    (0..count).map(|i| {
        let y = (r(i, 1) + s.fall.abs() * time / area).fract();
        let sway = if s.snow { (time * (0.6 + r(i, 5)) + r(i, 6) * 6.0).sin() * 0.02 } else { 0.0 };
        let shift = (s.shift[0] + (s.shift[1] - s.shift[0]) * r(i, 2)) / area;
        let turn = ((r(i, 3) - 0.5) * s.turn + s.spin * time).to_radians();
        ([(r(i, 4) + sway + shift).rem_euclid(1.0), if s.fall < 0.0 { 1.0 - y } else { y }], turn, (r(i, 7) * (s.tiles[0] * s.tiles[1]) as f32) as u32)
    }).collect()
}
/// Человеческая фигура из шаров и цилиндров: наклон поверхности к зрителю в каждой точке, 0 — мимо фигуры.
fn figure(w: usize, h: usize) -> Vec<f32> {
    // Отрезок и радиус; высота фигуры — единица.
    const PARTS: [([f32; 2], [f32; 2], f32); 7] = [([0.5, 0.11], [0.5, 0.12], 0.065), ([0.5, 0.25], [0.5, 0.46], 0.095), ([0.42, 0.22], [0.36, 0.52], 0.035), ([0.58, 0.22], [0.64, 0.52], 0.035), ([0.46, 0.52], [0.44, 0.93], 0.050), ([0.54, 0.52], [0.56, 0.93], 0.050), ([0.44, 0.23], [0.56, 0.23], 0.055)];
    let mut v = vec![0.0; w * h];
    v.par_chunks_mut(w).enumerate().for_each(|(y, row)| for (x, p) in row.iter_mut().enumerate() {
        let q = [(x as f32 + 0.5 - w as f32 / 2.0) / h as f32 + 0.5, (y as f32 + 0.5) / h as f32];
        for (a, b, r) in PARTS {
            let (d, e) = ([b[0] - a[0], b[1] - a[1]], [q[0] - a[0], q[1] - a[1]]);
            let k = ((e[0] * d[0] + e[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-9)).clamp(0.0, 1.0);
            let far = (e[0] - d[0] * k).hypot(e[1] - d[1] * k) / r;
            if far < 1.0 { *p = f32::max(*p, (1.0 - far * far).sqrt().max(1e-3)) }
        }
    });
    v
}

impl view::Preview {
    /// Нарисовать плоский просмотр вместо модели.
    pub(super) fn flat_ui(&mut self, ui: &mut Ui, flat: &Flat, pictures: &[Option<Picture>], paths: &[String]) {
        // Картинки уходят в видеокарту один раз на загрузку. Для блика и снега нужен вариант, который складывается с фоном.
        let glow = matches!(flat, Flat::Lens(_));
        if self.flat_for != self.id {
            self.flat_tex = pictures.iter().enumerate().map(|(i, p)| p.as_ref().map(|(w, h, px)| {
                let img = if glow { ColorImage::new([*w, *h], px.chunks_exact(4).map(|p| { let k = p[3] as u16; Color32::from_rgba_premultiplied((p[0] as u16 * k / 255) as u8, (p[1] as u16 * k / 255) as u8, (p[2] as u16 * k / 255) as u8, 0) }).collect()) } else { ColorImage::from_rgba_unmultiplied([*w, *h], px) };
                ui.ctx().load_texture(format!("flat{i}"), img, Default::default())
            })).collect();
            self.flat_for = self.id;
        }
        let moving = matches!(flat, Flat::Storm(_) | Flat::Shell { .. });
        if moving {
            ui.horizontal(|ui| {
                if ui.button(if self.play { t!("Стоп") } else { t!("Пуск") }).clicked() { self.play ^= true }
                if ui.button(t!("Сначала")).clicked() { self.time = 0.0 }
                ui.weak(tf!("{:.2} с", self.time));
            });
            if self.play { self.time += ui.input(|i| i.stable_dt.min(0.1)); ui.ctx().request_repaint(); }
        }
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), (ui.available_height() - 38.0).max(60.0)), Sense::click_and_drag());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, t!("Просмотр записи")));
        let g = ui.painter_at(rect);
        let lost: Vec<&String> = paths.iter().zip(pictures).filter(|x| x.1.is_none() && !x.0.is_empty()).map(|x| x.0).collect();
        match flat {
            Flat::Lens(v) => {
                let mut sky = Mesh::default();
                for (p, c) in [(rect.left_top(), [34, 48, 78]), (rect.right_top(), [34, 48, 78]), (rect.right_bottom(), [96, 88, 92]), (rect.left_bottom(), [96, 88, 92])] { sky.colored_vertex(p, Color32::from_rgb(c[0], c[1], c[2])) }
                sky.indices = vec![0, 1, 2, 0, 2, 3];
                g.add(egui::Shape::mesh(sky));
                if let Some(p) = r.interact_pointer_pos().filter(|_| r.dragged() || r.clicked()) { self.sun = [((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0), ((p.y - rect.top()) / rect.height()).clamp(0.0, 1.0)] }
                let light = rect.min + vec2(self.sun[0] * rect.width(), self.sun[1] * rect.height());
                for (s, (p, size, turn, k)) in v.iter().zip(flares(v, light, rect)) {
                    let c = s.tint.map(|x| (x.clamp(0.0, 1.0) * k * 255.0) as u8);
                    match self.flat_tex.get(s.texture).and_then(|t| t.as_ref()) {
                        Some(t) => quad(&g, t.id(), p, size, turn, ALL, Color32::from_rgba_premultiplied(c[0], c[1], c[2], (k * 255.0) as u8)),
                        // Без текстуры видно хотя бы место и размер.
                        None => { g.circle_stroke(p, size.x.min(size.y) / 2.0, egui::Stroke::new(1.0, Color32::from_rgb(c[0].max(60), c[1].max(60), c[2].max(60)))); }
                    }
                }
                g.circle_filled(light, 4.0, Color32::WHITE);
            }
            Flat::Storm(s) => {
                g.rect_filled(rect, 0.0, Color32::from_rgb(44, 50, 60));
                let scale = rect.width().min(rect.height()) / s.area.max(1.0);
                let n = (s.dense.max(0.0) * 40.0).clamp(20.0, 1500.0) as usize;
                for (p, turn, tile) in drops(s, self.time, n) {
                    let at = rect.min + vec2(p[0] * rect.width(), p[1] * rect.height());
                    let size = (vec2(s.size[0], s.size[1]) * scale).max(vec2(SPECK, SPECK));
                    let (x, y) = (tile % s.tiles[0], tile / s.tiles[0]);
                    let cell = vec2(1.0 / s.tiles[0] as f32, 1.0 / s.tiles[1] as f32);
                    let uv = Rect::from_min_size(pos2(x as f32 * cell.x, y as f32 * cell.y), cell);
                    match self.flat_tex.first().and_then(|t| t.as_ref()) { Some(t) => quad(&g, t.id(), at, size, turn, uv, Color32::from_white_alpha(200)), None => { g.rect_filled(Rect::from_center_size(at, size), 0.0, Color32::from_white_alpha(110)); } }
                }
            }
            Flat::Sheet(names) => {
                let n = names.len().max(1);
                let side = (1..=n).map(|c| (rect.width() / c as f32).min(rect.height() / n.div_ceil(c) as f32 - 18.0)).fold(20.0, f32::max);
                let cols = ((rect.width() / side).floor() as usize).clamp(1, n);
                for (i, name) in names.iter().enumerate() {
                    let c = Rect::from_min_size(rect.min + vec2((i % cols) as f32 * side, (i / cols) as f32 * (side + 18.0)), Vec2::splat(side - 6.0));
                    g.rect_filled(c, 0.0, Color32::from_gray(48));
                    match self.flat_tex.get(i).and_then(|t| t.as_ref()) {
                        Some(t) => { let s = t.resolution_vec2(); let k = (c.width() / s.x).min(c.height() / s.y); g.image(t.id(), Rect::from_center_size(c.center(), s * k), ALL, Color32::WHITE); }
                        None => { g.text(c.center(), egui::Align2::CENTER_CENTER, t!("нет файла"), egui::FontId::proportional(13.0), ERR); }
                    }
                    g.text(c.left_bottom() + vec2(2.0, 2.0), egui::Align2::LEFT_TOP, name, egui::FontId::proportional(12.0), Color32::from_gray(180));
                }
            }
            Flat::Shell { fill, edge, falloff, flow } => {
                let (w, h) = (200usize, 260usize);
                let shape = figure(w, h);
                let tex = pictures.first().and_then(|p| p.as_ref());
                let (a, b) = (fill.at(self.time), edge.at(self.time));
                let time = self.time;
                let mut px = vec![Color32::from_rgb(38, 42, 50); w * h];
                px.par_iter_mut().enumerate().for_each(|(i, p)| {
                    let n = shape[i];
                    if n <= 0.0 { return }
                    let (u, v) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
                    let t = tex.map_or([1.0; 4], |(tw, th, d)| { let x = ((u * 2.0 + flow[0] * time).rem_euclid(1.0) * *tw as f32) as usize % tw; let y = ((v * 2.0 + flow[1] * time).rem_euclid(1.0) * *th as f32) as usize % th; let o = (y * tw + x) * 4; [d[o], d[o + 1], d[o + 2], d[o + 3]].map(|x| x as f32 / 255.0) });
                    let rim = (1.0 - n).powf(falloff.clamp(0.1, 20.0)) * b;
                    let body = 0.18 + 0.42 * n;
                    let c: [f32; 3] = std::array::from_fn(|k| (body + fill.color[k] * t[k] * t[3] * a + edge.color[k] * rim).clamp(0.0, 1.0));
                    *p = Color32::from_rgb((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8);
                });
                let img = ColorImage::new([w, h], px);
                let id = match &mut self.shell { Some(t) => { t.set(img, Default::default()); t.id() } None => { let t = ui.ctx().load_texture("shell", img, Default::default()); let id = t.id(); self.shell = Some(t); id } };
                let k = (rect.width() / w as f32).min(rect.height() / h as f32);
                g.rect_filled(rect, 0.0, Color32::from_rgb(38, 42, 50));
                g.image(id, Rect::from_center_size(rect.center(), vec2(w as f32, h as f32) * k), ALL, Color32::WHITE);
                if self.play && fill.wave[1] == 0.0 && edge.wave[1] == 0.0 && *flow == [0.0; 2] && self.time > fill.long().max(edge.long()) + 1.5 { self.time = 0.0 }
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.weak(match flat {
                Flat::Lens(_) => t!("тяните источник света мышью · размеры и сложение цветов — приблизительно"),
                Flat::Storm(_) => t!("так падают частицы в области со стороной «Box Size» · густота приблизительная"),
                Flat::Sheet(_) => t!("текстуры набора"),
                Flat::Shell { .. } => t!("заливка и край по времени на пробной фигуре · частицы и прорехи не показаны"),
            });
            if !lost.is_empty() { ui.colored_label(ACCENT, tf!("нет файлов: {}", lost.len())).on_hover_text(lost.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n")); }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flares_stand_on_the_line_through_the_middle() {
        let s = |place: f32, angular: f32| Sprite { texture: 0, tint: [1.0; 3], size: [0.1, 0.2], place, angular, opacity: 0.8, turns: place == 1.0 };
        let f = Rect::from_min_size(pos2(10.0, 20.0), vec2(200.0, 100.0));
        let v = flares(&[s(0.0, 0.0), s(0.5, 0.0), s(1.0, 1.0)], pos2(30.0, 40.0), f);
        // На свете, в середине кадра и напротив.
        assert_eq!((v[0].0, v[1].0, v[2].0), (pos2(30.0, 40.0), f.center(), pos2(190.0, 100.0)));
        assert_eq!((v[0].1, v[0].2, v[0].3), (vec2(10.0, 20.0), 0.0, 0.8));
        assert!(v[2].2 != 0.0 && v[2].3 < 0.3, "у края кадра блик с угловым затуханием почти погас");
    }
    #[test]
    fn an_effect_fades_in_holds_and_settles() {
        let p = Pulse { times: [1.0, 2.0, 1.0], full: 0.8, stay: 0.2, ..Default::default() };
        let near = |a: f32, b: f32| (a - b).abs() < 1e-5;
        assert!(near(p.at(0.0), 0.0) && near(p.at(0.5), 0.4) && near(p.at(2.0), 0.8) && near(p.at(3.5), 0.5) && near(p.at(99.0), 0.2));
        assert!(near(Pulse { stay: 0.5, wave: [0.25, 1.0], ..Default::default() }.at(0.25), 0.75));
        // Мгновенный эффект не делит на ноль.
        assert!(near(Pulse { full: 1.0, stay: 1.0, ..Default::default() }.at(0.0), 1.0));
    }
    #[test]
    fn drops_fall_and_stay_inside() {
        let s = Storm { fall: 50.0, spin: 90.0, size: [1.0, 4.0], shift: [-5.0, 5.0], turn: 30.0, tiles: [4, 2], snow: false, area: 100.0, dense: 1.0 };
        let (a, b) = (drops(&s, 0.0, 200), drops(&s, 0.5, 200));
        assert!(b.iter().all(|d| (0.0..1.0).contains(&d.0[0]) && (0.0..1.0).contains(&d.0[1]) && d.2 < 8));
        // За полсекунды упали на четверть области.
        assert!(a.iter().zip(&b).all(|(a, b)| ((b.0[1] - a.0[1]).rem_euclid(1.0) - 0.25).abs() < 1e-3));
        assert_eq!(drops(&s, 0.5, 200), b);
        assert!(drops(&Storm { tiles: [1, 1], area: 0.0, ..s }, 3.0, 5).iter().all(|d| d.0[1].is_finite()));
    }
    #[test]
    fn the_figure_is_in_the_frame() {
        let v = figure(100, 130);
        let n = v.iter().filter(|x| **x > 0.0).count();
        assert!(n > 1000 && n < 6000 && v[..100].iter().all(|x| *x == 0.0) && v.iter().all(|x| (0.0..=1.0).contains(x)), "{n}");
    }
}
