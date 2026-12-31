//! Как заполняется алиас: рамка «Fill Type» окон CK «Reference Alias» и «Location Alias».
use super::quest::child;
use super::*;
use fk_core::alias::{fill_of, Fill};
use fk_core::schema::schema;
use fk_core::tree::Val;

impl Editor {
    /// Имя, флаги и способ заполнения. Показанное здесь убирается из `rest`: ниже идёт остальное.
    pub(super) fn alias_head(&mut self, ui: &mut Ui, q: Key, p: u16, n: &tree::Node, path: &str, rest: &mut Vec<(&tree::Node, String)>) {
        let loc = path.starts_with("LocationAlias");
        let whole = |k: &str| child(n, k).and_then(|c| match c.val() { Some(Val::Int(i)) => Some(*i), _ => None });
        // «Найти подходящее» без условий и события в записи ничем не отличается от «пусто»: выбранное помнится здесь.
        let (id, me) = (egui::Id::unique(("fill", q, whole("AliasID"), loc)), whole("AliasID"));
        let real = fill_of(n, loc);
        let now = if real == Fill::Empty { ui.data(|d| d.get_temp(id)).unwrap_or(real) } else { real };
        // «Игрок» — сокращение для конкретной ссылки, отдельного режима в ESP нет.
        let player = if loc { None } else { self.s.player_ref() };
        let is_player = real == Fill::Specific && player.is_some_and(|k|
            matches!(child(n, "Reference").and_then(|r| r.val()), Some(Val::Form(f)) if self.s.global(p, *f) == Some(k)));
        let mut take = |keys: &[&str]| -> Vec<(&tree::Node, String)> {
            let (a, b) = std::mem::take(rest).into_iter().partition(|x: &(&tree::Node, String)| keys.contains(&x.0.key));
            *rest = b;
            a
        };
        let top = take(&["AliasName", "Flags"]);
        self.nodes_form(ui, q, p, &top, vec![]);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let was = (!is_player).then_some(now);
            let mut choice = was;
            ui.horizontal(|ui| {
                ui.strong(t!("Как заполняется"));
                let title = if is_player { t!("Игрок") } else { now.title(loc) };
                named(egui::ComboBox::from_id_salt(("fill", path)).width(260.0).selected_text(title).show_ui(ui, |ui| for f in Fill::all(loc) {
                    if !loc && *f == Fill::Specific {
                        ui.add_enabled_ui(player.is_some(), |ui| ui.selectable_value(&mut choice, None, t!("Игрок")))
                            .response.on_disabled_hover_text(t!("Для выбора игрока загрузите Skyrim.esm"));
                    }
                    ui.selectable_value(&mut choice, Some(*f), f.title(loc));
                }).response, t!("Как заполняется"));
            });
            if choice != was {
                let r = match choice {
                    None => self.s.set_player_alias(q, path),
                    Some(Fill::Specific) if is_player => self.s.edit(q, &[EOp::Set(format!("{path}.Reference"), EVal::Form(None))]),
                    Some(f) => self.s.set_fill(q, path, f),
                };
                if self.done(r, |_| None).is_some() {
                    ui.data_mut(|d| {
                        if choice == Some(Fill::Match) { d.insert_temp(id, Fill::Match); } else { d.remove::<Fill>(id); }
                    });
                }
                return;
            }
            if is_player {
                take(&["Reference"]);
                return;
            }
            match now {
                Fill::Empty => { ui.weak(t!("Алиас остаётся пустым, пока его не заполнит скрипт или другой алиас.")); }
                Fill::Match => {
                    let (event, data) = if loc { ("FromEvent", "EventData") } else { ("Event", "Data") };
                    let who = schema().enums.get("EventMember").copied();
                    let cur = whole(event).and(whole(data));
                    let name = |v: Option<i64>| v.map_or(t!("— не из события —").to_string(), |v| who.and_then(|e| e.name(v)).map_or(v.to_string(), String::from));
                    let mut new = cur;
                    ui.horizontal(|ui| {
                        ui.label(t!("Участник события"));
                        let on = cur.is_some() || self.s.int_at(q, "Event").is_some();
                        ui.add_enabled_ui(on, |ui| named(egui::ComboBox::from_id_salt(("from event", path)).width(220.0).height(420.0).selected_text(name(cur)).show_ui(ui, |ui| {
                            ui.selectable_value(&mut new, None, name(None));
                            for (v, _) in who.map(|e| e.items.as_slice()).unwrap_or_default().iter().filter(|x| x.0 != 0) { ui.selectable_value(&mut new, Some(*v), name(Some(*v))); }
                        }).response, t!("Участник события")));
                        if !on { ui.weak(t!("у квеста не выбрано событие")).on_hover_text(t!("Событие выбирается на вкладке «Данные»: тогда квест запускает менеджер сюжетов")); }
                    });
                    if new != cur {
                        let r = self.s.set_from_event(q, path, new);
                        self.done(r, |_| None);
                        return;
                    }
                    if !loc {
                        let all: Vec<(i64, String)> = self.s.aliases(q).into_iter().filter(|a| !a.2 && Some(a.0) != me).map(|a| (a.0, a.1)).collect();
                        let cur = whole("Alias4");
                        let name = |v: Option<i64>| v.map_or(t!("— где угодно —").to_string(), |v| all.iter().find(|a| a.0 == v).map_or(v.to_string(), |a| a.1.clone()));
                        let mut new = cur;
                        ui.horizontal(|ui| {
                            ui.label(t!("Связан с алиасом")).on_hover_text(t!("Near Alias: искать только среди объектов, которые связаны с ним через Linked Ref"));
                            named(egui::ComboBox::from_id_salt(("near", path)).width(220.0).height(420.0).selected_text(name(cur)).show_ui(ui, |ui| {
                                ui.selectable_value(&mut new, None, name(None));
                                for (v, _) in &all { ui.selectable_value(&mut new, Some(*v), name(Some(*v))); }
                            }).response, t!("Связан с алиасом"));
                        });
                        if new != cur {
                            let r = self.s.set_near(q, path, new);
                            self.done(r, |_| None);
                            return;
                        }
                    }
                    let c = take(&["MatchConditions"]);
                    if c.iter().all(|c| c.0.children.is_empty()) { ui.weak(t!("Условий нет: подойдёт первый попавшийся. Добавьте условия, иначе выбор случаен.")); }
                    self.nodes_form(ui, q, p, &c, vec![]);
                }
                _ => {
                    let own = take(now.fields(loc).0);
                    self.nodes_form(ui, q, p, &own, vec![]);
                }
            }
        });
        // Поля других способов здесь не нужны; если в записи они всё же есть, спрятать их нельзя.
        let other = fk_core::alias::fill_fields(loc);
        rest.retain(|(c, _)| !other.contains(&c.key) || !matches!(c.kind, tree::Kind::Missing(_)) && !now.fields(loc).0.contains(&c.key) && !(now == Fill::Match && now.fields(loc).1.contains(&c.key)));
    }
}
