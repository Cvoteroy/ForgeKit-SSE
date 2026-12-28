//! Панель «Просмотр»: модель выбранной записи.
use super::*;
use crate::preview::{real, through, Info, Kick, Look, Out, Start, Style, Swap, Want, Worker};
use fk_core::tree::{Kind, Node, Val};
use fk_render::camera::Camera;

/// Модель записи: подпись поля, путь и замены текстур (форма, набор текстур, номер).
type Found = (String, String, Vec<(String, u32, i32)>);

#[derive(Default)]
pub struct Preview {
    /// Кто рисует; `None` — Direct3D 11.
    pub start: Option<Start>,
    worker: Option<Worker>,
    off: Option<String>,
    /// Для какой записи и какой её версии составлен список.
    pub(super) of: Option<(Key, u64)>,
    /// Запись, на которой остановились в окне выбора: пока оно открыто, видно её.
    pub peek: Option<Key>,
    /// На ком показывать движение анимации: «Preview Actor» в CK.
    pub stand_in: Option<Key>,
    want_actor: bool,
    /// Уровень детализации, если он встроен в модель: 0 — вблизи, 2 — издали.
    pub detail: u8,
    list: Vec<(String, Want)>,
    pick: usize,
    pub(super) id: u64,
    asked: Option<Want>,
    pub info: Option<Result<Info, String>>,
    pub again: u32,
    pub cam: Option<Camera>,
    sent: Option<Look>,
    pub image: Option<(Look, egui::TextureHandle)>,
    /// В кадре только фон.
    blank: bool,
    /// Выбранное движение (`None` — обычная стойка), строка поиска, идёт ли оно и сколько прошло секунд.
    pub motion: Option<String>,
    find: String,
    pub play: bool,
    pub time: f32,
    /// Каркас столкновений, падение и что известно о телах модели: словами и могут ли они падать.
    pub wires: bool,
    pub fall: bool,
    solid: (String, bool),
    /// Проба мимики: имя морфа и сила.
    pub mimic: std::collections::BTreeMap<String, f32>,
    /// Плоский просмотр: что показано, для какой загрузки сделаны текстуры, где источник света.
    pub flat: Option<super::flat::Flat>,
    pub(super) flat_for: u64,
    pub(super) flat_tex: Vec<Option<egui::TextureHandle>>,
    pub(super) shell: Option<egui::TextureHandle>,
    pub sun: [f32; 2],
    /// Узлы, которые просили отметить.
    pub marks: Vec<String>,
    /// Кадр камеры: смотреть из неё самой.
    pub through: bool,
    /// Во сколько раз быстрее или медленнее идёт движение; `None` — как в игре.
    pub speed: Option<f32>,
    /// Свой цвет фона и сетка пола.
    pub back: Option<[u8; 3]>,
    pub floor: bool,
    /// Высота пола от низа модели, чем показана поверхность, откуда светит.
    pub level: f32,
    pub style: Style,
    pub sun_at: Option<[f32; 2]>,
    /// Ветер: сила от 0 до 1 и направление в градусах; время, по которому он дует.
    pub wind: [f32; 2],
    breeze: f32,
    /// Картинка фона.
    pub scene: Option<Arc<str>>,
    /// Толчки падающей модели и сила следующего.
    pub kicks: Arc<Vec<Kick>>,
    pub punch: Option<f32>,
    /// Файл, который сейчас выбирают в окне «Выбор файла»: пока оно открыто, видно его, а не запись.
    pub trial: Option<String>,
    /// В списке стоит выбираемый файл, а не модели записи.
    guest: bool,
    /// Показана новая модель: она сама решит, двигаться ли сразу.
    fresh: bool,
    /// Просили выбрать картинку фона.
    want_scene: bool,
}

/// Звуки, которые лицо показывает губами; остальное в файле — выражения и движения глаз и бровей.
pub(super) const SOUNDS: [&str; 16] = ["Aah", "BigAah", "BMP", "ChJSh", "DST", "Eee", "Eh", "FV", "I", "K", "N", "Oh", "OohQ", "R", "Th", "W"];
fn group(n: &str) -> u8 {
    let l = n.to_lowercase();
    if SOUNDS.iter().any(|s| s.eq_ignore_ascii_case(n)) { 0 } else if ["dialogue", "mood", "combat"].iter().any(|p| l.starts_with(p)) { 1 } else { 2 }
}
fn is_model(n: &Node) -> Option<&str> {
    match n.val() {
        Some(Val::Str(s)) if s.trim_end_matches('\0').to_lowercase().ends_with(".nif") => Some(s),
        _ => None,
    }
}
fn child<'a>(n: &'a Node, key: &str) -> Option<&'a Val> {
    n.children.iter().find(|c| c.key == key)?.val()
}
/// Все пути к моделям, в каком бы поле они ни лежали.
fn models(nodes: &[Node], up: &str, out: &mut Vec<Found>) {
    for (i, n) in nodes.iter().enumerate() {
        let label = if up.is_empty() { n.label.to_string() } else { format!("{up}: {}", n.label) };
        if let Some(p) = is_model(n) {
            // Замены текстур стоят следом за своей моделью.
            let swaps = nodes[i + 1..].iter().take_while(|x| is_model(x).is_none()).flat_map(|x| &x.children).filter_map(|c| match (child(c, "Name"), child(c, "Texture"), child(c, "Index")) {
                (Some(Val::Str(n)), Some(Val::Form(f)), Some(Val::Int(i))) => Some((n.clone(), *f, *i as i32)),
                _ => None,
            }).collect();
            out.push((label, p.into(), swaps));
        } else if !matches!(n.kind, Kind::Leaf(..)) {
            models(&n.children, if n.label.is_empty() { up } else { &label }, out);
        }
    }
}

impl Preview {
    /// Строка движения: список с поиском, пуск и время.
    fn motion_ui(&mut self, ui: &mut Ui) {
        let Some(Ok(i)) = &self.info else { return };
        if i.motions.is_empty() && !i.live {
            return;
        }
        // Запись анимации: что именно начнёт её событие и на ком это показано.
        if let Some((_, e)) = self.asked.as_ref().and_then(|w| w.event.as_ref()) {
            let (v, all) = (i.begun.clone(), i.motions.clone());
            ui.horizontal_wrapped(|ui| {
                ui.weak(tf!("Событие {e}:"));
                if v.is_empty() { ui.weak(t!("в графах поведения этого существа его не начинает ни одно движение")); }
                for m in v.iter() {
                    let there = all.contains(m);
                    if ui.add_enabled(there, egui::Button::selectable(self.motion.as_ref() == Some(m), m)).on_disabled_hover_text(t!("Такого файла нет")).clicked() { (self.motion, self.time, self.play) = (Some(m.clone()), 0.0, true) }
                }
                if ui.small_button(t!("На ком…")).on_hover_text(t!("Выбрать NPC, на котором видно движение. В CK: Preview Actor")).clicked() { self.want_actor = true }
            });
        }
        let (all, playing, live) = (i.motions.clone(), i.playing.clone(), i.live);
        ui.horizontal(|ui| {
            if !all.is_empty() {
                self.pick_motion(ui, &all, playing.as_ref().map(|p| p.0.as_str()).filter(|n| !n.is_empty()));
            }
            let long = playing.map_or(0.0, |p| p.1);
            if long <= 0.0 && !live {
                return;
            }
            if ui.button(if self.play { t!("Стоп") } else { t!("Пуск") }).on_hover_text(if self.play { t!("Остановить") } else { t!("Пустить движение") }).clicked() {
                self.play = !self.play;
            }
            if self.play {
                self.time += ui.input(|i| i.stable_dt.min(0.1)) * self.speed.unwrap_or(1.0);
                if long > 0.0 {
                    self.time %= long;
                }
                ui.ctx().request_repaint();
            }
            // У огня и дыма конца нет, и прокручивать нечего.
            if long <= 0.0 {
                return;
            }
            self.time = self.time.min(long);
            let r = ui.add(egui::Slider::new(&mut self.time, 0.0..=long).fixed_decimals(2).suffix(t!(" с")));
            if r.dragged() {
                self.play = false;
            }
            named(r, t!("Время движения"));
        });
        self.marks_ui(ui);
    }
    /// «Animation Notes» из CK: события внутри движения. Щелчок ставит время на событие.
    fn marks_ui(&mut self, ui: &mut Ui) {
        let Some(Ok(i)) = &self.info else { return };
        if i.marks.is_empty() { return }
        let v = i.marks.clone();
        egui::CollapsingHeader::new(tf!("События движения: {}", v.len())).id_salt("marks").show(ui, |ui| {
            egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| ui.horizontal_wrapped(|ui| for (t, n) in v.iter() {
                // Событие подсвечено, пока время рядом с ним.
                let near = (self.time - t).abs() < 0.04;
                if ui.selectable_label(near, format!("{t:.2} {n}")).on_hover_text(t!("Поставить движение на это событие")).clicked() { (self.time, self.play) = (*t, false) }
            }));
        });
    }
    /// Фон, пол и скорость: рамки «Background», «Ground plane» и «Animation Speed» в окне Preview у CK.
    fn scene_menu(&mut self, ui: &mut Ui) {
        ui.menu_button(t!("Вид"), |ui| {
            ui.horizontal(|ui| {
                ui.label(t!("Фон"));
                let mut c = self.back.unwrap_or([41, 43, 48]);
                if named(ui.color_edit_button_srgb(&mut c), t!("Цвет фона")).changed() { self.back = Some(c) }
                if self.back.is_some() && ui.small_button("⟲").on_hover_text(t!("Обычный фон")).clicked() { self.back = None }
            });
            ui.horizontal(|ui| {
                ui.label(t!("Картинка"));
                let name = self.scene.as_ref().map_or(t!("нет").to_string(), |p| p.rsplit('\\').next().unwrap_or(p).to_string());
                if named(ui.button(name), t!("Картинка фона")).on_hover_text(t!("Любая текстура из папки Data за моделью. В CK: Background texture")).clicked() { self.want_scene = true; ui.close() }
                if self.scene.is_some() && named(ui.small_button("✕"), t!("Без картинки")).clicked() { self.scene = None }
            });
            ui.horizontal(|ui| for (s, t) in [(Style::Solid, t!("Поверхность")), (Style::Wire, t!("Каркас")), (Style::Points, t!("Точки модели"))] { ui.radio_value(&mut self.style, s, t); });
            ui.checkbox(&mut self.floor, t!("Сетка пола")).on_hover_text(t!("Под самой нижней точкой модели; клетка 64 единицы, у мелочи 8, у зданий 512"));
            let mut v = self.speed.unwrap_or(1.0);
            if named(ui.add(egui::Slider::new(&mut v, 0.1..=3.0).logarithmic(true).max_decimals(2).suffix("×").text(t!("скорость"))), t!("Скорость движения")).changed() { self.speed = Some(v) }
            if let Some(Ok(Info { levels: Some(v), .. })) = &self.info {
                ui.horizontal(|ui| {
                    ui.label(t!("Детали")).on_hover_text(t!("Уровни, встроенные в саму модель. В CK: LOD"));
                    for (i, t) in [t!("вблизи"), t!("средне"), t!("издали")].into_iter().enumerate() { ui.radio_value(&mut self.detail, i as u8, format!("{t} ({})", v[i])); }
                });
            }
            if self.floor { named(ui.add(egui::Slider::new(&mut self.level, -200.0..=200.0).text(t!("высота пола"))), t!("Высота пола")); }
            ui.separator();
            let mut power = self.wind[0] * 100.0;
            if named(ui.add(egui::Slider::new(&mut power, 0.0..=100.0).fixed_decimals(0).text(t!("ветер"))), t!("Сила ветра")).on_hover_text(t!("Качает деревья и траву. Как это считает сама игра, неизвестно: здесь примерно")).changed() { self.wind[0] = power / 100.0 }
            if self.wind[0] > 0.0 { named(ui.add(egui::Slider::new(&mut self.wind[1], 0.0..=360.0).fixed_decimals(0).suffix("°").text(t!("куда дует"))), t!("Направление ветра")); }
            ui.horizontal(|ui| {
                ui.weak(t!("Свет: Ctrl и мышь"));
                if self.sun_at.is_some() && ui.button(t!("Из-за плеча")).on_hover_text(t!("Обычный свет")).clicked() { self.sun_at = None }
            });
        }).response.on_hover_text(t!("Фон, пол, свет, ветер и скорость движения"));
    }
    /// Кадр камеры: взгляд из неё самой и ход времени.
    fn shot_ui(&mut self, ui: &mut Ui) {
        let Some(Ok(Info { way: Some(w), .. })) = &self.info else { return };
        let w = w.clone();
        ui.horizontal(|ui| {
            if ui.checkbox(&mut self.through, t!("Из самой камеры")).on_hover_text(t!("Камера стоит на своём пути и смотрит на человека в начале координат. Второго участника здесь нет: где он стоит, решает игра")).changed() {
                (self.time, self.play, self.cam) = (0.0, self.through && w.long > 0.0, None);
            }
            if !self.through || w.long <= 0.0 { return }
            if ui.button(if self.play { t!("Стоп") } else { t!("Пуск") }).clicked() { self.play = !self.play }
            if self.play {
                self.time = (self.time + ui.input(|i| i.stable_dt.min(0.1))) % w.long;
                ui.ctx().request_repaint();
            }
            let r = ui.add(egui::Slider::new(&mut self.time, 0.0..=w.long).fixed_decimals(2).suffix(t!(" с")));
            if r.dragged() { self.play = false }
            named(r, t!("Время кадра"));
        });
    }
    /// Фонемы и выражения лица ползунками.
    fn mimic_ui(&mut self, ui: &mut Ui) {
        let Some(Ok(i)) = &self.info else { return };
        if i.mimics.is_empty() { return }
        let (all, face) = (i.mimics.clone(), i.face);
        ui.horizontal(|ui| {
            if let Some(c) = face { if ui.button(t!("Голова")).on_hover_text(t!("Камера к лицу")).clicked() { self.cam = Some(c) } }
            if !self.mimic.is_empty() && ui.button(t!("Сбросить мимику")).clicked() { self.mimic.clear() }
        });
        egui::CollapsingHeader::new(tf!("Мимика: {}", all.len())).id_salt("mimic").show(ui, |ui| {
            egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| for (g, title) in [(0, t!("Звуки")), (1, t!("Выражения")), (2, t!("Глаза, брови, голова"))] {
                let v: Vec<&String> = all.iter().filter(|n| group(n) == g).collect();
                if v.is_empty() { continue }
                ui.weak(title);
                egui::Grid::new(("mimic", g)).num_columns(2).show(ui, |ui| for n in v {
                    let mut k = self.mimic.get(n.as_str()).copied().unwrap_or(0.0);
                    ui.label(n);
                    if named(ui.add(egui::Slider::new(&mut k, 0.0..=1.0)), n).changed() { if k == 0.0 { self.mimic.remove(n.as_str()); } else { self.mimic.insert(n.clone(), k); } }
                    ui.end_row();
                });
            });
        });
    }
    /// Список движений с поиском.
    fn pick_motion(&mut self, ui: &mut Ui, all: &[String], playing: Option<&str>) {
        let now = playing.unwrap_or(t!("без движения"));
        let mut chosen = None;
        let r = egui::ComboBox::from_id_salt("motion").width(200.0).height(320.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).selected_text(now).show_ui(ui, |ui| {
            named(ui.add(egui::TextEdit::singleline(&mut self.find).hint_text(tf!("поиск среди {}", all.len()))), t!("Поиск движения"));
            if ui.selectable_label(playing.is_none(), t!("без движения")).clicked() {
                chosen = Some(String::new());
            }
            let words = self.find.to_lowercase();
            let fit: Vec<&String> = all.iter().filter(|x| words.split_whitespace().all(|w| x.contains(w))).collect();
            let h = ui.text_style_height(&egui::TextStyle::Button) + 2.0 * ui.spacing().button_padding.y;
            egui::ScrollArea::vertical().max_height(260.0).show_rows(ui, h, fit.len(), |ui, rows| {
                ui.set_min_width(260.0);
                for x in &fit[rows] {
                    if ui.selectable_label(now == x.as_str(), x.as_str()).clicked() {
                        chosen = Some(x.to_string());
                    }
                }
            });
        });
        named(r.response, t!("Движение"));
        if let Some(c) = chosen {
            self.play = !c.is_empty();
            self.time = 0.0;
            self.motion = Some(c);
            egui::Popup::close_all(ui.ctx());
        }
    }
    fn poll(&mut self, ctx: &egui::Context) {
        let Some(w) = &self.worker else { return };
        while let Ok(o) = w.out.try_recv() {
            match o {
                Out::Off(e) => self.off = Some(e),
                Out::Model(id, r) if id == self.id => {
                    if let (Ok(i), None) = (&r, self.cam) {
                        self.cam = Some(i.home);
                    }
                    if let (Ok(i), true) = (&r, std::mem::take(&mut self.fresh)) {
                        self.play = i.live;
                    }
                    if let Ok(i) = &r {
                        self.solid = (i.solid.clone(), i.falls);
                    }
                    self.info = Some(r);
                    self.sent = None;
                }
                Out::Frame(id, l, r) if id == self.id => match r {
                    Ok(px) => {
                        self.blank = px.chunks_exact(4).all(|c| c == &px[..4]);
                        let img = egui::ColorImage::from_rgba_unmultiplied([l.size.0 as usize, l.size.1 as usize], &px);
                        match &mut self.image {
                            Some((k, t)) => {
                                *k = l;
                                t.set(img, Default::default());
                            }
                            None => self.image = Some((l, ctx.load_texture("preview", img, Default::default()))),
                        }
                    }
                    Err(e) => self.info = Some(Err(e)),
                },
                _ => {}
            }
        }
    }
}

impl Editor {
    /// Кто покажет движение: выбранный человеком NPC, если это существо того же вида, иначе раса с таким же графом поведения.
    fn stand_in(&self, graph: &str) -> Option<fk_core::actor::Actor> {
        // «Actors\Character\Behaviors\0_Master.hkx» → «meshes\actors\character».
        let up = |p: &str, n: usize| fk_model::assets::Assets::normal(p, "meshes").rsplitn(n + 1, '\\').nth(n).map(String::from);
        let home = up(graph, 2)?;
        let same = |a: &fk_core::actor::Actor| up(&a.skeleton, 2).as_ref() == Some(&home);
        if let Some(a) = self.preview.stand_in.and_then(|k| fk_core::actor::look(&self.s, k)).filter(same) { return Some(a) }
        let human = self.s.resolve("NordRace").ok();
        let races = self.s.rows.iter().filter(|r| r.alive && r.sig == *b"RACE").map(|r| r.key);
        human.into_iter().chain(races).filter(|k| up(&self.s.text_at(*k, "MaleSkeletalModel"), 2).as_ref() == Some(&home)).find_map(|k| fk_core::actor::race_look(&self.s, k, false))
    }
    /// Модели текущей записи; список обновляется после каждой правки.
    fn find_models(&mut self) {
        let of = self.preview.peek.or(self.current).map(|k| (k, self.s.revision));
        if let Some(t) = self.preview.trial.clone() {
            let p = &mut self.preview;
            if p.list.first().is_none_or(|l| l.1.path != t || p.of.is_some()) {
                (p.flat, p.of, p.pick, p.guest) = (None, None, 0, true);
                p.list = vec![(t!("Выбираемый файл").into(), Want { path: t, ..Default::default() })];
            }
            return;
        }
        if of == self.preview.of && !std::mem::take(&mut self.preview.guest) {
            return;
        }
        let same = of.map(|x| x.0) == self.preview.of.map(|x| x.0);
        let mut found = vec![];
        let mut plugin = 0;
        let grass = of.is_some_and(|x| self.s.sig_of(x.0) == Some(*b"GRAS"));
        if let Some((k, _)) = of {
            if let Some(c) = self.decoded(k) {
                plugin = c.2;
                if let Ok(d) = c.4.as_ref() {
                    models(&d.nodes, "", &mut found);
                }
            }
        }
        // У экрана загрузки своей модели нет: он показывает статику.
        if let Some(m) = of.filter(|x| self.s.sig_of(x.0) == Some(*b"LSCR")).and_then(|x| self.s.form_of(x.0, "LoadingScreenNIF")).map(|m| self.s.text_at(m, "Model")).filter(|m| !m.is_empty()) { found.insert(0, (t!("Модель экрана загрузки").into(), m, vec![])) }
        // Вода в модели берётся из поля «Тип воды», а без него — обычная вода игры.
        let own = of.and_then(|(k, _)| {
            let c = self.decoded(k)?;
            let f = match tree::find(&c.4.as_ref().as_ref().ok()?.nodes, "WaterType")?.val() { Some(Val::Form(f)) => *f, _ => return None };
            self.s.global(plugin, f)
        });
        let water = own.or_else(|| self.s.resolve("DefaultWater").ok()).and_then(|k| fk_core::water::water(&self.s, k)).map(std::sync::Arc::new);
        // NPC показывается целиком; отдельных моделей у него нет. У расы — два обычных представителя.
        let mut whole: Vec<(String, fk_core::actor::Actor)> = of.and_then(|x| fk_core::actor::look(&self.s, x.0)).map(|a| (t!("NPC целиком").to_string(), a)).into_iter().collect();
        if let Some((k, _)) = of.filter(|x| self.s.sig_of(x.0) == Some(*b"RACE")) {
            for (f, t) in [(false, t!("Раса: мужчина")), (true, t!("Раса: женщина"))] { whole.extend(fk_core::actor::race_look(&self.s, k, f).map(|a| (t.to_string(), a))) }
        }
        let mut event = None;
        if let Some((k, _)) = of.filter(|x| self.s.sig_of(x.0) == Some(*b"IDLE")) {
            let (graph, name) = (self.s.text_at(k, "FileName"), self.s.text_at(k, "AnimationEvent"));
            if !name.is_empty() {
                whole.extend(self.stand_in(&graph).map(|a| (tf!("Событие {name}"), a)));
                event = Some((graph, name));
            }
        }
        whole.retain(|x| !x.1.skeleton.is_empty());
        let whole = whole.into_iter().map(|(t, a)| (t, Want { path: a.skeleton.clone(), actor: Some(a.into()), event: event.clone(), ..Default::default() }));
        let dust = of.and_then(|x| self.s.dust(x.0)).map(std::sync::Arc::new);
        let camera = of.is_some_and(|x| self.s.sig_of(x.0) == Some(*b"CAMS"));
        let body = if camera { self.s.resolve("NordRace").ok().and_then(|k| fk_core::actor::race_look(&self.s, k, false)).filter(|a| !a.skeleton.is_empty()).map(std::sync::Arc::new) } else { None };
        let list: Vec<(String, Want)> = whole.chain(found.into_iter().map(|(label, path, swaps)| {
            let swaps = swaps.into_iter().filter_map(|(shape, f, index)| {
                let k = self.s.global(plugin, f)?;
                Some(Swap { shape, index, textures: fk_core::actor::textures(&self.s, k)? })
            }).collect();
            (label, Want { path, swaps, grass, camera, body: body.clone(), water: water.clone(), dust: dust.clone(), ..Default::default() })
        })).collect();
        let mut list = list;
        // Записи без модели, которым есть что показать.
        let sig = of.and_then(|x| self.s.sig_of(x.0)).unwrap_or_default();
        let mut flat = None;
        if let Some((k, _)) = of {
            if sig == *b"WATR" {
                let w = fk_core::water::water(&self.s, k).map(std::sync::Arc::new);
                list = vec![(t!("Вода").to_string(), Want { path: "water".into(), pool: true, water: w, ..Default::default() })];
            } else if let Some((_, _, _, _, dec, _)) = self.decoded(k).filter(|_| matches!(&sig, b"LENS" | b"SPGD" | b"TXST" | b"EFSH")) {
                if let Some((f, paths)) = dec.as_ref().as_ref().ok().and_then(|d| super::flat::read(sig, &d.nodes)) {
                    // Пустого списка картинок быть не должно: по нему просмотр узнаёт, что модели нет.
                    list = vec![(t!("Вид").to_string(), Want { path: format!("{}", self.s.form_id(k)), flat: if paths.is_empty() { vec![String::new()] } else { paths }, ..Default::default() })];
                    flat = Some(f);
                }
            }
        }
        let p = &mut self.preview;
        if p.sun == [0.0; 2] { p.sun = [0.28, 0.3] }
        p.flat = flat;
        p.of = of;
        p.pick = if same { p.pick.min(list.len().saturating_sub(1)) } else { 0 };
        p.list = list;
    }

    pub(super) fn preview_ui(&mut self, ui: &mut Ui) {
        if std::mem::take(&mut self.preview.want_scene) { self.choose_scene() }
        if std::mem::take(&mut self.preview.want_actor) { self.picker = Some(Picker::new(Target::StandIn, &[*b"NPC_"])) }
        self.find_models();
        self.preview.poll(ui.ctx());
        if self.preview.list.is_empty() {
            // Анимация показывается на существе, у которого есть такой граф; без него сказать об этом прямо.
            let idle = self.preview.of.is_some_and(|x| self.s.sig_of(x.0) == Some(*b"IDLE"));
            ui.centered_and_justified(|ui| ui.weak(if idle { t!("Нет события или нет расы с таким графом поведения") } else if self.current.is_some() { t!("У этой записи нет модели") } else { t!("Выберите запись, чтобы увидеть её модель") }));
            return;
        }
        let ctx = ui.ctx().clone();
        if self.preview.worker.is_none() && self.preview.off.is_none() {
            let start = self.preview.start.take().unwrap_or_else(|| real(self.data(), self.s.base.plugins.iter().map(|p| p.name.clone()).chain([self.s.active_name().to_string()]).collect()));
            self.preview.worker = Some(Worker::new(ctx, start));
        }
        let p = &mut self.preview;
        ui.horizontal(|ui| {
            if p.list.len() > 1 {
                let r = egui::ComboBox::from_id_salt("model").width(200.0).selected_text(&p.list[p.pick].0).show_ui(ui, |ui| {
                    for (i, m) in p.list.iter().enumerate() {
                        ui.selectable_value(&mut p.pick, i, &m.0).on_hover_text(&m.1.path);
                    }
                });
                named(r.response, t!("Модель"));
            }
            if ui.button("⟲").on_hover_text(t!("Показать модель целиком (двойной щелчок по картинке)")).clicked() {
                p.cam = p.info.as_ref().and_then(|i| i.as_ref().ok()).map(|i| i.home);
            }
            if ui.button(t!("Обновить")).on_hover_text(t!("Перечитать модель и текстуры с диска")).clicked() {
                p.again += 1;
            }
            if p.list[p.pick].1.flat.is_empty() { p.scene_menu(ui) }
            let w = &p.list[p.pick].1;
            if w.flat.is_empty() && !w.pool { ui.add(egui::Label::new(RichText::new(&w.path).weak()).truncate()).on_hover_text(&w.path); }
        });
        if p.asked.as_ref().is_some_and(|a| a.path != p.list[p.pick].1.path) {
            (p.motion, p.play, p.time, p.fall) = (None, false, 0.0, false);
            p.kicks = Default::default();
            p.mimic.clear();
            p.solid = Default::default();
        }
        if !p.solid.0.is_empty() {
            ui.horizontal(|ui| {
                ui.checkbox(&mut p.wires, t!("Столкновения")).on_hover_text(tf!("Каркас, по которому игра считает удары и опору: {}.\nЖёлтое может падать, синее закреплено.", p.solid.0));
                let r = ui.add_enabled(p.solid.1, egui::Checkbox::new(&mut p.fall, t!("Падение"))).on_hover_text(t!("Уронить на пол. Считает библиотека Rapier по формам и массам из модели: похоже на игру, но не точно так же.")).on_disabled_hover_text(t!("Все тела этой модели неподвижны"));
                if r.changed() {
                    (p.time, p.fresh) = (0.0, true);
                    p.kicks = Default::default();
                }
                // Толчок летит от камеры в середину картинки, как снаряд в окне CK.
                if p.fall && p.solid.1 {
                    let mut v = p.punch.unwrap_or(6.0);
                    let hit = ui.button(t!("Толкнуть")).on_hover_text(t!("Удар от камеры в то, что посередине картинки. Можно и пробелом. В CK: Applied Impulse")).clicked() || ui.ui_contains_pointer() && !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(egui::Key::Space));
                    if named(ui.add(egui::DragValue::new(&mut v).range(0.5..=60.0).speed(0.2).suffix(t!(" м/с"))), t!("Сила толчка")).changed() { p.punch = Some(v) }
                    if let (true, Some(c)) = (hit, p.cam) {
                        let eye = c.eye();
                        let way = std::array::from_fn(|i| c.target[i] - eye[i]);
                        Arc::make_mut(&mut p.kicks).push(Kick { time: p.time, from: eye, way, speed: v });
                        p.play = true;
                    }
                    if !p.kicks.is_empty() && ui.small_button(t!("Без толчков")).clicked() { p.kicks = Default::default() }
                }
            });
        }
        if p.list[p.pick].1.camera { p.shot_ui(ui) } else { p.motion_ui(ui) }
        p.mimic_ui(ui);
        let mut want = Want { again: p.again, motion: p.motion.clone(), wires: p.wires, fall: p.fall, level: p.detail, marks: p.marks.clone(), through: p.through && p.list[p.pick].1.camera, ..p.list[p.pick].1.clone() };
        if let (Some(a), false) = (&mut want.actor, p.mimic.is_empty()) {
            if let Some(f) = &mut std::sync::Arc::make_mut(a).sheet { f.mimic = p.mimic.iter().map(|(n, k)| (n.clone(), *k)).collect() }
        }
        if p.asked.as_ref() != Some(&want) {
            // Та же модель с другими текстурами остаётся в том же ракурсе.
            if p.asked.as_ref().is_none_or(|a| a.path != want.path) {
                p.cam = None;
                p.image = None;
                p.fresh = true;
                (p.detail, want.level) = (0, 0);
            }
            p.id += 1;
            // При смене одного движения модель остаётся прежней, и убирать её не нужно.
            // При смене мимики — тоже: иначе ползунки пропадали бы на каждом движении.
            if p.asked.as_ref().is_none_or(|a| Want { motion: want.motion.clone(), actor: want.actor.clone(), level: want.level, ..a.clone() } != want) {
                p.info = None;
            }
            p.sent = None;
            if let Some(w) = &p.worker {
                w.model(p.id, want.clone());
            }
            p.asked = Some(want);
        }

        if let Some(f) = p.flat.clone() {
            match (&p.off, p.info.clone()) {
                (Some(e), _) => { ui.weak(e.clone()); }
                (_, Some(Ok(i))) => { let paths = p.list[p.pick].1.flat.clone(); p.flat_ui(ui, &f, &i.flat, &paths) }
                (_, Some(Err(e))) => { ui.colored_label(ERR, e); }
                _ => { ui.weak(t!("Загружаю…")); }
            }
            return;
        }
        let foot = 24.0;
        let size = egui::vec2(ui.available_width(), (ui.available_height() - foot).max(40.0));
        let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, t!("Просмотр модели")));
        let r = r.on_hover_cursor(egui::CursorIcon::Grab);
        let c = p.back.unwrap_or([41, 43, 48]);
        ui.painter().rect_filled(rect, 3.0, egui::Color32::from_rgb(c[0], c[1], c[2]));
        let home = p.info.as_ref().and_then(|i| i.as_ref().ok()).map(|i| i.home);
        // Взгляд из камеры кадра мышью не вращают: им управляет время.
        if let (true, Some(Ok(Info { way: Some(w), home, .. }))) = (p.through, &p.info) { p.cam = Some(through(w, p.time, home)) }
        if let (Some(c), Some(home)) = (&mut p.cam, home) {
            if r.double_clicked() {
                *c = home;
            }
            let d = r.drag_delta();
            if r.dragged_by(egui::PointerButton::Primary) && ui.input(|i| i.modifiers.command) {
                // Свет поворачивается, модель стоит: «Hold Ctrl to Adjust Lighting».
                // Начинает с того же места, где стоит обычный свет: `Light::behind` для первого взгляда.
                let s = p.sun_at.get_or_insert([-0.404 - home.yaw, 0.862]);
                *s = [s[0] - d.x * 0.01, (s[1] - d.y * 0.01).clamp(-1.5, 1.5)];
            } else if r.dragged_by(egui::PointerButton::Primary) {
                c.turn(d.x * 0.01, d.y * 0.01);
            } else if r.dragged() {
                c.pan(d.x / rect.height(), d.y / rect.height());
            }
            if r.hovered() {
                let z = ui.input(|i| i.smooth_scroll_delta.y);
                if z != 0.0 {
                    c.zoom(z * 0.003, &home);
                }
            }
            let px = ui.ctx().pixels_per_point();
            // Ветер дует и без движения модели.
            if p.wind[0] > 0.0 {
                p.breeze += ui.input(|i| i.stable_dt.min(0.1));
                ui.ctx().request_repaint();
            }
            let time = if p.wind[0] > 0.0 && p.time == 0.0 { p.breeze } else { p.time };
            let l = Look { level: p.level, style: p.style, sun: p.sun_at, wind: [p.wind[0], p.wind[1].to_radians()], scene: p.scene.clone(), kicks: p.kicks.clone(), time, cam: *c, size: (((rect.width() * px) as u32).clamp(16, 4096), ((rect.height() * px) as u32).clamp(16, 4096)), back: p.back, floor: p.floor };
            if p.sent.as_ref() != Some(&l) {
                if let Some(w) = &p.worker {
                    w.look(p.id, l.clone());
                }
                p.sent = Some(l);
            }
        }
        let say = |ui: &Ui, t: &str, c| {
            let g = ui.painter().layout(t.into(), egui::FontId::proportional(13.0), c, rect.width() - 40.0);
            ui.painter().galley(rect.center() - g.size() / 2.0, g, c);
        };
        let gray = egui::Color32::from_gray(165);
        match (&p.off, &p.info) {
            (Some(e), _) => say(ui, e, gray),
            (_, Some(Err(e))) => say(ui, e, ERR),
            _ => match &p.image {
                Some((_, t)) => {
                    ui.painter().image(t.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                }
                None => say(ui, t!("Загружаю модель…"), gray),
            },
        }
        ui.horizontal(|ui| {
            if let Some(Ok(i)) = &p.info {
                ui.weak(tf!("{} · форм {} · треугольников {}", i.source, i.shapes, i.triangles));
                if p.blank && p.image.is_some() {
                    ui.colored_label(ACCENT, t!("модель не видна")).on_hover_text(t!("Файл прочитан, но в кадре только фон. Обычно это значит, что модель прозрачна, пока не запущено её движение (выберите его в списке, если он есть), или видна лишь с другой стороны: поверните её мышью."));
                }
                if !i.notes.is_empty() {
                    ui.colored_label(ACCENT, tf!("замечаний: {}", i.notes.len())).on_hover_text(i.notes.join("\n"));
                }
            } else {
                ui.weak(t!("мышь: вращать · правая кнопка: двигать · колесо: ближе и дальше"));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_model_field_is_found_with_its_textures() {
        use fk_core::plugin::Sub;
        use fk_core::tree::{decode_rec, Cx};
        let swap = |n: &str, f: u32, i: u32| [(n.len() as u32).to_le_bytes().to_vec(), n.as_bytes().to_vec(), f.to_le_bytes().to_vec(), i.to_le_bytes().to_vec()].concat();
        let subs = vec![
            Sub::new(b"EDID", b"Helm\0".to_vec()),
            Sub::new(b"MOD2", b"armor\\m.nif\0".to_vec()),
            Sub::new(b"MO2S", [2u32.to_le_bytes().to_vec(), swap("A", 0x800, 1), swap("B", 0x801, 0)].concat()),
            Sub::new(b"MOD4", b"Armor\\F.NIF\0".to_vec()),
        ];
        let d = decode_rec(schema().get(*b"ARMO").unwrap(), &subs, &Cx::plain());
        let mut v = vec![];
        models(&d.nodes, "", &mut v);
        assert_eq!(v.iter().map(|x| (x.0.as_str(), x.1.as_str(), x.2.len())).collect::<Vec<_>>(), [("Мужская модель (мир)", "armor\\m.nif", 2), ("Женская модель (мир)", "Armor\\F.NIF", 0)]);
        assert_eq!(v[0].2[0], ("A".into(), 0x800, 1));
    }
}
