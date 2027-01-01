//! Окна: выбор записи, создание, массовая правка, свойства плагина, подтверждения.
use crate::{named, ACCENT, ERR, OKC};
use eframe::egui::{self, Ui};
use egui_extras::{Column, TableBuilder};
use fk_core::edit::{bulk_value, parse_num, Bulk};
use fk_core::pex::{Library, Prop};
use fk_core::pexfile::V;
use fk_core::query::{columns, Query};
use fk_core::schema::{schema, Ty};
use fk_core::scripts::NewProp;
use fk_core::session::{Key, Session};
use fk_core::tree::{self, Kind, Val};
use fk_core::{sig_str, Sig};

#[derive(Clone)]
pub enum Target {
    /// Поле записи.
    Field(Key, String),
    /// Новый элемент списка: запись, список, номер, хвост пути.
    List(Key, String, usize, String),
    /// То же поле сразу у нескольких записей (группа алиасов): пути полей.
    GroupField(Key, u64, Vec<String>),
    /// Новый элемент списка сразу у нескольких записей: путь, номер и хвост.
    GroupList(Key, u64, Vec<(String, usize, String)>),
    /// Окно массовой правки.
    Bulk,
    /// Какой квест показать в окне квеста.
    Quest,
    /// Просто перейти к записи.
    Go,
    /// Чьи реплики показать в панели «Озвучка».
    Speaker,
    /// Кто говорит в графе диалогов.
    Talker,
    /// Новый участник этой сцены.
    Actor(Key),
    /// Запись для узла на схеме квеста.
    Plot(crate::editor::plot::Want),
    /// Шаблон для пакета.
    Template(Key),
    /// Тема после реплики.
    Link(Key),
    /// Квест в узел менеджера сюжетов.
    StoryQuest(Key),
    /// Новая строка в списке объектов региона; второе — строка-родитель.
    Crop(Key, Option<usize>),
    /// Новый базовый объект для этих размещённых.
    Base(Vec<Key>),
    /// Вторая дверь для этой.
    Door(Key),
    /// Ключевое слово, с которым связать эти объекты цепочкой.
    Chain(Vec<Key>),
    /// Цель и ключевое слово в окне «Действия над выбранными».
    Deed,
    DeedWord,
    /// Чьё лицо показать.
    Mimic,
    /// На ком показывать движение записи анимации.
    StandIn,
    /// Каким звуком пробовать помещение.
    Sample,
    /// Другой перк в том же узле дерева и другой связанный навык: навык дерева и номер узла.
    StarPerk(Key, u32),
    StarSkill(Key, u32),
    /// В какую тему уходят реплики или их копии.
    Speech(Vec<Key>, bool),
    /// Новая ветка этой темы.
    Bough(Key),
    /// Новый квест этой ветки, темы, сцены или пакета.
    Owner(Key),
    /// Чем заменить текстуру земли: мир, клетка, четверть, слой.
    Soil(Key, (i32, i32), usize, usize),
    /// Объект по умолчанию с этим кодом.
    Basic(u32),
    /// Перк в дерево навыка, в это место сетки.
    Star(Key, [f32; 2]),
    /// Базовый объект для нового объёма.
    Solid(fk_core::place::Solid),
    /// Ячейка, чей свет взять в этот шаблон.
    Light(Key),
    /// Набор ударов, из которого дополнить этот.
    Impacts(Key),
    /// Набор текстур для формы модели: запись, поле замен, имя и номер формы.
    Swap(Key, String, String, i64),
    /// Регион, чьи объекты добавить к этому.
    Copse(Key),
    /// Шаг в набор, к этому виду движения.
    Step(Key, usize),
}

pub struct Picker {
    pub target: Target,
    pub sigs: Vec<Sig>,
    pub q: String,
    any: bool,
    /// Отбор тем окна CK «Select topic»: только начала веток, только этот квест, только этот вид диалога.
    pub only: [bool; 3],
    /// Запись, для которой выбирают.
    pub about: Option<Key>,
    view: Vec<u32>,
    key: Option<(String, bool, [bool; 3], u64)>,
    cur: usize,
    focus: bool,
    /// Нужна не запись, а размещённый объект: открыть другое окно.
    pub world: bool,
    /// Отмеченные Ctrl+щелчком: в список можно добавить несколько сразу.
    pub more: Vec<Key>,
    clicked: bool,
}
impl Picker {
    /// Запись, на которой человек остановился: её видно в «Просмотре», пока окно открыто.
    pub fn looking(&self, s: &Session) -> Option<Key> {
        self.view.get(self.cur).filter(|_| self.clicked).map(|&i| s.rows[i as usize].key)
    }
    pub fn new(target: Target, sigs: &[Sig]) -> Picker {
        Picker { target, sigs: sigs.to_vec(), q: String::new(), any: false, only: [false; 3], about: None, view: vec![], key: None, cur: 0, focus: true, world: false, more: vec![], clicked: false }
    }
    /// `Some(None)` — закрыть, `Some(Some(k))` — выбрано.
    pub fn ui(&mut self, ctx: &egui::Context, s: &Session) -> Option<Option<Key>> {
        let mut out = None;
        let topics = self.sigs == [*b"DIAL"];
        let key = (self.q.clone(), self.any, self.only, s.revision);
        if self.key.as_ref() != Some(&key) {
            let all = self.any || self.sigs.is_empty();
            let sigs = &self.sigs;
            self.view = Query::parse(&self.q).run(s, &|x| all || sigs.contains(&x));
            if topics && self.only != [false; 3] { self.view = topics_like(s, &self.view, self.about, self.only) }
            // Точное начало EditorID важнее совпадения в середине.
            let q = self.q.to_lowercase();
            self.view.sort_by_cached_key(|&i| {
                let r = &s.rows[i as usize];
                (!r.lower.starts_with(&q), r.lower.clone())
            });
            self.key = Some(key);
            self.cur = 0;
        }
        let mut open = true;
        let types: Vec<String> = self.sigs.iter().map(|x| sig_str(*x)).collect();
        crate::windows::window(ctx, t!("Выбор записи"), egui::Id::unique("picker"), &mut open).collapsible(false).default_size([680.0, 460.0]).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            let (up, down, enter, esc) = ui.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown), i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
            ui.horizontal(|ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut self.q).hint_text(t!("EditorID, имя или FormID")).desired_width(330.0));
                if std::mem::take(&mut self.focus) {
                    r.request_focus();
                }
                if !self.sigs.is_empty() {
                    ui.checkbox(&mut self.any, t!("любой тип")).on_hover_text(t!("По умолчанию показаны только подходящие типы"));
                }
                // Свойства скриптов и связи принимают и объекты, стоящие в мире.
                if matches!(self.target, Target::Field(..) | Target::List(..)) && (self.sigs.is_empty() || self.sigs.contains(b"REFR")) {
                    self.world = ui.button(t!("Объект мира…")).on_hover_text(t!("Выбрать размещённый объект")).clicked();
                }
                ui.weak(format!("{} · {}", if types.is_empty() { t!("любой тип").into() } else { types.iter().take(5).cloned().collect::<Vec<_>>().join(", ") }, self.view.len()));
            });
            if topics {
                ui.horizontal(|ui| {
                    let quest = self.about.and_then(|k| s.quest_of(k));
                    ui.checkbox(&mut self.only[0], t!("Начала веток")).on_hover_text(t!("Только темы, с которых игрок может начать разговор: Top-Level"));
                    ui.add_enabled(quest.is_some(), egui::Checkbox::new(&mut self.only[1], t!("Этот квест")));
                    ui.add_enabled(quest.is_some() && topic_of(s, self.about).is_some(), egui::Checkbox::new(&mut self.only[2], t!("Этот вид диалога"))).on_hover_text(t!("Той же категории и подтипа, что и нынешняя тема"));
                });
            }
            if up || down { self.clicked = true }
            if down {
                self.cur = (self.cur + 1).min(self.view.len().saturating_sub(1));
            }
            if up {
                self.cur = self.cur.saturating_sub(1);
            }
            let many = matches!(self.target, Target::List(..));
            if enter {
                out = self.view.get(self.cur).map(|&i| Some(s.rows[i as usize].key));
            }
            if esc {
                out = Some(None);
            }
            let mut t = TableBuilder::new(ui).id_salt("pick").striped(true).sense(egui::Sense::click()).column(Column::exact(50.0)).column(Column::initial(270.0).clip(true).resizable(true)).column(Column::remainder().clip(true)).column(Column::exact(80.0)).min_scrolled_height(340.0);
            // В пустой таблице прокручивать некуда: egui_extras считает там строку номер −1.
            if (up || down) && !self.view.is_empty() {
                t = t.scroll_to_row(self.cur, None);
            }
            t.body(|b| {
                b.rows(20.0, self.view.len(), |mut r| {
                    let i = r.index();
                    let x = &s.rows[self.view[i] as usize];
                    r.set_selected(i == self.cur && self.more.is_empty() || self.more.contains(&x.key));
                    r.col(|ui| {
                        ui.weak(sig_str(x.sig));
                    });
                    r.col(|ui| {
                        ui.add(egui::Label::new(&*x.edid).selectable(false));
                    });
                    r.col(|ui| {
                        ui.add(egui::Label::new(&*x.name).selectable(false));
                    });
                    r.col(|ui| {
                        ui.monospace(s.form_id(x.key));
                    });
                    let resp = r.response();
                    if resp.clicked() {
                        if many && resp.ctx.input(|i| i.modifiers.command) {
                            // Первая отметка захватывает и ту строку, что была выбрана щелчком.
                            if self.more.is_empty() && self.clicked && self.cur != i { self.more.extend(self.view.get(self.cur).map(|v| s.rows[*v as usize].key)) }
                            match self.more.iter().position(|k| *k == x.key) { Some(n) => { self.more.remove(n); } None => self.more.push(x.key) }
                        } else {
                            self.more.clear();
                        }
                        (self.cur, self.clicked) = (i, true);
                    }
                    if resp.double_clicked() {
                        self.more.clear();
                        out = Some(Some(x.key));
                    }
                });
            });
            ui.horizontal(|ui| {
                if !self.more.is_empty() {
                    if ui.button(tf!("Добавить отмеченные ({})", self.more.len())).clicked() { out = Some(Some(self.more[0])) }
                } else if ui.add_enabled(self.cur < self.view.len(), egui::Button::new(t!("Выбрать"))).clicked() {
                    out = self.view.get(self.cur).map(|&i| Some(s.rows[i as usize].key));
                }
                if ui.button(t!("Отмена")).clicked() { out = Some(None) }
                ui.weak(if many { t!("Enter или двойной щелчок — выбрать, Ctrl+щелчок — отметить несколько, Esc — закрыть") } else { t!("Enter или двойной щелчок — выбрать, Esc — закрыть") });
            });
        });
        if !open {
            out = Some(None);
        }
        out
    }
}

/// Тема этой записи: сама или та, где лежит реплика.
fn topic_of(s: &Session, k: Option<Key>) -> Option<Key> {
    let k = k?;
    match &s.sig_of(k)? { b"DIAL" => Some(k), b"INFO" => s.parent(k).map(|p| p.0), _ => None }
}
fn topics_like(s: &Session, v: &[u32], about: Option<Key>, only: [bool; 3]) -> Vec<u32> {
    use rayon::prelude::*;
    // Начало разговора — тема, с которой начинается ветка с флагом Top-Level.
    let starts: std::collections::HashSet<Key> = if !only[0] { Default::default() } else {
        s.rows.par_iter().filter(|r| r.alive && r.sig == *b"DLBR" && s.int_at(r.key, "Flags").unwrap_or(0) & 1 != 0).filter_map(|r| s.form_of(r.key, "StartingTopic")).collect()
    };
    let quest = about.and_then(|k| s.quest_of(k));
    let kind = |k: Key| (s.int_at(k, "Data.Category"), s.int_at(k, "Data.Subtype"));
    let like = topic_of(s, about).map(kind);
    v.par_iter().copied().filter(|&i| {
        let k = s.rows[i as usize].key;
        (!only[0] || starts.contains(&k)) && (!only[1] || quest.is_none() || fk_core::voice::quest_of_topic(s, k) == quest) && (!only[2] || like.is_none_or(|l| kind(k) == l))
    }).collect()
}

pub struct Create {
    pub sig: Sig,
    pub type_search: Option<String>,
    /// Для расы: чьи скелет, движения и броню взять, и дополнять ли списки причёсок.
    pub basis: Option<Key>,
    pub heads: bool,
    pub edid: String,
    pub focus: bool,
    pub err: Option<String>,
}

/// Настройки, которые знает движок, с его значениями: «Game Settings» в CK. Имя отбирает строки, щелчок подставляет имя и возвращает его.
pub fn engine_settings(ui: &mut egui::Ui, name: &mut String) -> Option<&'static str> {
    let low = name.trim().to_ascii_lowercase();
    let v: Vec<_> = fk_core::settings::all().iter().filter(|s| s.name.to_ascii_lowercase().contains(&low)).collect();
    if v.is_empty() {
        ui.colored_label(ACCENT, t!("Движок настройки с таким именем не знает"));
        return None;
    }
    ui.weak(tf!("Настройки движка: {}. Справа значение, которое действует без записи", v.len()));
    let mut picked = None;
    let row = ui.spacing().interact_size.y;
    egui::ScrollArea::vertical().id_salt("engine settings").max_height(220.0).auto_shrink([false, true]).show_rows(ui, row, v.len(), |ui, rows| {
        for s in &v[rows] {
            let value = egui::RichText::new(s.value.map_or(t!("текст").into(), |x| x.to_string())).monospace().weak();
            let r = ui.add(egui::Button::selectable(s.name.eq_ignore_ascii_case(name.trim()), s.name).right_text(value).min_size(egui::vec2(ui.available_width(), row)));
            if r.on_hover_text(t!("Подставить имя; если запись уже есть, откроется она")).clicked() { picked = Some(s.name) }
        }
    });
    if let Some(n) = picked { *name = n.into() }
    picked
}

#[derive(PartialEq, Clone, Copy)]
enum Mode {
    Assign,
    Add,
    Mul,
    Prefix,
    Suffix,
    Replace,
}

pub struct BulkDlg {
    pub keys: Vec<Key>,
    lists: bool,
    fields: Vec<(String, String)>,
    list_fields: Vec<(String, String, Vec<Sig>)>,
    field: usize,
    list: usize,
    pub form: Option<Key>,
    add: bool,
    filter: String,
    mode: Mode,
    a: String,
    b: String,
    pub err: Option<String>,
    preview: Option<(String, Vec<(String, String, Result<String, String>)>, usize)>,
}

pub enum BulkAct {
    Apply(String, Bulk),
    List(String, Key, bool),
    Pick(Vec<Sig>),
    Close,
}

impl BulkDlg {
    pub fn new(s: &Session, keys: Vec<Key>) -> BulkDlg {
        let mut fields: Vec<(String, String)> = vec![];
        let mut lists = vec![];
        // Поля берём у нескольких записей: у первой необязательное поле может отсутствовать.
        for &k in keys.iter().take(40) {
            let Ok((_, d)) = s.decode_winner(k) else { continue };
            fn go(n: &tree::Node, path: String, label: String, out: &mut Vec<(String, String)>) {
                match &n.kind {
                    Kind::Leaf(t, v) if !matches!(v, Val::Bytes(_) | Val::None) && !matches!(t, Ty::CondOp | Ty::CondFn) && path != "EditorID" => out.push((path, label)),
                    Kind::Struct => {
                        for c in n.children.iter().filter(|c| !c.key.is_empty() && !matches!(c.key, "Script" | "Property")) {
                            go(c, format!("{path}.{}", c.key), format!("{label} → {}", c.label), out);
                        }
                    }
                    _ => {}
                }
            }
            for n in &d.nodes {
                let mut v = vec![];
                go(n, n.key.into(), n.label.to_string(), &mut v);
                for f in v {
                    if !fields.contains(&f) {
                        fields.push(f);
                    }
                }
            }
            if let Some(sig) = s.sig_of(k) {
                for (key, sigs) in list_targets(sig) {
                    let l = d.nodes.iter().find(|n| n.key == key).map(|n| n.label.to_string()).unwrap_or_default();
                    if !lists.iter().any(|x: &(String, String, Vec<Sig>)| x.0 == key) {
                        lists.push((key.to_string(), l, sigs));
                    }
                }
            }
        }
        // Начинаем с главного поля типа: урон, защита, стоимость…
        let main = keys.first().and_then(|k| s.sig_of(*k)).and_then(|x| columns(x).first()).map_or("", |c| c.0);
        let field = fields.iter().position(|f| f.0 == main).unwrap_or(0);
        BulkDlg { keys, lists: false, fields, list_fields: lists, field, list: 0, form: None, add: true, filter: String::new(), mode: Mode::Assign, a: String::new(), b: String::new(), err: None, preview: None }
    }

    fn op(&self) -> Result<Bulk, String> {
        let n = |t: &str| parse_num(t).map_err(|e| e.to_string());
        Ok(match self.mode {
            Mode::Assign => Bulk::Assign(self.a.clone()),
            Mode::Add => Bulk::Add(n(&self.a)?),
            Mode::Mul => Bulk::Mul(n(&self.a)?),
            Mode::Prefix => Bulk::Prefix(self.a.clone()),
            Mode::Suffix => Bulk::Suffix(self.a.clone()),
            Mode::Replace => Bulk::Replace(self.a.clone(), self.b.clone()),
        })
    }

    fn make_preview(&self, s: &Session, path: &str) -> (Vec<(String, String, Result<String, String>)>, usize) {
        let mut v = vec![];
        let mut n = 0;
        // Запись для всех строк одна и ищется, если понадобится, один раз.
        let mut target: Option<Result<String, String>> = None;
        for &k in &self.keys {
            let Ok((p, d)) = s.decode_winner(k) else { continue };
            let Some(Kind::Leaf(ty, old)) = tree::find(&d.nodes, path).map(|n| &n.kind) else { continue };
            n += 1;
            if v.len() >= 6 {
                continue;
            }
            let o = match old {
                Val::LStr(_, t) => Val::Str(t.clone().unwrap_or_default()),
                x => x.clone(),
            };
            let new = match self.op() {
                Ok(Bulk::Assign(t)) if matches!(ty, Ty::Form(_)) => if t.trim().is_empty() { Ok("—".into()) } else { target.get_or_insert_with(|| s.resolve_any(&t).map(|k| s.describe_nested(k)).map_err(|e| format!("{e:#}"))).clone().map_err(anyhow::Error::msg) },
                Ok(op) => bulk_value(ty, &o, &op).map(|x| x.map(|x| s.fmt_val(p, ty, &x)).unwrap_or_else(|| t!("без изменений").into())),
                Err(e) => Err(anyhow::anyhow!(e)),
            };
            v.push((s.row(k).map(|r| r.edid.to_string()).unwrap_or_default(), s.fmt_val(p, ty, old), new.map_err(|e| e.to_string())));
        }
        (v, n)
    }

    pub fn ui(&mut self, ctx: &egui::Context, s: &Session) -> Option<BulkAct> {
        let mut out = None;
        let mut open = true;
        crate::windows::window(ctx, tf!("Массовая правка · записей: {}", self.keys.len()), egui::Id::unique("bulk"), &mut open).collapsible(false).resizable(false).default_width(620.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.lists, false, t!("Значение поля"));
                ui.add_enabled_ui(!self.list_fields.is_empty(), |ui| ui.selectable_value(&mut self.lists, true, t!("Списки (ключевые слова, перки…)")));
            });
            ui.separator();
            if self.lists {
                self.lists_ui(ui, s, &mut out);
            } else {
                self.field_ui(ui, s, &mut out);
            }
            if let Some(e) = &self.err {
                ui.colored_label(ERR, e);
            }
        });
        if !open {
            out = Some(BulkAct::Close);
        }
        out
    }

    fn lists_ui(&mut self, ui: &mut Ui, s: &Session, out: &mut Option<BulkAct>) {
        let (key, label, sigs) = &self.list_fields[self.list.min(self.list_fields.len() - 1)];
        let mut pick = self.list;
        ui.horizontal(|ui| {
            ui.label(t!("Список:"));
            let r = egui::ComboBox::from_id_salt("bl").selected_text(label).width(260.0).show_ui(ui, |ui| {
                for (i, l) in self.list_fields.iter().enumerate() {
                    ui.selectable_value(&mut pick, i, &l.1);
                }
            });
            named(r.response, t!("Список"));
            ui.radio_value(&mut self.add, true, t!("добавить"));
            ui.radio_value(&mut self.add, false, t!("убрать"));
        });
        ui.horizontal(|ui| {
            ui.label(t!("Запись:"));
            let t = self.form.map(|k| s.describe(k)).unwrap_or_else(|| t!("выбрать…").into());
            if ui.button(t).clicked() {
                *out = Some(BulkAct::Pick(sigs.clone()));
            }
        });
        ui.add_space(8.0);
        if ui.add_enabled(self.form.is_some(), egui::Button::new(t!("Применить"))).clicked() {
            *out = Some(BulkAct::List(key.clone(), self.form.unwrap(), self.add));
        }
        if pick != self.list {
            self.list = pick;
            self.form = None;
        }
    }

    fn field_ui(&mut self, ui: &mut Ui, s: &Session, out: &mut Option<BulkAct>) {
        if self.fields.is_empty() {
            ui.weak(t!("У выбранных записей нет полей, доступных для массовой правки."));
            return;
        }
        ui.horizontal(|ui| {
            ui.label(t!("Поле:"));
            let r = egui::ComboBox::from_id_salt("bf").selected_text(&self.fields[self.field].1).width(420.0).height(360.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text(t!("Поиск поля")));
                let q = self.filter.to_lowercase();
                for (i, (p, l)) in self.fields.iter().enumerate() {
                    if (l.to_lowercase().contains(&q) || p.to_lowercase().contains(&q)) && ui.selectable_label(i == self.field, l).on_hover_text(p).clicked() {
                        self.field = i;
                        ui.close();
                    }
                }
            });
            named(r.response, t!("Поле"));
        });
        ui.horizontal(|ui| {
            for (m, t) in [(Mode::Assign, t!("задать")), (Mode::Add, t!("прибавить")), (Mode::Mul, t!("умножить на")), (Mode::Prefix, t!("текст в начало")), (Mode::Suffix, t!("текст в конец")), (Mode::Replace, t!("заменить текст"))] {
                ui.radio_value(&mut self.mode, m, t);
            }
        });
        ui.horizontal(|ui| {
            ui.label(if self.mode == Mode::Replace { t!("Что:") } else { t!("Значение:") });
            named(ui.add(egui::TextEdit::singleline(&mut self.a).desired_width(220.0)), t!("Значение"));
            if self.mode == Mode::Replace {
                ui.label(t!("на:"));
                named(ui.add(egui::TextEdit::singleline(&mut self.b).desired_width(220.0)), t!("Заменить на"));
            }
        });
        let path = self.fields[self.field].0.clone();
        let pk = format!("{path}|{}|{}|{}|{}", self.mode as u8, self.a, self.b, s.revision);
        if self.preview.as_ref().is_none_or(|p| p.0 != pk) {
            let (v, n) = self.make_preview(s, &path);
            self.preview = Some((pk, v, n));
        }
        let (_, v, n) = self.preview.as_ref().unwrap();
        ui.add_space(4.0);
        ui.weak(tf!("Поле есть у {n} из {} записей. Пример результата:", self.keys.len()));
        egui::Grid::new("prev").num_columns(3).striped(true).show(ui, |ui| {
            for (a, b, c) in v {
                ui.label(a);
                ui.weak(b);
                match c {
                    _ if self.a.is_empty() => {}
                    Ok(c) => {
                        ui.colored_label(OKC, format!("→ {c}"));
                    }
                    Err(e) => {
                        ui.colored_label(ERR, e);
                    }
                }
                ui.end_row();
            }
        });
        ui.add_space(8.0);
        let ready = *n > 0 && (self.mode == Mode::Assign || !self.a.is_empty());
        if ui.add_enabled(ready, egui::Button::new(tf!("Применить к {n}"))).clicked() {
            match self.op() {
                Ok(o) => *out = Some(BulkAct::Apply(path, o)),
                Err(e) => self.err = Some(e),
            }
        }
    }
}

/// Списки ссылок типа, пригодные для массового добавления.
fn list_targets(sig: Sig) -> Vec<(&'static str, Vec<Sig>)> {
    use fk_core::schema::Item;
    let form = |t: &'static Ty| match t {
        Ty::Form(s) => Some(s.clone()),
        Ty::Struct(f) => f.iter().find_map(|f| if let Ty::Form(s) = &f.ty { Some(s.clone()) } else { None }),
        _ => None,
    };
    schema().get(sig).map(|d| {
        d.items.iter().filter_map(|i| match i {
            Item::Repeat { key, items, single: true, .. } => match &items[0] {
                Item::Sub { field, .. } => Some((*key, form(&field.ty)?)),
                _ => None,
            },
            Item::Sub { field, .. } => match &field.ty {
                Ty::Array(t) => match &**t {
                    Ty::Form(s) => Some((field.key, s.clone())),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        }).collect()
    }).unwrap_or_default()
}

const PROP_TYPES: [(u8, &str); 10] = [(1, "Объект (форма)"), (2, "String"), (3, "Int"), (4, "Float"), (5, "Bool"), (11, "Объект[]"), (12, "String[]"), (13, "Int[]"), (14, "Float[]"), (15, "Bool[]")];

/// Добавление скрипта или свойства по списку из скомпилированных файлов либо вручную.
pub struct ScriptDlg {
    pub key: Key,
    /// Пути блоков скриптов: один или несколько (у группы алиасов — по пути на участника).
    pub revision: Option<u64>,
    pub paths: Vec<String>,
    /// `None` — выбираем скрипт; иначе — свойство этого скрипта.
    pub script: Option<String>,
    have: Vec<String>,
    q: String,
    ty: u8,
    all: Vec<(String, u8, String, String)>,
    /// Свойства скрипта: из них берётся начальное значение.
    props: Vec<Prop>,
    pub note: Option<String>,
    focus: bool,
    /// Новое свойство для исходника.
    fresh: NewProp,
    /// Скрипт лежит в чужом архиве.
    foreign: bool,
    /// Имена типов для подсказки.
    types: Vec<String>,
}
pub enum ScriptAct {
    Close,
    Script(String),
    /// Имя, тип и значение, с которого начать.
    Prop(String, u8, V),
    /// Дописать свойство в сам скрипт.
    New(NewProp),
}
impl ScriptDlg {
    pub fn script(key: Key, path: String, lib: &Library) -> ScriptDlg {
        Self::script_many(key, vec![path], lib)
    }
    pub fn script_many(key: Key, paths: Vec<String>, lib: &Library) -> ScriptDlg {
        let all = lib.names().into_iter().map(|n| (n, 0, String::new(), String::new())).collect();
        let note = lib.is_empty().then(|| t!("Скомпилированные скрипты (.pex) не найдены. Введите имя вручную.").to_string());
        ScriptDlg { key, paths, revision: None, script: None, have: vec![], q: String::new(), ty: 1, all, props: vec![], note, focus: true, fresh: Default::default(), foreign: false, types: vec![] }
    }
    pub fn prop(key: Key, path: String, script: String, have: Vec<String>, lib: &Library, me: &str) -> ScriptDlg {
        Self::prop_many(key, vec![path], script, have, lib, me)
    }
    pub fn prop_many(key: Key, paths: Vec<String>, script: String, have: Vec<String>, lib: &Library, me: &str) -> ScriptDlg {
        let (props, miss) = lib.props(&script);
        // Рядом с типом — значение из скрипта: оно действует, пока своего у записи нет.
        let kind = |p: &Prop| { let d = p.default_text(); if d.is_empty() { p.ty.clone() } else { format!("{} = {d}", p.ty) } };
        let all = props.iter().filter(|p| !have.iter().any(|h| h.eq_ignore_ascii_case(&p.name))).map(|p| (p.name.clone(), p.code(), kind(p), if p.doc.is_empty() { p.owner.clone() } else { format!("{} · {}", p.owner, p.doc) })).collect();
        let note = miss.map(|m| tf!("Не найден файл {m}.pex — его свойства не показаны, но имя можно ввести вручную."));
        let foreign = lib.foreign(&script.to_lowercase(), me);
        let types = ["Int", "Float", "Bool", "String"].iter().map(|t| t.to_string()).chain(lib.names()).collect();
        ScriptDlg { key, paths, revision: None, script: Some(script), have, q: String::new(), ty: 1, all, props, note, focus: true, fresh: Default::default(), foreign, types }
    }
    /// С чего начнёт свойство записи: со значения из скрипта.
    fn start(&self, name: &str) -> V {
        self.props.iter().find(|p| p.name.eq_ignore_ascii_case(name)).map_or(V::None, |p| p.init.clone())
    }
    /// «Add Script Property» из CK: свойство, которого в скрипте ещё нет.
    fn fresh_ui(&mut self, ui: &mut Ui) -> Option<NewProp> {
        let mut go = false;
        let (p, types) = (&mut self.fresh, &self.types);
        egui::CollapsingHeader::new(t!("Новое свойство в самом скрипте")).id_salt("fresh").show(ui, |ui| {
            if self.foreign { ui.colored_label(crate::ACCENT, t!("Это скрипт игры или другого мода: ваш исходник и сборка лягут рядом и заменят чужие")); }
            egui::Grid::new("fresh").num_columns(2).show(ui, |ui| {
                ui.label(t!("Тип:"));
                ui.horizontal(|ui| {
                    named(ui.add(egui::TextEdit::singleline(&mut p.ty).desired_width(170.0).hint_text("Int, Float, Keyword…")), t!("Тип нового свойства"));
                    let find = p.ty.trim().to_lowercase();
                    ui.menu_button(t!("Список"), |ui| {
                        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| for t in types.iter().filter(|t| t.to_lowercase().contains(&find)).take(200) {
                            if ui.button(t).clicked() { p.ty = t.clone(); ui.close() }
                        });
                    }).response.on_hover_text(t!("Типы, в имени которых есть набранное"));
                    ui.checkbox(&mut p.array, t!("массив"));
                });
                ui.end_row();
                ui.label(t!("Имя:"));
                named(ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(280.0)), t!("Имя нового свойства"));
                ui.end_row();
                let simple = !p.array && matches!(p.ty.trim().to_lowercase().as_str(), "int" | "float" | "bool" | "string");
                ui.label(t!("Начальное значение:"));
                named(ui.add_enabled(simple, egui::TextEdit::singleline(&mut p.init).desired_width(280.0)), t!("Начальное значение")).on_disabled_hover_text(t!("Бывает только у числа, строки и Bool. Ссылку задают в записи"));
                if !simple { p.init.clear() }
                ui.end_row();
                ui.label(t!("Описание:"));
                named(ui.add(egui::TextEdit::multiline(&mut p.doc).desired_width(280.0).desired_rows(2)), t!("Описание нового свойства"));
                ui.end_row();
                ui.label("");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut p.hidden, "Hidden").on_hover_text(t!("Не показывать свойство в редакторе"));
                    ui.checkbox(&mut p.conditional, "Conditional").on_hover_text(t!("Условия смогут читать его функцией GetVMQuestVariable или GetVMScriptVariable. Такую же пометку получит и сам скрипт: без неё переменная им не видна"));
                });
                ui.end_row();
            });
            let ready = !p.ty.trim().is_empty() && !p.name.trim().is_empty();
            go = ui.add_enabled(ready, egui::Button::new(t!("Добавить в скрипт"))).on_hover_text(t!("Допишет строку в исходник, соберёт скрипт и задаст свойство этой записи")).clicked();
        });
        go.then(|| NewProp { name: p.name.trim().into(), ..p.clone() })
    }
    pub fn ui(&mut self, ctx: &egui::Context) -> Option<ScriptAct> {
        let mut out = None;
        let mut open = true;
        let title = match &self.script {
            None => t!("Добавить скрипт").to_string(),
            Some(s) => tf!("Свойство скрипта {s}"),
        };
        crate::windows::window(ctx, title, egui::Id::unique("scriptdlg"), &mut open).collapsible(false).default_size([600.0, 420.0]).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            let q = self.q.trim().to_lowercase();
            let vis: Vec<usize> = (0..self.all.len()).filter(|&i| self.all[i].0.to_lowercase().contains(&q)).collect();
            ui.horizontal(|ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut self.q).hint_text(t!("Имя")).desired_width(280.0));
                if std::mem::take(&mut self.focus) {
                    r.request_focus();
                }
                if self.script.is_some() {
                    let c = egui::ComboBox::from_id_salt("pt").selected_text(fk_lang::tr(PROP_TYPES.iter().find(|x| x.0 == self.ty).unwrap().1)).show_ui(ui, |ui| {
                        for (c, n) in PROP_TYPES {
                            ui.selectable_value(&mut self.ty, c, fk_lang::tr(n));
                        }
                    });
                    named(c.response, t!("Тип свойства"));
                }
                let known = self.all.iter().find(|x| x.0.to_lowercase() == q).cloned();
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui.add_enabled(!q.is_empty(), egui::Button::new(t!("Добавить"))).clicked() || enter) && !q.is_empty() {
                    let name = known.as_ref().map_or(self.q.trim().to_string(), |k| k.0.clone());
                    out = Some(match &self.script {
                        None => ScriptAct::Script(name),
                        Some(_) => { let v = self.start(&name); ScriptAct::Prop(name, known.map_or(self.ty, |k| k.1), v) }
                    });
                }
                ui.weak(tf!("{} найдено", vis.len()));
            });
            if let Some(n) = &self.note {
                ui.colored_label(crate::ACCENT, n);
            }
            if !self.have.is_empty() {
                ui.weak(tf!("Уже задано свойств: {}", self.have.len()));
            }
            if self.paths.len() == 1 && self.script.is_some() { if let Some(p) = self.fresh_ui(ui) { out = Some(ScriptAct::New(p)) } }
            TableBuilder::new(ui).id_salt(("sl", self.script.is_some())).striped(true).sense(egui::Sense::click()).column(Column::initial(250.0).clip(true).resizable(true)).column(Column::initial(150.0).at_least(60.0).clip(true).resizable(true)).column(Column::remainder().clip(true)).min_scrolled_height(300.0).body(|b| {
                b.rows(20.0, vis.len(), |mut r| {
                    let (n, c, t, d) = &self.all[vis[r.index()]];
                    for x in [n, t, d] {
                        r.col(|ui| {
                            ui.add(egui::Label::new(x).selectable(false).truncate());
                        });
                    }
                    let resp = r.response();
                    if resp.clicked() {
                        self.q = n.clone();
                    }
                    if resp.double_clicked() {
                        out = Some(if self.script.is_none() { ScriptAct::Script(n.clone()) } else { ScriptAct::Prop(n.clone(), *c, self.start(n)) });
                    }
                });
            });
        });
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            out = Some(ScriptAct::Close);
        }
        out
    }
}
