//! Окно «Объекты по умолчанию»: какую запись движок берёт для золота, отмычки, действий и прочего. В CK это «Default Objects…».
use super::*;
use fk_core::basics::Basic;

#[derive(Default)]
pub struct Basics {
    pub open: bool,
    pub find: String,
    /// Показать только такой тип.
    pub kind: Option<Sig>,
    /// Только то, что меняли плагины после первого.
    pub changed: bool,
    made: Option<(u64, Vec<Basic>)>,
}
impl Editor {
    pub(super) fn basics_window(&mut self, ctx: &egui::Context) {
        if !self.basics.open { return }
        let mut w = std::mem::take(&mut self.basics);
        if w.made.as_ref().is_none_or(|m| m.0 != self.s.revision) { w.made = Some((self.s.revision, self.s.basics())) }
        let all = std::mem::take(&mut w.made.as_mut().unwrap().1);
        let mut kinds: Vec<Sig> = all.iter().filter_map(|b| b.kind).collect();
        kinds.sort_unstable();
        kinds.dedup();
        // Плагин, в котором список появился: у игры это Skyrim.esm.
        let home = self.s.basics_record().map(key_plugin);
        let words = w.find.trim().to_lowercase();
        let v: Vec<&Basic> = all.iter().filter(|b| {
            let name = b.key.and_then(|k| self.s.row(k)).map(|r| r.lower.clone());
            (words.is_empty() || b.title.to_lowercase().contains(&words) || name.is_some_and(|n| n.contains(&words))) && w.kind.is_none_or(|k| b.kind == Some(k)) && (!w.changed || b.from.is_some_and(|p| Some(p) != home))
        }).collect();
        let (mut open, mut pick, mut set, mut go) = (true, None, None, None);
        let room = ctx.content_rect();
        crate::windows::window(ctx, t!("Объекты по умолчанию"), egui::Id::unique("basics"), &mut open).default_size([room.width().min(1040.0) - 40.0, room.height().min(760.0) - 60.0]).default_pos(room.min + egui::vec2(60.0, 40.0)).show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                named(ui.add(egui::TextEdit::singleline(&mut w.find).hint_text(t!("Назначение или запись")).desired_width(240.0)), t!("Назначение или запись"));
                let label = |k: Option<Sig>| k.map_or(t!("любой тип").to_string(), |k| format!("{} {}", sig_str(k), schema().get(k).map_or("", |d| d.label)));
                named(egui::ComboBox::from_id_salt("basic kind").width(200.0).selected_text(label(w.kind)).show_ui(ui, |ui| for k in std::iter::once(None).chain(kinds.iter().map(|k| Some(*k))) { ui.selectable_value(&mut w.kind, k, label(k)); }).response, t!("Тип записи"));
                ui.checkbox(&mut w.changed, t!("Только изменённые")).on_hover_text(t!("Те, что задал другой плагин, а не первый"));
                ui.weak(tf!("показано {} из {}", v.len(), all.len()));
            });
            if all.is_empty() { ui.label(t!("В загруженных плагинах нет записи с объектами по умолчанию: она лежит в Skyrim.esm.")); return }
            ui.weak(t!("Игра складывает списки всех плагинов по порядку загрузки. В активный попадает только изменённая строка."));
            TableBuilder::new(ui).id_salt("basics").striped(true).cell_layout(egui::Layout::left_to_right(egui::Align::Center)).auto_shrink(false).column(Column::initial(270.0).at_least(200.0).clip(true).resizable(true)).column(Column::exact(48.0)).column(Column::initial(270.0).at_least(200.0).clip(true).resizable(true)).column(Column::initial(130.0).at_least(110.0).clip(true).resizable(true)).column(Column::remainder().at_least(150.0).clip(true)).header(20.0, |mut h| {
                for t in [t!("Назначение"), t!("Тип"), t!("Запись"), t!("Задано в"), ""] { h.col(|ui| { ui.strong(t); }); }
            }).body(|b| b.rows(22.0, v.len(), |mut r| {
                let x = v[r.index()];
                r.col(|ui| { ui.add(egui::Label::new(&x.title).truncate()).on_hover_text(String::from_utf8_lossy(&x.code.to_le_bytes())); });
                r.col(|ui| { ui.weak(x.kind.map_or(String::new(), sig_str)); });
                r.col(|ui| match (x.key, x.lost) {
                    (Some(k), _) => if ui.link(self.s.row(k).filter(|r| !r.edid.is_empty()).map_or_else(|| self.s.describe(k), |r| r.edid.to_string())).on_hover_text(self.s.describe(k)).clicked() { go = Some(k) },
                    (_, Some(f)) => { ui.colored_label(ERR, tf!("{f:08X}: записи нет")); }
                    _ => { ui.weak(t!("не задано")); }
                });
                r.col(|ui| { ui.weak(x.from.map_or(String::new(), |p| self.s.plugin(p).name.clone())).on_hover_text(x.was.map_or(String::new(), |k| tf!("раньше: {}", self.s.describe(k)))); });
                r.col(|ui| {
                    if named(ui.small_button(t!("Выбрать…")), &tf!("Выбрать: {}", x.title)).clicked() { pick = Some((x.code, x.kind)) }
                    if let Some(k) = x.was { if named(ui.small_button("↶"), &tf!("Вернуть прежнее: {}", x.title)).on_hover_text(tf!("Вернуть {}", self.s.describe(k))).clicked() { set = Some((x.code, Some(k))) } }
                    if x.key.is_some() && named(ui.small_button("✕"), &tf!("Убрать: {}", x.title)).on_hover_text(t!("Оставить назначение пустым")).clicked() { set = Some((x.code, None)) }
                });
            }));
        });
        w.made.as_mut().unwrap().1 = all;
        w.open = open;
        self.basics = w;
        if let Some((code, kind)) = pick { self.picker = Some(Picker::new(Target::Basic(code), &kind.into_iter().collect::<Vec<_>>())) }
        if let Some((code, k)) = set { let r = self.s.set_basic(code, k); self.done(r, |_| None); }
        if let Some(k) = go { self.goto(k) }
    }
}
