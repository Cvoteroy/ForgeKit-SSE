//! Редактор скриптов Papyrus и код фрагментов.
use super::*;
use crate::jobs::{Job, Poll};
use eframe::egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat};
use eframe::egui::{Color32, FontId};
use fk_core::deeds::Shelf;
use fk_core::fragments::{self, Entry, Slot};
use fk_core::papyrus::{self, Env};
use fk_core::papyrus_ast::Diag;
use std::path::PathBuf;

pub struct Doc {
    pub name: String,
    pub path: PathBuf,
    pub text: String,
    saved: Option<String>,
    pub diags: Vec<Diag>,
    checked: String,
    changed: Instant,
    job: (String, LayoutJob),
    jump: Option<(u32, u32)>,
    /// Что выделить и вернуть ли внимание в код.
    select: Option<((usize, usize), bool)>,
    /// Найденное, пока внимание в поле поиска: само поле кода без внимания выделения не держит.
    found: Option<(usize, usize)>,
}
impl Doc {
    fn field(&self) -> egui::Id {
        egui::Id::unique(("codetext", &self.name))
    }
    /// Где стоим: найденное или выделенное.
    fn here(&self, ctx: &egui::Context) -> Option<(usize, usize)> {
        self.found.or_else(|| typing::selection(ctx, self.field()))
    }
    fn dirty(&self) -> bool {
        self.saved.as_ref() != Some(&self.text)
    }
    fn errors(&self) -> usize {
        self.diags.iter().filter(|d| !d.warn).count()
    }
}

struct ScriptRow {
    name: String,
    key: String,
    has_source: bool,
}

enum PluginScripts {
    Loading(Job<HashSet<String>>),
    Ready(HashSet<String>),
}

fn script_rows(sources: Vec<String>, compiled: Vec<String>) -> Vec<ScriptRow> {
    let mut rows = std::collections::BTreeMap::new();
    for name in sources {
        rows.insert(name.to_lowercase(), (name, true));
    }
    for name in compiled {
        rows.entry(name.to_lowercase()).or_insert((name, false));
    }
    rows.into_iter().map(|(key, (name, has_source))| ScriptRow { name, key, has_source }).collect()
}

/// Исходники и имена всех скриптов; собирается в фоне вместе со списком собранных.
pub struct Sources {
    env: Env,
    rows: Vec<ScriptRow>,
}
impl Sources {
    pub fn new(data: &std::path::Path, lib: &Arc<Library>) -> Sources {
        let env = Env::of_data(data, Some(lib.clone()));
        let rows = script_rows(env.names(), lib.names());
        Sources { env, rows }
    }
}

/// Правка текста скрипта, сделанная вместе с правкой записи: отменяются они одновременно.
struct Linked {
    script: String,
    sig: Sig,
    func: String,
    added: bool,
    code: String,
    /// Текст без фрагмента и с ним сразу после правки.
    without: String,
    with: String,
}

#[derive(Default)]
pub struct Code {
    linked: HashMap<u64, Linked>,
    /// Исходники, изменённые схемой и листом разговора: по шагу отмены — имя, что было, что стало.
    woven: HashMap<u64, Vec<(String, Option<String>, String)>>,
    pub docs: Vec<Doc>,
    cur: usize,
    env: Option<Env>,
    rows: Vec<ScriptRow>,
    sources_only: bool,
    plugin_only: bool,
    plugin_scripts: Option<(u64, PluginScripts)>,
    q: String,
    find: String,
    /// Поле поиска ждёт ввода.
    asks: bool,
    /// На что заменить; `None` — замену не показываем.
    swap: Option<String>,
    /// К какой строке перейти.
    line: Option<String>,
    /// Полный вывод компилятора CK.
    out: String,
    ext: Option<(String, Receiver<Result<(bool, Vec<Diag>, String), String>>)>,
    frags: Option<(Key, u64, Vec<Entry>, String, Option<String>)>,
    pub assist: super::assist::Assist,
    /// Время изменения файлов открытых скриптов и когда на них смотрели.
    seen: HashMap<PathBuf, std::time::SystemTime>,
    looked: Option<Instant>,
}
impl Code {
    pub fn dirty(&self) -> bool {
        self.docs.iter().any(|d| d.dirty())
    }
    pub fn set_sources(&mut self, s: Sources) {
        self.env = Some(s.env);
        self.rows = s.rows;
        // Появились новые определения: открытые скрипты нужно проверить заново.
        self.docs.iter_mut().for_each(|d| d.checked = "\0".into());
    }
    fn source_saved(&mut self, name: &str) {
        let key = name.to_lowercase();
        match self.rows.binary_search_by(|row| row.key.cmp(&key)) {
            Ok(i) => self.rows[i].has_source = true,
            Err(i) => self.rows.insert(i, ScriptRow { name: name.into(), key, has_source: true }),
        }
    }
    /// Момент последней правки несохранённых скриптов.
    pub fn changed(&self) -> Option<Instant> {
        self.docs.iter().filter(|d| d.dirty()).map(|d| d.changed).max()
    }
    pub fn unsaved(&self) -> Vec<fk_core::recovery::Script> {
        self.docs.iter().filter(|d| d.dirty()).map(|d| fk_core::recovery::Script { name: d.name.clone(), path: d.path.clone(), text: d.text.clone() }).collect()
    }
    /// Открыть скрипт из файла восстановления. Сохранённым считается то, что лежит на диске.
    pub fn restore(&mut self, s: fk_core::recovery::Script) {
        let saved = std::fs::read(&s.path).ok().map(|b| unix(papyrus::decode_source(&b)));
        self.docs.push(Doc { name: s.name, path: s.path, saved, text: s.text, diags: vec![], checked: "\0".into(), changed: Instant::now(), select: None, found: None, job: Default::default(), jump: None });
    }
    /// Имя скрипта, открытого в редакторе.
    pub fn current(&self) -> Option<String> {
        self.docs.get(self.cur).map(|d| d.name.clone())
    }
    pub(super) fn at(&self, name: &str) -> Option<usize> {
        self.docs.iter().position(|d| d.name.eq_ignore_ascii_case(name))
    }
}
fn unix(s: String) -> String {
    if s.contains('\r') { s.replace("\r\n", "\n").replace('\r', "\n") } else { s }
}

const KEYWORDS: &[&str] = &[
    "as", "auto", "autoreadonly", "conditional", "else", "elseif", "endevent", "endfunction", "endif", "endproperty", "endstate", "endwhile", "event", "extends", "false", "function", "global", "hidden", "if", "import", "length", "native", "new", "none", "parent", "property", "return", "scriptname", "self", "state", "true", "while",
];
const TYPES: &[&str] = &["bool", "float", "int", "string"];

/// Раскраска по байтам: комментарии, строки, числа, ключевые слова.
fn highlight(t: &str, size: f32) -> LayoutJob {
    let b = t.as_bytes();
    let mut job = LayoutJob { text: t.to_string(), ..Default::default() };
    job.wrap.max_width = f32::INFINITY;
    let (plain, com, st, num, kw, ty, call) = (
        // Простому тексту цвет даёт само поле: его можно сменить в настройках.
        Color32::PLACEHOLDER, Color32::from_rgb(120, 150, 110), Color32::from_rgb(214, 157, 133), Color32::from_rgb(181, 206, 168), Color32::from_rgb(110, 165, 225), Color32::from_rgb(90, 200, 180), Color32::from_rgb(220, 215, 165),
    );
    let font = FontId::monospace(size);
    let mut push = |a: usize, e: usize, c: Color32| {
        if a < e {
            match job.sections.last_mut() {
                Some(l) if l.format.color == c => l.byte_range.end = e.into(),
                _ => job.sections.push(egui::text::LayoutSection { leading_space: 0.0, wrap_indent: 0.0, byte_range: a.into()..e.into(), format: TextFormat::simple(font.clone(), c) }),
            }
        }
    };
    let find = |from: usize, pat: &str| t.get(from..).and_then(|s| s.find(pat)).map_or(b.len(), |n| from + n + pat.len());
    let mut i = 0;
    while i < b.len() {
        let s = i;
        match b[i] {
            b';' if b.get(i + 1) == Some(&b'/') => {
                i = find(i + 2, "/;");
                push(s, i, com);
            }
            b';' => {
                i = t[i..].find('\n').map_or(b.len(), |n| i + n);
                push(s, i, com);
            }
            b'{' => {
                i = find(i + 1, "}");
                push(s, i, com);
            }
            b'"' => {
                i += 1;
                while i < b.len() && b[i] != b'"' && b[i] != b'\n' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                i = (i + 1).min(b.len());
                while !t.is_char_boundary(i) {
                    i += 1;
                }
                push(s, i, st);
            }
            c if c.is_ascii_digit() => {
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'.') {
                    i += 1;
                }
                push(s, i, num);
            }
            c if c.is_ascii_alphabetic() || c == b'_' => {
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                    i += 1;
                }
                let w = t[s..i].to_ascii_lowercase();
                let col = if KEYWORDS.contains(&w.as_str()) { kw } else if TYPES.contains(&w.as_str()) { ty } else if b.get(i) == Some(&b'(') { call } else { plain };
                push(s, i, col);
            }
            _ => {
                i += 1;
                while !t.is_char_boundary(i) {
                    i += 1;
                }
                push(s, i, plain);
            }
        }
    }
    job
}

/// Поле с раскраской. Возвращает вывод виджета, чтобы вызвавший дорисовал своё.
fn code_field(ui: &mut Ui, id: egui::Id, text: &mut String, cache: &mut (String, LayoutJob), rows: usize) -> egui::text_edit::TextEditOutput {
    let size = 13.0;
    let mut lay = |ui: &Ui, b: &dyn egui::TextBuffer, _: f32| {
        if cache.0 != b.as_str() || cache.1.text.is_empty() {
            *cache = (b.as_str().to_string(), highlight(b.as_str(), size));
        }
        ui.ctx().fonts_mut(|f| f.layout_job(cache.1.clone()))
    };
    // Пометка для Ctrl+Z: в этом поле отмена относится к тексту.
    ui.data_mut(|d| d.insert_temp(id, true));
    let (ink, paper) = ui.data(|d| d.get_temp(egui::Id::unique("sheet"))).unwrap_or((Color32::from_gray(215), ui.visuals().text_edit_bg_color()));
    let o = egui::TextEdit::multiline(text).id(id).code_editor().text_color(ink).background_color(paper).desired_width(f32::INFINITY).desired_rows(rows).layouter(&mut lay).show(ui);
    crate::named(o.response.response.clone(), t!("Код Papyrus"));
    o
}

/// Записать файл скрипта, если он изменился; прежний уходит в резервные копии.
pub(super) fn write_backed(p: &std::path::Path, b: &[u8]) -> anyhow::Result<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    if std::fs::read(p).is_ok_and(|o| o != b) {
        let dir = env::config_dir().join("backups").join("Scripts");
        std::fs::create_dir_all(&dir)?;
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let n = p.file_name().unwrap_or_default().to_string_lossy();
        std::fs::copy(p, dir.join(format!("{n}.{}.bak", env::utc_stamp(secs))))?;
    }
    fk_core::plugin::write_atomic(p, b)
}

/// Открыть файл той программой, которая назначена ему в системе.
fn open_outside(p: &std::path::Path) -> std::io::Result<()> {
    std::process::Command::new(if cfg!(windows) { "explorer" } else { "xdg-open" }).arg(p).spawn().map(drop)
}

impl Editor {
    /// Скрипт могли изменить в другой программе: нетронутый здесь перечитывается, о споре говорится один раз.
    pub(super) fn watch_docs(&mut self) {
        if self.code.looked.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) { return }
        self.code.looked = Some(Instant::now());
        for i in 0..self.code.docs.len() {
            let d = &self.code.docs[i];
            let Some(now) = std::fs::metadata(&d.path).ok().and_then(|m| m.modified().ok()) else { continue };
            let (path, name) = (d.path.clone(), d.name.clone());
            if self.code.seen.insert(path.clone(), now).is_none_or(|t| t == now) { continue }
            let Ok(b) = std::fs::read(&path) else { continue };
            let text = unix(papyrus::decode_source(&b));
            let d = &mut self.code.docs[i];
            // Наша же запись: текст на диске тот же.
            if d.saved.as_ref() == Some(&text) { continue }
            if d.dirty() {
                self.say(tf!("{name}.psc изменила другая программа, а здесь есть несохранённые правки: сохранение заменит её версию"), true);
                continue;
            }
            (d.text, d.saved, d.checked) = (text.clone(), Some(text.clone()), "\0".into());
            self.env().set_open(&name, &text);
            self.say(tf!("{name}.psc изменён в другой программе и перечитан"), false);
        }
    }
    pub fn data(&self) -> PathBuf {
        self.s.plugin(self.s.active.idx).path.parent().map(|p| p.to_path_buf()).unwrap_or_default()
    }
    fn env(&mut self) -> &mut Env {
        if self.code.env.is_none() {
            // Скрипт понадобился раньше, чем закончилось чтение в фоне.
            let lib = self.lib.clone().unwrap_or_else(|| Arc::new(Library::scan(&self.data())));
            self.code.set_sources(Sources::new(&self.data(), &lib));
            self.lib.get_or_insert(lib);
        }
        self.code.env.as_mut().unwrap()
    }
    /// Открыть исходник: уже открытый, с диска или из Scripts.zip.
    fn load_doc(&mut self, name: &str) -> Option<usize> {
        if let Some(i) = self.code.at(name) {
            return Some(i);
        }
        let text = unix(self.env().text(name)?);
        let on_disk = self.env().source(name).map(|p| p.to_path_buf());
        let path = on_disk.unwrap_or_else(|| self.new_path(name));
        self.code.docs.push(Doc { name: name.into(), path, saved: Some(text.clone()), text, diags: vec![], checked: "\0".into(), changed: Instant::now(), select: None, found: None, job: Default::default(), jump: None });
        Some(self.code.docs.len() - 1)
    }
    fn new_path(&self, name: &str) -> PathBuf {
        env::source_dirs(&self.data())[0].join(format!("{name}.psc"))
    }
    fn new_doc(&mut self, name: &str, text: String) -> usize {
        self.code.docs.push(Doc { name: name.into(), path: self.new_path(name), saved: None, text: unix(text), diags: vec![], checked: "\0".into(), changed: Instant::now(), select: None, found: None, job: Default::default(), jump: None });
        self.code.docs.len() - 1
    }
    /// Есть ли уже скрипт с таким именем: открытый, исходник или собранный.
    pub(super) fn has_script(&mut self, name: &str) -> bool {
        self.code.at(name).is_some() || self.env().source(name).is_some() || self.lib.as_ref().is_some_and(|l| l.cased(&name.to_lowercase()).is_some())
    }
    /// Записать на диск правки этих скриптов, не собирая их.
    pub(super) fn code_write(&mut self, names: &[String]) -> anyhow::Result<()> {
        for i in 0..self.code.docs.len() {
            if self.code.docs[i].dirty() && names.iter().any(|n| n.eq_ignore_ascii_case(&self.code.docs[i].name)) { self.save_doc(i, false)?; }
        }
        Ok(())
    }
    /// Исходники после переименования скрипта: он сам под новым именем и те, где он упомянут. На диск ничего не пишется.
    pub(super) fn rename_sources(&mut self, old: &str, new: &str, texts: &[String]) -> usize {
        let mut n = 0;
        if let Some(i) = self.load_doc(old) {
            let d = self.code.docs.remove(i);
            self.new_doc(new, fk_core::scripts::renamed_source(&d.text, old, new));
            n += 1;
        }
        for x in texts {
            let Some(i) = self.load_doc(x) else { continue };
            let d = &mut self.code.docs[i];
            let t = fk_core::scripts::renamed_source(&d.text, old, new);
            if t != d.text { (d.text, d.changed, n) = (t, Instant::now(), n + 1) }
        }
        if let Some(i) = self.code.at(new) { self.code.cur = i; self.go(Mode::Scripts) }
        n
    }
    /// Показать скрипт в редакторе, при желании — нужную строку.
    pub fn open_script(&mut self, name: &str, line: Option<u32>) {
        match self.load_doc(name) {
            Some(i) => {
                self.code.cur = i;
                self.code.docs[i].jump = line.map(|l| (l, 1));
                self.go(Mode::Scripts);
            }
            None => self.say(tf!("Исходник {name}.psc не найден. Искали в Source\\Scripts, Scripts\\Source и Scripts.zip"), true),
        }
    }
    pub(super) fn new_script(&mut self, name: &str, parent: &str) -> anyhow::Result<()> {
        anyhow::ensure!(!name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !name.starts_with(|c: char| c.is_ascii_digit()), t!("имя скрипта: латинские буквы, цифры и «_»"));
        anyhow::ensure!(self.code.at(name).is_none() && self.env().text(name).is_none(), tf!("скрипт {name} уже есть"));
        let ext = if parent.trim().is_empty() { String::new() } else { format!(" extends {}", parent.trim()) };
        self.code.cur = self.new_doc(name, format!("ScriptName {name}{ext}\n\n"));
        self.go(Mode::Scripts);
        Ok(())
    }

    /// Проверка текста после паузы в наборе.
    fn check_doc(&mut self, i: usize, ctx: &egui::Context) {
        let d = &self.code.docs[i];
        if d.checked == d.text {
            return;
        }
        if d.changed.elapsed() < Duration::from_millis(400) && d.checked != "\0" {
            ctx.request_repaint_after(Duration::from_millis(420));
            return;
        }
        let had_errors = d.errors() > 0;
        self.compile_doc(i);
        // Вкладки уже нарисованы в этом кадре.
        if had_errors != (self.code.docs[i].errors() > 0) {
            ctx.request_repaint();
        }
    }
    fn compile_doc(&mut self, i: usize) -> Option<fk_core::pexfile::Pex> {
        let open: Vec<(String, String)> = self.code.docs.iter().enumerate().filter(|(j, d)| *j != i && d.dirty()).map(|(_, d)| (d.name.clone(), d.text.clone())).collect();
        let env = self.env();
        for (n, t) in open {
            env.set_open(&n, &t);
        }
        let d = &self.code.docs[i];
        let r = papyrus::compile(&d.text, &format!("{}.psc", d.name), self.code.env.as_ref().unwrap());
        let d = &mut self.code.docs[i];
        d.diags = r.diags;
        d.checked = d.text.clone();
        r.pex
    }

    /// Записать исходник и, если ошибок нет, скомпилированный файл. `Ok(false)` — есть ошибки.
    pub(super) fn save_doc(&mut self, i: usize, compile: bool) -> anyhow::Result<bool> {
        let d = &self.code.docs[i];
        write_backed(&d.path, d.text.replace('\n', "\r\n").as_bytes())?;
        let d = &mut self.code.docs[i];
        d.saved = Some(d.text.clone());
        let (name, text) = (d.name.clone(), d.text.clone());
        self.env().set_open(&name, &text);
        self.code.source_saved(&name);
        if !compile {
            return Ok(true);
        }
        let Some(pex) = self.compile_doc(i) else { return Ok(false) };
        let b = fk_core::pexfile::write(&pex)?;
        anyhow::ensure!(fk_core::pexfile::read(&b)? == pex, t!("самопроверка .pex не прошла, файл не записан"));
        let p = env::subdir(&self.data(), "Scripts").join(format!("{}.pex", pex.object.name));
        write_backed(&p, &b)?;
        // Новые свойства должны появиться в списках.
        self.scan_lib();
        Ok(true)
    }
    /// «Add Script Property»: строка в исходник, сборка и то же свойство у записи.
    pub(super) fn new_prop(&mut self, k: Key, d: &crate::dialogs::ScriptDlg, p: &fk_core::scripts::NewProp) -> anyhow::Result<()> {
        use anyhow::Context;
        let script = d.script.clone().unwrap_or_default();
        let i = self.load_doc(&script).with_context(|| tf!("Исходника {script}.psc нет: добавить свойство некуда"))?;
        let text = fk_core::scripts::with_property(&self.code.docs[i].text, p)?;
        self.code.docs[i].text = text;
        if !self.save_doc(i, true)? {
            let m = self.code.docs[i].diags.iter().find(|m| !m.warn).map_or(String::new(), |m| format!("{}: {}", m.line, m.msg));
            anyhow::bail!(tf!("Исходник записан, но не собран. Строка {m}"));
        }
        // Что получилось, берём из собранного файла, а не из набранного.
        let pex = env::subdir(&self.data(), "Scripts").join(format!("{script}.pex"));
        let made = fk_core::pex::parse(&std::fs::read(pex)?)?.props.into_iter().find(|x| x.name == p.name).context(t!("свойство не найдено"))?;
        self.s.give_prop(k, &d.paths[0], &made.name, made.code(), &made.init)
    }
    /// Сохранить и собрать все изменённые скрипты; возвращает текст для строки состояния.
    pub(super) fn save_scripts(&mut self) -> Result<Option<String>, String> {
        let (mut ok, mut bad) = (0, vec![]);
        for i in 0..self.code.docs.len() {
            if self.code.docs[i].dirty() {
                match self.save_doc(i, true) {
                    Ok(true) => ok += 1,
                    Ok(false) => bad.push(tf!("{} (ошибок: {})", self.code.docs[i].name, self.code.docs[i].errors())),
                    Err(e) => return Err(format!("{}: {e:#}", self.code.docs[i].name)),
                }
            }
        }
        if !bad.is_empty() {
            return Err(tf!("Исходники записаны, но не собраны: {}", bad.join(", ")));
        }
        Ok((ok > 0).then(|| tf!("скриптов собрано: {ok}")))
    }

    fn run_ck(&mut self, i: usize, ctx: &egui::Context) {
        let data = self.data();
        let Some(exe) = papyrus::external(&data) else { return };
        if let Err(e) = self.save_doc(i, false) {
            return self.say(format!("{e:#}"), true);
        }
        let name = self.code.docs[i].name.clone();
        let (tx, rx) = channel();
        self.code.ext = Some((name.clone(), rx));
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(papyrus::run_external(&exe, &name, &data).map_err(|e| format!("{e:#}")));
            ctx.request_repaint();
        });
    }

    fn plugin_script_filter(&mut self, ui: &mut Ui) -> bool {
        ui.checkbox(&mut self.code.plugin_only, t!("Только из активного плагина"));
        if !self.code.plugin_only { return true }
        let rev = self.s.revision;
        if self.code.plugin_scripts.as_ref().is_none_or(|(at, _)| *at != rev) {
            let s = self.s.share();
            let job = Job::spawn(&self.work.ctx, move || s.own_scripts().into_iter().map(|n| n.to_lowercase()).collect());
            self.code.plugin_scripts = Some((rev, PluginScripts::Loading(job)));
        }
        if let Some((_, PluginScripts::Loading(job))) = &self.code.plugin_scripts {
            match job.poll() {
                Poll::Ready(names) => self.code.plugin_scripts = Some((rev, PluginScripts::Ready(names))),
                Poll::Wait => { ui.spinner(); return false }
                Poll::Dead => {
                    self.code.plugin_scripts = None;
                    self.code.plugin_only = false;
                    self.say(t!("Поиск прервался, подробности в crash.log"), true);
                }
            }
        }
        true
    }

    pub(super) fn scripts_ui(&mut self, ui: &mut Ui) {
        self.watch_docs();
        self.env();
        if let Some((n, rx)) = &self.code.ext {
            if let Ok(r) = rx.try_recv() {
                let n = n.clone();
                self.code.ext = None;
                match r {
                    Ok((ok, v, out)) => {
                        let ok = ok && v.is_empty();
                        if let Some(i) = self.code.at(&n) {
                            let d = &mut self.code.docs[i];
                            (d.diags, d.checked) = (v, d.text.clone());
                        }
                        self.code.out = if ok { String::new() } else { out };
                        self.say(if ok { tf!("Компилятор CK собрал {n}") } else { tf!("Компилятор CK не собрал {n}") }, !ok);
                    }
                    Err(e) => self.say(tf!("Компилятор CK не запустился: {e}"), true),
                }
            }
        }
        let (mut open, mut again, mut many) = (None, false, false);
        egui::Panel::left("scripts").resizable(true).default_size(230.0).max_size(side(ui.available_width(), 260.0)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.code.q).hint_text(t!("Найти скрипт")).desired_width(ui.available_width() - 90.0));
                if ui.button(t!("+ Скрипт")).clicked() {
                    self.ask = Some(Ask::new(AskKind::Script, String::new()));
                }
            });
            ui.checkbox(&mut self.code.sources_only, t!("Только с исходниками"));
            if !self.plugin_script_filter(ui) { return }
            let own = match &self.code.plugin_scripts {
                Some((_, PluginScripts::Ready(names))) if self.code.plugin_only => Some(names),
                _ => None,
            };
            let q = self.code.q.to_lowercase();
            let v: Vec<_> = self.code.rows.iter().filter(|row| {
                (!self.code.sources_only || row.has_source) && row.key.contains(&q)
                    && own.is_none_or(|names| names.contains(&row.key))
            }).collect();
            ui.horizontal(|ui| {
                ui.weak(tf!("Скриптов: {}", v.len()));
                again = ui.small_button(t!("Обновить")).on_hover_text(t!("Перечитать папки скриптов: например, после распаковки исходников")).clicked();
                many = ui.small_button(t!("Собрать много…")).on_hover_text(t!("Собрать все изменённые или выбранные скрипты разом")).clicked();
            });
            egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, 20.0, v.len(), |ui, r| {
                for row in &v[r] {
                    let label = egui::RichText::new(&row.name);
                    let (label, hint) = if row.has_source {
                        (label, t!("Есть исходник (.psc)"))
                    } else {
                        (label.weak(), t!("Исходник (.psc) не найден"))
                    };
                    if ui.add(egui::Button::selectable(false, label).min_size([ui.available_width(), 20.0].into())).on_hover_text(hint).clicked() {
                        open = Some(row.name.clone());
                    }
                }
            });
        });
        if again {
            self.scan_lib();
        }
        if many { self.open_manager(manager::Page::Build) }
        if let Some(n) = open {
            self.open_script(&n, None);
        }
        if self.code.docs.is_empty() {
            ui.centered_and_justified(|ui| ui.weak(t!("Выберите скрипт слева или создайте новый.\n\nИсходники самой игры лежат в Scripts.zip из Creation Kit: распаковывать его не обязательно.")));
            return;
        }
        self.code.cur = self.code.cur.min(self.code.docs.len() - 1);
        let mut close = None;
        ui.horizontal_wrapped(|ui| {
            for i in 0..self.code.docs.len() {
                let d = &self.code.docs[i];
                let t = RichText::new(format!("{}{}", if d.dirty() { "● " } else { "" }, d.name));
                let t = if d.errors() > 0 { t.color(ERR) } else { t };
                if ui.selectable_label(i == self.code.cur, t).clicked() {
                    self.code.cur = i;
                }
                if i == self.code.cur && ui.small_button("✕").on_hover_text(t!("Закрыть")).clicked() {
                    close = Some(i);
                }
            }
        });
        if close.is_some() {
            self.shut_script();
            if self.code.docs.is_empty() { return }
            self.code.cur = self.code.cur.min(self.code.docs.len() - 1);
        }
        let i = self.code.cur;
        let ctx = ui.ctx().clone();
        // Куда искать и осталось ли внимание в поле поиска.
        let (mut next, mut field) = (0, false);
        let keys = self.bound();
        // В узкой панели кнопки поиска переходят на следующую строку, а не за край.
        ui.horizontal_wrapped(|ui| {
            let f7 = !self.modal() && keys.hit(&ctx, Cmd::Compile);
            if ui.button(t!("Собрать")).on_hover_text(tf!("Сохранить исходник и записать .pex ({})", keys.text(Cmd::Compile))).clicked() || f7 {
                match self.save_doc(i, true) {
                    Ok(true) => self.say(tf!("Скрипт {} собран", self.code.docs[i].name), false),
                    Ok(false) => self.say(tf!("Скрипт не собран, ошибок: {}", self.code.docs[i].errors()), true),
                    Err(e) => self.say(format!("{e:#}"), true),
                }
            }
            if papyrus::external(&self.data()).is_some() {
                let busy = self.code.ext.is_some();
                if ui.add_enabled(!busy, egui::Button::new(t!("Собрать компилятором CK"))).on_hover_text(t!("PapyrusCompiler.exe из установленного Creation Kit")).clicked() {
                    self.run_ck(i, &ctx);
                }
                if busy {
                    ui.spinner();
                }
            }
            if ui.button(t!("Где используется")).on_hover_text(t!("Записи, на которых висит скрипт, и исходники, где он назван")).clicked() { self.open_manager(manager::Page::Uses); self.find_script() }
            if ui.button(t!("Переименовать…")).clicked() { self.open_manager(manager::Page::Rename); self.find_script() }
            let d = &self.code.docs[i];
            if ui.add_enabled(d.path.is_file(), egui::Button::new(t!("В другой программе"))).on_hover_text(t!("Открыть исходник программой, которая стоит у вас для .psc. Сохранённое там перечитается само. В CK: Open in External Editor")).on_disabled_hover_text(t!("Файла ещё нет: сначала сохраните")).clicked() {
                let p = d.path.clone();
                match self.code.docs[i].dirty().then(|| self.save_doc(i, false)).transpose() {
                    Ok(_) => if let Err(e) = open_outside(&p) { self.say(format!("{}: {e}", p.display()), true) },
                    Err(e) => self.say(format!("{e:#}"), true),
                }
            }
            ui.separator();
            let id = egui::Id::unique("codefind");
            if std::mem::take(&mut self.focus_search) {
                // Выделенное слово и ищут чаще всего.
                let d = &mut self.code.docs[i];
                let sel = d.here(&ctx).map(|(a, b)| ((a, b), d.text.chars().skip(a).take(b - a).collect::<String>()));
                if let Some((at, t)) = sel.filter(|x| !x.1.is_empty() && !x.1.contains('\n')) { (d.found, self.code.find) = (Some(at), t) }
                (self.code.asks, field) = (true, true);
            }
            let r = ui.add(egui::TextEdit::singleline(&mut self.code.find).id(id).hint_text(t!("Найти в тексте")).desired_width(180.0));
            if std::mem::take(&mut self.code.asks) { begin(ui, &r, &self.code.find) }
            if r.lost_focus() && ui.input(|x| x.key_pressed(K::Enter)) {
                (next, field) = (if ui.input(|x| x.modifiers.shift) { -1 } else { 1 }, true);
            }
            if ui.button(t!("Раньше")).on_hover_text(keys.tip(t!("Предыдущее совпадение"), Cmd::CodeBack)).clicked() { next = -1 }
            if ui.button(t!("Далее")).on_hover_text(keys.tip(t!("Следующее совпадение"), Cmd::CodeNext)).clicked() { next = 1 }
            ui.weak(self.code.docs[i].path.display().to_string());
        });
        self.code_keys(&ctx, i, &keys, &mut next);
        self.swap_ui(ui, i, &keys, &mut next);
        if next != 0 && !self.code.find.is_empty() {
            let d = &mut self.code.docs[i];
            let (from, to) = d.here(&ctx).unwrap_or_default();
            match typing::find(&d.text, &self.code.find, if next < 0 { from } else { to }, next < 0) {
                Some(at) => d.select = Some(((at, at + self.code.find.chars().count()), !field)),
                None => self.say(t!("Не найдено"), true),
            }
            // Enter в поле поиска ищет дальше, а не правит найденное.
            if field { ctx.memory_mut(|m| m.request_focus(egui::Id::unique("codefind"))) }
        }
        self.check_doc(i, &ctx);
        if !self.code.docs[i].diags.is_empty() || !self.code.out.is_empty() {
            egui::Panel::bottom("diags").resizable(true).default_size(120.0).min_size(24.0).max_size(side(ui.available_height(), 120.0)).show(ui, |ui| {
                let d = &mut self.code.docs[i];
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    if !d.diags.is_empty() && ui.small_button(t!("Копировать список")).clicked() {
                        ui.ctx().copy_text(d.diags.iter().map(|m| format!("{}.psc({},{}): {}", d.name, m.line, m.col, m.msg)).collect::<Vec<_>>().join("\r\n"));
                    }
                    for m in &d.diags {
                        let t = format!("{}:{}  {}", m.line, m.col, m.msg);
                        if ui.add(egui::Label::new(RichText::new(t).color(if m.warn { ACCENT } else { ERR })).sense(egui::Sense::click())).clicked() {
                            d.jump = Some((m.line, m.col));
                        }
                    }
                    if !self.code.out.is_empty() {
                        ui.collapsing(t!("Вывод компилятора CK"), |ui| ui.monospace(&self.code.out));
                    }
                });
            });
        }
        if self.code.env.is_none() { self.env(); }
        let keys = self.bound();
        let mut help = std::mem::take(&mut self.code.assist);
        let (docs, env, find) = (&mut self.code.docs, self.code.env.as_ref(), &self.code.find);
        let d = &mut docs[i];
        egui::ScrollArea::both().id_salt(("code", &d.name)).auto_shrink(false).show(ui, |ui| {
            ui.horizontal_top(|ui| {
                let lines = d.text.matches('\n').count() + 1;
                let gw = 14.0 + 8.0 * lines.to_string().len() as f32;
                let (gutter, _) = ui.allocate_exact_size(egui::vec2(gw, 10.0), egui::Sense::hover());
                let id = d.field();
                let before = d.text.len();
                let put = matches!(help.before(ui, id, &mut d.text, &keys), super::assist::Before::Put) | typing::edit(ui, id, &mut d.text, &keys);
                let o = code_field(ui, id, &mut d.text, &mut d.job, 30);
                let typed = o.response.response.changed();
                if typed || d.text.len() != before {
                    d.changed = Instant::now();
                }
                if let (Some(at), Some(env)) = (help.wants(ui.ctx(), id, &d.text, typed || put), env) { help.count(id, &d.text, at, 0, env, typed) }
                if help.show(ui, id, &o, &mut d.text) { d.changed = Instant::now() }
                let clip = ui.clip_rect();
                let p = ui.painter();
                for (n, r) in o.galley.rows.iter().enumerate() {
                    let rect = r.rect().translate(o.galley_pos.to_vec2());
                    if rect.bottom() < clip.top() || rect.top() > clip.bottom() {
                        continue;
                    }
                    let m = d.diags.iter().filter(|m| m.line as usize == n + 1).min_by_key(|m| m.warn);
                    let c = m.map_or(Color32::from_gray(110), |m| if m.warn { ACCENT } else { ERR });
                    p.text(egui::pos2(gutter.right() - 4.0, rect.top()), egui::Align2::RIGHT_TOP, n + 1, FontId::monospace(12.0), c);
                    if m.is_some() {
                        p.hline(rect.x_range(), rect.bottom(), egui::Stroke::new(1.0, c));
                    }
                }
                let place = |n: usize| o.galley.pos_from_cursor(CCursor::new(n)).translate(o.galley_pos.to_vec2());
                // Пока печатают в поле поиска, найденное видно и без внимания к коду.
                if ui.memory(|m| m.has_focus(id)) || put || find.is_empty() { d.found = None }
                if let Some((a, b)) = d.found {
                    let (x, y) = (place(a), place(b));
                    if x.top() == y.top() { p.rect_filled(egui::Rect::from_min_max(x.left_top(), y.right_bottom()), 0.0, ACCENT.linear_multiply(0.35)); }
                }
                if let Some((sel, focus)) = d.select.take() {
                    typing::select(ui.ctx(), id, sel);
                    d.found = (!focus).then_some(sel);
                    if focus { ui.ctx().memory_mut(|m| m.request_focus(id)) }
                    ui.scroll_to_rect(place(sel.0).expand2(egui::vec2(40.0, 80.0)), Some(egui::Align::Center));
                }
                if let Some((l, c)) = d.jump.take() {
                    let start: usize = d.text.split('\n').take(l as usize - 1).map(|x| x.chars().count() + 1).sum();
                    let cur = CCursor::new(start + c as usize - 1);
                    let mut st = o.state;
                    st.cursor.set_char_range(Some(CCursorRange::one(cur)));
                    st.store(ui.ctx(), id);
                    ui.ctx().memory_mut(|m| m.request_focus(id));
                    let r = o.galley.pos_from_cursor(cur).translate(o.galley_pos.to_vec2());
                    ui.scroll_to_rect(r.expand2(egui::vec2(40.0, 80.0)), Some(egui::Align::Center));
                }
            });
        });
        self.code.assist = help;
    }

    // ───── фрагменты ─────

    fn frag_entries(&mut self, k: Key) -> (Vec<Entry>, String, Option<String>) {
        if self.code.frags.as_ref().is_none_or(|f| (f.0, f.1) != (k, self.s.revision)) {
            let e = self.s.fragments(k);
            let n = self.s.fragment_script(k).unwrap_or_default();
            let err = e.as_ref().err().map(|e| format!("{e:#}"));
            self.code.frags = Some((k, self.s.revision, e.unwrap_or_default(), n, err));
        }
        let f = self.code.frags.as_ref().unwrap();
        (f.2.clone(), f.3.clone(), f.4.clone())
    }
    /// Открыть скрипт на этой функции.
    pub(super) fn show_function(&mut self, script: &str, func: &str) {
        let line = self.load_doc(script).map(|i| {
            let t = &self.code.docs[i].text;
            let at = t.to_lowercase().find(&format!("function {}(", func.to_lowercase())).unwrap_or(0);
            t[..at].matches('\n').count() as u32 + 1
        });
        self.open_script(script, line);
    }
    /// Поле с кодом фрагмента: тем самым, который CK показывает в «Papyrus Fragment».
    pub(super) fn fragment_box(&mut self, ui: &mut Ui, k: Key, slot: Slot, label: &str) {
        let (all, _, err) = self.frag_entries(k);
        if let Some(e) = err {
            ui.colored_label(ERR, e);
            return;
        }
        let Some(e) = all.into_iter().find(|e| e.slot == slot) else {
            ui.horizontal(|ui| {
                ui.weak(label);
                if ui.small_button(t!("+ Код")).on_hover_text(t!("Добавить фрагмент Papyrus")).clicked() {
                    let r = self.add_fragment(k, slot);
                    self.done(r, |_| None);
                }
            });
            return;
        };
        ui.push_id((k, slot), |ui| {
            let doc = self.load_doc(&e.script);
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).strong());
                ui.weak(format!("{} · {}", e.script, e.func));
                if doc.is_some() && ui.small_button(t!("В редактор")).clicked() { self.show_function(&e.script, &e.func) }
                if ui.small_button("✕").on_hover_text(t!("Удалить фрагмент")).clicked() {
                    let r = self.s.set_fragment(k, slot, &e.script, None);
                    if self.done(r, |_| None).is_some() {
                        if let Some(i) = doc {
                            let d = &mut self.code.docs[i];
                            let with = d.text.clone();
                            (d.text, d.changed) = (unix(fragments::remove(&with, &e.func)), Instant::now());
                            let l = Linked { script: e.script.clone(), sig: self.s.sig_of(k).unwrap_or_default(), func: e.func.clone(), added: false, code: fragments::get_code(&with, &e.func).unwrap_or_default(), without: d.text.clone(), with };
                            self.code.linked.insert(self.s.position(), l);
                        }
                    }
                }
            });
            let Some(i) = doc else {
                ui.weak(tf!("Исходник {}.psc не найден: код есть только в собранном виде", e.script));
                return;
            };
            let Some(code) = fragments::get_code(&self.code.docs[i].text, &e.func) else {
                ui.weak(t!("В исходнике нет пометок этого фрагмента — правьте его в редакторе скриптов"));
                return;
            };
            let id = ui.make_persistent_id("frag");
            // Свой текст поля: пробелы и переводы строк в конце не должны пропадать при наборе.
            let mut buf = ui.data(|d| d.get_temp::<String>(id)).filter(|b| b.trim_end() == code.trim_end()).unwrap_or(code);
            let mut job = ui.data(|d| d.get_temp::<(String, LayoutJob)>(id)).unwrap_or_default();
            if self.code.env.is_none() { self.env(); }
            let keys = self.bound();
            let mut help = std::mem::take(&mut self.code.assist);
            let field = id.with("t");
            let mut put = matches!(help.before(ui, field, &mut buf, &keys), super::assist::Before::Put) | typing::edit(ui, field, &mut buf, &keys);
            let o = code_field(ui, field, &mut buf, &mut job, 4);
            let typed = o.response.response.changed();
            if let Some(at) = help.wants(ui.ctx(), field, &buf, typed || put) {
                // Фрагмент видит весь скрипт: его свойства, алиасы и параметры функции.
                let full = fragments::set_code(&self.code.docs[i].text, &e.func, &buf).ok().map(unix);
                if let Some((full, start)) = full.and_then(|f| { let s = fragments::code_start(&f, &e.func, &buf)?; Some((f, s)) }) {
                    help.count(field, &full, start + at, start, self.code.env.as_ref().unwrap(), typed);
                }
            }
            put |= help.show(ui, field, &o, &mut buf);
            self.code.assist = help;
            if typed || put {
                match fragments::set_code(&self.code.docs[i].text, &e.func, &buf) {
                    Ok(t) => {
                        let d = &mut self.code.docs[i];
                        (d.text, d.changed) = (unix(t), Instant::now());
                    }
                    Err(e) => self.say(format!("{e:#}"), true),
                }
            }
            ui.data_mut(|d| {
                d.insert_temp(id, buf);
                d.insert_temp(id, job);
            });
            self.check_doc(i, &ui.ctx().clone());
            self.frag_errors(ui, i, &e.func);
        });
    }
    fn frag_errors(&self, ui: &mut Ui, i: usize, func: &str) {
        let d = &self.code.docs[i];
        let low = d.text.to_lowercase();
        let line_of = |at: usize| low[..at].matches('\n').count() as u32 + 1;
        let Some(a) = low.find(&format!("function {}(", func.to_lowercase())) else { return };
        let e = low[a..].find(";end code").map_or(low.len(), |e| a + e);
        let begin = low[a..e].find(";begin code").map_or(line_of(a), |b| line_of(a + b));
        let last = line_of(e);
        for m in d.diags.iter().filter(|m| m.line >= begin && m.line <= last) {
            ui.colored_label(if m.warn { ACCENT } else { ERR }, tf!("строка {}: {}", m.line - begin, m.msg));
        }
    }
    pub fn add_fragment(&mut self, k: Key, slot: Slot) -> anyhow::Result<()> {
        let sig = self.s.sig_of(k).unwrap_or_default();
        let name = self.s.fragment_script(k)?;
        let i = match self.load_doc(&name) {
            Some(i) => i,
            // Имя уже записано в плагине, а исходника нет: новый файл потерял бы чужой код.
            None if !self.s.fragments(k)?.is_empty() => anyhow::bail!(tf!("исходник {name}.psc не найден. Добавление фрагмента затёрло бы уже собранный код, поэтому сначала положите исходник в Source\\Scripts")),
            None => self.new_doc(&name, fragments::new_source(sig, &name)),
        };
        let (t, f) = fragments::add(&self.code.docs[i].text, sig)?;
        self.s.set_fragment(k, slot, &name, Some(&f))?;
        let t = if sig == *b"QUST" { fragments::sync_aliases(&t, &self.s.fragment_aliases(k, &name)) } else { t };
        let d = &mut self.code.docs[i];
        let without = std::mem::replace(&mut d.text, unix(t));
        d.changed = Instant::now();
        self.code.linked.insert(self.s.position(), Linked { script: name, sig, func: f, added: true, code: String::new(), without, with: d.text.clone() });
        Ok(())
    }
    /// Правка, которая меняет записи вместе с исходниками. Отменяется она тоже вместе.
    pub(super) fn woven<T>(&mut self, f: impl FnOnce(&mut Session, &mut Shelf) -> anyhow::Result<T>) -> anyhow::Result<T> {
        self.env();
        let open: HashMap<String, String> = self.code.docs.iter().map(|d| (d.name.to_lowercase(), d.text.clone())).collect();
        let (env, lib) = (self.code.env.as_ref().unwrap(), self.lib.clone());
        let load = |n: &str| open.get(&n.to_lowercase()).cloned().or_else(|| env.text(n));
        let mut shelf = Shelf::new(&load, lib.as_deref());
        let r = f(&mut self.s, &mut shelf)?;
        let out = std::mem::take(&mut shelf.out);
        if !out.is_empty() {
            for (n, _, t) in &out { self.put_source(n, Some(t)) }
            self.code.woven.insert(self.s.position(), out);
        }
        Ok(r)
    }
    /// Прочитать что-то из записей вместе с исходниками, ничего не меняя.
    pub(super) fn reading<T>(&mut self, f: impl FnOnce(&Session, &Shelf) -> T) -> T {
        self.env();
        let open: HashMap<String, String> = self.code.docs.iter().map(|d| (d.name.to_lowercase(), d.text.clone())).collect();
        let (env, lib) = (self.code.env.as_ref().unwrap(), self.lib.clone());
        let load = |n: &str| open.get(&n.to_lowercase()).cloned().or_else(|| env.text(n));
        f(&self.s, &Shelf::new(&load, lib.as_deref()))
    }
    fn put_source(&mut self, name: &str, text: Option<&str>) {
        match (self.load_doc(name), text) {
            (Some(i), Some(t)) => { let d = &mut self.code.docs[i]; if d.text != t { (d.text, d.changed) = (t.into(), Instant::now()) } }
            (None, Some(t)) => { self.new_doc(name, t.into()); }
            // Скрипт появился только ради отменённой правки. Записанный на диск не трогаем: без записей он безвреден.
            (Some(i), None) => if self.code.docs[i].saved.is_none() { self.code.docs.remove(i); },
            (None, None) => {}
        }
    }
    /// Отмена или повтор шага `id` в тексте скрипта.
    pub(super) fn replay_fragment(&mut self, id: u64, redo: bool) {
        if let Some(v) = self.code.woven.remove(&id) {
            for (n, was, now) in &v {
                let (from, to) = if redo { (was.as_deref(), Some(now.as_str())) } else { (Some(now.as_str()), was.as_deref()) };
                let cur = self.load_doc(n).map(|i| self.code.docs[i].text.clone());
                if cur.is_none() || from.is_none() || cur.as_deref() == from { self.put_source(n, to) }
                else { self.say(tf!("Код {n}.psc меняли и после этого шага: он остался как есть, проверьте его"), true) }
            }
            self.code.woven.insert(id, v);
        }
        let Some(mut l) = self.code.linked.remove(&id) else { return };
        let put = l.added == redo;
        let i = match self.load_doc(&l.script) {
            Some(i) => i,
            None if put => self.new_doc(&l.script, fragments::new_source(l.sig, &l.script)),
            None => return,
        };
        let d = &mut self.code.docs[i];
        if put {
            // Другие правки, сделанные в скрипте после этого, не теряются.
            let t = if d.text == l.without { fragments::set_code(&l.with, &l.func, &l.code) } else { fragments::insert(&d.text, l.sig, &l.func, &l.code) }.map(unix);
            match t {
                Ok(t) => d.text = t,
                Err(e) => self.say(tf!("Код фрагмента не возвращён: {e:#}"), true),
            }
        } else {
            l.code = fragments::get_code(&d.text, &l.func).unwrap_or(l.code);
            d.text = if d.text == l.with { l.without.clone() } else { unix(fragments::remove(&d.text, &l.func)) };
        }
        self.code.docs[i].changed = Instant::now();
        // Скрипт появился только ради этого фрагмента: без него он не нужен.
        let d = &self.code.docs[i];
        if !put && d.saved.is_none() && !d.text.to_lowercase().contains(";begin fragment fragment_") {
            self.code.docs.remove(i);
        }
        self.code.linked.insert(id, l);
    }
    /// Закрыть открытый скрипт; несохранённый сначала спросит.
    pub(super) fn shut_script(&mut self) {
        let Some(d) = self.code.docs.get(self.code.cur) else { return };
        let name = d.name.clone();
        if d.dirty() { self.confirm = Some(Confirm::CloseDoc(name)) } else { self.close_doc(&name) }
    }
    /// Клавиши редактора скриптов, которым не нужен курсор в тексте.
    fn code_keys(&mut self, ctx: &egui::Context, i: usize, keys: &super::keys::Bound, next: &mut i32) {
        // Скрипт бывает виден и рядом с тем окном, где работают: тогда клавиши не его.
        if self.modal() || !self.dock.is(dock::Pane::Scripts) { return }
        let on = |c: Cmd| keys.hit(ctx, c);
        if on(Cmd::CodeNext) { *next = 1 }
        if on(Cmd::CodeBack) { *next = -1 }
        if on(Cmd::CodeSwap) {
            self.code.swap.get_or_insert_default();
            self.focus_search = true;
        }
        if on(Cmd::CodeLine) { self.code.line = Some(String::new()) }
        let n = self.code.docs.len();
        if on(Cmd::NextDoc) { self.code.cur = (i + 1) % n }
        if on(Cmd::PrevDoc) { self.code.cur = (i + n - 1) % n }
        if on(Cmd::Define) { self.go_define(ctx, i) }
    }
    /// К тому, что названо под курсором: скрипту, функции, свойству — в этом скрипте или в тех, от кого он произошёл.
    fn go_define(&mut self, ctx: &egui::Context, i: usize) {
        let d = &self.code.docs[i];
        let Some((owner, word)) = typing::selection(ctx, d.field()).and_then(|s| typing::word_at(&d.text, s.0)) else { return };
        let (mut name, mut text) = (d.name.clone(), Some(d.text.clone()));
        let known = |e: &Editor, n: &str| e.code.rows.iter().find(|row| row.name.eq_ignore_ascii_case(n)).map(|row| row.name.clone());
        if let Some(o) = owner.and_then(|o| known(self, &o)) {
            text = self.env().text(&o);
            name = o;
        } else if let Some(n) = known(self, &word) {
            return self.open_script(&n, None);
        }
        // Родителей у скриптов игры немного, но по кругу ходить нельзя.
        for _ in 0..16 {
            let Some(t) = text.take() else { break };
            if let Some(l) = typing::defined(&t, &word) { return self.open_script(&name, Some(l)) }
            let up = t.lines().find(|l| !l.trim().is_empty() && !l.trim_start().starts_with(';')).and_then(|l| {
                let v: Vec<&str> = l.split_whitespace().collect();
                v.iter().position(|w| w.eq_ignore_ascii_case("extends")).and_then(|i| v.get(i + 1)).map(|w| w.to_string())
            });
            let Some(up) = up else { break };
            text = self.env().text(&up);
            name = up;
        }
        self.say(tf!("Где объявлено «{word}», не найдено"), true);
    }
    /// Вторая строка: замена и переход к строке. Появляется по клавише.
    fn swap_ui(&mut self, ui: &mut Ui, i: usize, keys: &super::keys::Bound, next: &mut i32) {
        if let Some(mut to) = self.code.swap.take() {
            let (mut one, mut all, mut shut) = (false, false, false);
            ui.horizontal(|ui| {
                ui.label(t!("Заменить на"));
                named(ui.add(egui::TextEdit::singleline(&mut to).desired_width(180.0)), t!("Заменить на"));
                one = ui.button(t!("Заменить")).on_hover_text(t!("Заменить найденное и перейти к следующему")).clicked();
                all = ui.button(t!("Заменить всё")).clicked();
                shut = ui.small_button("✕").on_hover_text(t!("Закрыть")).clicked();
            });
            let q = self.code.find.clone();
            let d = &mut self.code.docs[i];
            if one && !q.is_empty() {
                if let Some((a, b)) = d.here(ui.ctx()) {
                    let v: Vec<char> = d.text.chars().collect();
                    let was: String = v[a.min(v.len())..b.min(v.len())].iter().collect();
                    if was.to_lowercase() == q.to_lowercase() {
                        d.text = v[..a].iter().collect::<String>() + &to + &v[b..].iter().collect::<String>();
                        d.changed = Instant::now();
                        let at = a + to.chars().count();
                        typing::select(ui.ctx(), d.field(), (at, at));
                        d.found = Some((at, at));
                    }
                }
                *next = 1;
            }
            if all && !q.is_empty() {
                let (t, n) = typing::swap_all(&d.text, &q, &to);
                if n > 0 { (d.text, d.changed, d.found) = (t, Instant::now(), None) }
                self.say(tf!("Замен: {n}"), n == 0);
            }
            self.code.swap = (!shut).then_some(to);
        }
        if let Some(mut n) = self.code.line.take() {
            let (mut go, mut shut) = (false, false);
            ui.horizontal(|ui| {
                ui.label(t!("Строка"));
                let r = named(ui.add(egui::TextEdit::singleline(&mut n).id(egui::Id::unique("codeline")).desired_width(80.0)), t!("Строка"));
                if n.is_empty() && !r.lost_focus() { r.request_focus() }
                go = r.lost_focus() && ui.input(|i| i.key_pressed(K::Enter)) || ui.button(t!("Перейти")).on_hover_text(keys.text(Cmd::CodeLine)).clicked();
                shut = r.lost_focus();
            });
            let d = &mut self.code.docs[i];
            if let Some(l) = n.trim().parse::<u32>().ok().filter(|_| go) { d.jump = Some((l.clamp(1, d.text.matches('\n').count() as u32 + 1), 1)) }
            if !go && !shut { self.code.line = Some(n) }
        }
    }
    pub(super) fn close_doc(&mut self, name: &str) {
        if let Some(i) = self.code.at(name) {
            self.closed.push(dock::Closed::Script(self.code.docs[i].name.clone()));
            self.code.docs.remove(i);
            // Собранные раньше сведения относились к закрытому тексту.
            self.code.env = None;
        }
    }
}
