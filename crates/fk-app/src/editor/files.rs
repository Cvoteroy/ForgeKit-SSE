//! Окно «Выбор файла»: модель, текстура или звук из папки Data и архивов, и картинки рядом с путями к текстурам. В CK это кнопки «Edit»,
//! «ICON» и «Sound ID» у каждого пути и окно Archive Browser.
use super::*;
use crate::jobs::{Job, Poll};
use fk_model::assets::Assets;
use fk_model::dds::Texture;
use std::sync::OnceLock;

/// Что лежит в поле записи: папка, расширения и начало пути, с которым его пишет CK.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub root: &'static str,
    pub ext: &'static [&'static str],
    pub lead: &'static str,
}
pub const MODEL: Place = Place { root: "meshes", ext: &[".nif"], lead: "" };
const IMAGE: Place = Place { root: "textures", ext: &[".dds"], lead: "" };

/// Путь к какому файлу хранит это поле. Правила сняты с записей игры: `fk-audit twelve18`.
pub fn place(sig: Sig, path: &str) -> Option<Place> {
    let last = path.rsplit('.').next().unwrap_or(path);
    let key = last.split('[').next().unwrap_or(last);
    let mesh = |ext: &'static [&'static str]| Some(Place { ext, ..MODEL });
    Some(match (&sig, key) {
        (b"SNDR", "Sounds") => Place { root: "sound", ext: &[".wav", ".xwm"], lead: "Data\\Sound\\" },
        (b"MUST", "TrackFileName" | "FinaleFileName") => Place { root: "music", ext: &[".xwm", ".wav"], lead: "Data\\Music\\" },
        (b"CELL" | b"WRLD" | b"WATR", k) if k.starts_with("Layer") || k.contains("Texture") || k.contains("EnvironmentMap") || k.contains("CanopyShadow") => Place { lead: "Data\\Textures\\", ..IMAGE },
        (b"IDLE", "FileName") => return mesh(&[".hkx"]),
        (b"RACE", "Model") if path.contains("BehaviorGraph") => return mesh(&[".hkx"]),
        (b"RACE", "Model") if path.contains("Parts[") => return mesh(&[".egt", ".nif"]),
        (b"HDPT", "Filename") => return mesh(&[".tri"]),
        (b"BPTD", "GoreEffectsTargetBone" | "IKDataStartNode" | "VATSTarget") => return None,
        (b"RACE", "FileName") => IMAGE,
        (b"TXST", "EditorID") => return None,
        (b"TXST", _) => IMAGE,
        (b"STAT", k) if k.starts_with("Level") => MODEL,
        (b"LSCR", "CameraPath") => MODEL,
        (b"WTHR", k) if k.starts_with("Layer") => IMAGE,
        (_, "Icon" | "MessageIcon" | "LargeIconFileName" | "MaleIcon" | "FemaleIcon" | "MaleMessageIcon" | "FemaleMessageIcon") => IMAGE,
        (_, k) if k.ends_with("Texture") => IMAGE,
        (_, k) if k.ends_with("Model") || k == "ModelFileName" => MODEL,
        _ => return None,
    })
}
impl Place {
    /// Полный путь внутри `Data` по тому, что записано в поле.
    pub fn full(&self, v: &str) -> String {
        Assets::normal(v, self.root)
    }
    /// Что записать в поле для этого файла.
    pub fn value(&self, full: &str) -> String {
        let rel = full.strip_prefix(self.root).and_then(|x| x.strip_prefix('\\')).unwrap_or(full);
        format!("{}{rel}", self.lead)
    }
}

pub enum Thumb {
    Wait,
    /// Почему картинки нет.
    Lost(String),
    Got(egui::TextureHandle, [usize; 2]),
}
type Small = anyhow::Result<(usize, usize, [usize; 2], Vec<u8>)>;
struct Ask {
    key: Key,
    path: String,
    place: Place,
    q: String,
    cur: Option<String>,
    focus: bool,
    /// Список уже прокручен к нынешнему файлу.
    seen: bool,
    /// Не поле записи, а картинка фона просмотра.
    scene: bool,
}
#[derive(Default)]
pub struct Files {
    assets: Arc<OnceLock<Assets>>,
    ask: Option<Ask>,
    lists: HashMap<&'static str, Arc<Vec<String>>>,
    listing: Option<(Place, Job<Vec<String>>)>,
    view: (String, usize, Vec<u32>),
    pub thumbs: HashMap<String, Thumb>,
    waiting: Vec<(String, Job<Small>)>,
    /// Чтение списка архивов ради набранного пути.
    warm: Option<Job<()>>,
}
/// Больше этого картинка в подсказке не нужна.
const SIDE: usize = 256;
fn small(b: &[u8]) -> Small {
    let t = Texture::read(b)?;
    let (w, h) = (t.width, t.height);
    let px = t.pixels()?;
    let step = (w.max(h)).div_ceil(SIDE).max(1);
    let (sw, sh) = (w.div_ceil(step), h.div_ceil(step));
    let mut out = Vec::with_capacity(sw * sh * 4);
    for y in 0..sh { for x in 0..sw { let p = px[(y * step).min(h - 1) * w + (x * step).min(w - 1)]; out.extend([p[0], p[1], p[2], 255]) } }
    Ok((sw, sh, [w, h], out))
}

impl Files {
    pub fn open(&self) -> bool {
        self.ask.is_some()
    }
    /// Забыть прочитанное: файлы на диске поменялись.
    pub fn forget(&mut self) {
        self.assets = Default::default();
        self.lists.clear();
        self.thumbs.clear();
    }
    /// Уже прочитанный список файлов этого вида.
    pub fn listed(&self, p: Place) -> Option<Arc<Vec<String>>> {
        self.lists.get(p.ext[0]).cloned()
    }
    /// Картинка к полному пути; если её ещё не читали — `None`, и нужно попросить.
    pub fn thumb(&self, full: &str) -> Option<&Thumb> {
        self.thumbs.get(full)
    }
}
/// Строки списка, в которых есть все слова запроса.
fn fits(all: &[String], q: &str) -> Vec<u32> {
    let q = q.to_lowercase().replace('/', "\\");
    let words: Vec<&str> = q.split_whitespace().collect();
    all.iter().enumerate().filter(|(_, p)| words.iter().all(|w| p.contains(w))).map(|x| x.0 as u32).collect()
}

impl Editor {
    pub(super) fn game_files(&self) -> impl FnOnce() -> Arc<OnceLock<Assets>> + Send + 'static {
        let (a, data) = (self.files.assets.clone(), self.data());
        let names: Vec<String> = self.s.base.plugins.iter().map(|p| p.name.clone()).chain([self.s.active_name().to_string()]).collect();
        move || { a.get_or_init(|| Assets::only(&data, &names, &["meshes\\", "textures\\", "sound\\", "music\\"])); a }
    }
    /// Попросить картинку: появится, когда прочитается.
    pub(super) fn want_thumb(&mut self, full: &str) {
        if self.files.thumbs.contains_key(full) || full.is_empty() { return }
        self.files.thumbs.insert(full.into(), Thumb::Wait);
        let (p, get) = (full.to_string(), self.game_files());
        self.files.waiting.push((full.into(), Job::spawn(&self.work.ctx, move || {
            let a = get();
            let b = a.get().unwrap().read(&p)?.ok_or_else(|| anyhow::anyhow!(t!("файла нет")))?;
            small(&b)
        })));
    }
    /// Путь к модели набрали руками: когда поле отпустили, запись получает список текстур и габариты, как при выборе файла.
    pub(super) fn fit_typed(&mut self, ctx: &egui::Context) {
        if self.typed_model.is_none() || ctx.egui_wants_keyboard_input() { return }
        // Список архивов читается впервые: в другом потоке, чтобы окно не ждало.
        if self.files.assets.get().is_none() {
            if self.files.warm.is_none() { let get = self.game_files(); self.files.warm = Some(Job::spawn(&self.work.ctx, move || drop(get()))) }
            return;
        }
        self.files.warm = None;
        let (k, path) = self.typed_model.take().unwrap();
        let now = self.s.text_at(k, &path);
        if !now.to_lowercase().ends_with(".nif") || !self.s.active.records.contains_key(&k) { return }
        let ops = fk_model::census::fit(&self.s, self.game_files()().get().unwrap(), k, &path, &MODEL.full(&now));
        if !ops.is_empty() { let r = self.s.edit_after(k, &path, &ops); self.done(r, |_| None); }
    }
    /// Открыть выбор файла для поля записи.
    pub fn choose_file(&mut self, key: Key, path: &str, now: &str) {
        let Some(place) = self.s.sig_of(key).and_then(|s| place(s, path)) else { return };
        let full = if now.is_empty() { String::new() } else { place.full(now) };
        // Сначала видно соседей нынешнего файла: нужный чаще всего лежит рядом.
        let near = full.rsplit_once('\\').map(|x| x.0.strip_prefix(place.root).unwrap_or(x.0).trim_start_matches('\\')).unwrap_or("");
        let q = if near.is_empty() || near.contains(' ') { String::new() } else { format!("{near}\\") };
        self.files.ask = Some(Ask { key, path: path.into(), place, q, cur: (!full.is_empty()).then_some(full), focus: true, seen: false, scene: false });
        self.files.view.0.clear();
    }
    /// Выбрать картинку, которая встанет за моделью в просмотре.
    pub(super) fn choose_scene(&mut self) {
        let cur = self.preview.scene.as_ref().map(|p| p.to_string());
        self.files.ask = Some(Ask { key: 0, path: String::new(), place: IMAGE, q: String::new(), cur, focus: true, seen: false, scene: true });
        self.files.view.0.clear();
    }
    pub(super) fn list_files(&mut self, p: Place) {
        if self.files.lists.contains_key(p.ext[0]) || self.files.listing.is_some() { return }
        let get = self.game_files();
        self.files.listing = Some((p, Job::spawn(&self.work.ctx, move || {
            let a = get();
            let a = a.get().unwrap();
            let mut v: Vec<String> = p.ext.iter().flat_map(|e| a.list(&format!("{}\\", p.root), e)).collect();
            v.sort();
            v
        })));
    }
    pub(super) fn files_window(&mut self, ctx: &egui::Context) {
        self.cards_tick();
        for (p, j) in std::mem::take(&mut self.files.waiting) {
            let t = match j.poll() {
                Poll::Wait => { self.files.waiting.push((p, j)); continue }
                Poll::Ready(Ok((w, h, real, px))) => Thumb::Got(ctx.load_texture(&p, egui::ColorImage::from_rgba_unmultiplied([w, h], &px), Default::default()), real),
                Poll::Ready(Err(e)) => Thumb::Lost(format!("{e:#}")),
                Poll::Dead => Thumb::Lost(t!("картинка не читается").into()),
            };
            self.files.thumbs.insert(p, t);
        }
        if let Some((p, j)) = self.files.listing.take() {
            match j.poll() {
                Poll::Wait => self.files.listing = Some((p, j)),
                Poll::Ready(v) => { self.files.lists.insert(p.ext[0], Arc::new(v)); }
                Poll::Dead => self.say(t!("Список файлов не прочитался, подробности в crash.log"), true),
            }
        }
        let Some(mut a) = self.files.ask.take() else { return };
        self.list_files(a.place);
        let all = self.files.lists.get(a.place.ext[0]).cloned().unwrap_or_default();
        if self.files.view.0 != a.q || self.files.view.1 != all.len() {
            self.files.view = (a.q.clone(), all.len(), fits(&all, &a.q));
        }
        let (mut open, mut close, mut take, mut fresh, mut hear, mut moved) = (true, false, false, false, None, false);
        let picture = if a.place.root == "textures" { a.cur.clone() } else { None };
        if let Some(p) = &picture { self.want_thumb(p) }
        let (title, reading) = (match a.place.root { "textures" => t!("Выбор текстуры"), "sound" | "music" => t!("Выбор звука"), _ => t!("Выбор файла") }, self.files.listing.is_some());
        let view = &self.files.view.2;
        crate::windows::window(ctx, title, egui::Id::unique("file picker"), &mut open).collapsible(false).default_size([720.0, 480.0]).default_pos(ctx.content_rect().center() - egui::vec2(360.0, 260.0)).show(ctx, |ui| {
            let (up, down, enter, esc) = ui.input(|i| (i.key_pressed(K::ArrowUp), i.key_pressed(K::ArrowDown), i.key_pressed(K::Enter), i.key_pressed(K::Escape)));
            ui.horizontal(|ui| {
                let r = named(ui.add(egui::TextEdit::singleline(&mut a.q).hint_text(t!("часть пути: слова через пробел")).desired_width(380.0)), t!("Поиск файла"));
                if std::mem::take(&mut a.focus) { r.request_focus() }
                if reading { ui.spinner(); } else { ui.weak(tf!("файлов: {}", view.len())); }
                fresh = ui.button(t!("Обновить")).on_hover_text(t!("Прочитать папку Data заново")).clicked();
            });
            let at = a.cur.as_ref().and_then(|c| view.iter().position(|i| all[*i as usize] == *c));
            if (up || down) && !view.is_empty() {
                let n = match at { Some(i) if down => (i + 1).min(view.len() - 1), Some(i) => i.saturating_sub(1), None => 0 };
                (a.cur, moved) = (Some(all[view[n] as usize].clone()), true);
            }
            let at = a.cur.as_ref().and_then(|c| view.iter().position(|i| all[*i as usize] == *c));
            egui::Panel::bottom("file buttons").show_separator_line(false).show(ui, |ui| ui.horizontal(|ui| {
                take = ui.add_enabled(a.cur.is_some(), egui::Button::new(t!("Выбрать"))).clicked() || enter && at.is_some();
                if matches!(a.place.root, "sound" | "music") { if ui.add_enabled(a.cur.is_some(), egui::Button::new("▶")).on_hover_text(t!("Прослушать")).clicked() { hear = a.cur.clone() } }
                if let Some(c) = &a.cur { ui.add(egui::Label::new(RichText::new(c).weak()).truncate()); }
            }));
            if a.place.root == "textures" {
                egui::Panel::right("file picture").exact_size(270.0).resizable(false).show(ui, |ui| match picture.as_ref().and_then(|p| self.files.thumbs.get(p)) {
                    Some(Thumb::Got(t, real)) => { ui.image((t.id(), t.resolution_vec2())); ui.weak(format!("{} × {}", real[0], real[1])); }
                    Some(Thumb::Lost(e)) => { ui.colored_label(ERR, e); }
                    Some(Thumb::Wait) => { ui.spinner(); }
                    None => { ui.weak(t!("Выберите файл, чтобы увидеть его")); }
                });
            }
            let h = ui.text_style_height(&egui::TextStyle::Button) + 2.0 * ui.spacing().button_padding.y;
            let mut s = egui::ScrollArea::vertical().auto_shrink(false);
            if let (true, Some(i)) = (moved || !a.seen, at) {
                s = s.vertical_scroll_offset((i as f32 - 5.0).max(0.0) * (h + ui.spacing().item_spacing.y));
                a.seen = true;
            }
            s.show_rows(ui, h, view.len(), |ui, rows| for i in rows {
                let p = &all[view[i] as usize];
                let r = ui.selectable_label(a.cur.as_ref() == Some(p), p.strip_prefix(a.place.root).unwrap_or(p).trim_start_matches('\\'));
                if r.clicked() { a.cur = Some(p.clone()) }
                if r.double_clicked() { (a.cur, take) = (Some(p.clone()), true) }
            });
            close = esc;
        });
        // Модель видно в «Просмотре», пока окно открыто.
        let trial = a.cur.clone().filter(|p| p.ends_with(".nif"));
        self.preview.trial = trial;
        if let Some(p) = hear { self.listen(&p) }
        if fresh {
            self.files.forget();
            self.cards_forget();
        }
        if let (true, Some(c), true) = (take, &a.cur, a.scene) {
            self.preview.scene = Some(c.as_str().into());
        } else if let (true, Some(c)) = (take, &a.cur) {
            let mut ops = vec![EOp::Set(a.path.clone(), EVal::Val(tree::Val::Str(a.place.value(c))))];
            if c.ends_with(".nif") { ops.extend(fk_model::census::fit(&self.s, self.game_files()().get().unwrap(), a.key, &a.path, c)) }
            let r = self.s.edit(a.key, &ops);
            self.done(r, |_| None);
        }
        if open && !take && !close { self.files.ask = Some(a) } else { self.preview.trial = None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths_are_written_the_way_ck_writes_them() {
        let at = |s: &[u8; 4], p: &str| place(*s, p);
        let icon = at(b"MISC", "Icon").unwrap();
        assert_eq!((icon.full("Icons\\A.dds"), icon.value("textures\\icons\\a.dds")), ("textures\\icons\\a.dds".into(), "icons\\a.dds".into()));
        let water = at(b"WATR", "LayerTwo").unwrap();
        assert_eq!((water.full("Data\\Textures\\Water\\a.dds"), water.value("textures\\water\\a.dds")), ("textures\\water\\a.dds".into(), "Data\\Textures\\water\\a.dds".into()));
        assert_eq!(at(b"SNDR", "Sounds[2]").unwrap().value("sound\\fx\\a.wav"), "Data\\Sound\\fx\\a.wav");
        assert_eq!((at(b"WTHR", "Layer12").unwrap().lead, at(b"STAT", "DistantLOD.Level1").unwrap().root), ("", "meshes"));
        assert_eq!((at(b"RACE", "HeadData.MaleHeadData.TintMasks[3].FileName").unwrap().root, at(b"RACE", "MaleBehaviorGraph.Model").unwrap().ext[0]), ("textures", ".hkx"));
        assert!(at(b"WEAP", "EditorID").is_none() && at(b"TXST", "EditorID").is_none() && at(b"BPTD", "BodyParts[0].VATSTarget").is_none() && at(b"WEAP", "Name").is_none());
    }
    #[test]
    fn every_word_must_be_in_the_path() {
        let all = ["meshes\\weapons\\iron\\sword.nif", "meshes\\weapons\\steel\\sword.nif"].map(String::from);
        assert_eq!((fits(&all, "sword iron"), fits(&all, "Weapons/Steel"), fits(&all, "").len()), (vec![0], vec![1], 2));
    }
}
