use super::*;
use fk_core::alias_group::{alias_split, AliasRow, Change, GroupKey};
use fk_core::alias::{fill_of, Fill};
use std::collections::HashSet;

// Вертикальная раскладка выравнивает подпись широкой кнопки по левому краю.
fn tree_button(ui: &mut Ui, selected: bool, label: String) -> bool {
    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.add(egui::Button::selectable(selected, RichText::new(label).monospace())
            .truncate().min_size([ui.available_width(), 20.0].into())).clicked()
    }).inner
}

impl Editor {
    pub(super) fn alias_tree(&mut self, ui: &mut Ui, q: Key, d: &Decoded, groups: &Groups) {
        let revision = self.s.revision;
        if self.qw.alias_diffs.as_ref().is_none_or(|(k, rev, _)| (*k, *rev) != (q, revision)) {
            self.qw.alias_diffs = Some((q, revision, Arc::new(groups.differences(d))));
        }
        let diffs = self.qw.alias_diffs.as_ref().unwrap().2.clone();
        let mut drawn = HashSet::new();
        for (i, row) in groups.rows.iter().enumerate() {
            let key = (row.loc, row.base.clone().unwrap_or_default());
            let Some(members) = groups.members.get(&key) else {
                ui.horizontal(|ui| self.alias_leaf(ui, i, row));
                continue;
            };
            if !drawn.insert(key.clone()) { continue; }
            let open = self.qw.alias_open.contains(&key);
            if !open && self.qw.alias_group.is_none() && members.contains(&self.qw.sel) {
                self.qw.alias_group = Some(key.clone());
            }
            let selected = self.qw.alias_group.as_ref() == Some(&key);
            let diff = diffs.get(&key);
            let comparison = || match diff.and_then(|v| v.example) {
                Some(index) => tf!("Сравнение с {}", groups.rows[index].name),
                None => t!("Несколько вариантов встречаются одинаково часто").to_owned(),
            };
            ui.horizontal(|ui| {
                if ui.small_button(if open { "▼" } else { "▶" }).on_hover_text(t!("Свернуть или развернуть")).clicked() {
                    if open {
                        self.qw.alias_open.remove(&key);
                        if self.qw.alias_group.is_none() && members.contains(&self.qw.sel) { self.qw.alias_group = Some(key.clone()); }
                    } else { self.qw.alias_open.insert(key.clone()); }
                }
                let label = format!("{} ({}){}", key.1, members.len(), if row.loc { t!(" · локация") } else { "" });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(diff) = diff {
                        ui.colored_label(ACCENT, format!("⚠ {}", diff.fields.len())).on_hover_ui(|ui| {
                            ui.strong(comparison());
                            for (&index, fields) in diff.fields.iter().take(12) {
                                ui.label(format!("{} — {}", groups.rows[index].name, fields.join(", ")));
                            }
                            if diff.fields.len() > 12 { ui.weak(tf!("Ещё {}", diff.fields.len() - 12)); }
                        });
                    }
                    if tree_button(ui, selected, label) { self.qw.alias_group = Some(key.clone()); }
                });
            });
            if open {
                ui.indent(("members", &key), |ui| for &m in members {
                    ui.horizontal(|ui| ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Some(fields) = diff.and_then(|v| v.fields.get(&m)) {
                            ui.colored_label(ACCENT, "⚠").on_hover_text(format!("{}\n{}", comparison(), fields.join(", ")));
                        }
                        self.alias_leaf(ui, m, &groups.rows[m]);
                    }));
                });
            }
        }
    }

    fn alias_leaf(&mut self, ui: &mut Ui, i: usize, row: &AliasRow) {
        let label = format!("{:<4} {}{}", row.id, row.name, if row.loc { t!(" · локация") } else { "" });
        let selected = self.qw.alias_group.is_none() && self.qw.sel == i;
        if tree_button(ui, selected, label) {
            self.qw.sel = i;
            self.qw.alias_group = None;
        }
    }

    fn group_change(&mut self, q: Key, key: &GroupKey, change: Change) -> Result<(), String> {
        let refs = if let RefState::Ready(r) = &self.refs { Some(&**r) } else { None };
        self.s.change_alias_group(q, key, change, refs).map_err(|e| e.to_string())
    }
    pub(super) fn alias_dialog_ui(&mut self, ctx: egui::Context, q: Key, groups: &Groups) -> bool {
        let Some(mut dlg) = self.qw.alias_dlg.take() else { return false };
        if let AliasDlg::Confirm { key, count, revision } = &dlg {
            if *revision != self.s.revision { self.say(t!("Группа изменилась. Повторите действие."), true); return false; }
            let rows = groups.sorted(key);
            let mut keep = true;
            let mut cancel = false;
            let mut confirm = false;
            egui::Window::new(tf!("Удалить алиасов: {}?", rows.len() - count)).collapsible(false).open(&mut keep).show(&ctx, |ui| {
                egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| for row in &rows[*count..] { ui.label(format!("{}  {}", row.id, row.name)); });
                ui.horizontal(|ui| {
                    confirm = ui.button(t!("Удалить")).clicked();
                    cancel = ui.button(t!("Отмена")).clicked();
                });
            });
            if confirm {
                let change = if *count == 0 { Change::Delete } else { Change::Resize(*count) };
                if let Err(e) = self.group_change(q, key, change) { self.say(e, true); }
            } else if keep && !cancel { self.qw.alias_dlg = Some(dlg); }
            return confirm;
        }
        let all: Vec<_> = groups.rows.iter().map(|r| (r.id, r.name.as_str(), r.loc)).collect();
        let title = match &dlg {
            AliasDlg::Confirm { .. } => unreachable!(),
            AliasDlg::New { .. } => t!("Новая группа алиасов").to_string(),
            AliasDlg::Add { base, .. } => tf!("Добавить в группу {}", base),
        };
        let mut open = true;
        let mut commit = false;
        let mut cancel = false;
        let create = matches!(dlg, AliasDlg::New { .. });
        let (base, mut count, loc, picked, err) = match &mut dlg {
            AliasDlg::New { base, count, loc, picked, err } => (base, Some(count), loc, picked, err),
            AliasDlg::Add { base, loc, picked, err } => (base, None, loc, picked, err),
            AliasDlg::Confirm { .. } => unreachable!(),
        };
        egui::Window::new(title).id(egui::Id::unique("alias_dlg")).open(&mut open).collapsible(false)
            .resizable(false).default_width(420.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(&ctx, |ui| {
                if let Some(count) = count.as_deref_mut() {
                    ui.horizontal(|ui| {
                        ui.label(t!("Базовое имя:"));
                        named(ui.add(egui::TextEdit::singleline(base).desired_width(140.0)), t!("Базовое имя"));
                        ui.label(t!("Количество:"));
                        named(ui.add(egui::DragValue::new(count).range(2..=999)), t!("Количество"));
                    });
                    let old = *loc;
                    ui.horizontal(|ui| {
                        ui.label(t!("Вид:"));
                        ui.radio_value(loc, false, t!("Ссылка"));
                        ui.radio_value(loc, true, t!("Локация"));
                    });
                    if *loc != old { picked.clear(); }
                    let auto = all.iter().filter(|(_, n, l)| *l == *loc && alias_split(n).is_some_and(|(b, _)| b == base.trim())).count();
                    ui.weak(tf!("Подхвачены по имени: {}", auto));
                    ui.separator();
                    ui.label(t!("Добавить ещё существующие:"));
                }
                ui.weak(t!("Отмеченные алиасы будут переименованы в эту группу с сохранением полей и скриптов."));
                egui::ScrollArea::vertical().max_height(240.0).auto_shrink([false, true]).show(ui, |ui| {
                    for &(id, name, location) in &all {
                        if location != *loc || alias_split(name).is_some_and(|(b, _)| b == base.trim()) { picked.remove(&id); continue; }
                        let mut on = picked.contains(&id);
                        if ui.checkbox(&mut on, format!("{id:<4} {name}")).changed() {
                            if on { picked.insert(id); } else { picked.remove(&id); }
                        }
                    }
                });
                if let Some(e) = err { ui.colored_label(ERR, e); }
                ui.horizontal(|ui| {
                    commit = ui.add_enabled(create || !picked.is_empty(), egui::Button::new(if create { t!("Создать") } else { t!("Добавить в группу") })).clicked();
                    cancel = ui.button(t!("Отмена")).clicked();
                });
            });
        if commit {
            let key = (*loc, base.trim().to_owned());
            let change = match count { Some(n) => Change::Create(*n as usize, picked), None => Change::Include(picked) };
            match self.group_change(q, &key, change) {
                Ok(()) => {
                    self.qw.flat_aliases = false;
                    self.qw.alias_group = Some(key);
                }
                Err(e) => {
                    *err = Some(e);
                    self.qw.alias_dlg = Some(dlg);
                }
            }
        } else if open && !cancel {
            self.qw.alias_dlg = Some(dlg);
        }
        commit
    }

    pub(super) fn alias_group_panel(&mut self, ui: &mut Ui, q: Key, p: u16, d: &Decoded, groups: &Groups, key: &GroupKey) {
        let rows = &groups.rows;
        let mut members = groups.members[key].clone();
        members.sort_by_key(|&i| (rows[i].num, rows[i].id));
        let tmpl = &rows[members[0]];
        let members = &members;
        let prefixes: Vec<String> = members.iter().map(|&i| rows[i].path.clone()).collect();
        let (mut rename_base, mut set_count, mut norm, mut open_add) = (None, None, false, false);
        ui.checkbox(&mut self.qw.empty, t!("пустые поля"));
        ui.horizontal_wrapped(|ui| {
            ui.label(t!("Базовое имя:"));
            let id = ui.scope_id().with(("alias_base", q, key.0, &key.1));
            let mut draft: String = ui.data_mut(|d| d.get_temp(id)).unwrap_or_else(|| key.1.clone());
            let r = named(ui.add(egui::TextEdit::singleline(&mut draft).desired_width(140.0)), t!("Базовое имя"));
            if r.lost_focus() && draft.trim() != key.1 {
                rename_base = Some(draft.trim().to_string());
                ui.data_mut(|d| d.remove::<String>(id));
            } else if r.has_focus() {
                ui.data_mut(|d| d.insert_temp(id, draft));
            }
            ui.label(t!("Количество:"));
            let cid = ui.scope_id().with(("alias_count", q, key.0, &key.1, members.len()));
            let mut cdraft: String = ui.data_mut(|d| d.get_temp(cid)).unwrap_or_else(|| members.len().to_string());
            let r = named(ui.add(egui::TextEdit::singleline(&mut cdraft).desired_width(50.0)), t!("Количество"));
            if r.lost_focus() && cdraft.trim() != members.len().to_string() {
                set_count = Some(cdraft.trim().parse::<usize>().unwrap_or(0));
                ui.data_mut(|d| d.remove::<String>(cid));
            } else if r.has_focus() {
                ui.data_mut(|d| d.insert_temp(cid, cdraft));
            }
            if ui.button(t!("Упорядочить")).on_hover_text(t!("Перенумеровать участников подряд с 00, не меняя их номера AliasID")).clicked() {
                norm = true;
            }
            if ui.button(t!("+ В группу…")).on_hover_text(t!("Переименовать выбранные существующие алиасы в эту группу")).clicked() {
                open_add = true;
            }
        });
        let canonical = members.iter().enumerate().all(|(j, &i)| rows[i].name == format!("{}{:02}", key.1, j));
        if canonical {
            ui.weak(tf!("Номера: 00…{:02}; правки полей применяются ко всем участникам.", members.len().saturating_sub(1)));
        } else {
            ui.colored_label(ACCENT, t!("Нумерация не 00…NN-1 подряд: нажмите «Упорядочить» или измените количество. Правки полей применяются ко всем участникам."));
        }
        if let Some(base) = rename_base {
            if let Err(e) = self.group_change(q, key, Change::Rename(&base)) {
                self.say(e, true);
            } else {
                let nk = (key.0, base.clone());
                if self.qw.alias_open.remove(key) { self.qw.alias_open.insert(nk.clone()); }
                else { self.qw.alias_open.remove(&nk); }
                self.qw.alias_group = Some(nk);
            }
            return;
        }
        if let Some(n) = set_count.or_else(|| norm.then_some(members.len())) {
            if (2..members.len()).contains(&n) {
                self.qw.alias_dlg = Some(AliasDlg::Confirm { key: key.clone(), count: n, revision: self.s.revision });
            } else if let Err(e) = self.group_change(q, key, Change::Resize(n)) { self.say(e, true); }
            return;
        }
        if open_add { self.qw.alias_dlg = Some(AliasDlg::Add { loc: key.0, base: key.1.clone(), picked: HashSet::new(), err: None }); }
        ui.separator();
        ui.weak(tf!("Общие правки применяются ко всей группе. Показаны значения {}.", tmpl.name));
        let loc = key.0;
        let player = self.s.player_ref();
        let mode = |n: &tree::Node| {
            let fill = fill_of(n, loc);
            if !loc && fill == Fill::Specific && player.is_some_and(|k| matches!(child(n, "Reference").and_then(|r| r.val()), Some(Val::Form(f)) if self.s.global(p, *f) == Some(k))) { None } else { Some(fill) }
        };
        let first = mode(tmpl.node);
        let common = members.iter().all(|&i| mode(rows[i].node) == first);
        let mode_id = ui.scope_id().with("match");
        let first = if first == Some(Fill::Empty) && ui.data(|d| d.get_temp::<bool>(mode_id)).unwrap_or(false) { Some(Fill::Match) } else { first };
        let was = common.then_some(first);
        let mut choice = was;
        let title = match was { None => t!("Разные значения"), Some(None) => t!("Игрок"), Some(Some(f)) => f.title(loc) };
        ui.horizontal(|ui| {
            ui.strong(t!("Как заполняется"));
            named(egui::ComboBox::from_id_salt("group_fill").width(260.0).selected_text(title).show_ui(ui, |ui| {
                for &fill in Fill::all(loc) {
                    if !loc && fill == Fill::Specific {
                        ui.add_enabled_ui(player.is_some(), |ui| ui.selectable_value(&mut choice, Some(None), t!("Игрок")));
                    }
                    ui.selectable_value(&mut choice, Some(Some(fill)), fill.title(loc));
                }
            }).response, t!("Как заполняется"));
        });
        if choice != was {
            let r = self.s.set_group_fill(q, key, choice.unwrap());
            if self.done(r, |_| None).is_some() { ui.data_mut(|d| d.insert_temp(mode_id, choice == Some(Some(Fill::Match)))); }
            return;
        }
        if let Some(flags) = child(tmpl.node, "Flags") {
            if let tree::Kind::Leaf(fk_core::schema::Ty::Flags(width, names), _) = flags.kind {
                let masks: Vec<_> = members.iter().map(|&i| int(rows[i].node, "Flags")).collect();
                egui::CollapsingHeader::new(t!("Флаги")).show(ui, |ui| ui.horizontal_wrapped(|ui| {
                    for bit in 0..width.size() as i64 * 8 {
                        let mask = 1i64 << bit;
                        let any = masks.iter().any(|v| v & mask != 0);
                        let mut all = masks.iter().all(|v| v & mask != 0);
                        let name = match names.name(bit) { Some(n) => n.to_string(), None if any => { let b = bit; tf!("бит {b}") }, None => continue };
                        let mixed = any && !all;
                        if ui.add(egui::Checkbox::new(&mut all, name).indeterminate(mixed)).changed() {
                            let ops: Vec<_> = prefixes.iter().zip(&masks).map(|(path, &v)| set(format!("{path}.Flags"), if all { v | mask } else { v & !mask })).collect();
                            let r = self.s.edit(q, &ops);
                            self.done(r, |_| None);
                        }
                    }
                }));
            }
        }
        let fields = fk_core::alias::fill_fields(loc);
        let nodes: Vec<_> = tmpl.node.children.iter().filter(|c| !matches!(c.key, "AliasID" | "AliasName" | "Flags") &&
            (!fields.contains(&c.key) || common && first.is_some_and(|f| f.fields(loc).0.contains(&c.key))))
            .map(|c| (c, format!("{}.{}", tmpl.path, c.key))).collect();
        self.nodes_form_group(ui, q, p, d, &prefixes, &nodes);
        ui.separator();
        self.alias_scripts_group(ui, q, p, d, rows, members);
    }
    fn nodes_form_group(&mut self, ui: &mut Ui, k: Key, p: u16, data: &Decoded, members: &[String], nodes: &[(&tree::Node, String)]) {
        let editable = self.s.sig_of(k).is_some_and(|s| schema().editable(s));
        let acts = {
            let mut f = Form { s: &self.s, plugin: p, show_empty: self.qw.empty, filter: "", acts: vec![], fixed: false, room: false, names: vec![], sig: self.s.sig_of(k).unwrap_or_default(), key: k, lib: self.lib.as_deref(), files: &self.files, clips: &self.clips, len: 0 };
            ui.add_enabled_ui(editable, |ui| {
                ui.push_id((k, &members[0]), |ui| {
                    for (n, path) in nodes {
                        f.node(ui, n, path, None);
                    }
                });
            });
            f.acts
        };


        let group = fk_core::alias_group::GroupForm { data, roots: members };
        if let Err(e) = self.apply_group_acts(k, &group, acts) { self.say(e.to_string(), true); }
    }

    fn apply_group_acts(&mut self, k: Key, group: &fk_core::alias_group::GroupForm, acts: Vec<Act>) -> anyhow::Result<()> {
        let mut ops = vec![];
        let mut follow = vec![];
        for a in acts {
            match a {
                Act::Op(list) => ops.extend(group.edits(&list)?),
                Act::Pick { path, sigs, add } => {
                    let t = match add {
                        Some((l, _, tail)) => Target::GroupList(k, self.s.revision, group.append(&l, &tail)?),
                        None => Target::GroupField(k, self.s.revision, group.paths(&path)?),
                    };
                    if refs::wants_ref(sigs) { self.pick_ref(t, None); } else { self.picker = Some(Picker::new(t, sigs)); }
                }
                Act::Script(path) => {
                    let paths = group.paths(&path)?;
                    match &self.lib {
                        Some(l) => self.script = Some(ScriptDlg::script_many(k, paths, l)),
                        None => self.say(t!("Список скриптов ещё читается, повторите через пару секунд"), false),
                    }
                    if let Some(d) = &mut self.script { d.revision = Some(self.s.revision); }
                }
                Act::Prop(path, name, have) => {
                    let paths = group.paths(&path)?;
                    match &self.lib {
                        Some(l) => self.script = Some(ScriptDlg::prop_many(k, paths, name, have, l, self.s.active_name())),
                        None => self.say(t!("Список скриптов ещё читается, повторите через пару секунд"), false),
                    }
                    if let Some(d) = &mut self.script { d.revision = Some(self.s.revision); }
                }
                Act::Give(path, prop) => {
                    self.s.give_prop_many(k, &group.paths(&path)?, &prop.name, prop.code(), &prop.init)?;
                }
                Act::Fill => self.fill_scripts_in(k, group.roots.to_vec()),
                Act::Twin(path) => self.s.twin_many(k, &group.paths(&path)?)?,
                Act::Paste(list, at) => {
                    let targets = group.paths(&format!("{list}[{at}]"))?.into_iter().map(|path| {
                        let Some((list, i)) = path.strip_suffix(']').and_then(|p| p.rsplit_once('[')) else { anyhow::bail!(t!("такого списка нет")); };
                        Ok((list.to_owned(), i.parse::<usize>()?))
                    }).collect::<anyhow::Result<Vec<_>>>()?;
                    self.s.lay_many(k, &targets, &self.clips)?;
                }
                Act::File(..) => anyhow::bail!(t!("Действие доступно для отдельного алиаса")),
                other => follow.push(other),
            }
        }
        if !ops.is_empty() { self.s.edit(k, &ops)?; }
        if !follow.is_empty() { self.apply_acts(k, follow); }
        Ok(())
    }
    /// Скрипты алиасов группы: показываем блок первого участника, правим у всех.
    fn alias_scripts_group(&mut self, ui: &mut Ui, q: Key, p: u16, d: &Decoded, rows: &[AliasRow], members: &[usize]) {
        ui.strong(t!("Скрипты алиасов"));
        let Some(sc) = d.nodes.iter().find(|n| n.key == "Scripts") else {
            if ui.button(t!("+ Скрипты алиаса")).clicked() {
                let ids: Vec<i64> = members.iter().map(|&i| rows[i].id).collect();
                let r = self.s.add_alias_scripts_many(q, &ids);
                self.done(r, |_| None);
            }
            return;
        };
        let by_id: std::collections::HashMap<_, _> = sc.children.iter().enumerate().filter(|(_, c)| c.key == "AliasScripts").map(|(i, c)| (int(c, "Alias"), i)).collect();
        let index_of = |id: i64| by_id.get(&id).copied();
        let tmpl = &rows[members[0]];
        let tmpl_idx = index_of(tmpl.id);
        let missing: Vec<i64> = members.iter().map(|&i| rows[i].id).filter(|id| index_of(*id).is_none()).collect();
        if tmpl_idx.is_none() || !missing.is_empty() {
            let label = if tmpl_idx.is_none() { t!("+ Скрипты алиаса") } else { t!("+ Скрипты алиаса остальным участникам") };
            if ui.button(label).clicked() {
                let r = self.s.add_alias_scripts_many(q, &missing);
                self.done(r, |_| None);
            }
            if tmpl_idx.is_none() {
                return;
            }
        }
        let Some(ti) = tmpl_idx else { return };
        let entry = &sc.children[ti];
        let Some(s_node) = child(entry, "Scripts") else { return };
        let tmpl_prefix = format!("{}.Scripts", tree::child_path("Scripts", sc, ti, entry));
        let prefixes: Vec<String> = members.iter().filter_map(|&i| {
            let id = rows[i].id;
            let mi = index_of(id)?;
            Some(format!("{}.Scripts", tree::child_path("Scripts", sc, mi, &sc.children[mi])))
        }).collect();
        if prefixes.len() != members.len() {
            return;
        }
        let nodes = [(s_node, tmpl_prefix)];
        self.nodes_form_group(ui, q, p, d, &prefixes, &nodes);
    }
}
