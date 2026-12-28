//! «Собрать в одну статику»: выбранные неподвижные предметы становятся одной моделью и одним объектом.
use super::*;
use crate::jobs::{Job, Poll};
use fk_core::place::{angles, matrix};
use fk_core::pile::{Body, NAV_BOX, NAV_GROUND, NAV_SKIP, OBSTACLE};
use fk_core::world::Spot;
use fk_core::plugin::write_atomic;
use fk_model::assets::Assets;
use fk_model::nif::graft::{join, solid, split, unfit, Part};
use fk_model::nif::{raw::Raw, Nif, Transform};
use fk_model::scene::Scene;
use std::path::{Path, PathBuf};

/// Что годится: модели по объектам, и кто не подошёл с причиной.
#[derive(Default)]
pub struct Sorted {
    good: Vec<(Key, Arc<Raw>)>,
    pub bad: Vec<(Key, String)>,
}
pub struct Pile {
    pub name: String,
    looking: Option<Job<Sorted>>,
    pub got: Option<Sorted>,
    /// Чем сборка считается для навмеша и огибают ли её NPC.
    pub nav: u32,
    pub obstacle: bool,
}
/// Одна часть будущей модели: основа, её модель и место относительно сборки.
type Bit = (Key, Arc<Raw>, Transform);
/// Собрать модель и, если у частей есть дальние, — дальние тоже. Возвращает запись, созданные файлы и чего в дальние не вошло.
fn build(s: &Session, a: &Assets, data: &Path, plugin: &str, name: &str, bits: &[Bit]) -> anyhow::Result<(Body, Vec<PathBuf>, Vec<String>)> {
    let part = |b: &Key, m: &Arc<Raw>, t: &Transform| (s.stable(*b), m.clone(), *t);
    let glue = |v: &[(String, Arc<Raw>, Transform)], name: &str| -> anyhow::Result<Vec<u8>> {
        Ok(join(name, &v.iter().map(|(n, m, t)| Part { model: m, name: n.clone(), at: *t }).collect::<Vec<_>>())?.write())
    };
    let near = glue(&bits.iter().map(|(b, m, t)| part(b, m, t)).collect::<Vec<_>>(), name)?;
    let mut body = Body { bounds: bounds(&near)?, ..Default::default() };
    let (mut files, mut lost, mut seen): (Vec<PathBuf>, Vec<String>, HashMap<String, Option<Arc<Raw>>>) = Default::default();
    let mut put = |b: &[u8], name: &str| -> anyhow::Result<String> {
        let (file, model) = free_path(data, "scol", plugin, name);
        std::fs::create_dir_all(file.parent().unwrap())?;
        write_atomic(&file, b)?;
        files.push(file);
        Ok(model)
    };
    let r = (|| -> anyhow::Result<()> {
        body.model = put(&near, name)?;
        let far: Vec<[String; 4]> = bits.iter().map(|b| s.far_of(b.0)).collect();
        for level in 0..4 {
            // Соседние уровни часто указывают на одни и те же файлы: второй раз их не складываем.
            if let Some(same) = (0..level).find(|l| far.iter().all(|f| f[*l] == f[level])) { body.far[level] = body.far[same].clone(); continue }
            let mut v = vec![];
            for ((b, _, t), f) in bits.iter().zip(&far).filter(|x| !x.1[level].is_empty()) {
                let m = seen.entry(f[level].to_lowercase()).or_insert_with(|| {
                    let r = a.read(&Assets::normal(&f[level], "meshes")).ok().flatten().and_then(|b| Raw::read(&b).ok()).filter(|r| unfit(r).is_none());
                    if r.is_none() { lost.push(f[level].clone()) }
                    r.map(Arc::new)
                });
                if let Some(m) = m { v.push(part(b, m, t)) }
            }
            // Файлы двух форматов в одну модель не идут: остаётся тот, которого больше.
            let new = v.iter().filter(|x| x.1.bs == 100).count() * 2 >= v.len();
            v.retain(|x| { let ok = (x.1.bs == 100) == new; if !ok { lost.push(x.0.clone()) } ok });
            if !v.is_empty() { body.far[level] = put(&glue(&v, name)?, &format!("{name}_lod_{level}"))? }
        }
        Ok(())
    })();
    if let Err(e) = r { files.iter().for_each(|f| drop(std::fs::remove_file(f))); return Err(e) }
    lost.sort();
    lost.dedup();
    Ok((body, files, lost))
}
/// Хвост сообщения о дальних моделях.
fn told(body: &Body, lost: &[String]) -> String {
    let n = body.far.iter().filter(|f| !f.is_empty()).count();
    let mut t = if n > 0 { tf!(", уровней для дали: {n}") } else { String::new() };
    if !lost.is_empty() { t += &tf!(". В дальние не вошло: {}", lost.join(", ")) }
    t
}
/// Прочитать модели и отобрать те, что можно сложить без потерь.
fn sort(s: &fk_core::session::Snapshot, a: &Assets, keys: &[Key]) -> Sorted {
    let mut seen: HashMap<String, Result<Arc<Raw>, String>> = HashMap::new();
    let mut out = Sorted::default();
    for k in keys {
        if let Some(why) = s.unpilable(*k) { out.bad.push((*k, why)); continue }
        let p = s.placed(*k).unwrap();
        let path = Assets::normal(&s.look(p.base.unwrap()).path, "meshes");
        let m = seen.entry(path.clone()).or_insert_with(|| {
            let b = a.read(&path).map_err(|e| format!("{e:#}"))?.ok_or_else(|| tf!("нет файла модели {path}"))?;
            let r = Raw::read(&b).map_err(|e| format!("{e:#}"))?;
            unfit(&r).map_or(Ok(Arc::new(r)), Err)
        });
        match m {
            // Тело столкновений игра с размером узла не сопоставляет: проверить это без игры нельзя.
            Ok(m) if p.spot.scale != 1.0 && solid(m) => out.bad.push((*k, t!("размер не 1, а у модели есть столкновения").into())),
            Ok(m) => out.good.push((*k, m.clone())),
            Err(e) => out.bad.push((*k, e.clone())),
        }
    }
    // В одну модель идут файлы одного формата; остаётся тот, которого больше.
    let new = out.good.iter().filter(|g| g.1.bs == 100).count() * 2 >= out.good.len();
    let (good, other): (Vec<_>, Vec<_>) = out.good.into_iter().partition(|g| (g.1.bs == 100) == new);
    out.good = good;
    out.bad.extend(other.into_iter().map(|g| (g.0, t!("модель другого формата, чем у большинства").into())));
    out
}
/// Свободное имя файла: чужая или прежняя модель не затирается.
fn free_path(data: &Path, folder: &str, plugin: &str, name: &str) -> (PathBuf, String) {
    let dir = ["meshes", folder, plugin].iter().fold(data.to_path_buf(), |p, x| env::subdir(&p, x));
    (1..).map(|i| if i == 1 { format!("{name}.nif") } else { format!("{name}_{i}.nif") }).map(|f| (dir.join(&f), format!("{folder}\\{plugin}\\{f}"))).find(|x| !x.0.exists()).unwrap()
}
/// Границы модели по её формам.
fn bounds(b: &[u8]) -> anyhow::Result<[[f32; 3]; 2]> {
    let s = Scene::new(&Nif::read(b)?);
    let mut v = [[f32::MAX; 3], [f32::MIN; 3]];
    for m in s.meshes.iter().filter(|m| !m.at.wire) {
        for p in &m.verts.pos {
            let p = m.world.point(*p);
            for i in 0..3 { (v[0][i], v[1][i]) = (v[0][i].min(p[i]), v[1][i].max(p[i])) }
        }
    }
    anyhow::ensure!(v[0][0] <= v[1][0], t!("в модели нет ни одной формы"));
    Ok(v)
}

impl Editor {
    pub(super) fn open_pile(&mut self) {
        let (keys, s, data) = (self.world.picked.clone(), self.s.share(), self.data());
        let names: Vec<String> = self.s.base.plugins.iter().map(|p| p.name.clone()).collect();
        let base = keys.last().and_then(|k| self.s.placed(*k)?.base).and_then(|b| self.s.row(b)).map_or(String::new(), |r| r.edid.to_string());
        let name = (1..).map(|i| format!("{base}Pile{i:02}")).find(|n| self.s.resolve(n).is_err()).unwrap();
        self.pile = Some(Pile { name, got: None, nav: 0, obstacle: false, looking: Some(Job::spawn(&self.work.ctx, move || sort(&s, &Assets::open(&data, &names), &keys))) });
    }
    pub(super) fn pile_window(&mut self, ctx: &egui::Context) {
        let Some(mut p) = self.pile.take() else { return };
        if let Some(j) = p.looking.take() {
            match j.poll() {
                Poll::Ready(v) => p.got = Some(v),
                Poll::Wait => p.looking = Some(j),
                Poll::Dead => return self.say(t!("Чтение моделей прервалось, подробности в crash.log"), true),
            }
        }
        let (mut open, mut go) = (true, false);
        crate::windows::window(ctx, t!("Собрать в одну статику"), egui::Id::unique("pile"), &mut open).collapsible(false).resizable(false).default_width(480.0).default_pos(ctx.content_rect().center() - egui::vec2(240.0, 200.0)).show(ctx, |ui| {
            let Some(got) = &p.got else { ui.horizontal(|ui| { ui.spinner(); ui.label(t!("Читаю модели…")); }); return };
            ui.label(tf!("Подходит объектов: {}", got.good.len()));
            if !got.bad.is_empty() {
                ui.colored_label(ACCENT, tf!("Не подходит: {}. Они останутся на месте", got.bad.len()));
                egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| for (k, why) in &got.bad { ui.label(format!("{}: {why}", self.s.placed(*k).and_then(|p| p.base).map_or_else(|| self.s.describe_nested(*k), |b| self.s.describe(b)))); });
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("EditorID:");
                named(ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(260.0)), t!("EditorID новой статики"));
            });
            ui.horizontal(|ui| {
                ui.label(t!("Для навмеша:"));
                let kinds = [(0, t!("свои столкновения")), (NAV_BOX, t!("ящик по габаритам")), (NAV_SKIP, t!("не замечать")), (NAV_GROUND, t!("пол"))];
                let r = egui::ComboBox::from_id_salt("pile nav").selected_text(kinds.iter().find(|k| k.0 == p.nav).map_or("", |k| k.1)).show_ui(ui, |ui| for (k, t) in kinds { ui.selectable_value(&mut p.nav, k, t); });
                named(r.response, t!("Чем сборка считается для навмеша"));
                ui.checkbox(&mut p.obstacle, t!("Препятствие")).on_hover_text(t!("Флаг Obstacle: NPC обходят этот предмет, даже если навмеш под ним сплошной"));
            });
            ui.weak(t!("Модель запишется в Data\\meshes\\scol. Столкновения частей сохраняются. Отмена вернёт объекты, а файл останется"));
            ui.add_space(4.0);
            go = ui.add_enabled(got.good.len() > 1 && !p.name.trim().is_empty(), egui::Button::new(t!("Собрать модель"))).clicked();
        });
        if !go {
            if open { self.pile = Some(p) }
            return;
        }
        let (name, data, plugin) = (p.name.trim().to_string(), self.data(), self.s.active_name().to_string());
        if let Err(e) = self.s.check_name(&name) {
            self.say(format!("{e:#}"), true);
            self.pile = Some(p);
            return;
        }
        let nav = p.nav | if p.obstacle { OBSTACLE } else { 0 };
        let names: Vec<String> = self.s.base.plugins.iter().map(|p| p.name.clone()).collect();
        let good = p.got.unwrap().good;
        // Модели читаются и пишутся в фоне, каким бы малым ни был выбор.
        self.run(t!("Сборка статики"), usize::MAX, move |s| {
            let spots: Vec<Spot> = good.iter().map(|g| s.placed(g.0).map(|p| p.spot).ok_or_else(|| anyhow::anyhow!(t!("это не размещённый объект")))).collect::<anyhow::Result<_>>()?;
            // Начало сборки — под серединой, на самой низкой точке установки.
            let mid = |i: usize| { let (a, b) = spots.iter().fold((f32::MAX, f32::MIN), |x, s| (x.0.min(s.pos[i]), x.1.max(s.pos[i]))); ((a + b) / 2.0).round() };
            let home = [mid(0), mid(1), spots.iter().map(|s| s.pos[2]).fold(f32::MAX, f32::min).round()];
            let bits: Vec<Bit> = good.iter().zip(&spots).filter_map(|(g, p)| Some((s.placed(g.0)?.base?, g.1.clone(), Transform { t: std::array::from_fn(|i| p.pos[i] - home[i]), r: matrix(p.rot), s: p.scale }))).collect();
            let (mut body, files, lost) = build(s, &Assets::open(&data, &names), &data, &plugin, &name, &bits)?;
            body.nav = Some(nav);
            let keys: Vec<Key> = good.iter().map(|g| g.0).collect();
            s.pile(&keys, &name, &body, Spot { pos: home, ..Default::default() }).inspect_err(|_| files.iter().for_each(|f| drop(std::fs::remove_file(f)))).map(|k| (k, format!("{}{}", body.model, told(&body, &lost))))
        }, |e, r| {
            let z = e.undo_key();
            if let Some((k, _)) = e.done(r, |(_, m)| Some(tf!("Собрано в одну модель: {m}. Отмена — {z}"))) { e.pick_new(vec![k]) }
        });
    }
    /// Там, где модели выбранных статик сходятся, сделать нормали и касательные общими: шов в освещении пропадает.
    pub(super) fn smooth_seams(&mut self) {
        let (keys, data, plugin) = (self.world.picked.clone(), self.data(), self.s.active_name().to_string());
        let names: Vec<String> = self.s.base.plugins.iter().map(|p| p.name.clone()).collect();
        self.run(t!("Сглаживание стыка"), usize::MAX, move |s| {
            let a = Assets::open(&data, &names);
            let (mut good, mut bad) = (vec![], vec![]);
            for k in keys {
                let model = || -> anyhow::Result<(Raw, String, Spot)> {
                    if let Some(why) = s.unshapable(k) { anyhow::bail!(why) }
                    let p = s.placed(k).unwrap();
                    let path = Assets::normal(&s.look(p.base.unwrap()).path, "meshes");
                    let r = Raw::read(&a.read(&path)?.ok_or_else(|| anyhow::anyhow!(tf!("нет файла модели {path}")))?)?;
                    anyhow::ensure!(r.bs == 100, t!("модель старого Skyrim: у неё другая запись вершин"));
                    let name = path.rsplit('\\').next().unwrap_or(&path).trim_end_matches(".nif").to_string();
                    Ok((r, name, p.spot))
                };
                match model() { Ok(m) => good.push((k, m)), Err(e) => bad.push(format!("{}: {e:#}", s.describe_nested(k))) }
            }
            anyhow::ensure!(good.len() > 1, tf!("нужны хотя бы две статики с моделями. {}", bad.join("; ")));
            // Считать от первого объекта: далеко от начала мира у чисел не хватает точности.
            let home = good[0].1.2.pos;
            let sides: Vec<(&Raw, Transform)> = good.iter().map(|(_, (r, _, p))| (r, Transform { t: std::array::from_fn(|i| p.pos[i] - home[i]), r: matrix(p.rot), s: p.scale })).collect();
            let w = fk_model::nif::seam::weld(&sides)?;
            anyhow::ensure!(w.points > 0 || w.even == 0, tf!("стык и так ровный: общих точек {}, направления в них одинаковы", w.even));
            anyhow::ensure!(w.points > 0, t!("у выбранных моделей нет общих точек: они не сходятся вплотную"));
            let mut made = vec![];
            let mut list = vec![];
            let r = (|| {
                for ((k, (_, name, _)), m) in good.iter().zip(&w.models) {
                    let Some(m) = m else { continue };
                    let (file, model) = free_path(&data, "seams", &plugin, name);
                    std::fs::create_dir_all(file.parent().unwrap())?;
                    write_atomic(&file, &m.write())?;
                    made.push(file);
                    list.push((*k, model));
                }
                s.reshape(&list)
            })();
            r.inspect_err(|_| made.iter().for_each(|f| drop(std::fs::remove_file(f)))).map(|v| (v.len(), w.points, bad))
        }, |e, r| {
            let z = e.undo_key();
            e.done(r, |(n, p, bad)| Some(tf!("Стык сглажен: общих точек {p}, новых моделей {n}. Отмена — {z}{}", if bad.is_empty() { String::new() } else { tf!(". Пропущено: {}", bad.join("; ")) })));
        });
    }
    /// Собрать модель заново из нынешних моделей частей: у одной из них сменилась статика. Прежний файл остаётся.
    pub(super) fn repile(&mut self, k: Key) {
        let names: Vec<String> = self.s.base.plugins.iter().map(|p| p.name.clone()).collect();
        let (data, plugin) = (self.data(), self.s.active_name().to_string());
        self.run(t!("Пересборка статики"), usize::MAX, move |s| {
            let a = Assets::open(&data, &names);
            let read = |p: &str| -> anyhow::Result<Raw> { let path = Assets::normal(p, "meshes"); Raw::read(&a.read(&path)?.ok_or_else(|| anyhow::anyhow!(tf!("нет файла модели {path}")))?) };
            let b = s.placed(k).and_then(|p| p.base).ok_or_else(|| anyhow::anyhow!(t!("это не размещённый объект")))?;
            let parts = split(&read(&s.look(b).path)?);
            anyhow::ensure!(!parts.is_empty(), t!("модель не сборная: частей в ней нет"));
            let mut seen: HashMap<Key, Arc<Raw>> = HashMap::new();
            let mut bits: Vec<Bit> = vec![];
            for (n, t) in parts {
                let c = s.from_stable(&n).ok_or_else(|| anyhow::anyhow!(tf!("основы {n} нет среди загруженных плагинов")))?;
                if let std::collections::hash_map::Entry::Vacant(e) = seen.entry(c) {
                    let r = read(&s.look(c).path)?;
                    if let Some(why) = unfit(&r) { anyhow::bail!("{}: {why}", s.describe(c)) }
                    e.insert(Arc::new(r));
                }
                bits.push((c, seen[&c].clone(), t));
            }
            let name = s.row(b).map_or(String::new(), |r| r.edid.to_string());
            let (body, files, lost) = build(s, &a, &data, &plugin, &name, &bits)?;
            s.repile(b, &body).inspect_err(|_| files.iter().for_each(|f| drop(std::fs::remove_file(f)))).map(|_| format!("{}{}", body.model, told(&body, &lost)))
        }, |e, r| {
            let z = e.undo_key();
            e.done(r, |m| Some(tf!("Пересобрано: {m}. Отмена — {z}")));
        });
    }
    /// Разобрать сборную статику: части встают туда, где стояли.
    pub(super) fn unpile(&mut self, k: Key) {
        let names: Vec<String> = self.s.base.plugins.iter().map(|p| p.name.clone()).collect();
        let data = self.data();
        self.run(t!("Разборка статики"), usize::MAX, move |s| {
            let p = s.placed(k).ok_or_else(|| anyhow::anyhow!(t!("это не размещённый объект")))?;
            let path = Assets::normal(&p.base.map_or(String::new(), |b| s.look(b).path), "meshes");
            let b = Assets::open(&data, &names).read(&path)?.ok_or_else(|| anyhow::anyhow!(tf!("нет файла модели {path}")))?;
            let at = Transform { t: p.spot.pos, r: matrix(p.spot.rot), s: p.spot.scale };
            let mut lost = 0;
            let parts: Vec<(Key, Spot)> = split(&Raw::read(&b)?).into_iter().filter_map(|(n, t)| {
                let base = s.from_stable(&n);
                lost += base.is_none() as usize;
                let w = at.then(&t);
                Some((base?, Spot { pos: w.t, rot: angles(w.r), scale: w.s }))
            }).collect();
            anyhow::ensure!(lost == 0 || parts.is_empty(), tf!("не разобрать: у частей ({lost}) основы нет среди загруженных плагинов"));
            s.unpile(k, &parts)
        }, |e, r| {
            if let Some(v) = e.done(r, |v| Some(tf!("Разобрано на части: {}", v.len()))) { e.pick_new(v) }
        });
    }
}
