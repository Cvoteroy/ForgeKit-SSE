//! Список команд: найти действие по названию и выполнить. Выбранное срабатывает так же, как от своей клавиши.
use super::keys::{call, zone, Def};
use super::*;

pub struct Launcher {
    pub q: String,
    cur: usize,
    focus: bool,
    /// Поле, где работали: команды кода относятся к нему.
    back: Option<egui::Id>,
    place: u8,
}

impl Editor {
    pub(super) fn open_launcher(&mut self, ctx: &egui::Context, place: u8) {
        self.launcher = Some(Launcher { q: String::new(), cur: 0, focus: true, back: ctx.memory(|m| m.focused()), place });
    }
    pub(super) fn launcher_ui(&mut self, ctx: &egui::Context) {
        let Some(mut l) = self.launcher.take() else { return };
        let keys = self.bound();
        let words: Vec<String> = l.q.to_lowercase().split_whitespace().map(String::from).collect();
        // Сначала то, что относится к нынешнему месту.
        let mut all: Vec<Def> = Cmd::ALL.iter().map(|c| c.def()).filter(|d| d.zones & (l.place | zone::APP) != 0 && d.cmd != Cmd::Launch).collect();
        all.retain(|d| { let t = d.title.to_lowercase(); words.iter().all(|w| t.contains(w.as_str())) });
        all.sort_by_key(|d| (d.zones & l.place == 0, words.first().is_some_and(|w| !d.title.to_lowercase().starts_with(w.as_str()))));
        let (up, down, enter, esc) = ctx.input_mut(|i| [K::ArrowUp, K::ArrowDown, K::Enter, K::Escape].map(|k| i.consume_key(Modifiers::NONE, k))).into();
        if up { l.cur = l.cur.saturating_sub(1) }
        if down { l.cur += 1 }
        l.cur = l.cur.min(all.len().saturating_sub(1));
        let (mut open, mut go) = (true, all.get(l.cur).filter(|_| enter).map(|d| d.cmd));
        let top = ctx.content_rect().center_top() + egui::vec2(0.0, 80.0);
        crate::windows::window(ctx, t!("Список команд"), egui::Id::unique("launcher"), &mut open).collapsible(false).resizable(false).pivot(egui::Align2::CENTER_TOP).default_pos(top).show(ctx, |ui| {
            ui.set_width(460.0);
            let r = named(ui.add(egui::TextEdit::singleline(&mut l.q).hint_text(t!("Что сделать")).desired_width(f32::INFINITY)), t!("Что сделать"));
            if std::mem::take(&mut l.focus) { r.request_focus() }
            if r.changed() { l.cur = 0 }
            egui::ScrollArea::vertical().max_height(360.0).auto_shrink([false, true]).show(ui, |ui| for (i, d) in all.iter().enumerate() {
                let r = ui.add(egui::Button::selectable(i == l.cur, d.title).right_text(RichText::new(keys.text(d.cmd)).weak()).min_size([ui.available_width(), 22.0].into()));
                if i == l.cur && (up || down) { r.scroll_to_me(None) }
                if r.clicked() { go = Some(d.cmd) }
            });
            if all.is_empty() { ui.weak(t!("Такой команды здесь нет")); }
        });
        if go.is_none() && open && !esc { self.launcher = Some(l); return }
        ctx.memory_mut(|m| match (l.back, m.focused()) { (Some(b), _) => m.request_focus(b), (None, Some(f)) => m.surrender_focus(f), _ => {} });
        if let Some(c) = go { call(ctx, c) }
    }
}
