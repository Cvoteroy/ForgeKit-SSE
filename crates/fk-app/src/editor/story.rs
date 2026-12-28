//! Менеджер сюжетов: какие квесты запускает событие. Дерево то же, что у анимаций и путей камеры: порядок решает, кто первый.
use super::boughs::Do;
use super::*;

impl Editor {
    pub(super) fn story_ui(&mut self, ui: &mut Ui) {
        let sig = *b"SMEN";
        let mut w = std::mem::take(&mut self.story);
        w.open = Some(sig);
        let g = w.fresh(&self.s);
        // Событий немного: сначала они раскрыты.
        if w.first() { w.expand(g.of(None).iter().copied()) }
        let mut act = None;
        let cur = w.cur.filter(|k| self.s.exists(*k));
        ui.horizontal_wrapped(|ui| {
            let node = cur.and_then(|k| self.s.sig_of(k)).unwrap_or_default();
            let up = matches!(&node, b"SMEN" | b"SMBN");
            for (t, s) in [(t!("+ Ветка"), *b"SMBN"), (t!("+ Узел квестов"), *b"SMQN")] {
                if ui.add_enabled(up, egui::Button::new(t)).on_disabled_hover_text(t!("Сначала выберите событие или ветку")).clicked() {
                    self.ask = Some(Ask::new(AskKind::Story(s, cur.unwrap()), String::new()));
                }
            }
            if ui.add_enabled(node == *b"SMQN", egui::Button::new(t!("+ Квест в узел"))).on_disabled_hover_text(t!("Сначала выберите узел квестов")).clicked() {
                self.picker = Some(Picker::new(Target::StoryQuest(cur.unwrap()), &[*b"QUST"]));
            }
            if ui.button(t!("Раскрыть всё")).clicked() { w.expand(g.kin.keys().copied()) }
            if ui.button(t!("Свернуть всё")).clicked() { w.collapse() }
        });
        if g.of(None).is_empty() {
            ui.weak(t!("В загруженных плагинах нет узлов менеджера сюжетов: корневые события находятся в Skyrim.esm."));
            w.keep(g);
            self.story = w;
            return;
        }
        egui::Panel::right("story node").resizable(true).default_size(360.0).max_size(ui.available_width() * 0.6).show(ui, |ui| egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| match cur {
            Some(k) => self.story_card(ui, k, &g, &mut act),
            None => { ui.weak(t!("Выберите событие, ветку или узел: здесь будут условия и свойства")); }
        }));
        self.bough_bar(ui, sig, &mut w, &g, &mut act);
        let roots = g.of(None).to_vec();
        self.bough_tree(ui, sig, &mut w, &g, &roots, &mut act);
        w.keep(g);
        self.story = w;
        match act {
            Some(Do::Move(k, up, after)) => {
                let r = self.s.graft(k, up, after);
                self.done(r, |_| None);
                self.story.point(k);
            }
            Some(Do::Open(k)) if self.s.sig_of(k) == Some(*b"QUST") => self.open_quest(k),
            Some(Do::Open(k)) => self.open(k),
            Some(Do::Edit(k, ops)) => { let r = self.s.edit(k, &ops); self.done(r, |_| None); }
            Some(Do::Remove(k)) => self.confirm = Some(Confirm::Remove(vec![k])),
            _ => {}
        }
    }
    /// Рамки «Node Properties» и «Node Conditions» окна CK, у узла — ещё и его квесты по порядку.
    fn story_card(&mut self, ui: &mut Ui, k: Key, g: &fk_core::boughs::Grove, act: &mut Option<Do>) {
        ui.strong(self.s.describe(k));
        if ui.button(t!("Открыть запись")).clicked() { *act = Some(Do::Open(k)) }
        if let Some(t) = g.odd.get(&k) { ui.add(egui::Label::new(RichText::new(t).color(ACCENT)).wrap()); }
        ui.separator();
        let quests = self.s.story_quests(k);
        if self.s.sig_of(k) == Some(*b"SMQN") {
            ui.strong(tf!("Квесты по порядку ({})", quests.len()));
            for (i, q) in quests.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.weak(format!("{}", i + 1));
                    let t = self.s.row(*q).map_or_else(|| self.s.form_id(*q), |r| r.edid.to_string());
                    if ui.link(&t).clicked() { *act = Some(Do::Open(*q)) }
                    let mut go = |on: bool, ui: &mut Ui, text: &str, name: String, op: EOp| if named(ui.add_enabled(on, egui::Button::new(text).small()), &name).clicked() { *act = Some(Do::Edit(k, vec![op])) };
                    go(i > 0, ui, "▲", tf!("Раньше: {t}"), EOp::Move(format!("Quests[{i}]"), i.saturating_sub(1)));
                    go(i + 1 < quests.len(), ui, "▼", tf!("Позже: {t}"), EOp::Move(format!("Quests[{i}]"), i + 1));
                    go(true, ui, "✕", tf!("Убрать из узла: {t}"), EOp::Remove(format!("Quests[{i}]")));
                });
            }
            ui.separator();
        }
        let Some((_, _, p, _, dec, _)) = self.decoded(k) else { return };
        let Ok(d) = &*dec else { return };
        let v: Vec<(&tree::Node, String)> = d.nodes.iter().filter(|n| !matches!(n.key, "ParentNode" | "PreviousNode" | "ConditionCount")).map(|n| (n, n.key.to_string())).collect();
        self.nodes_form(ui, k, p, &v, vec![]);
    }
}
