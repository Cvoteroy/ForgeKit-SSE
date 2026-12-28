//! Карточки над полями записи: то, что в CK делают кнопки внутри её окна. Дальние модели статики, текстуры форм, текст магии, свет из
//! ячейки, набор ударов и числа, которые CK показывает рядом с полями.
use super::*;
use crate::files::MODEL;
use crate::jobs::{Job, Poll};
use fk_core::schema::Item;
use fk_core::tree::Node;
use fk_model::assets::Assets;
use fk_model::echo;
use fk_model::scene::{Material, Scene};

/// Форма модели: имя, номер и её собственная текстура.
type Shape = (String, String);
#[derive(Default)]
pub struct Cards {
    /// Формы моделей по полному пути; ошибка — почему их нет.
    shapes: HashMap<String, Option<Result<Vec<Shape>, String>>>,
    reading: Vec<(String, Job<Result<Vec<Shape>, String>>)>,
    /// Какой статике подобрать дальние модели, когда список файлов прочитается.
    far: Option<Key>,
    /// События атак из файлов поведения, по папке существа.
    blows: HashMap<String, Option<Result<Vec<String>, String>>>,
    hearing: Vec<(String, Job<Result<Vec<String>, String>>)>,
    /// Текст магии на одну версию записей.
    words: Option<((Key, u64), Vec<fk_core::wording::Phrase>)>,
    /// Поиск слоя столкновений: с каким слоем искомый сталкивается (да) или не сталкивается (нет).
    wish: std::collections::BTreeMap<Key, bool>,
    /// Что прозвучало последним: файл и с какими громкостью и частотой.
    pub(super) heard: Option<(String, String)>,
    /// Каким звуком пробуют помещение.
    pub(super) sample: Option<Key>,
}
/// Модели записи и список замен текстур у каждой: подпись, путь модели, поле замен.
fn dressed(nodes: &[Node], up: &str, out: &mut Vec<(String, String, String)>) {
    for (i, n) in nodes.iter().enumerate() {
        let path = if up.is_empty() { n.key.to_string() } else { format!("{up}.{}", n.key) };
        if let Some(tree::Val::Str(m)) = n.val().filter(|v| matches!(v, tree::Val::Str(m) if m.to_lowercase().ends_with(".nif"))) {
            // Замены стоят сразу за своей моделью, даже если их ещё нет.
            let next = nodes[i + 1..].iter().take(3).take_while(|x| !matches!(x.val(), Some(tree::Val::Str(_)))).find(|x| x.key.ends_with("Textures") && match &x.kind { tree::Kind::Array(..) => true, tree::Kind::Missing(Item::Sub { .. }) => true, _ => false });
            if let Some(x) = next { out.push((n.label.to_string(), m.clone(), if up.is_empty() { x.key.to_string() } else { format!("{up}.{}", x.key) })) }
        } else if matches!(n.kind, tree::Kind::Struct) {
            dressed(&n.children, &path, out);
        }
    }
}
/// Событие графа поведения, с которого начинается удар: у рас игры все атаки называются так.
fn blow(e: &str) -> bool {
    let l = e.to_lowercase();
    l.starts_with("attackstart") || l.starts_with("attackpowerstart") || l.starts_with("bashstart") || l.starts_with("bashpowerstart")
}
/// Урон в секунду: удар и сколько их в секунду. Скорость 1 — это один удар за время обычной анимации, поэтому число годится для сравнения.
fn per_second(damage: i64, speed: f64) -> f64 {
    damage as f64 * speed
}

impl Editor {
    pub(super) fn cards(&mut self, ui: &mut Ui, k: Key, sig: Sig) {
        match &sig {
            b"STAT" => self.far_card(ui, k),
            b"SPEL" | b"SCRL" | b"ENCH" | b"ALCH" | b"INGR" => self.words_card(ui, k),
            b"LGTM" => self.light_card(ui, k),
            b"IPDS" => {
                ui.horizontal(|ui| if ui.button(t!("Дополнить из набора…")).on_hover_text(t!("Добавить материалы, которых здесь нет, вместе с их ударами. Имеющиеся не меняются. В CK — Fill from default")).clicked() {
                    self.picker = Some(Picker::new(Target::Impacts(k), &[*b"IPDS"]));
                });
            }
            b"MUST" => {
                ui.horizontal(|ui| if ui.button(t!("Метки из файла .wav…")).on_hover_text(t!("Взять Cue Points из меток звукового файла. В CK — Import Metadata")).clicked() {
                    if let Some(f) = rfd::FileDialog::new().add_filter("wav", &["wav"]).pick_file() {
                        let r = std::fs::read(&f).map_err(anyhow::Error::from).and_then(|b| fk_model::sound::cues(&b)).and_then(|v| self.set_cues(k, &v));
                        self.done(r, |n| Some(if *n == 0 { t!("В этом файле меток нет").into() } else { tf!("Меток записано: {n}") }));
                    }
                });
            }
            b"RACE" => self.blows_card(ui, k),
            b"FSTS" => self.steps_card(ui, k),
            b"COLL" => self.layers_card(ui),
            b"SNDR" => { ui.horizontal_wrapped(|ui| self.play_buttons(ui, k, None)); }
            b"REVB" => self.reverb_card(ui, k),
            b"CLMT" => if let Some(n) = self.s.int_at(k, "Timing.MoonsPhaseLength") {
                let days = n & 0x3F;
                ui.weak(tf!("Полный круг лун: дней {}, по {days} на фазу", days * 8));
                self.chances_card(ui, k);
            },
            b"REGN" => self.chances_card(ui, k),
            b"WEAP" => {
                let (d, v) = (self.s.int_at(k, "Game.Damage").unwrap_or(0), self.number_at(k, "Data.Speed"));
                if d > 0 { ui.weak(tf!("Урон в секунду: {:.1}", per_second(d, v))).on_hover_text(t!("Урон, умноженный на скорость: для сравнения оружия между собой. Навыки, перки и крит не учтены")); }
            }
            _ => {}
        }
        self.swap_card(ui, k);
    }
    /// Шансы погод в сумме не 100: какой погоде сколько достанется, по записи уже не понять.
    fn chances_card(&mut self, ui: &mut Ui, k: Key) {
        for (path, v, global) in self.s.chances(k) {
            let sum: i64 = v.iter().sum();
            if global || sum == 100 { continue }
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(ACCENT, tf!("Шансы погод в сумме {sum}, а не 100"));
                if sum > 0 && ui.button(t!("Довести до 100")).on_hover_text(t!("Доли погод останутся прежними")).clicked() {
                    let ops: Vec<EOp> = fk_core::sky::to_hundred(&v).into_iter().enumerate().map(|(i, n)| EOp::Set(format!("{path}[{i}].Chance"), EVal::Val(tree::Val::Int(n)))).collect();
                    let r = self.s.edit(k, &ops);
                    self.done(r, |_| None);
                }
            });
        }
    }
    /// «Play», «Stop» и строка «Auditioning» окна Sound Descriptor.
    fn play_buttons(&mut self, ui: &mut Ui, k: Key, room: Option<echo::Room>) {
        let tip = t!("Как в игре: случайный файл записи, её громкость, частота и их разброс, петля. Громкость категории и расстояние не учтены");
        if ui.button(t!("Проиграть")).on_hover_text(tip).clicked() { self.audition(k, room) }
        let now = self.audio().now();
        if ui.add_enabled(now.what.is_some(), egui::Button::new(t!("Стоп"))).clicked() { self.audio().stop() }
        if let Some(e) = &now.error { ui.colored_label(ERR, e); }
        if let Some((file, note)) = self.cards.heard.as_ref().filter(|h| now.what.as_ref() == Some(&h.0)) {
            ui.weak(tf!("{:.1} из {:.1} с", now.at, now.len));
            ui.label(file.rsplit('\\').next().unwrap_or(file));
            if !note.is_empty() { ui.weak(note); }
        }
    }
    /// Помещение записи REVB в секундах, герцах и децибелах. «Reflect Delay» подписан в xEdit «scaled»; множитель неизвестен,
    /// поэтому берётся как есть, в миллисекундах [П].
    pub fn room(&self, k: Key) -> echo::Room {
        let v = |p: &str| self.number_at(k, &format!("Data.{p}")) as f32;
        echo::Room {
            decay: v("DecayTimeMs") / 1000.0, high: v("DecayHFRatio"), hf: v("HFReferenceHz").max(20.0), room: v("RoomFilter"), room_hf: v("RoomHFFilter"),
            early: v("Reflections"), early_at: v("ReflectDelayMsScaled") / 1000.0, late: v("ReverbAmp"), late_at: v("ReverbDelayMs") / 1000.0, diffusion: v("Diffusion") / 100.0, density: v("Density") / 100.0,
        }
    }
    /// «Presets», «Test» и «Play» окна Reverb Settings.
    fn reverb_card(&mut self, ui: &mut Ui, k: Key) {
        ui.horizontal_wrapped(|ui| {
            let mut take = None;
            ui.menu_button(t!("Готовое помещение"), |ui| egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| for p in echo::presets() {
                if ui.button(p.0).clicked() { take = Some(p); ui.close() }
            })).response.on_hover_text(t!("Записать числа готового помещения: пещера, зал, ванная и другие"));
            if let Some(p) = take { let r = self.take_preset(k, &p); self.done(r, |_| None); }
            if ui.button(t!("Щелчок")).on_hover_text(t!("Короткий щелчок в этом помещении: так лучше всего слышны отзвуки. Алгоритм свой, в игре звучит похоже, но не точь-в-точь")).clicked() { let r = self.room(k); self.clap(r) }
            let name = self.cards.sample.map_or(t!("Звук…").to_string(), |x| self.s.describe(x));
            if ui.button(name).on_hover_text(t!("Каким звуком пробовать помещение")).clicked() { self.picker = Some(Picker::new(Target::Sample, &[*b"SNDR", *b"SOUN"])) }
            match self.cards.sample.filter(|x| self.s.exists(*x)) {
                Some(x) => { let r = self.room(k); self.play_buttons(ui, x, Some(r)) }
                None => { let on = self.audio().now().what.is_some(); if ui.add_enabled(on, egui::Button::new(t!("Стоп"))).clicked() { self.audio().stop() } }
            }
        });
    }
    pub fn take_preset(&mut self, k: Key, p: &echo::Preset) -> anyhow::Result<()> {
        const AT: [&str; 11] = ["DecayTimeMs", "HFReferenceHz", "RoomFilter", "RoomHFFilter", "Reflections", "ReverbAmp", "DecayHFRatio", "ReflectDelayMsScaled", "ReverbDelayMs", "Diffusion", "Density"];
        let ops: Vec<EOp> = AT.iter().zip(p.1).map(|(n, v)| EOp::Set(format!("Data.{n}"), EVal::Val(if *n == "DecayHFRatio" { tree::Val::Div(v as f64 / 100.0) } else { tree::Val::Int(v) }))).collect();
        self.s.edit(k, &ops)
    }
    pub(super) fn number_at(&self, k: Key, path: &str) -> f64 {
        let v = self.s.decode_winner(k).ok().and_then(|(_, d)| tree::find(&d.nodes, path).and_then(|n| n.val().cloned()));
        match v { Some(tree::Val::F32(f)) => f as f64, Some(tree::Val::Div(f)) => f, Some(tree::Val::Int(i)) => i as f64, _ => 0.0 }
    }
    /// Заменить метки времени дорожки этими. Без меток запись не меняется.
    pub fn set_cues(&mut self, k: Key, v: &[f32]) -> anyhow::Result<usize> {
        if v.is_empty() { return Ok(0) }
        let has = self.s.decode_winner(k).is_ok_and(|(_, d)| tree::find(&d.nodes, "CuePoints").is_some_and(|n| matches!(n.kind, tree::Kind::Array(..))));
        let mut ops = if has { vec![EOp::Remove("CuePoints".into())] } else { vec![] };
        for (i, t) in v.iter().enumerate() { ops.extend([EOp::Add("CuePoints".into()), EOp::Set(format!("CuePoints[{i}]"), EVal::Val(tree::Val::F32(*t)))]) }
        self.s.edit(k, &ops)?;
        Ok(v.len())
    }
    /// «Update Events» и «Display Event Data» из окна атак CK: какие атаки умеет граф поведения, а расе они не заданы.
    fn blows_card(&mut self, ui: &mut Ui, k: Key) {
        let graph = Assets::normal(&self.s.text_at(k, "MaleBehaviorGraph.Model"), "meshes");
        let Some(dir) = graph.rsplit_once('\\').map(|x| x.0.to_string()).filter(|d| d.len() > 7) else { return };
        let mut add = None;
        egui::CollapsingHeader::new(t!("Атаки из графа поведения")).id_salt("blows").show(ui, |ui| match self.cards.blows.get(&dir) {
            None => {
                let (d, get) = (dir.clone(), self.game_files());
                self.cards.blows.insert(dir.clone(), None);
                self.cards.hearing.push((dir.clone(), Job::spawn(&self.work.ctx, move || {
                    let a = get();
                    let a = a.get().unwrap();
                    let files: Vec<String> = a.list(&format!("{d}\\"), ".hkx").into_iter().filter(|f| f.contains("behavior")).collect();
                    if files.is_empty() { return Err(t!("файлов поведения этого существа нет").into()) }
                    let mut v: Vec<String> = files.iter().filter_map(|f| fk_model::hkx::Hkx::read(&a.read(f).ok()??).ok()).flat_map(|h| h.events).filter(|e| blow(e)).collect();
                    v.sort_by_key(|e| e.to_lowercase());
                    v.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
                    Ok(v)
                })));
            }
            Some(None) => { ui.spinner(); }
            Some(Some(Err(e))) => { ui.weak(e); }
            Some(Some(Ok(v))) => {
                let have: Vec<String> = self.s.decode_winner(k).ok().and_then(|(_, d)| tree::find(&d.nodes, "Attacks").map(|n| n.children.iter().filter_map(|c| match tree::find(&c.children, "AttackEvent").and_then(|n| n.val()) { Some(tree::Val::Str(t)) => Some(t.to_lowercase()), _ => None }).collect())).unwrap_or_default();
                let free: Vec<&String> = v.iter().filter(|e| !have.contains(&e.to_lowercase())).collect();
                ui.weak(tf!("В графе атак: {}, из них у расы заданы {}", v.len(), v.len() - free.len()));
                // Событие, которого граф не знает, удара не даст.
                for h in have.iter().filter(|h| !v.iter().any(|e| e.eq_ignore_ascii_case(h))) { ui.colored_label(ACCENT, tf!("«{h}» в графе нет: такой удар не начнётся")); }
                ui.horizontal_wrapped(|ui| for e in free { if ui.small_button(format!("+ {e}")).on_hover_text(t!("Добавить расе эту атаку")).clicked() { add = Some(e.clone()) } });
            }
        });
        if let Some(e) = add {
            let r = self.s.add_attack(k, &e);
            self.done(r, |_| Some(tf!("Атака добавлена: {e}")));
        }
    }
    /// «Collision Layer Search» из CK: какие слои сталкиваются с одними и не сталкиваются с другими.
    fn layers_card(&mut self, ui: &mut Ui) {
        let mut go = None;
        egui::CollapsingHeader::new(t!("Найти слой по столкновениям")).id_salt("layer search").show(ui, |ui| {
            let mut all: Vec<(Key, String)> = self.s.rows.iter().filter(|r| r.alive && r.sig == *b"COLL").map(|r| (r.key, r.edid.to_string())).collect();
            all.sort_by_key(|x| x.1.to_lowercase());
            let wish = &mut self.cards.wish;
            wish.retain(|k, _| all.iter().any(|a| a.0 == *k));
            ui.horizontal(|ui| {
                ui.weak(t!("Искомый слой сталкивается с отмеченными «да» и не сталкивается с отмеченными «нет»"));
                if ui.add_enabled(!wish.is_empty(), egui::Button::new(t!("Сбросить"))).clicked() { wish.clear() }
            });
            egui::ScrollArea::vertical().id_salt("layer wishes").max_height(200.0).show_rows(ui, 20.0, all.len(), |ui, r| for (k, n) in &all[r] {
                ui.horizontal(|ui| {
                    for (want, t) in [(true, t!("да")), (false, t!("нет"))] {
                        let on = wish.get(k) == Some(&want);
                        if named(ui.selectable_label(on, t), &format!("{n}: {t}")).clicked() { if on { wish.remove(k); } else { wish.insert(*k, want); } }
                    }
                    ui.label(n);
                });
            });
            if wish.is_empty() { return }
            let hits: Vec<&(Key, String)> = all.iter().filter(|(k, _)| { let v = self.s.forms_at(*k, "CollidesWith"); wish.iter().all(|(w, yes)| v.contains(w) == *yes) }).collect();
            ui.strong(tf!("Подходят: {}", hits.len()));
            ui.horizontal_wrapped(|ui| for (k, n) in hits { if ui.link(n).clicked() { go = Some(*k) } });
        });
        if let Some(k) = go { self.goto(k) }
    }
    /// Окно «Footstep Set» из CK: у каждого вида движения свои шаги.
    fn steps_card(&mut self, ui: &mut Ui, k: Key) {
        let was = self.s.paces(k);
        let (mut v, mut add, mut go) = (was.clone(), None, None);
        egui::CollapsingHeader::new(t!("Шаги по видам движения")).id_salt("steps").default_open(true).show(ui, |ui| for way in 0..fk_core::steps::WAYS {
            let title = fk_core::steps::way_title(way);
            ui.horizontal(|ui| {
                ui.strong(tf!("{title}: {}", was[way].len()));
                if named(ui.small_button("+"), &tf!("Добавить шаг: {title}")).on_hover_text(t!("Добавить шаг")).clicked() { add = Some(way) }
            });
            for (i, f) in was[way].iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.add_space(16.0);
                    let name = f.and_then(|f| self.s.row(f)).map_or(t!("— не задано —").to_string(), |r| r.edid.to_string());
                    if ui.link(name).clicked() { go = *f }
                    if named(ui.small_button("✕"), &tf!("Убрать шаг: {title} {}", i + 1)).on_hover_text(t!("Удалить")).clicked() { v[way].remove(i); }
                });
            }
        });
        if v != was { let r = self.s.set_steps(k, &v); self.done(r, |_| None); }
        if let Some(w) = add { self.picker = Some(Picker::new(Target::Step(k, w), &[*b"FSTP"])) }
        if let Some(f) = go { self.goto(f) }
    }
    /// «Distant LOD Meshes» из CK: подобрать по имени или повторить одну на все уровни.
    fn far_card(&mut self, ui: &mut Ui, k: Key) {
        let far = self.s.far_of(k);
        let (mut find, mut same) = (false, false);
        ui.horizontal_wrapped(|ui| {
            ui.label(t!("Дальние модели:"));
            let n = far.iter().filter(|f| !f.is_empty()).count();
            if n == 0 { ui.weak(t!("нет, издалека статики не видно")); } else { ui.weak(tf!("уровней {n} из 4")); }
            find = ui.add_enabled(self.cards.far.is_none(), egui::Button::new(t!("Подобрать"))).on_hover_text(t!("По имени: «Имя_LOD_0.nif», «Имя_LOD_1.nif» или «Имя_LOD.nif» в папке meshes\\lod. В CK — Auto-populate")).clicked();
            same = ui.add_enabled(!far[0].is_empty(), egui::Button::new(t!("Нулевую — на все"))).on_hover_text(t!("Та же модель на уровнях 1 и 2. В CK — Propagate L0")).clicked();
            if self.cards.far == Some(k) { ui.spinner(); }
        });
        if same {
            let r = self.s.set_far(k, &[far[0].clone(), far[0].clone(), far[0].clone(), far[3].clone()]);
            self.done(r, |_| None);
        }
        if find {
            self.cards.far = Some(k);
            self.list_files(MODEL);
        }
    }
    /// Что прочитает игрок.
    fn words_card(&mut self, ui: &mut Ui, k: Key) {
        let at = (k, self.s.revision);
        if self.cards.words.as_ref().is_none_or(|w| w.0 != at) { self.cards.words = Some((at, self.s.wording(k))) }
        let v = &self.cards.words.as_ref().unwrap().1;
        if v.is_empty() { return }
        let mut go = None;
        egui::CollapsingHeader::new(t!("Как это прочитает игрок")).id_salt("wording").default_open(true).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for p in v {
                    let name = self.s.row(p.effect).map(|r| r.edid.to_string()).unwrap_or_default();
                    let (t, dim, why) = if p.hidden { (tf!("[{name}: скрыт]"), true, t!("У эффекта стоит «Скрыт в интерфейсе»")) } else if p.text.is_empty() { (tf!("[{name}: без описания]"), true, t!("У эффекта нет описания: игрок о нём не узнает")) } else { (p.text.clone(), false, "") };
                    let r = ui.add(egui::Label::new(if dim { RichText::new(t).weak() } else { RichText::new(t) }).sense(egui::Sense::click()));
                    if r.on_hover_text(format!("{name}{}{why}", if why.is_empty() { "" } else { "\n" })).clicked() { go = Some(p.effect) }
                }
            });
        });
        if let Some(e) = go { self.goto(e) }
    }
    fn light_card(&mut self, ui: &mut Ui, k: Key) {
        let mut six = false;
        ui.horizontal_wrapped(|ui| {
            if ui.button(t!("Взять свет из ячейки…")).on_hover_text(t!("Цвета, туман и рассеянный свет по сторонам. В CK — Get values from cell")).clicked() { self.picker = Some(Picker::new(Target::Light(k), &[*b"CELL"])) }
            six = ui.button(t!("Стороны — из рассеянного света")).on_hover_text(t!("Все шесть сторон станут одного цвета с рассеянным светом. В CK — Set From Ambient")).clicked();
        });
        if six { let r = self.s.light_sides(k); self.done(r, |_| None); }
    }
    /// «Model Data» из CK: формы модели и чем заменены их текстуры.
    fn swap_card(&mut self, ui: &mut Ui, k: Key) {
        let mut all = vec![];
        let Some(c) = self.decoded(k) else { return };
        if let Ok(d) = c.4.as_ref() { dressed(&d.nodes, "", &mut all) }
        if all.is_empty() { return }
        let (mut pick, mut drop, mut go) = (None, None, None);
        egui::CollapsingHeader::new(t!("Текстуры форм модели")).id_salt("swaps").show(ui, |ui| for (label, model, list) in &all {
            if all.len() > 1 { ui.strong(label); }
            let full = MODEL.full(model);
            match self.cards.shapes.get(&full) {
                None => {
                    let (p, get) = (full.clone(), self.game_files());
                    self.cards.shapes.insert(full.clone(), None);
                    self.cards.reading.push((full, Job::spawn(&self.work.ctx, move || {
                        let a = get();
                        let b = a.get().unwrap().read(&p).map_err(|e| format!("{e:#}"))?.ok_or_else(|| t!("файла модели нет").to_string())?;
                        let n = fk_model::nif::Nif::read(&b).map_err(|e| format!("{e:#}"))?;
                        Ok(Scene::new(&n).meshes.iter().map(|m| (m.name.clone(), if let Material::Lighting { textures, .. } = &m.material { textures.first().cloned().unwrap_or_default() } else { String::new() })).collect())
                    })));
                }
                Some(None) => { ui.spinner(); }
                Some(Some(Err(e))) => { ui.colored_label(ERR, e); }
                Some(Some(Ok(v))) => {
                    let now = self.s.swaps(k, list);
                    egui::Grid::new(("swaps", list)).num_columns(3).striped(true).show(ui, |ui| for (i, (name, own)) in v.iter().enumerate() {
                        ui.label(if name.is_empty() { t!("без имени") } else { name.as_str() }).on_hover_text(own);
                        // Номер решает, только когда имён в модели несколько: в старых записях он бывает прежним.
                        let twins = v.iter().filter(|x| x.0.eq_ignore_ascii_case(name)).count() > 1;
                        let set = now.iter().find(|s| s.0.eq_ignore_ascii_case(name) && (!twins || s.1 == i as i64)).and_then(|s| s.2);
                        let t = set.and_then(|t| self.s.row(t)).map_or(t!("свои").to_string(), |r| r.edid.to_string());
                        if named(ui.button(t), &tf!("Текстуры формы {name}")).on_hover_text(t!("Выбрать другой набор текстур для этой формы")).clicked() { pick = Some((list.clone(), name.clone(), i as i64)) }
                        if let Some(t) = set {
                            ui.horizontal(|ui| {
                                if ui.small_button("→").on_hover_text(t!("Перейти к записи")).clicked() { go = Some(t) }
                                if ui.small_button("⊘").on_hover_text(t!("Вернуть собственные текстуры модели")).clicked() { drop = Some((list.clone(), name.clone(), i as i64)) }
                            });
                        }
                        ui.end_row();
                    });
                    // Замена для формы, которой в модели уже нет, игрой не используется.
                    for s in now.iter().filter(|s| !v.iter().any(|x| x.0.eq_ignore_ascii_case(&s.0))) { ui.colored_label(ACCENT, tf!("Формы «{}» в модели нет", s.0)); }
                }
            }
        });
        if let Some((l, n, i)) = pick { self.picker = Some(Picker::new(Target::Swap(k, l, n, i), &[*b"TXST"])) }
        if let Some((l, n, i)) = drop { let r = self.s.set_swap(k, &l, &n, i, None); self.done(r, |_| None); }
        if let Some(t) = go { self.goto(t) }
    }
    /// Каждый кадр: забрать прочитанное.
    pub(super) fn cards_tick(&mut self) {
        for (p, j) in std::mem::take(&mut self.cards.reading) {
            let r = match j.poll() {
                Poll::Wait => { self.cards.reading.push((p, j)); continue }
                Poll::Ready(r) => r,
                Poll::Dead => Err(t!("модель не читается, подробности в crash.log").into()),
            };
            self.cards.shapes.insert(p, Some(r));
        }
        for (p, j) in std::mem::take(&mut self.cards.hearing) {
            let r = match j.poll() {
                Poll::Wait => { self.cards.hearing.push((p, j)); continue }
                Poll::Ready(r) => r,
                Poll::Dead => Err(t!("файлы поведения не читаются, подробности в crash.log").into()),
            };
            self.cards.blows.insert(p, Some(r));
        }
        let Some(k) = self.cards.far else { return };
        let Some(files) = self.files.listed(MODEL) else { self.list_files(MODEL); return };
        self.cards.far = None;
        let lods: Vec<String> = files.iter().filter(|f| f.contains("lod")).cloned().collect();
        let far = fk_model::lodgen::guess_far(&self.s.text_at(k, "Model"), &lods);
        if far.iter().all(|f| f.is_empty()) {
            self.say(t!("Дальних моделей с таким именем нет. Их можно выбрать вручную в разделе «Дальние модели»"), true);
            return;
        }
        let r = self.s.set_far(k, &far);
        self.done(r, |_| Some(tf!("Дальние модели подобраны: {}", far.iter().filter(|f| !f.is_empty()).count())));
    }
    /// Файлы на диске изменились: формы моделей прочитать заново.
    pub(super) fn cards_forget(&mut self) {
        self.cards.shapes.clear();
        self.cards.blows.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fk_core::plugin::Sub;
    use fk_core::tree::{decode_rec, Cx};
    #[test]
    fn only_the_start_of_a_blow_is_offered() {
        let v = ["attackStart_Bite", "AttackPowerStartInPlace", "bashStart", "attackStop", "HitFrame", "blockStart"];
        assert_eq!(v.iter().filter(|e| blow(e)).count(), 3);
    }
    #[test]
    fn every_model_knows_its_list_of_textures() {
        let subs = vec![Sub::new(b"EDID", b"Helm\0".to_vec()), Sub::new(b"MOD2", b"m.nif\0".to_vec()), Sub::new(b"MOD4", b"f.nif\0".to_vec())];
        let d = decode_rec(schema().get(*b"ARMO").unwrap(), &subs, &Cx::plain());
        let mut v = vec![];
        dressed(&d.nodes, "", &mut v);
        assert_eq!(v.iter().map(|x| (x.1.as_str(), x.2.as_str())).collect::<Vec<_>>(), [("m.nif", "MaleTextures"), ("f.nif", "FemaleTextures")]);
    }
}
