//! Окно квеста: вкладки как в Creation Kit.
mod groups;
use fk_core::alias_group::Groups;
use super::graph::Graph;
use super::*;
use crate::jobs::{Job, Poll};
use fk_core::fragments::{self, Slot};
use fk_core::quest::Parts;
use fk_core::tree::Val;
use std::path::PathBuf;

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum QTab {
    Plot,
    Data,
    Stages,
    Objectives,
    Aliases,
    Dialog,
    Scenes,
    Packages,
    Scripts,
}

pub struct QuestWin {
    pub key: Option<Key>,
    pub tab: QTab,
    pub(super) sel: usize,
    pub(super) empty: bool,
    pub(super) parts: Option<(Key, u64, bool, Parts)>,
    pub graph: Graph,
    pub plot: super::plot::PlotWin,
    pub(super) scene: Option<Key>,
    /// Выбранное в сцене: действие или фаза.
    pub(super) pick: ScenePick,
    /// Скопированное действие сцены: откуда и какое по счёту.
    pub(super) taken: Option<(Key, usize)>,
    pub(super) drag: Option<(usize, bool, i64, i64, f32)>,
    pub(super) code: CodeList,
    pub(super) flat_aliases: bool,
    /// Выбрана строка группы алиасов: (это локация, база имени).
    pub(super) alias_group: Option<(bool, String)>,
    /// Развёрнутые группы алиасов: тип и базовое имя.
    pub(super) alias_open: std::collections::HashSet<(bool, String)>,
    pub(super) alias_diffs: Option<(Key, u64, Arc<std::collections::HashMap<fk_core::alias_group::GroupKey, fk_core::alias_group::Differences>>)>,
    /// Открытое окно «Новая группа» или «Добавить в группу».
    pub(super) alias_dlg: Option<AliasDlg>,
}

/// Окно работы с группой алиасов.
pub(super) enum AliasDlg {
    Confirm { key: (bool, String), count: usize, revision: u64 },
    New { base: String, count: u32, loc: bool, picked: std::collections::HashSet<i64>, err: Option<String> },
    Add { loc: bool, base: String, picked: std::collections::HashSet<i64>, err: Option<String> },
}

/// Одно место, где у квеста есть код.
pub(super) struct CodeRow {
    key: Key,
    slot: Slot,
    script: String,
    func: String,
    /// Текст фрагмента; `None` — исходника нет.
    code: Option<String>,
}
#[derive(Default)]
pub(super) struct CodeList {
    of: Option<(Key, u64)>,
    rows: Vec<CodeRow>,
    job: Option<Job<Vec<CodeRow>>>,
    q: String,
    lines: Option<((Key, u64), usize)>,
}
#[derive(PartialEq, Clone, Copy, Default)]
pub enum ScenePick {
    #[default]
    None,
    Action(usize),
    Phase(usize),
    Actor(usize),
}
impl QuestWin {
    /// Готовые списки пора построить заново.
    pub(super) fn forget(&mut self) {
        self.parts = None;
        self.alias_diffs = None;
    }
}
impl Default for QuestWin {
    fn default() -> QuestWin {
        QuestWin { key: None, tab: QTab::Plot, sel: 0, empty: true, parts: None, graph: Graph::default(), plot: Default::default(), scene: None, pick: ScenePick::None, taken: None, drag: None, code: CodeList::default(), flat_aliases: false, alias_group: None, alias_open: Default::default(), alias_diffs: None, alias_dlg: None }
    }
}

pub(super) fn child<'a>(n: &'a tree::Node, k: &str) -> Option<&'a tree::Node> {
    n.children.iter().find(|c| c.key == k)
}
pub(super) fn int(n: &tree::Node, k: &str) -> i64 {
    child(n, k).and_then(|c| if let Some(Val::Int(i)) = c.val() { Some(*i) } else { None }).unwrap_or(0)
}
pub(super) fn txt(n: &tree::Node, k: &str) -> String {
    match child(n, k).and_then(|c| c.val()) {
        Some(Val::Str(s)) => s.clone(),
        Some(Val::LStr(_, Some(s))) => s.clone(),
        _ => String::new(),
    }
}
/// Одна строка без переводов, не длиннее `n` знаков.
pub(super) fn short(s: &str, n: usize) -> String {
    let s = s.replace(['\r', '\n'], " ");
    if s.chars().count() > n { s.chars().take(n - 1).chain(['…']).collect() } else { s }
}
/// Где стоит фрагмент, словами.
fn place(s: Slot) -> String {
    match s {
        Slot::Stage(n, 0) => tf!("стадия {n}"),
        Slot::Stage(n, i) => tf!("стадия {n}, запись {}", i + 1),
        Slot::Begin => t!("при начале").into(),
        Slot::End => t!("при завершении").into(),
        Slot::Change => t!("при смене").into(),
        Slot::PhaseBegin(i) => tf!("фаза {}, начало", i + 1),
        Slot::PhaseEnd(i) => tf!("фаза {}, завершение", i + 1),
        Slot::PhaseOther(_, i) => tf!("фаза {}", i + 1),
        Slot::Perk(i) => tf!("эффект {i}"),
        Slot::Lost(_) => t!("не запускается: флаг снят").into(),
    }
}
fn set(p: String, v: i64) -> EOp {
    EOp::Set(p, EVal::Val(Val::Int(v)))
}

impl Editor {
    pub fn open_quest(&mut self, k: Key) {
        let Some(q) = self.s.quest_of(k) else { return self.say(t!("У записи не указан квест"), true) };
        if self.qw.key != Some(q) {
            self.other_quest(Some(q));
        }
        match self.s.sig_of(k) {
            Some(s) if matches!(&s, b"DIAL" | b"INFO" | b"DLBR") => {
                self.qw.tab = QTab::Dialog;
                self.qw.graph.focus = Some(if s == *b"INFO" { self.s.parent(k).map_or(k, |p| p.0) } else { k });
            }
            Some(s) if s == *b"SCEN" => {
                self.qw.tab = QTab::Scenes;
                self.qw.scene = Some(k);
            }
            Some(s) if s == *b"PACK" => self.qw.tab = QTab::Packages,
            _ => {}
        }
        self.go(Mode::Quest);
    }
    /// Показать другой квест. Набранный разговор сначала записывается, расположение узлов остаётся.
    pub(super) fn other_quest(&mut self, q: Option<Key>) {
        self.flush_talk();
        let old = std::mem::take(&mut self.qw);
        self.qw = QuestWin { key: q, tab: old.tab, plot: old.plot.other(), ..Default::default() };
    }
    pub(super) fn parts(&mut self, q: Key) -> Parts {
        let ready = matches!(self.refs, RefState::Ready(_));
        if self.qw.parts.as_ref().is_none_or(|p| (p.0, p.1) != (q, self.s.revision)) {
            // Без индекса ссылок придётся просмотреть все записи: в большой сборке это заметно, поэтому результат хранится.
            let r = if let RefState::Ready(r) = &self.refs { Some(&**r) } else { None };
            self.qw.parts = Some((q, self.s.revision, ready, self.s.quest_parts(q, r)));
        }
        self.qw.parts.as_ref().unwrap().3.clone()
    }

    pub(super) fn quest_ui(&mut self, ui: &mut Ui) {
        if self.qw.key.is_some_and(|k| !self.s.exists(k)) {
            self.other_quest(None);
        }
        if self.qw.key.is_none() {
            self.qw.key = self.current.and_then(|k| self.s.quest_of(k));
        }
        ui.horizontal(|ui| {
            let t = self.qw.key.map_or(t!("Выбрать квест…").to_string(), |k| self.s.describe(k));
            if ui.button(RichText::new(t).strong()).on_hover_text(t!("Выбрать другой квест")).clicked() {
                self.picker = Some(Picker::new(Target::Quest, &[*b"QUST"]));
            }
            if ui.button(t!("+ Квест")).clicked() {
                self.ask = Some(Ask::new(AskKind::Quest, String::new()));
            }
            if ui.button(t!("Заготовка…")).on_hover_text(t!("Готовый квест: принеси предмет, убей, поговори, выбор с двумя концовками")).clicked() { self.ask_mould() }
            if let Some(q) = self.qw.key {
                if ui.button(t!("Запись")).on_hover_text(t!("Показать запись квеста справа")).clicked() {
                    self.open(q);
                }
            }
        });
        let Some(q) = self.qw.key else {
            // Чаще всего нужен квест из своего плагина.
            let mine: Vec<Key> = self.s.rows.iter().filter(|r| r.alive && r.active && r.sig == *b"QUST").map(|r| r.key).collect();
            ui.add_space(8.0);
            ui.weak(if mine.is_empty() { t!("В активном плагине нет квестов: создайте новый или выберите чужой.").into() } else { tf!("Квесты активного плагина: {}", mine.len()) });
            egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, 20.0, mine.len(), |ui, r| {
                for &k in &mine[r] {
                    if ui.link(self.s.describe(k)).clicked() {
                        self.open_quest(k);
                    }
                }
            });
            return;
        };
        let parts = self.parts(q);
        ui.horizontal_wrapped(|ui| {
            let tab = self.qw.tab;
            for (t, n) in [
                (QTab::Plot, t!("Сюжет").to_string()), (QTab::Data, t!("Данные").into()), (QTab::Stages, t!("Стадии").into()), (QTab::Objectives, t!("Цели").into()), (QTab::Aliases, t!("Алиасы").into()), (QTab::Dialog, tf!("Диалоги ({})", parts.topics.len())),
                (QTab::Scenes, tf!("Сцены ({})", parts.scenes.len())), (QTab::Packages, tf!("Пакеты ({})", parts.packages.len())), (QTab::Scripts, t!("Скрипты квеста").into()),
            ] {
                ui.selectable_value(&mut self.qw.tab, t, n);
            }
            if tab != self.qw.tab {
                self.qw.sel = 0;
                self.qw.alias_group = None;
                self.qw.alias_dlg = None;
                self.flush_talk();
            }
        });
        ui.separator();
        match self.qw.tab {
            QTab::Plot => self.plot_ui(ui, q),
            QTab::Data => { self.quest_tools(ui, q, &parts); self.quest_data(ui, q) }
            QTab::Stages => self.quest_list(ui, q, "Stages"),
            QTab::Objectives => self.quest_list(ui, q, "Objectives"),
            QTab::Aliases => self.quest_list(ui, q, "Alias"),
            QTab::Dialog => self.graph_ui(ui, q, &parts),
            QTab::Scenes => self.scenes_ui(ui, q, &parts),
            QTab::Packages => self.packages_ui(ui, q, &parts),
            QTab::Scripts => self.quest_scripts(ui, q, &parts),
        }
    }

    /// Показать узлы записи обычной формой. `path` пустой — узел верхнего уровня.
    pub(super) fn nodes_form(&mut self, ui: &mut Ui, k: Key, p: u16, nodes: &[(&tree::Node, String)], names: Vec<String>) {
        let editable = self.s.sig_of(k).is_some_and(|s| schema().editable(s));
        let mut f = Form { s: &self.s, plugin: p, show_empty: self.qw.empty, filter: "", acts: vec![], fixed: false, room: false, names, sig: self.s.sig_of(k).unwrap_or_default(), key: k, lib: self.lib.as_deref(), files: &self.files, clips: &self.clips, len: 0 };
        ui.add_enabled_ui(editable, |ui| {
            ui.push_id(k, |ui| {
                for (n, path) in nodes {
                    f.node(ui, n, path, None);
                }
            });
        });
        let acts = f.acts;
        self.apply_acts(k, acts);
    }

    fn quest_data(&mut self, ui: &mut Ui, q: Key) {
        let Some((_, _, p, _, dec, _)) = self.decoded(q) else { return };
        let Ok(d) = &*dec else { return };
        let on = self.s.int_at(q, "General.Flags").unwrap_or(0) & fk_core::quest::START_ENABLED != 0;
        let mut x = on;
        ui.horizontal(|ui| {
            let free = on || !self.s.by_event(q);
            if ui.add_enabled(free, egui::Checkbox::new(&mut x, "Start Game Enabled")).on_hover_text(t!("Квест запускается вместе с игрой")).on_disabled_hover_text(t!("Квест начинает событие менеджера сюжетов: вместе с игрой он не запускается")).changed() {
                let r = self.s.set_starts(q, x);
                self.done(r, |_| None);
            }
            if on {
                ui.weak(t!("файл Seq обновляется сам при каждом сохранении"));
            }
            ui.checkbox(&mut self.qw.empty, t!("пустые поля"));
        });
        let v: Vec<(&tree::Node, String)> = d.nodes.iter().filter(|n| !matches!(n.key, "Scripts" | "Stages" | "Objectives" | "ReferenceAlias" | "LocationAlias" | "Marker" | "NextAliasID")).map(|n| (n, n.key.to_string())).collect();
        egui::ScrollArea::vertical().id_salt("qdata").auto_shrink(false).show(ui, |ui| self.nodes_form(ui, q, p, &v, vec![]));
    }

    /// Список слева, выбранный элемент справа: стадии, цели, алиасы.
    fn quest_list(&mut self, ui: &mut Ui, q: Key, what: &str) {
        let Some((_, _, p, _, dec, _)) = self.decoded(q) else { return };
        let Ok(d) = &*dec else { return };
        let groups = if what == "Alias" { Groups::new(d) } else { Groups::default() };
        if self.qw.alias_group.as_ref().is_some_and(|g| !groups.members.contains_key(g)) { self.qw.alias_group = None; }
        let lists: &[&str] = if what == "Alias" { &["ReferenceAlias", "LocationAlias"] } else { std::slice::from_ref(&what) };
        let mut items: Vec<(&tree::Node, String, String)> = vec![];
        for l in lists {
            for (i, n) in tree::find(&d.nodes, l).map(|n| n.children.as_slice()).unwrap_or_default().iter().enumerate() {
                let t = match *l {
                    "Stages" => {
                        let log = child(n, "LogEntries").and_then(|l| l.children.iter().map(|e| txt(e, "LogEntry")).find(|t| !t.is_empty())).unwrap_or_default();
                        format!("{:<5} {}", child(n, "StageIndex").map_or(0, |s| int(s, "StageIndex")), short(&log, 60))
                    }
                    "Objectives" => format!("{:<5} {}", int(n, "ObjectiveIndex"), short(&txt(n, "DisplayText"), 60)),
                    _ => format!("{:<4} {}{}", int(n, "AliasID"), txt(n, "AliasName"), if *l == "LocationAlias" { t!(" · локация") } else { "" }),
                };
                items.push((n, format!("{l}[{i}]"), t));
            }
        }
        let numbers = |k: &str| -> i64 {
            items.iter().map(|(n, ..)| if k == "Stages" { child(n, "StageIndex").map_or(0, |s| int(s, "StageIndex")) } else { int(n, "ObjectiveIndex") }).max().map_or(10, |m| (m / 10 + 1) * 10)
        };
        let (mut ops, mut select, mut twin) = (vec![], None, None::<String>);
        self.qw.sel = self.qw.sel.min(items.len().saturating_sub(1));
        egui::Panel::left(("qlist", what)).resizable(true).default_size(280.0).max_size(side(ui.available_width(), 260.0)).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                match what {
                    "Stages" => {
                        if ui.button(t!("+ Стадия")).clicked() {
                            let n = items.len();
                            ops = vec![EOp::Add("Stages".into()), set(format!("Stages[{n}].StageIndex.StageIndex"), numbers("Stages")), EOp::Add(format!("Stages[{n}].LogEntries"))];
                            select = Some(n);
                        }
                    }
                    "Objectives" => {
                        if ui.button(t!("+ Цель")).clicked() {
                            let n = items.len();
                            ops = vec![EOp::Add("Objectives".into()), set(format!("Objectives[{n}].ObjectiveIndex"), numbers("Objectives"))];
                            select = Some(n);
                        }
                    }
                    _ => {
                        if ui.button(t!("+ Группа")).on_hover_text(t!("Несколько алиасов с общей базой и номером: Slot00, Slot01…")).clicked() {
                            self.qw.alias_dlg = Some(AliasDlg::New { base: String::new(), count: 2, loc: false, picked: Default::default(), err: None });
                        }
                        for (l, t, base) in [("ReferenceAlias", t!("+ Ссылка"), "Alias"), ("LocationAlias", t!("+ Локация"), "Location")] {
                            if ui.button(t).clicked() {
                                let have: Vec<String> = self.s.aliases(q).into_iter().map(|a| a.1).collect();
                                let name = (1..).map(|i| format!("{base}{i:02}")).find(|n| !have.contains(n)).unwrap();
                                let n = items.iter().filter(|i| i.1.starts_with(l)).count();
                                ops = vec![EOp::Add(l.into()), EOp::Set(format!("{l}[{n}].AliasName"), EVal::Val(Val::Str(name)))];
                                let refs = items.iter().filter(|i| i.1.starts_with("Ref")).count();
                                select = Some(if l == "ReferenceAlias" { refs } else { items.len() });
                            }
                        }
                    }
                }
                if let Some(g) = &self.qw.alias_group {
                    if ui.button(t!("Удалить группу")).clicked() {
                        self.qw.alias_dlg = Some(AliasDlg::Confirm { key: g.clone(), count: 0, revision: self.s.revision });
                    }
                } else if let Some(i) = items.get(self.qw.sel) {
                    if ui.button(t!("Удалить")).clicked() {
                        ops = vec![EOp::Remove(i.1.clone())];
                    }
                    if ui.button(t!("Дублировать")).on_hover_text(t!("Дублировать под новым номером. Скрипты алиаса копируются, код стадии — нет")).clicked() { twin = Some(i.1.clone()) }
                    if what != "Stages" && (self.qw.flat_aliases || groups.members.is_empty()) {
                        // Порядок важен алиасам: игра заполняет их сверху вниз.
                        let (list, at) = i.1.trim_end_matches(']').rsplit_once('[').map(|(l, n)| (l.to_string(), n.parse::<usize>().unwrap_or(0))).unwrap_or_default();
                        let n = items.iter().filter(|x| x.1.starts_with(&format!("{list}["))).count();
                        for (t, on, to, name) in [("▲", at > 0, at.wrapping_sub(1), t!("Выше")), ("▼", at + 1 < n, at + 1, t!("Ниже"))] {
                            if named(ui.add_enabled(on, egui::Button::new(t)), name).on_hover_text(t!("Изменить порядок. Алиасы заполняются сверху вниз")).clicked() {
                                ops = vec![EOp::Move(i.1.clone(), to)];
                                select = Some(if to < at { self.qw.sel - 1 } else { self.qw.sel + 1 });
                            }
                        }
                    }
                }
            });
            if what == "Alias" && !groups.members.is_empty() {
                let mut tree = !self.qw.flat_aliases;
                if ui.checkbox(&mut tree, t!("Дерево групп")).on_hover_text(t!("Отключите дерево для перестановки алиасов в порядке заполнения")).changed() {
                    self.qw.flat_aliases = !tree;
                    if let Some(key) = self.qw.alias_group.take() { self.qw.sel = groups.members[&key][0]; }
                }
            }
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                if !self.qw.flat_aliases && !groups.members.is_empty() {
                    self.alias_tree(ui, q, d, &groups);
                    return;
                }
                for (i, (_, _, t)) in items.iter().enumerate() {
                    let r = ui.add(egui::Button::selectable(i == self.qw.sel, RichText::new(t).monospace()).truncate().min_size([ui.available_width(), 20.0].into()));
                    if r.clicked() {
                        self.qw.sel = i;
                    }
                }
            });
        });
        if let Some(p) = twin {
            let (list, i) = p.trim_end_matches(']').rsplit_once('[').map(|(l, n)| (l.to_string(), n.parse::<usize>().unwrap_or(0))).unwrap_or_default();
            // Локации в общем списке алиасов стоят после ссылок.
            let before = items.iter().filter(|x| list == "LocationAlias" && x.1.starts_with("ReferenceAlias")).count();
            let r = self.s.twin_part(q, &list, i);
            if let Some(at) = self.done(r, |_| None) { self.qw.sel = before + at }
            return;
        }
        if !ops.is_empty() {
            let r = self.s.edit(q, &ops);
            if self.done(r, |_| None).is_some() {
                self.qw.sel = select.unwrap_or(self.qw.sel);
                self.qw.alias_group = None;
            }
            return;
        }
        if what == "Alias" {
            if self.alias_dialog_ui(ui.ctx().clone(), q, &groups) { return; }
            if let Some(key) = self.qw.alias_group.clone() {
                let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(ui.available_rect_before_wrap().shrink2(egui::vec2(8.0, 0.0))));
                egui::ScrollArea::vertical().id_salt(("qgroup", q, &key)).auto_shrink(false).show(ui, |ui| {
                    ui.push_id((q, &key), |ui| self.alias_group_panel(ui, q, p, d, &groups, &key));
                });
                return;
            }
        }
        let Some((n, path, _)) = items.get(self.qw.sel) else {
            ui.centered_and_justified(|ui| ui.weak(t!("Список пуст")));
            return;
        };
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(ui.available_rect_before_wrap().shrink2(egui::vec2(8.0, 0.0))));
        egui::ScrollArea::vertical().id_salt(("qitem", what, self.qw.sel)).auto_shrink(false).show(ui, |ui| {
            ui.checkbox(&mut self.qw.empty, t!("пустые поля"));
            if what == "Stages" {
                // Сам фрагмент привязан к записи журнала: показываем их рядом.
                let head: Vec<(&tree::Node, String)> = n.children.iter().filter(|c| c.key != "LogEntries").map(|c| (c, format!("{path}.{}", c.key))).collect();
                self.nodes_form(ui, q, p, &head, vec![]);
                let num = child(n, "StageIndex").map_or(0, |s| int(s, "StageIndex")) as u16;
                let logs = child(n, "LogEntries").map(|l| l.children.as_slice()).unwrap_or_default();
                for (j, l) in logs.iter().enumerate() {
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.strong(tf!("Запись журнала {}", j + 1));
                        if ui.small_button("✕").on_hover_text(t!("Удалить запись журнала")).clicked() {
                            let r = self.s.edit(q, &[EOp::Remove(format!("{path}.LogEntries[{j}]"))]);
                            self.done(r, |_| None);
                        }
                    });
                    let body: Vec<(&tree::Node, String)> = l.children.iter().map(|c| (c, format!("{path}.LogEntries[{j}].{}", c.key))).collect();
                    self.nodes_form(ui, q, p, &body, vec![]);
                    self.fragment_box(ui, q, Slot::Stage(num, j as u32), t!("Код стадии"));
                }
                ui.separator();
                if ui.button(t!("+ Запись журнала")).clicked() {
                    let r = self.s.edit(q, &[EOp::Add(format!("{path}.LogEntries"))]);
                    self.done(r, |_| None);
                }
            } else {
                let mut body: Vec<(&tree::Node, String)> = n.children.iter().map(|c| (c, format!("{path}.{}", c.key))).collect();
                if what == "Alias" { self.alias_head(ui, q, p, n, path, &mut body) }
                self.nodes_form(ui, q, p, &body, vec![]);
                if what == "Alias" {
                    let id = int(n, "AliasID");
                    if ui.button(t!("Где используется")).on_hover_text(t!("Условия, сцены, цели, пакеты, другие алиасы и свойства скриптов")).clicked() {
                        self.alias_seek(q, id, &txt(n, "AliasName"));
                    }
                    self.alias_scripts(ui, q, p, d, id);
                }
            }
            ui.add_space(30.0);
        });
    }

    fn alias_scripts(&mut self, ui: &mut Ui, q: Key, p: u16, d: &Decoded, id: i64) {
        ui.separator();
        let sc = d.nodes.iter().find(|n| n.key == "Scripts");
        let own = sc.and_then(|s| s.children.iter().enumerate().find(|(_, c)| c.key == "AliasScripts" && int(c, "Alias") == id));
        match own {
            Some((i, c)) => {
                let base = tree::child_path("Scripts", sc.unwrap(), i, c);
                if let Some(s) = child(c, "Scripts") {
                    self.nodes_form(ui, q, p, &[(s, format!("{base}.Scripts"))], vec![]);
                }
            }
            None => {
                if ui.button(t!("+ Скрипты алиаса")).clicked() {
                    let r = self.s.add_alias_scripts(q, id);
                    self.done(r, |_| None);
                }
            }
        }
    }

    fn packages_ui(&mut self, ui: &mut Ui, q: Key, parts: &Parts) {
        if ui.button(t!("+ Пакет")).clicked() {
            self.ask = Some(Ask::new(AskKind::Package(q), self.free_edid(q, "Package")));
        }
        let mut go = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            egui::Grid::new("packs").num_columns(2).striped(true).show(ui, |ui| {
                for &k in &parts.packages {
                    if ui.selectable_label(self.current == Some(k), self.s.describe(k)).clicked() {
                        go = Some(k);
                    }
                    ui.weak(self.s.form_of(k, "Counter.PackageTemplate").map_or(t!("без шаблона").into(), |t| tf!("шаблон: {}", self.s.row(t).map_or(String::new(), |r| r.edid.to_string()))));
                    ui.end_row();
                }
            });
        });
        if let Some(k) = go {
            self.open(k);
        }
    }

    /// Кнопки рамки «Quest Data» CK: собрать скрипты, выгрузить диалоги, посчитать озвучку.
    fn quest_tools(&mut self, ui: &mut Ui, q: Key, parts: &Parts) {
        let at = (q, self.s.revision);
        if self.qw.code.lines.is_none_or(|x| x.0 != at) {
            let n: usize = parts.topics.par_iter().map(|t| self.s.ordered_infos(*t).into_iter().map(|i| self.s.lines(i).len()).sum::<usize>()).sum();
            self.qw.code.lines = Some((at, n));
        }
        let mut out = None;
        ui.horizontal_wrapped(|ui| {
            if ui.button(t!("Собрать скрипты квеста")).on_hover_text(t!("Скрипты самого квеста, его реплик, сцен и пакетов. В CK: Recompile All Papyrus Scripts")).clicked() { self.build_quest(q) }
            for (scenes, t, h) in [(false, t!("Диалоги в файл…"), t!("Все реплики квеста таблицей. В CK: Export Quest Dialogue")), (true, t!("Реплики сцен в файл…"), t!("По сценам и фазам, с предыдущей репликой. В CK: Export Scene Dialogue"))] {
                if ui.button(t).on_hover_text(h).clicked() { out = Some(scenes) }
            }
            if ui.button(t!("Озвучка квеста")).on_hover_text(t!("Реплики квеста, голоса и файлы. В CK: Calculate voice assets")).clicked() { self.open_quest_voice(q) }
            let n = self.qw.code.lines.map_or(0, |x| x.1);
            ui.weak(match self.quest_assets(q) {
                Some((need, have)) => tf!("Ответов: {n} · файлов озвучки {have} из {need}"),
                None => tf!("Ответов: {n}"),
            });
        });
        if let Some(scenes) = out {
            let name = format!("{}{}", self.s.row(q).map_or(String::new(), |r| r.edid.to_string()), if scenes { "SceneDialogue" } else { "Dialogue" });
            if let Some(to) = Self::ask_file(&name) { self.export_quest(q, scenes, to) }
        }
        ui.separator();
    }
    /// Записать реплики квеста таблицей.
    pub fn export_quest(&mut self, q: Key, scenes: bool, to: PathBuf) {
        let (parts, have) = (self.parts(q), self.voice_have());
        self.write_table(to, move |s| fk_core::export::quest(s, &parts, scenes, &have()));
    }

    /// Код квеста одним списком: в CK для этого открывают каждую стадию, реплику и сцену по очереди.
    fn quest_code(&mut self, ui: &mut Ui, q: Key, parts: &Parts) {
        let at = (q, self.s.revision);
        if self.qw.code.of != Some(at) && self.qw.code.job.is_none() {
            let (s, parts, dirs) = (self.s.share(), parts.clone(), env::source_dirs(&self.data()));
            let open: HashMap<String, String> = self.code.docs.iter().map(|d| (d.name.to_lowercase(), d.text.clone())).collect();
            self.qw.code.of = Some(at);
            self.qw.code.job = Some(Job::spawn(&self.work.ctx, move || {
                let mut texts: HashMap<String, Option<String>> = HashMap::new();
                s.quest_code(q, &parts).into_iter().map(|(key, e)| {
                    let t = texts.entry(e.script.to_lowercase()).or_insert_with_key(|n| open.get(n).cloned().or_else(|| dirs.iter().find_map(|d| std::fs::read(d.join(format!("{}.psc", e.script))).ok()).map(|b| fk_core::strings::decode(&b))));
                    CodeRow { key, slot: e.slot, code: t.as_ref().and_then(|t| fragments::get_code(t, &e.func)), script: e.script, func: e.func }
                }).collect()
            }));
        }
        if let Some(j) = self.qw.code.job.take() {
            match j.poll() { Poll::Wait => self.qw.code.job = Some(j), Poll::Ready(v) => self.qw.code.rows = v, Poll::Dead => self.qw.code.rows = vec![] }
        }
        let mut go: Option<(usize, bool)> = None;
        let w = &mut self.qw.code;
        ui.horizontal(|ui| {
            ui.strong(tf!("Весь код квеста ({})", w.rows.len()));
            named(ui.add(egui::TextEdit::singleline(&mut w.q).hint_text(t!("Найти в коде")).desired_width(200.0)), t!("Найти в коде"));
            if w.job.is_some() { ui.spinner(); }
        });
        let words = w.q.to_lowercase();
        let show: Vec<usize> = (0..w.rows.len()).filter(|&i| words.is_empty() || w.rows[i].code.as_ref().is_some_and(|c| c.to_lowercase().contains(&words)) || w.rows[i].script.to_lowercase().contains(&words)).collect();
        egui::ScrollArea::vertical().id_salt("quest code").auto_shrink(false).show_rows(ui, 20.0, show.len(), |ui, r| {
            for &i in &show[r] {
                let x = &w.rows[i];
                ui.horizontal(|ui| {
                    let place = if x.key == q { place(x.slot) } else { format!("{} · {}", self.s.describe(x.key), place(x.slot)) };
                    if ui.add(egui::Button::selectable(false, place).truncate().min_size([260.0, 18.0].into())).on_hover_text(t!("Открыть это место")).clicked() { go = Some((i, false)) }
                    if ui.link(&x.script).on_hover_text(tf!("{} — открыть в редакторе", x.func)).clicked() { go = Some((i, true)) }
                    match &x.code {
                        Some(c) => { let line = c.split_whitespace().collect::<Vec<_>>().join(" "); ui.add(egui::Label::new(RichText::new(line).monospace()).truncate()).on_hover_text(c.trim()); }
                        None => { ui.weak(t!("исходника нет")); }
                    }
                });
            }
        });
        let Some((i, code)) = go else { return };
        let (k, slot, script, func) = { let x = &self.qw.code.rows[i]; (x.key, x.slot, x.script.clone(), x.func.clone()) };
        if code { return self.show_function(&script, &func) }
        match (self.s.sig_of(k).as_ref(), slot) {
            (Some(b"QUST"), Slot::Stage(n, _)) => {
                let Ok((_, d)) = self.s.decode_winner(q) else { return };
                let at = tree::find(&d.nodes, "Stages").and_then(|l| l.children.iter().position(|c| child(c, "StageIndex").is_some_and(|s| int(s, "StageIndex") == n as i64)));
                (self.qw.tab, self.qw.sel) = (QTab::Stages, at.unwrap_or(0));
            }
            (Some(b"SCEN"), _) => { (self.qw.tab, self.qw.scene) = (QTab::Scenes, Some(k)); }
            _ => self.open(k),
        }
    }

    fn quest_scripts(&mut self, ui: &mut Ui, q: Key, parts: &Parts) {
        let Some((_, _, p, _, dec, _)) = self.decoded(q) else { return };
        let Ok(d) = &*dec else { return };
        let Some(n) = d.nodes.iter().find(|n| n.key == "Scripts") else { return };
        ui.horizontal_wrapped(|ui| {
            for c in n.children.iter().filter(|c| c.key == "Script") {
                if ui.button(tf!("Открыть {}", c.label)).clicked() {
                    self.open_script(&c.label, None);
                }
            }
        });
        let room = ui.available_height() * 0.5;
        egui::ScrollArea::vertical().id_salt("own scripts").max_height(room).auto_shrink([false, true]).show(ui, |ui| self.nodes_form(ui, q, p, &[(n, "Scripts".into())], vec![]));
        ui.separator();
        self.quest_code(ui, q, parts);
    }

    /// Свободный EditorID: имя квеста, вид записи и номер.
    pub(super) fn free_edid(&self, q: Key, what: &str) -> String {
        let base = self.s.row(q).map(|r| r.edid.to_string()).unwrap_or_default();
        (1..).map(|i| format!("{base}{what}{i:02}")).find(|n| self.s.resolve(n).is_err()).unwrap()
    }
    /// Перенос и копия: у реплики — в другую тему, у темы — в другую ветку, у ветки, сцены и пакета — в другой квест.
    pub(super) fn send_menu(&mut self, ui: &mut Ui, k: Key, sig: Sig) {
        let mut act: Option<Box<dyn FnOnce(&mut Editor)>> = None;
        ui.menu_button(t!("Перенести и скопировать"), |ui| {
            let mut item = |ui: &mut Ui, on: bool, t: &str, tip: &str, f: Box<dyn FnOnce(&mut Editor)>| {
                if ui.add_enabled(on, egui::Button::new(t)).on_hover_text(tip).clicked() { act = Some(f); ui.close() }
            };
            let pick = |t: Target, s: Sig| -> Box<dyn FnOnce(&mut Editor)> { Box::new(move |e| e.picker = Some(Picker::new(t, &[s]))) };
            let mine = key_plugin(k) == self.s.active.idx;
            if sig == *b"INFO" {
                item(ui, mine, t!("Реплику — в другую тему…"), t!("Номера алиасов в условиях меняются на номера одноимённых алиасов нового квеста. В CK: Move to Topic"), pick(Target::Speech(vec![k], false), *b"DIAL"));
                item(ui, true, t!("Копию реплики — в другую тему…"), t!("В CK: Replicate to Topic"), pick(Target::Speech(vec![k], true), *b"DIAL"));
                item(ui, self.s.form_of(k, "SharedInfo").is_none(), t!("Сделать общей репликой"), t!("Ответ уходит в особую тему квеста, и его с одной озвучкой смогут брать другие реплики. В CK: Make Shared Info"), Box::new(move |e| {
                    let r = e.s.share_info(k);
                    e.done(r, |_| Some(t!("Ответ теперь общий. Файлы озвучки зовутся по общей реплике").into()));
                }));
                return;
            }
            if sig == *b"DIAL" {
                let all = self.s.ordered_infos(k);
                item(ui, true, t!("В другую ветку…"), t!("Тема уходит и в квест этой ветки. В CK: Move to Branch"), pick(Target::Bough(k), *b"DLBR"));
                item(ui, self.s.form_of(k, "Branch").is_some(), t!("Вынуть из ветки"), t!("Тема останется в квесте сама по себе"), Box::new(move |e| { let r = e.s.topic_to_branch(k, None); e.done(r, |_| None); }));
                item(ui, !all.is_empty(), t!("Копии всех реплик — в другую тему…"), t!("В CK: Copy Stack и Paste Stack"), pick(Target::Speech(all, true), *b"DIAL"));
            }
            if sig != *b"QUST" {
                item(ui, true, t!("В другой квест…"), t!("Ветка уходит вместе с темами, сцена — со своими репликами. Номера алиасов меняются на номера одноимённых алиасов. В CK: Move to Quest"), pick(Target::Owner(k), *b"QUST"));
            } else {
                ui.weak(t!("Переносятся ветки, темы, реплики, сцены и пакеты: откройте их запись"));
            }
        });
        if let Some(f) = act { f(self) }
    }
    /// Чем кончился перенос. Об алиасах, которых в новом квесте нет, сказать обязательно: их номера теперь значат другое.
    pub(super) fn tell_carried(&mut self, c: &fk_core::talk::Carried) {
        if c.lost.is_empty() { self.say(tf!("Готово. Записей: {}, номеров алиасов заменено: {}", c.records, c.aliases), false) }
        else { self.say(tf!("Перенесено, но в новом квесте нет алиасов: {}. Их номера остались прежними — поправьте условия", c.lost.join(", ")), true) }
    }
}
