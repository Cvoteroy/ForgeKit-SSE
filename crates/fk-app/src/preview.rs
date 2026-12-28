//! Поток просмотра моделей: держит видеокарту и файлы игры, окну отдаёт готовые кадры.
//!
//! Окно никогда не ждёт: оно оставляет последнее пожелание (модель, камера, размер), а поток берёт самое свежее.
use eframe::egui::Context;
use fk_core::actor::Part;
use fk_core::water::Water;
use fk_model::assets::Assets;
use fk_model::body::{self, Skeleton};
use fk_model::facegen::{self, Shop};
use fk_model::hkx;
use fk_model::nif::{Nif, Transform};
use fk_model::scene::At;
use fk_model::solid::Solids;
#[cfg(windows)]
use fk_physics::Fall;
#[cfg(windows)]
use fk_model::play::Player;
use fk_model::scene::{Material, Scene};
use fk_render::camera::Camera;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};

pub use fk_core::actor::{Actor, Swap};
pub use fk_physics::Kick;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Want {
    /// Путь, как он записан в поле.
    pub path: String,
    pub swaps: Vec<Swap>,
    /// NPC целиком; `path` тогда — его скелет.
    pub actor: Option<Arc<Actor>>,
    /// Движение: у NPC — файл (`None` — обычная стойка), у предмета — последовательность из модели; пустая строка — без движения.
    pub motion: Option<String>,
    /// Показать каркас столкновений; уронить модель на пол.
    pub wires: bool,
    pub fall: bool,
    /// Какая вода в модели, если она есть.
    pub water: Option<Arc<Water>>,
    /// Снег или мох сверху.
    pub dust: Option<Arc<fk_core::dust::Dust>>,
    /// Модель из записи травы.
    pub grass: bool,
    /// Модели нет, нужны только эти картинки.
    pub flat: Vec<String>,
    /// Бассейн с этой водой вместо модели.
    pub pool: bool,
    /// Отметить на модели эти узлы.
    pub marks: Vec<String>,
    /// Модель — путь камеры: показать его линией.
    pub camera: bool,
    /// Смотреть из самой камеры: путь тогда не рисуется, он закрыл бы вид.
    pub through: bool,
    /// Человек, на которого смотрит камера кадра.
    pub body: Option<Arc<Actor>>,
    /// Запись анимации: граф поведения и событие, которое в него приходит. Движение находится по ним, если не выбрано другое.
    pub event: Option<(String, String)>,
    /// Уровень детализации, если он встроен в модель: 0 — вблизи, 2 — издали.
    pub level: u8,
    /// Растёт, когда файл просят перечитать.
    pub again: u32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    pub home: Camera,
    pub source: String,
    pub shapes: usize,
    pub triangles: usize,
    /// Чего не хватает и что показано не так, как в игре.
    pub notes: Vec<String>,
    /// Движения, которые есть у этого скелета или предмета.
    pub motions: Arc<Vec<String>>,
    /// Выбранное движение и сколько секунд оно длится.
    pub playing: Option<(String, f32)>,
    /// Модель меняется и сама по себе: огонь, дым, текущая вода, падение.
    pub live: bool,
    /// Тела модели словами; пусто — столкновений нет.
    pub solid: String,
    /// Есть ли чему падать.
    pub falls: bool,
    /// Фонемы и выражения этого лица и ракурс, с которого видно голову.
    pub mimics: Arc<Vec<String>>,
    pub face: Option<Camera>,
    /// Картинки, которые просили: ширина, высота, точки.
    pub flat: Arc<Vec<Option<(usize, usize, Vec<u8>)>>>,
    /// Узлы модели: по ним проверяют записи, которые ссылаются на кости.
    pub nodes: Arc<Vec<String>>,
    /// Путь камеры, если это кадр `CAMS`.
    pub way: Option<Arc<fk_model::way::Way>>,
    /// Метки внутри движения: время и событие.
    pub marks: Arc<Vec<(f32, String)>>,
    /// Движения, которые начинает событие записи.
    pub begun: Arc<Vec<String>>,
    /// Сколько треугольников видно на каждом уровне детализации, если они встроены в модель.
    pub levels: Option<[usize; 3]>,
}
/// Вид из камеры кадра. Все 190 кадров игры помечены «поворот следует за целью», а поворот в их файлах почти нулевой: камера смотрит
/// со своего места на цель. **[П]** Цель — середина человеческого роста в начале координат.
pub fn through(w: &fk_model::way::Way, time: f32, home: &Camera) -> Camera {
    const CHEST: [f32; 3] = [0.0, 0.0, 90.0];
    let eye = w.at(time);
    let d: [f32; 3] = std::array::from_fn(|i| CHEST[i] - eye[i]);
    let far = d.iter().map(|x| x * x).sum::<f32>().sqrt().max(1.0);
    Camera { target: CHEST, distance: far, yaw: d[0].atan2(d[1]), pitch: -(d[2] / far).asin(), ..*home }
}
/// Чем показана поверхность: три переключателя окна CK «Preview».
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    #[default]
    Solid,
    Wire,
    Points,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub cam: Camera,
    /// Время от начала движения, в секундах.
    pub time: f32,
    pub size: (u32, u32),
    /// Свой цвет фона и сетка пола под моделью.
    pub back: Option<[u8; 3]>,
    pub floor: bool,
    /// На сколько пол выше или ниже низа модели.
    pub level: f32,
    pub style: Style,
    /// Откуда светит: угол вокруг и высота; `None` — из-за плеча.
    pub sun: Option<[f32; 2]>,
    /// Ветер: сила от 0 до 1 и куда дует, в радианах.
    pub wind: [f32; 2],
    /// Картинка вместо ровного фона: путь внутри `Data`.
    pub scene: Option<Arc<str>>,
    /// Толчки падающей модели.
    pub kicks: Arc<Vec<Kick>>,
}

/// Кто рисует. Настоящий работает через Direct3D 11, в тестах окна его заменяет простой.
pub trait Painter {
    fn load(&mut self, w: &Want) -> Result<Info, String>;
    fn frame(&mut self, l: &Look) -> Result<Vec<u8>, String>;
}
pub type Start = Box<dyn FnOnce() -> Result<Box<dyn Painter>, String> + Send>;

pub enum Out {
    /// Просмотр невозможен совсем: нет видеокарты или не та система.
    Off(String),
    Model(u64, Result<Info, String>),
    Frame(u64, Look, Result<Vec<u8>, String>),
}
#[derive(Default)]
struct Inbox {
    model: Option<(u64, Want)>,
    look: Option<(u64, Look)>,
    quit: bool,
}
pub struct Worker {
    inbox: Arc<(Mutex<Inbox>, Condvar)>,
    pub out: Receiver<Out>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.put(|i| i.quit = true);
    }
}
impl Worker {
    pub fn new(ctx: Context, start: Start) -> Worker {
        let inbox: Arc<(Mutex<Inbox>, Condvar)> = Default::default();
        let (tx, out) = channel();
        let mine = inbox.clone();
        std::thread::spawn(move || run(&mine, &tx, &ctx, start));
        Worker { inbox, out }
    }
    fn put(&self, f: impl FnOnce(&mut Inbox)) {
        // Упавший поток оставляет замок «отравленным», но данные под ним целы.
        f(&mut self.inbox.0.lock().unwrap_or_else(|e| e.into_inner()));
        self.inbox.1.notify_one();
    }
    pub fn model(&self, id: u64, w: Want) {
        self.put(|i| i.model = Some((id, w)));
    }
    pub fn look(&self, id: u64, l: Look) {
        self.put(|i| i.look = Some((id, l)));
    }
}

fn run(inbox: &(Mutex<Inbox>, Condvar), tx: &Sender<Out>, ctx: &Context, start: Start) {
    let send = |o: Out| {
        let ok = tx.send(o).is_ok();
        ctx.request_repaint();
        ok
    };
    // Сбой при разборе одной модели не должен отключать просмотр остальных.
    let guard = |f: &mut dyn FnMut() -> Result<(), String>| std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Err(t!("Внутренняя ошибка просмотра. Подробности в crash.log").into()));
    let mut p = match start() {
        Ok(p) => p,
        Err(e) => {
            send(Out::Off(e));
            return;
        }
    };
    let mut ready = 0;
    loop {
        let (model, look) = {
            let mut i = inbox.0.lock().unwrap_or_else(|e| e.into_inner());
            while !i.quit && i.model.is_none() && i.look.is_none() {
                i = inbox.1.wait(i).unwrap_or_else(|e| e.into_inner());
            }
            if i.quit {
                return;
            }
            // Сначала модель: кадр прежней уже никому не нужен.
            let m = i.model.take();
            (m.clone(), if m.is_none() { i.look.take() } else { None })
        };
        if let Some((id, w)) = model {
            let mut r = Err(String::new());
            if let Err(e) = guard(&mut || {
                r = p.load(&w);
                Ok(())
            }) {
                r = Err(e);
            }
            ready = if r.is_ok() { id } else { 0 };
            if !send(Out::Model(id, r)) {
                return;
            }
        }
        if let Some((id, l)) = look.filter(|x| x.0 == ready) {
            let mut r = Err(String::new());
            if let Err(e) = guard(&mut || {
                r = p.frame(&l);
                Ok(())
            }) {
                r = Err(e);
            }
            if !send(Out::Frame(id, l, r)) {
                return;
            }
        }
    }
}

/// Рисование через Direct3D 11 по файлам игры из папки `data`.
pub fn real(data: PathBuf, plugins: Vec<String>) -> Start {
    Box::new(move || start(&data, &plugins))
}

#[cfg(not(windows))]
fn start(_: &Path, _: &[String]) -> Result<Box<dyn Painter>, String> {
    Err(t!("Просмотр моделей работает только в Windows").into())
}

/// Файлы игры и видеокарта. Последнее — замечание, если шейдеров игры нет.
#[cfg(windows)]
pub fn device(data: &Path, plugins: &[String]) -> Result<(Assets, fk_render::Renderer, Option<String>), String> {
    use fk_core::log;
    let assets = fk_model::assets::Assets::open(data, plugins);
    assets.warnings.iter().for_each(|w| log::warn(w));
    // Шейдеры игры лежат в её же папке. Без них просмотр работает, но картинка проще.
    let bsa = data.join("Skyrim - Shaders.bsa");
    let pack = fk_core::bsa::Bsa::open(&bsa).and_then(|b| b.read("shadersfx\\shaders011.fxp")).and_then(|f| f.ok_or_else(|| anyhow::anyhow!(t!("в архиве нет shaders011.fxp")))).and_then(fk_render::fxp::Pack::read);
    let (pack, note) = match pack {
        Ok(p) => (Some(Arc::new(p)), None),
        Err(e) => {
            log::warn(tf!("шейдеры игры: {e:#}"));
            (None, Some(t!("Шейдеры игры не прочитаны: картинка упрощённая").to_string()))
        }
    };
    let r = fk_render::Renderer::new(false, pack.clone()).or_else(|e| {
        log::warn(tf!("видеокарта: {e:#}; рисую без неё"));
        fk_render::Renderer::new(true, pack)
    }).map_err(|e| tf!("Просмотр недоступен: {e:#}"))?;
    log::info(tf!("просмотр моделей: {}, файлов в архивах {}", r.adapter, assets.len()));
    Ok((assets, r, note))
}

#[cfg(windows)]
fn start(data: &Path, plugins: &[String]) -> Result<Box<dyn Painter>, String> {
    let (assets, mut r, note) = device(data, plugins)?;
    r.breeze = true;
    Ok(Box::new(Direct { assets, r, scene: None, graphs: Default::default(), model: None, light: Default::default(), note, last: None, motion: None, player: None, fall: None, bones: None, ground: 0.0 }))
}

#[cfg(windows)]
struct Direct {
    assets: fk_model::assets::Assets,
    r: fk_render::Renderer,
    model: Option<fk_render::Model>,
    light: fk_render::lighting::Light,
    note: Option<String>,
    /// Что показано сейчас: смена движения не требует загружать модель заново.
    last: Option<(Want, Info)>,
    motion: Option<Motion>,
    player: Option<Player>,
    fall: Option<Fall>,
    /// Скелет NPC: по нему кости следуют за телами.
    bones: Option<Skeleton>,
    /// Высота пола: низ модели.
    ground: f32,
    /// Прочитанная картинка фона: путь, ширина, высота, точки.
    scene: Option<(Arc<str>, usize, usize, Vec<u8>)>,
    graphs: Graphs,
}
/// Сетка пола под моделью: клетка — 64 единицы, у мелочи — 8, у зданий — 512.
#[cfg(windows)]
fn floor(mid: [f32; 3], radius: f32, z: f32) -> fk_render::strokes::Strokes {
    let step = if radius < 40.0 { 8.0 } else if radius < 700.0 { 64.0 } else { 512.0 };
    let n = ((radius * 1.6 / step).ceil() as i32).clamp(2, 24);
    let [x, y] = [mid[0], mid[1]].map(|v| (v / step).round() * step);
    let far = n as f32 * step;
    let lines = (-n..=n).flat_map(|i| {
        let d = i as f32 * step;
        let c = if i == 0 { [0.55, 0.6, 0.7, 1.0] } else { [0.34, 0.37, 0.42, 1.0] };
        [([[x - far, y + d, z], [x + far, y + d, z]], c), ([[x + d, y - far, z], [x + d, y + far, z]], c)]
    }).collect();
    fk_render::strokes::Strokes { lines, ..Default::default() }
}
#[cfg(windows)]
impl Painter for Direct {
    fn load(&mut self, w: &Want) -> Result<Info, String> {
        use fk_model::assets::{Assets, Source};
        if let (Some((old, info)), true) = (&self.last, self.model.is_some()) {
            if (Want { motion: None, ..old.clone() }) == (Want { motion: None, ..w.clone() }) {
                let mut i = info.clone();
                self.begin(w, &mut i);
                return Ok(i);
            }
        }
        self.last = None;
        self.model = None;
        self.motion = None;
        self.player = None;
        self.fall = None;
        self.bones = None;
        if !w.flat.is_empty() {
            let home = Camera::around(&Scene::default());
            return Ok(Info { flat: pictures(&self.assets, &w.flat).into(), ..blank(home) });
        }
        let path = Assets::normal(&w.path, "meshes");
        let source = match self.assets.find(&path) {
            _ if w.pool => t!("запись").to_string(),
            Some(Source::Loose(_)) => t!("отдельный файл").to_string(),
            Some(Source::Archive(a)) => a,
            None => return Err(tf!("Модели нет ни в папке Data, ни в подключённых архивах: {path}")),
        };
        let mut notes: Vec<String> = self.note.iter().cloned().collect();
        let mut made = HashMap::new();
        let (mut face, mut mimics, mut nodes) = (None, vec![], vec![]);
        let mut way = None;
        let mut levels = None;
        let mut s = match &w.actor {
            Some(a) => {
                let ((s, n, m), body) = figure_with(&self.assets, a)?;
                if let Some(f) = a.sheet.as_ref().filter(|_| body < s.meshes.len()) {
                    face = Some(portrait(&Scene { meshes: s.meshes[body..].to_vec(), ..Default::default() }));
                    mimics = Shop::new(&self.assets).mimics(f);
                }
                notes.extend(n);
                made = m;
                s
            }
            None if w.pool => pool(w.water.as_deref().cloned().unwrap_or_default()),
            None => {
                let n = open(&self.assets, &path)?;
                let mut s = Scene::new(&n);
                levels = s.levels(&n);
                if w.level > 0 { s.detail(&n, w.level as usize) }
                nodes = n.blocks.iter().filter_map(|b| if let fk_model::nif::Block::Node { av, .. } = b { Some(av.o.name.to_string()) } else { None }).collect();
                // У скелета своих форм нет: без костей метка висела бы в пустоте.
                if s.meshes.is_empty() { bones(&mut s, &n) }
                notes.extend(mark(&mut s, &n, &w.marks));
                if w.camera {
                    match fk_model::way::Way::of(open(&self.assets, &path)?) {
                        Some(x) => { notes.push(tf!("Узел камеры «{}», {:.1} с", x.name, x.long)); trail(&mut s, &x, !w.through, w.body.is_none()); way = Some(Arc::new(x)) }
                        None => notes.push(t!("Узла камеры в модели не нашлось").into()),
                    }
                }
                if let Some(w) = &w.water {
                    s.pour(w);
                }
                if let Some(d) = &w.dust {
                    s.cover(d.clone(), |p| open(&self.assets, &Assets::normal(p, "meshes")).ok());
                }
                self.player = if w.wires || w.fall { Some(Player::any(n, &mut s)) } else { Player::new(n, &mut s) };
                // Человек — после проигрывателя: дорожки камеры его не касаются.
                if let Some(a) = &w.body {
                    match figure(&self.assets, a) {
                        Ok((mut f, n, m)) => {
                            let all = motions(&self.assets, a);
                            if let Some(x) = stand(&all, a.female).and_then(|n| motion(&self.assets, a, n).ok()) { settle(&mut f, &x.at(0.0)) }
                            s.meshes.append(&mut f.meshes);
                            notes.extend(n);
                            made.extend(m);
                        }
                        Err(e) => notes.push(e),
                    }
                }
                s
            }
        };
        s.grass = w.grass;
        notes.extend(swap(&mut s, &w.swaps).into_iter().map(|x| tf!("Замена текстур: в модели нет формы «{x}»")));
        // Тела: у NPC — из скелета, у предмета — из самой модели.
        let solids = self.solids(w, &path);
        let home = Camera::around(&s);
        let (solid, falls) = (describe(&solids), solids.free());
        if w.wires {
            net(&mut s, &solids, w.actor.is_some());
        }
        self.ground = fk_render::camera::bounds(&s).map_or(0.0, |b| b.0[2]);
        if w.fall && falls {
            let floor = fk_render::camera::bounds(&s).map_or(0.0, |b| b.0[2]);
            // Предмет приподнят и падает; NPC просто перестаёт стоять.
            let lift = if w.actor.is_some() { 0.0 } else { home.radius * 0.6 };
            self.fall = Fall::new(solids, floor, lift);
            let k = home.radius * 1.5;
            let [x, y, _] = home.target;
            s.sketch(t!("Пол"), Transform::default(), vec![[x - k, y - k, floor], [x + k, y - k, floor], [x + k, y + k, floor], [x - k, y + k, floor]], vec![[0, 1, 2], [0, 2, 3]], [0.16, 0.17, 0.19, 1.0], Default::default());
        }
        let a = &self.assets;
        let m = self.r.load(&s, |p| { let p = Assets::normal(p, "textures"); made.get(&p).cloned().or_else(|| a.read(&p).ok().flatten()) }).map_err(|e| format!("{path}: {e:#}"))?;
        notes.extend(m.missing.iter().map(|x| tf!("Текстура {x}")));
        // Без шейдеров игры запасной используется всегда: повторять это для каждой формы незачем.
        if self.note.is_none() {
            notes.extend(m.plain.iter().map(|x| tf!("Упрощённая поверхность {x}")));
        }
        notes.extend(s.notes.iter().cloned());
        let motions = match (&w.actor, &self.player) {
            (Some(a), _) => motions(&self.assets, a),
            (_, Some(p)) => p.sequences().iter().map(|x| x.1.to_string()).collect(),
            _ => vec![],
        };
        let i = Info { motions: motions.into(), playing: None, live: self.fall.is_some() || self.player.as_ref().is_some_and(|p| p.free()), solid, falls, flat: Default::default(), face, mimics: mimics.into(), nodes: nodes.into(), way, marks: Default::default(), begun: Default::default(), levels, home, source, shapes: s.meshes.len(), triangles: s.meshes.iter().map(|m| m.tris.len()).sum(), notes };
        self.light = fk_render::lighting::Light::behind(&i.home);
        self.model = Some(m);
        self.last = Some((w.clone(), i.clone()));
        let mut i = i;
        self.begin(w, &mut i);
        Ok(i)
    }
    fn frame(&mut self, l: &Look) -> Result<Vec<u8>, String> {
        let m = self.model.as_mut().ok_or(t!("модель не загружена"))?;
        if let Some(x) = &self.motion {
            m.pose(&x.at(l.time));
        }
        if let Some(f) = &mut self.fall {
            f.kick(&l.kicks);
            let at = f.at(l.time);
            if let Some(b) = &self.bones {
                m.pose(&b.fallen(&at.iter().map(|x| (x.1.to_string(), x.2)).collect()));
            } else if let Some(p) = &mut self.player {
                p.hold(at.iter().map(|x| (x.0, x.2)).collect());
            }
        }
        if let Some(p) = &mut self.player {
            self.r.play(m, &p.at(l.time, l.cam.axes()), &l.cam).map_err(|e| tf!("Кадр не нарисован: {e:#}"))?;
        }
        // Без ветра вершины возвращаются на места, поэтому сдвиг считается всегда.
        self.r.sway(m, l.wind, l.time).map_err(|e| tf!("Кадр не нарисован: {e:#}"))?;
        let back = l.back.map_or(BACK, |c| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, 1.0]);
        let lines = if l.floor { floor(m.ball.0, m.ball.1, self.ground + l.level) } else { Default::default() };
        let light = l.sun.map_or(self.light, |s| fk_render::lighting::Light::from(s[0], s[1]));
        (self.r.wire, self.r.points) = (l.style == Style::Wire, l.style == Style::Points);
        // Точка в один пиксель при уменьшении кадра пропала бы.
        self.r.smooth = if l.style == Style::Points { fk_render::Smooth::Off } else { Default::default() };
        let mut draw = |back: [f32; 4]| {
            let item = fk_render::Item { model: self.model.as_ref().unwrap(), at: Default::default(), fade: 1.0, signs: true };
            self.r.world(&[item], &[], &[], &lines, &l.cam, &light, l.size.0, l.size.1, back).map_err(|e| tf!("Кадр не нарисован: {e:#}"))
        };
        let Some(path) = &l.scene else { return draw(back) };
        if self.scene.as_ref().is_none_or(|s| s.0 != *path) {
            let (w, h, px) = pictures(&self.assets, &[path.to_string()]).remove(0).unwrap_or_default();
            self.scene = Some((path.clone(), w, h, px));
        }
        // Прозрачность модели видна по двум кадрам, на чёрном и на белом: так картинка сзади видна и сквозь стекло.
        let (dark, bright) = (draw([0.0, 0.0, 0.0, 1.0])?, draw([1.0; 4])?);
        let (_, w, h, px) = self.scene.as_ref().unwrap();
        Ok(behind(&dark, &bright, (l.size.0 as usize, l.size.1 as usize), (*w, *h, px)))
    }
}
/// Подложить картинку под модель. `dark` и `bright` — один и тот же кадр на чёрном и на белом фоне: чем меньше они
/// отличаются, тем плотнее там модель. Картинка заполняет кадр целиком, лишнее по краям обрезается.
pub fn behind(dark: &[u8], bright: &[u8], size: (usize, usize), (pw, ph, px): (usize, usize, &[u8])) -> Vec<u8> {
    let mut out = dark.to_vec();
    if pw == 0 || ph == 0 || px.len() < pw * ph * 4 { return out }
    let k = (pw as f32 / size.0 as f32).min(ph as f32 / size.1 as f32);
    let from = [(pw as f32 - size.0 as f32 * k) / 2.0, (ph as f32 - size.1 as f32 * k) / 2.0];
    for y in 0..size.1 {
        for x in 0..size.0 {
            let i = (y * size.0 + x) * 4;
            let clear = (0..3).map(|c| bright[i + c].saturating_sub(dark[i + c])).max().unwrap() as u32;
            if clear == 0 { continue }
            let (u, v) = (((from[0] + (x as f32 + 0.5) * k) as usize).min(pw - 1), ((from[1] + (y as f32 + 0.5) * k) as usize).min(ph - 1));
            let p = &px[(v * pw + u) * 4..];
            for c in 0..3 { out[i + c] = (dark[i + c] as u32 + p[c] as u32 * clear / 255).min(255) as u8 }
        }
    }
    out
}
/// Тела словами.
pub fn describe(s: &Solids) -> String {
    if s.all.is_empty() {
        return String::new();
    }
    let mut t = tf!("тел {}", s.all.len());
    if !s.joints.is_empty() {
        t += &tf!(", сочленений {}", s.joints.len());
    }
    t + &if s.free() { tf!(", масса {:.1}", s.mass()).replace('.', ",") } else { t!(", неподвижно").into() }
}

/// Прочитать картинки; каких нет — `None`.
pub fn pictures(assets: &Assets, paths: &[String]) -> Vec<Option<(usize, usize, Vec<u8>)>> {
    paths.iter().map(|p| {
        if p.is_empty() { return None }
        let t = fk_model::dds::Texture::read(&assets.read(&Assets::normal(p, "textures")).ok()??).ok()?;
        Some((t.width, t.height, t.pixels().ok()?.concat()))
    }).collect()
}
/// Сведения о том, что моделью не является.
pub fn blank(home: Camera) -> Info {
    Info { home, source: String::new(), shapes: 0, triangles: 0, notes: vec![], motions: Default::default(), playing: None, live: false, solid: String::new(), falls: false, mimics: Default::default(), face: None, flat: Default::default(), nodes: Default::default(), way: None, marks: Default::default(), begun: Default::default(), levels: None }
}
/// Бассейн: светлое дно уступами и столбы, чтобы было видно глубину, прозрачность и рябь.
pub fn pool(w: Water) -> Scene {
    let mut s = Scene::default();
    let quad = |a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]| (vec![a, b, c, d], vec![[0u16, 1, 2], [0, 2, 3]]);
    for i in 0..8 {
        for j in 0..8 {
            // Дно опускается к дальнему краю.
            let (x, y, z) = (i as f32 * 128.0 - 512.0, j as f32 * 128.0 - 512.0, -24.0 - j as f32 * 36.0);
            let c = if (i + j) % 2 == 0 { [0.62, 0.56, 0.44, 1.0] } else { [0.36, 0.33, 0.28, 1.0] };
            let (v, t) = quad([x, y, z], [x + 128.0, y, z], [x + 128.0, y + 128.0, z], [x, y + 128.0, z]);
            s.sketch(t!("Дно"), Transform::default(), v, t, c, Default::default());
        }
    }
    for k in 0..4 {
        let (x, y) = (k as f32 * 240.0 - 360.0, 60.0 + k as f32 * 60.0);
        let b: Vec<[f32; 3]> = (0..8).map(|i| [x + if i & 1 == 0 { -16.0 } else { 16.0 }, y + if i & 2 == 0 { -16.0 } else { 16.0 }, if i & 4 == 0 { -320.0 } else { 90.0 }]).collect();
        s.sketch(t!("Столб"), Transform::default(), b, vec![[0, 1, 5], [0, 5, 4], [2, 7, 3], [2, 6, 7], [0, 6, 2], [0, 4, 6], [1, 3, 7], [1, 7, 5], [4, 5, 7], [4, 7, 6]], [0.55, 0.30, 0.20, 1.0], Default::default());
    }
    let verts = fk_model::nif::Verts { pos: vec![[-512.0, -512.0, 0.0], [512.0, -512.0, 0.0], [512.0, 512.0, 0.0], [-512.0, 512.0, 0.0]], ..Default::default() };
    s.meshes.push(fk_model::scene::Mesh { name: t!("Вода").into(), world: Transform::default(), verts, tris: vec![[0, 1, 2], [0, 2, 3]], material: fk_model::scene::Material::Water { look: Box::new(w), uv: false }, alpha: None, bones: vec![], parts: vec![], billboard: None, hang: None, at: Default::default() });
    s
}
/// Небольшой восьмигранник: метка места.
fn gem(s: &mut Scene, name: &str, at: Transform, r: f32, color: [f32; 4]) {
    let v = vec![[r, 0.0, 0.0], [-r, 0.0, 0.0], [0.0, r, 0.0], [0.0, -r, 0.0], [0.0, 0.0, r], [0.0, 0.0, -r]];
    let t = vec![[0, 2, 4], [2, 1, 4], [1, 3, 4], [3, 0, 4], [2, 0, 5], [1, 2, 5], [3, 1, 5], [0, 3, 5]];
    s.sketch(name, at, v, t, color, Default::default());
}
/// Камера к лицу: чуть сбоку от прямого взгляда. Люди и звери в моделях игры смотрят вдоль +Y, значит камера — навстречу.
#[cfg(any(windows, test))]
fn portrait(head: &Scene) -> Camera {
    Camera { yaw: std::f32::consts::PI + 0.3, pitch: 0.05, ..Camera::around(head) }
}
/// Кости скелета: тонкая полоса от каждого узла к его потомкам. Полоса привязана к своему узлу и движется вместе с ним.
pub fn bones(s: &mut Scene, nif: &Nif) {
    use fk_model::nif::Block;
    let (at, _) = fk_model::scene::walk(nif, &Default::default(), &Default::default(), &Default::default());
    let node = |r: usize| at.get(r).copied().flatten().filter(|_| matches!(nif.blocks[r], Block::Node { .. }));
    let size = (0..nif.blocks.len()).filter_map(node).flat_map(|t| t.t).fold(0.0f32, |m, x| m.max(x.abs()));
    for (i, b) in nif.blocks.iter().enumerate() {
        let Block::Node { children, .. } = b else { continue };
        // Корень стоит у ног: полосы от него к каждой крупной кости только мешали бы.
        if nif.roots.contains(&(i as i32)) { continue }
        let Some(home) = node(i) else { continue };
        let back = fk_model::particles::inverse(&home);
        let to: Vec<[f32; 3]> = children.iter().filter_map(|c| node(usize::try_from(*c).ok()?)).map(|t| back.point(t.t)).filter(|p| p.iter().any(|x| x.abs() > 1e-4)).collect();
        if to.is_empty() { continue }
        let k = size * 0.004 / home.s.max(1e-6);
        let pos = to.iter().flat_map(|b| [[k, 0.0, 0.0], [0.0, k, 0.0], [0.0, 0.0, k]].into_iter().flat_map(move |d| [[0.0; 3], *b].into_iter().flat_map(move |p| [-1.0, 1.0].map(|q| std::array::from_fn(|i| p[i] + d[i] * q))))).collect();
        let tris = (0..to.len() as u16 * 3).flat_map(|i| { let a = i * 4; [[a, a + 1, a + 2], [a + 1, a + 3, a + 2], [a + 2, a + 1, a], [a + 2, a + 3, a + 1]] }).collect();
        // Каркас рисуется без света, это треть яркости.
        s.sketch(t!("Скелет"), home, pos, tris, [2.0, 2.0, 2.2, 1.0], At { block: i, wire: true, ..Default::default() });
    }
}
/// Отметить узлы модели; возвращает замечания о тех, которых в ней нет.
pub fn mark(s: &mut Scene, nif: &Nif, names: &[String]) -> Vec<String> {
    if names.is_empty() { return vec![] }
    let (at, _) = fk_model::scene::walk(nif, &Default::default(), &Default::default(), &Default::default());
    let find = |n: &str| nif.blocks.iter().zip(&at).enumerate().find_map(|(i, (b, t))| if let fk_model::nif::Block::Node { av, .. } = b { t.filter(|_| av.o.name.eq_ignore_ascii_case(n)).map(|t| (i, t)) } else { None });
    let all: Vec<[f32; 3]> = at.iter().flatten().map(|t| t.t).collect();
    let size = (0..3).map(|i| { let v = all.iter().map(|p| p[i]); v.clone().fold(f32::MIN, f32::max) - v.fold(f32::MAX, f32::min) }).fold(1.0, f32::max);
    let mut lost = vec![];
    for n in names {
        match find(n) {
            Some((i, t)) => {
                gem(s, n, t, size * 0.02 / t.s.max(1e-6), [3.0, 2.0, 0.3, 1.0]);
                // Метка держится за кость: падает и движется вместе с ней.
                s.meshes.last_mut().unwrap().at = At { block: i, wire: true, ..Default::default() };
            }
            None => lost.push(tf!("В модели нет узла «{n}»")),
        }
    }
    lost
}
/// Поставить кости фигуры на эти места ещё до загрузки в видеокарту.
pub fn settle(s: &mut Scene, at: &fk_model::body::Places) {
    for m in &mut s.meshes {
        for b in &mut m.bones {
            if let Some(t) = at.get(&b.name.to_lowercase()) {
                b.rest = Some(*t);
            }
        }
        if let Some(t) = m.hang.as_ref().and_then(|(n, local)| Some(at.get(&n.to_lowercase())?.then(local))) {
            m.world = t;
        }
    }
}

/// Путь камеры: лента по ходу движения, начало зелёное, конец красный. `path` — рисовать ли её саму, `man` — ставить ли вместо человека брусок.
pub fn trail(s: &mut Scene, w: &fk_model::way::Way, path: bool, man: bool) {
    let p: Vec<[f32; 3]> = w.keys.iter().map(|k| k.t).collect();
    // Вместе с человеком в начале координат: у неподвижной камеры путь — одна точка, и метка вышла бы невидимой.
    let size = (0..3).map(|i| { let v = p.iter().map(|p| p[i]).chain([0.0]); v.clone().fold(f32::MIN, f32::max) - v.fold(f32::MAX, f32::min) }).fold(20.0, f32::max) * 0.01;
    // Человек ростом 128 в начале координат: иначе непонятно, далеко ли камера.
    let b: Vec<[f32; 3]> = (0..8).map(|i| [if i & 1 == 0 { -18.0 } else { 18.0 }, if i & 2 == 0 { -12.0 } else { 12.0 }, if i & 4 == 0 { 0.0 } else { 128.0 }]).collect();
    if man { s.sketch(t!("Рост человека"), Transform::default(), b, vec![[0, 1, 5], [0, 5, 4], [2, 7, 3], [2, 6, 7], [0, 6, 2], [0, 4, 6], [1, 3, 7], [1, 7, 5], [4, 5, 7], [4, 7, 6]], [0.5, 0.5, 0.55, 1.0], Default::default()); }
    if !path { return }
    if p.len() > 1 {
        let v = p.iter().flat_map(|q| [[q[0], q[1], q[2] - size], [q[0], q[1], q[2] + size]]).collect();
        let t = (0..p.len() as u16 - 1).flat_map(|i| { let a = i * 2; [[a, a + 1, a + 2], [a + 1, a + 3, a + 2], [a + 2, a + 1, a], [a + 2, a + 3, a + 1]] }).collect();
        s.sketch(&w.name, Transform::default(), v, t, [0.8, 2.2, 2.8, 1.0], Default::default());
    }
    if let (Some(a), Some(b)) = (w.keys.first(), w.keys.last()) {
        gem(s, t!("Начало"), Transform { s: 1.0, ..*a }, size * 4.0, [0.4, 2.8, 0.5, 1.0]);
        if p.len() > 1 { gem(s, t!("Конец"), Transform { s: 1.0, ..*b }, size * 4.0, [3.0, 0.5, 0.4, 1.0]) }
    }
}

/// Каркасы всех тел: жёлтые могут падать, синие закреплены. `named` — тела следуют за костями скелета.
pub fn net(s: &mut Scene, solids: &Solids, named: bool) {
    for x in &solids.all {
        // Каркас рисуется без света, это треть яркости.
        let color = if x.rigid.free() { [2.8, 2.4, 0.3, 1.0] } else { [0.8, 2.2, 2.8, 1.0] };
        let (v, tris) = fk_physics::wire(x);
        // Номера вершин при рисовании двухбайтовые: большая сетка делится.
        for part in tris.chunks(20_000) {
            let mut new = std::collections::HashMap::new();
            let mut pos = vec![];
            let t = part.iter().map(|t| t.map(|i| *new.entry(i).or_insert_with(|| { pos.push(v[i as usize]); pos.len() as u16 - 1 }))).collect();
            s.sketch(&x.name, x.home, pos, t, color, At { block: x.node, wire: true, ..Default::default() });
            if named {
                s.meshes.last_mut().unwrap().hang = Some((x.name.clone(), Transform::default()));
            }
        }
    }
}

#[cfg(windows)]
impl Direct {
    fn solids(&mut self, w: &Want, path: &str) -> Solids {
        let none = Default::default();
        let Some(a) = &w.actor else {
            let own;
            let nif = match &self.player {
                Some(p) => p.nif(),
                None => match open(&self.assets, path) {
                    Ok(n) => { own = n; &own }
                    Err(_) => return none,
                },
            };
            let (at, _) = fk_model::scene::walk(nif, &Default::default(), &Default::default(), &Default::default());
            return Solids::new(nif, &at);
        };
        let Ok(nif) = open(&self.assets, &Assets::normal(&a.skeleton, "meshes")) else { return none };
        let bones = Skeleton::new(&nif);
        // Падение начинается из обычной стойки.
        let all = motions(&self.assets, a);
        let pose = stand(&all, a.female).and_then(|n| motion(&self.assets, a, n).ok()).map_or(bones.rest.clone(), |m| m.at(0.0));
        let at: Vec<Option<Transform>> = nif.blocks.iter().map(|b| if let fk_model::nif::Block::Node { av, .. } = b { pose.get(&av.o.name.to_lowercase()).copied() } else { None }).collect();
        self.bones = Some(bones);
        Solids::new(&nif, &at)
    }
    /// Включить движение, о котором просит окно.
    fn begin(&mut self, w: &Want, i: &mut Info) {
        i.marks = Default::default();
        if let Some(f) = &mut self.fall {
            // Сколько падать: пока всё не ляжет, но не дольше десяти секунд, и ещё секунда посмотреть.
            let long = (1..=20).map(|k| k as f32 / 2.0).find(|t| {
                f.at(*t);
                f.still()
            }).unwrap_or(10.0);
            i.playing = Some((String::new(), long + 1.0));
            return;
        }
        if let Some(a) = &w.actor {
            // Событие записи само находит движение, но выбранное человеком важнее.
            let begun = w.event.as_ref().map(|(graph, e)| begun(&self.assets, &a.skeleton, graph, e, &mut self.graphs));
            let own = begun.as_ref().filter(|_| w.motion.is_none()).and_then(|v| v.iter().find(|n| i.motions.contains(n)).cloned());
            i.begun = begun.unwrap_or_default().into();
            self.motion = self.start(a, w.motion.as_deref().or(own.as_deref()), i);
        } else if let Some(p) = &mut self.player {
            let own = p.idle().map(String::from).filter(|_| w.motion.is_none());
            // Знамя или фонарь качается сразу, как в игре.
            i.live |= own.is_some();
            let name = w.motion.as_deref().or(own.as_deref()).filter(|n| !n.is_empty());
            // У вспышки имени нет, есть только длительность.
            i.playing = p.choose(name).zip(name).map(|(long, n)| (n.to_string(), long)).or(p.once().map(|t| (String::new(), t)));
        }
    }
    /// Включить движение; о неудаче — замечание, модель при этом остаётся в обычной позе.
    fn start(&mut self, a: &Actor, want: Option<&str>, i: &mut Info) -> Option<Motion> {
        let m = self.model.as_mut()?;
        let name = match want {
            Some(n) => n.to_string(),
            None => stand(&i.motions, a.female)?.clone(),
        };
        let got = if name.is_empty() { None } else { Some(motion(&self.assets, a, &name)) };
        match got {
            Some(Ok(x)) => {
                m.pose(&x.at(0.0));
                i.playing = Some((name, x.clip.duration));
                i.marks = x.clip.marks.clone().into();
                Some(x)
            }
            other => {
                if let Some(Err(e)) = other {
                    i.notes.push(e);
                }
                if let Ok(n) = open(&self.assets, &Assets::normal(&a.skeleton, "meshes")) {
                    m.pose(&Skeleton::new(&n).rest);
                }
                None
            }
        }
    }
}
#[cfg(windows)]
const BACK: [f32; 4] = [0.16, 0.17, 0.19, 1.0];

pub fn open(assets: &Assets, path: &str) -> Result<Nif, String> {
    let b = assets.read(path).map_err(|e| format!("{path}: {e:#}"))?.ok_or_else(|| tf!("{path}: файла нет"))?;
    Nif::read(&b).map_err(|e| format!("{path}: {e:#}"))
}

/// Движение, готовое к показу.
pub struct Motion {
    places: Skeleton,
    bones: hkx::Skeleton,
    pub clip: hkx::Clip,
}
impl Motion {
    pub fn at(&self, time: f32) -> body::Places {
        self.places.pose(&self.bones, &self.clip, time)
    }
}

/// Папка существа: в ней лежат и скелет, и движения.
fn home(skeleton: &str) -> Option<String> {
    let p = Assets::normal(skeleton, "meshes");
    Some(p.rsplitn(3, '\\').nth(2)?.to_string())
}

/// Все движения существа, пути от его папки `animations`.
pub fn motions(assets: &Assets, a: &Actor) -> Vec<String> {
    let Some(dir) = home(&a.skeleton).map(|d| format!("{d}\\animations\\")) else { return vec![] };
    assets.list(&dir, ".hkx").into_iter().map(|p| p[dir.len()..].to_string()).collect()
}

/// Прочитанные графы поведения: файл → что какое событие начинает.
pub type Graphs = HashMap<String, HashMap<String, Vec<String>>>;
/// Движения, которые начнёт событие, под теми же именами, что в [`motions`]. Сначала спрашивается граф из записи, затем
/// остальные графы этого существа: главный граф передаёт событие им.
pub fn begun(assets: &Assets, skeleton: &str, graph: &str, event: &str, known: &mut Graphs) -> Vec<String> {
    let Some(home) = home(skeleton).filter(|_| !event.is_empty()) else { return vec![] };
    let first = Assets::normal(graph, "meshes");
    let mut files = assets.list(&format!("{home}\\behaviors\\"), ".hkx");
    files.sort_by_key(|f| *f != first);
    let mut out: Vec<String> = vec![];
    for f in files {
        let g = known.entry(f.clone()).or_insert_with(|| assets.read(&f).ok().flatten().and_then(|b| hkx::Hkx::read(&b).ok()).map(|h| h.plays).unwrap_or_default());
        for clip in g.get(&event.to_lowercase()).into_iter().flatten() {
            let n = clip.to_lowercase().replace('/', "\\");
            let n = n.strip_prefix("animations\\").unwrap_or(&n).to_string();
            if !out.contains(&n) { out.push(n) }
        }
    }
    out
}
/// Стойка, в которой NPC показывается сразу.
pub fn stand(all: &[String], female: bool) -> Option<&String> {
    let find = |n: &str| all.iter().find(|x| x.as_str() == n);
    // У людей общей стойки нет: она своя у каждого пола.
    find(if female { "female\\mt_idle.hkx" } else { "male\\mt_idle.hkx" }).or_else(|| ["mt_idle.hkx", "idle.hkx", "mtidle.hkx", "mainidle.hkx"].into_iter().find_map(find)).or_else(|| all.iter().filter(|x| x.contains("idle")).min_by_key(|x| (x.len(), x.as_str())))
}

/// Прочитать движение вместе со скелетом Havok, к костям которого оно привязано.
pub fn motion(assets: &Assets, a: &Actor, name: &str) -> Result<Motion, String> {
    let read = |p: &str| -> Result<hkx::Hkx, String> {
        let b = assets.read(p).map_err(|e| format!("{p}: {e:#}"))?.ok_or_else(|| tf!("{p}: файла нет"))?;
        hkx::Hkx::read(&b).map_err(|e| format!("{p}: {e:#}"))
    };
    let nif = Assets::normal(&a.skeleton, "meshes");
    let places = Skeleton::new(&open(assets, &nif)?);
    let hk = format!("{}.hkx", nif.strip_suffix(".nif").unwrap_or(&nif));
    // Рядом с основным скелетом в файле лежит упрощённый, для физики. У зверорас своего файла нет: подходит соседний,
    // в котором больше всего знакомых костей.
    let files = if assets.find(&hk).is_some() { vec![hk.clone()] } else { assets.list(&nif[..nif.rfind('\\').map_or(0, |i| i + 1)], ".hkx") };
    let known = |s: &hkx::Skeleton| s.bones.iter().filter(|b| places.rest.contains_key(&b.name.to_lowercase())).count();
    let bones = files.iter().filter_map(|f| read(f).ok()).flat_map(|h| h.skeletons).max_by_key(known).filter(|s| known(s) > 0).ok_or_else(|| tf!("{hk}: скелета Havok нет"))?;
    let path = format!("{}\\animations\\{name}", home(&a.skeleton).unwrap_or_default());
    let clip = read(&path)?.clips.into_iter().next().ok_or_else(|| tf!("{path}: движения нет"))?;
    Ok(Motion { places, bones, clip })
}

/// NPC целиком: тело, одежда и голова на скелете расы. Второе — чего не хватило.
/// Фигура, замечания и сделанные по ходу картинки: путь → содержимое.
pub type Figure = (Scene, Vec<String>, HashMap<String, Vec<u8>>);
pub fn figure(assets: &Assets, a: &Actor) -> Result<Figure, String> {
    figure_with(assets, a).map(|x| x.0)
}
/// То же и место в сцене, с которого начинается голова.
pub fn figure_with(assets: &Assets, a: &Actor) -> Result<(Figure, usize), String> {
    let bones = Skeleton::new(&open(assets, &Assets::normal(&a.skeleton, "meshes"))?);
    let mut notes = a.notes.clone();
    let all = std::cell::RefCell::new(Scene::default());
    let add = |part: &Part, ready: Option<Nif>, hidden: u32, notes: &mut Vec<String>| {
        let mut s = match ready.map_or_else(|| open(assets, &Assets::normal(&part.path, "meshes")), Ok) {
            Ok(n) => Scene::new(&n),
            Err(e) => {
                notes.push(e);
                return;
            }
        };
        if let Some(t) = &part.thin {
            match open(assets, &Assets::normal(t, "meshes")) {
                Ok(n) => notes.extend(body::blend(&mut s, &Scene::new(&n), a.weight).into_iter().map(|x| tf!("{}: «{x}» не меняется с весом", part.path))),
                Err(e) => notes.push(e),
            }
        }
        body::paint(&mut s, a.skin, a.hair, part.skin.as_ref());
        let missed = swap(&mut s, &part.swaps);
        if !missed.is_empty() {
            let have: Vec<&str> = s.meshes.iter().map(|m| m.name.as_str()).collect();
            notes.push(tf!("{}: в модели нет формы «{}», есть «{}»", part.from, missed.join("», «"), have.join("», «")));
        }
        let lost = bones.dress(&mut s);
        if !lost.is_empty() {
            notes.push(tf!("{}: в скелете нет костей {}", part.path, lost.join(", ")));
        }
        s.meshes.iter_mut().for_each(|m| body::hide(m, hidden));
        s.meshes.retain(|m| !m.tris.is_empty());
        all.borrow_mut().meshes.append(&mut s.meshes);
        notes.append(&mut s.notes);
    };
    a.parts.iter().for_each(|p| add(p, None, p.hidden, &mut notes));
    let body = all.borrow().meshes.len();
    let face = Part { path: a.face.clone(), ..Default::default() };
    let file = if a.face.is_empty() { None } else { assets.read(&Assets::normal(&a.face, "meshes")).ok().flatten() };
    let mut made = HashMap::new();
    // Готовый файл чужого NPC верен; у своего запись могла измениться после его создания.
    let shop = Shop::new(assets);
    let fresh = a.sheet.as_ref().filter(|f| file.is_none() || a.mine || !f.mimic.is_empty()).and_then(|f| match shop.head(f) {
        Ok(b) => (!f.mimic.is_empty() || file.as_ref().is_none_or(|x| facegen::apart(x, &b.nif).is_none_or(|d| d > 0.1))).then_some((f, b)),
        Err(e) => {
            notes.push(tf!("Голова по записи не собралась: {e:#}"));
            None
        }
    });
    match (fresh, file) {
        (Some((f, b)), file) => {
            // Проба мимики и лицо расы — не повод обновлять файл.
            if f.mimic.is_empty() && !a.face.is_empty() {
                notes.push(if file.is_some() { t!("Файл FaceGen не совпадает с записью: показано лицо по записи. Обновить файл: «Запись → Лица NPC»") } else { t!("Нет файла FaceGen: лицо собрано по записи. Создать файл: «Запись → Лица NPC»") }.into());
            }
            notes.extend(b.notes);
            let (dots, n) = shop.skin(f);
            notes.extend(n);
            made.insert(f.tint(), facegen::pack_plain(&dots));
            match Nif::read(&b.nif) {
                Ok(n) => add(&face, Some(n), a.covered, &mut notes),
                Err(e) => notes.push(tf!("Собранная голова не читается: {e:#}")),
            }
        }
        (None, Some(_)) => add(&face, None, a.covered, &mut notes),
        (None, None) if !a.head.is_empty() => {
            notes.push(t!("Нет файла FaceGen: голова собрана из общих частей, без черт лица этого NPC").into());
            a.head.iter().for_each(|p| add(p, None, a.covered, &mut notes));
        }
        _ => {}
    }
    let mut all = all.into_inner();
    if all.meshes.is_empty() {
        return Err(tf!("У NPC нет ни одной модели\n{}", notes.join("\n")));
    }
    all.notes = vec![];
    Ok(((all, notes, made), body))
}

/// Подставить текстуры из записи. Возвращает формы, которых в модели нет.
pub fn swap(s: &mut Scene, swaps: &[Swap]) -> Vec<String> {
    let mut missed = vec![];
    for w in swaps {
        // Имена в модели могут повторяться: тогда форму выбирает номер.
        let name = w.shape.to_lowercase();
        let same: Vec<usize> = s.meshes.iter().enumerate().filter(|(_, m)| m.name.to_lowercase() == name).map(|x| x.0).collect();
        // В старых записях имя формы бывает прежним, а номер верным («horse:0» вместо «HorseBody:0»).
        let by_index = usize::try_from(w.index).ok().filter(|i| *i < s.meshes.len());
        let hit = same.iter().find(|i| **i as i32 == w.index).or(same.first()).copied().or(by_index);
        let Some(m) = hit.map(|i| &mut s.meshes[i]) else {
            missed.push(w.shape.clone());
            continue;
        };
        if let Material::Lighting { textures, .. } = &mut m.material {
            body::put(textures, &w.textures);
        }
    }
    missed
}

#[cfg(test)]
mod tests {
    use super::*;
    use fk_model::nif::{Lighting, Transform, Verts};
    use fk_model::scene::{Material, Mesh, Scene};
    /// Картинка видна там, где нет модели, и просвечивает сквозь стекло; сама модель не меняется.
    #[test]
    fn a_picture_stands_behind_the_model() {
        // Четыре точки: пусто, плотная красная, наполовину прозрачная серая, пусто.
        let dark = [[0, 0, 0, 255], [200, 0, 0, 255], [50, 50, 50, 255], [0, 0, 0, 255u8]].concat();
        let bright = [[255, 255, 255, 255], [200, 0, 0, 255], [178, 178, 178, 255], [255, 255, 255, 255u8]].concat();
        let picture = [[0, 0, 255, 255], [0, 255, 0, 255], [0, 0, 255, 255], [0, 255, 0, 255u8]].concat();
        let out = behind(&dark, &bright, (2, 2), (2, 2, &picture));
        let at = |i: usize| [out[i * 4], out[i * 4 + 1], out[i * 4 + 2]];
        assert_eq!((at(0), at(1), at(3)), ([0, 0, 255], [200, 0, 0], [0, 255, 0]));
        assert_eq!(at(2), [50, 50, 178], "сквозь стекло видна половина картинки");
        // Широкая картинка в узком кадре обрезается по бокам, а не сплющивается.
        let wide: Vec<u8> = (0..8).flat_map(|x| [x * 10, 0, 0, 255]).collect();
        let out = behind(&[0, 0, 0, 255].repeat(2), &[255; 8], (1, 2), (8, 1, &wide));
        assert!((out[0] as i32 - 40).abs() <= 10, "{out:?}");
        assert_eq!(behind(&dark, &bright, (2, 2), (0, 0, &[])), dark, "картинки нет — кадр как есть");
    }
    #[test]
    fn the_portrait_is_taken_from_the_front() {
        let mut head = Scene { meshes: vec![], ..Default::default() };
        head.sketch("голова", Transform { t: [0.0, 5.0, 120.0], ..Default::default() }, vec![[-8.0, -10.0, -10.0], [8.0, 10.0, 10.0], [8.0, -10.0, 10.0]], vec![[0, 1, 2]], [1.0; 4], Default::default());
        let c = portrait(&head);
        let e = c.eye();
        let d = [e[0] - c.target[0], e[1] - c.target[1]];
        assert!(d[1] > 0.0 && d[1] > d[0].abs() * 2.0, "камера не перед лицом: {d:?}");
    }
    #[test]
    fn a_skeleton_is_drawn_by_its_bones() {
        use fk_model::nif::{Av, Block, Object};
        let node = |n: &str, z: f32, kids: Vec<i32>| Block::Node { av: Av { o: Object { name: n.into(), ..Default::default() }, tr: Transform { t: [0.0, 0.0, z], ..Default::default() }, ..Default::default() }, children: kids, billboard: None, only: None };
        // Корень, таз, спина, голова: полосы идут от таза, а не от корня.
        let nif = Nif { bs: 100, blocks: vec![node("Root", 0.0, vec![1]), node("Pelvis", 60.0, vec![2]), node("Spine", 30.0, vec![3]), node("Head", 20.0, vec![])], kinds: vec!["NiNode".into(); 4], roots: vec![0], names: vec![], unread: vec![], broken: vec![] };
        let mut s = Scene { meshes: vec![], ..Default::default() };
        bones(&mut s, &nif);
        assert_eq!((s.meshes.len(), s.meshes.iter().map(|m| m.tris.len()).sum::<usize>()), (2, 2 * 12));
        let z: Vec<f32> = s.meshes.iter().flat_map(|m| m.verts.pos.iter().map(|p| m.world.point(*p)[2])).collect();
        assert!(z.iter().copied().fold(f32::MAX, f32::min) > 59.0 && z.iter().copied().fold(0.0, f32::max) > 109.0);
        assert!(mark(&mut s, &nif, &["head".into()]).is_empty() && s.meshes.len() == 3 && s.meshes[2].world.t == [0.0, 0.0, 110.0]);
    }
    #[test]
    fn a_calm_stand_is_chosen() {
        let v = |l: &[&str]| l.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let man = v(&["female\\mt_idle.hkx", "idlehoe.hkx", "male\\mt_idle.hkx", "mt_run.hkx"]);
        assert_eq!((stand(&man, true), stand(&man, false)), (Some(&man[0]), Some(&man[2])));
        let falmer = v(&["attack.hkx", "idle_a.hkx", "mtidle.hkx"]);
        assert_eq!(stand(&falmer, true), Some(&falmer[2]));
        assert_eq!((stand(&v(&["run.hkx"]), false), stand(&v(&["sit_idle_long.hkx", "h2hidle.hkx"]), false).cloned()), (None, Some("h2hidle.hkx".into())));
    }
    #[test]
    fn textures_from_the_record_replace_those_of_the_model() {
        let mesh = |n: &str| Mesh { name: n.into(), world: Transform::default(), verts: Verts::default(), tris: vec![], material: Material::Lighting { p: Lighting::default(), textures: vec!["старая".into(), "старая_n".into()] }, alpha: None, bones: vec![], parts: vec![], billboard: None, hang: None, at: Default::default() };
        let mut s = Scene { meshes: vec![mesh("Лезвие"), mesh("Лезвие"), mesh("Рукоять")], ..Default::default() };
        let set = |c: &str, mask: &str| { let mut t: [String; 8] = Default::default(); t[0] = c.into(); t[2] = mask.into(); t };
        let missed = swap(&mut s, &[Swap { shape: "лезвие".into(), index: 1, textures: set("новая", "маска") }, Swap { shape: "Нет".into(), index: 7, textures: set("x", "") }, Swap { shape: "ручка:2".into(), index: 2, textures: set("обмотка", "") }]);
        let tex = |i: usize| if let Material::Lighting { textures, .. } = &s.meshes[i].material { textures.clone() } else { vec![] };
        assert_eq!((missed, tex(0), &tex(1)[..2], tex(1)[5].as_str()), (vec!["Нет".to_string()], vec!["старая".to_string(), "старая_n".into()], &["новая".to_string(), "старая_n".into()][..], "маска"));
        assert_eq!(tex(2)[0], "обмотка", "имя прежнее, а номер верный");
    }
    /// Начерченные кости и метка идут за своими узлами: без этого скелет в «Падении» стоял на месте.
    #[test]
    fn drawn_bones_follow_their_nodes() {
        use fk_model::nif::{Av, Block, Object};
        use fk_model::play::Player;
        let node = |n: &str, t: [f32; 3], kids: Vec<i32>| Block::Node { av: Av { o: Object { name: n.into(), ..Default::default() }, tr: Transform { t, ..Default::default() }, ..Default::default() }, children: kids, billboard: None, only: None };
        let n = Nif { bs: 100, blocks: vec![node("Root", [0.0; 3], vec![1]), node("Hip", [10.0, 0.0, 100.0], vec![2]), node("Shin", [0.0, 0.0, -50.0], vec![3]), node("Foot", [0.0, 20.0, -40.0], vec![])], roots: vec![0], kinds: vec!["NiNode".into(); 4], names: vec![], unread: vec![], broken: vec![] };
        let mut s = Scene::default();
        bones(&mut s, &n);
        assert!(mark(&mut s, &n, &["Shin".into()]).is_empty());
        assert_eq!(s.meshes.len(), 3, "бедро, голень и метка");
        // Конец полосы голени — там, где ступня.
        let ends = |s: &Scene, w: &[Transform]| s.meshes[1].verts.pos.iter().map(|p| w[1].point(*p)).fold([f32::MAX; 3], |m, p| std::array::from_fn(|i| m[i].min(p[i])));
        let home: Vec<Transform> = s.meshes.iter().map(|m| m.world).collect();
        assert!((ends(&s, &home)[2] - 10.0).abs() < 1.0, "{:?}", ends(&s, &home));
        let mut p = Player::any(n, &mut s);
        p.hold([(2, Transform { t: [500.0, 0.0, 0.0], ..Default::default() })].into());
        let f = p.at(0.0, ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]));
        let w: Vec<Transform> = f.states.iter().map(|x| x.world).collect();
        assert_eq!((w[0].t, w[1].t, w[2].t), ([10.0, 0.0, 100.0], [500.0, 0.0, 0.0], [500.0, 0.0, 0.0]));
        assert!((ends(&s, &w)[2] + 40.0).abs() < 1.0);
    }
}
