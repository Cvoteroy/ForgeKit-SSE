//! Как выглядит список видов записей: свой цвет у каждого, скрытые виды, именованные шаблоны. В CK это «Object Window Layout».
use super::*;
use std::collections::BTreeMap;

/// Вид записей в списке слева.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Kind {
    pub color: Option<[u8; 3]>,
    pub hidden: bool,
}
type Plan = BTreeMap<String, Kind>;
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Kinds {
    /// Действует сейчас. Чего здесь нет, то показано обычно.
    now: Plan,
    templates: BTreeMap<String, Plan>,
    #[serde(skip)]
    pub open: bool,
    #[serde(skip)]
    name: String,
}
impl Kinds {
    fn file() -> std::path::PathBuf {
        env::config_dir().join("kinds.ron")
    }
    pub(super) fn load() -> Kinds {
        std::fs::read_to_string(Kinds::file()).ok().and_then(|t| ron::from_str(&t).ok()).unwrap_or_default()
    }
    fn save(&self) -> anyhow::Result<()> {
        std::fs::create_dir_all(env::config_dir())?;
        fk_core::plugin::write_atomic(&Kinds::file(), ron::ser::to_string_pretty(self, Default::default())?.as_bytes())
    }
    pub fn of(&self, s: Sig) -> Kind {
        self.now.get(&sig_str(s)).copied().unwrap_or_default()
    }
    pub fn set(&mut self, s: Sig, k: Kind) {
        if k == Kind::default() { self.now.remove(&sig_str(s)); } else { self.now.insert(sig_str(s), k); }
    }
    pub fn color(&self, s: Sig) -> Option<egui::Color32> {
        self.of(s).color.map(|c| egui::Color32::from_rgb(c[0], c[1], c[2]))
    }
}

impl Editor {
    /// Изменить вид списка и запомнить это.
    pub(super) fn set_kinds(&mut self, k: Kinds) {
        self.kinds = k;
        if let Err(e) = self.kinds.save() { self.say(tf!("Настройки действуют, но не записались: {e}"), true) }
    }
    pub(super) fn kinds_window(&mut self, ctx: &egui::Context) {
        if !self.kinds.open { return }
        let mut k = self.kinds.clone();
        let mut open = true;
        crate::windows::window(ctx, t!("Вид списка записей"), egui::Id::unique("kinds"), &mut open).collapsible(false).default_size([520.0, 560.0]).default_pos(below_menu(ctx)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(t!("Шаблон"));
                let on = k.templates.iter().find(|t| *t.1 == k.now).map(|t| t.0.clone());
                let mut pick = None;
                named(egui::ComboBox::from_id_salt("kind template").width(150.0).selected_text(on.clone().unwrap_or_else(|| if k.now.is_empty() { t!("обычный").into() } else { t!("свой").into() })).show_ui(ui, |ui| {
                    if ui.selectable_label(k.now.is_empty(), t!("обычный")).clicked() { pick = Some(Plan::new()) }
                    for (n, p) in &k.templates { if ui.selectable_label(on.as_ref() == Some(n), n).clicked() { pick = Some(p.clone()) } }
                }).response, t!("Шаблон"));
                if let Some(p) = pick { k.now = p }
                named(ui.add(egui::TextEdit::singleline(&mut k.name).hint_text(t!("Имя шаблона")).desired_width(130.0)), t!("Имя шаблона"));
                let name = k.name.trim().to_string();
                if ui.add_enabled(!name.is_empty() && !k.now.is_empty(), egui::Button::new(t!("Сохранить шаблон"))).clicked() { k.templates.insert(name, k.now.clone()); k.name.clear(); }
                if let Some(n) = on { if named(ui.small_button("✕"), t!("Удалить шаблон")).on_hover_text(t!("Удалить шаблон")).clicked() { k.templates.remove(&n); } }
            });
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| for cat in CATS {
                ui.strong(fk_lang::tr(cat));
                egui::Grid::new(("kinds", cat)).num_columns(4).striped(true).min_col_width(28.0).show(ui, |ui| for r in schema().records.iter().filter(|r| r.category == cat && !HIDDEN_TYPES.contains(&&r.sig)) {
                    let was = k.of(r.sig);
                    let mut x = was;
                    let mut c = x.color.unwrap_or([205; 3]);
                    if named(ui.color_edit_button_srgb(&mut c), &tf!("Цвет: {}", r.label)).changed() { x.color = Some(c) }
                    named(ui.checkbox(&mut x.hidden, ""), &tf!("Скрыть: {}", r.label)).on_hover_text(t!("Не показывать этот вид в списке слева. Поиск по всем записям его находит"));
                    let t = RichText::new(&*r.label);
                    ui.label(match k.color(r.sig) { Some(c) => t.color(c), None => t });
                    if was != Kind::default() && named(ui.small_button("⟲"), &tf!("Как обычно: {}", r.label)).on_hover_text(t!("Вернуть обычный вид")).clicked() { x = Kind::default() }
                    ui.end_row();
                    if x != was { k.set(r.sig, x) }
                });
                ui.add_space(6.0);
            });
        });
        k.open = open;
        // Записывать нужно только настройки, а не то, что окно открыто или в поле печатают.
        if (&k.now, &k.templates) != (&self.kinds.now, &self.kinds.templates) { self.set_kinds(k) } else { self.kinds = k }
    }
}
