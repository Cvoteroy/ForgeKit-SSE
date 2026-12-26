//! Карточки расы и частей тела: фонемы, наборы окраски лица, кости.
use super::view::SOUNDS;
use super::*;
use fk_core::tree::{Node, Val};

fn child<'a>(n: &'a Node, key: &str) -> Option<&'a Val> {
    n.children.iter().find(|c| c.key == key)?.val()
}
fn text(n: &Node, key: &str) -> String {
    match child(n, key) { Some(Val::Str(t)) => t.trim_end_matches('\0').to_string(), _ => String::new() }
}

impl Editor {
    /// «Facial Animation…»: просмотр лица с фонемами и выражениями у выбранного NPC или расы.
    pub(super) fn open_mimics(&mut self) {
        if !self.current.and_then(|k| self.s.sig_of(k)).is_some_and(|s| matches!(&s, b"NPC_" | b"RACE")) {
            self.picker = Some(Picker::new(Target::Mimic, &[*b"NPC_", *b"RACE"]));
        }
        self.show_pane(Pane::Preview);
    }
    /// Фонемы расы: какие морфы и с какой силой показывают каждый звук.
    pub(super) fn phoneme_card(&mut self, ui: &mut Ui, k: Key) {
        let Some((_, _, _, _, dec, _)) = self.decoded(k) else { return };
        let Ok(d) = &*dec else { return };
        let names: Vec<String> = tree::find(&d.nodes, "PhonemeTargetNames").map_or(vec![], |n| n.children.iter().filter_map(|c| if let Some(Val::Str(t)) = c.val() { Some(t.trim_end_matches('\0').to_string()) } else { None }).collect());
        let rows: Vec<(&'static str, Vec<(&'static str, f32)>)> = tree::find(&d.nodes, "FaceFXPhonemes").map_or(vec![], |n| n.children.iter().filter_map(|p| {
            let w: Vec<(&'static str, f32)> = p.children.first()?.children.iter().filter_map(|c| if let Some(Val::F32(x)) = c.val() { Some((c.key, *x)) } else { None }).collect();
            (!w.is_empty()).then_some((p.key, w))
        }).collect());
        let (mut ops, mut show) = (vec![], None);
        egui::CollapsingHeader::new(t!("Фонемы")).id_salt("phonemes").show(ui, |ui| {
            if rows.is_empty() {
                ui.add(egui::Label::new(t!("Своих фонем у расы нет: действуют обычные веса движка. Как лицо показывает звуки, видно в «Просмотре», раздел «Мимика».")).wrap());
                return;
            }
            // Имена целей хранит раса; без них это обычный набор лица FaceGen.
            let name = |i: usize| names.get(i).cloned().unwrap_or_else(|| SOUNDS.get(i).map_or(format!("{}", i + 1), |s| s.to_string()));
            let used: Vec<usize> = (0..rows.iter().map(|r| r.1.len()).max().unwrap_or(0)).filter(|i| *i < names.len().max(SOUNDS.len())).collect();
            egui::ScrollArea::horizontal().id_salt("phoneme rows").show(ui, |ui| egui::Grid::new("phonemes").striped(true).spacing([4.0, 3.0]).show(ui, |ui| {
                ui.label("");
                for i in &used { ui.weak(name(*i)); }
                ui.end_row();
                for (sound, w) in &rows {
                    if named(ui.small_button(*sound), &tf!("Показать звук {sound}")).on_hover_text(t!("Показать этот звук на лице в «Просмотре»")).clicked() { show = Some(used.iter().filter_map(|i| Some((name(*i), w.get(*i)?.1))).filter(|x| x.1 != 0.0).collect::<Vec<_>>()) }
                    for i in &used {
                        let Some((key, x)) = w.get(*i) else { ui.label(""); continue };
                        let mut v = *x;
                        // Чем сильнее участвует морф, тем ярче ячейка.
                        ui.scope(|ui| {
                            let c = ACCENT.linear_multiply(0.55 * v.clamp(0.0, 1.0));
                            let w = &mut ui.visuals_mut().widgets;
                            (w.inactive.weak_bg_fill, w.hovered.weak_bg_fill) = (c, c);
                            if named(ui.add(egui::DragValue::new(&mut v).range(0.0..=1.0).clamp_existing_to_range(false).speed(0.01).max_decimals(2)), &format!("{sound}: {}", name(*i))).changed() { ops.push(EOp::Set(format!("FaceFXPhonemes.{sound}.PhonemeTargetWeight.{key}"), EVal::Val(Val::F32(v)))) }
                        });
                    }
                    ui.end_row();
                }
            }));
        });
        if let Some(v) = show { self.preview.mimic = v.into_iter().collect(); self.show_pane(Pane::Preview); }
        if !ops.is_empty() { let r = self.s.edit(k, &ops); self.done(r, |_| None); }
    }
    /// Наборы окраски лица расы: вид, маска, цвета на выбор.
    pub(super) fn tint_card(&mut self, ui: &mut Ui, k: Key) {
        let Some((_, _, plugin, _, dec, _)) = self.decoded(k) else { return };
        let Ok(d) = &*dec else { return };
        let mut open = None;
        egui::CollapsingHeader::new(t!("Окраска лица")).id_salt("race tints").show(ui, |ui| for (sex, t) in [("Male", t!("Мужчины")), ("Female", t!("Женщины"))] {
            let Some(n) = tree::find(&d.nodes, &format!("HeadData.{sex}HeadData.TintMasks")).filter(|n| !n.children.is_empty()) else { continue };
            ui.strong(tf!("{t}: {}", n.children.len()));
            egui::Grid::new(("tints", sex)).striped(true).show(ui, |ui| for m in &n.children {
                if let Some(c) = m.children.iter().find(|c| c.key == "Index") { ui.weak(c.val().map_or(String::new(), |v| if let Val::Int(i) = v { i.to_string() } else { String::new() })); } else { ui.label(""); }
                ui.label(m.children.iter().find(|c| c.key == "MaskType").map_or(String::new(), |c| match (&c.kind, c.val()) { (tree::Kind::Leaf(ty, _), Some(v)) => self.s.fmt_val(plugin, ty, v), _ => String::new() }));
                let f = text(m, "FileName");
                ui.weak(f.rsplit(['\\', '/']).next().unwrap_or("").to_string()).on_hover_text(&f);
                ui.horizontal(|ui| for p in m.children.iter().find(|c| c.key == "Presets").map_or(&[][..], |c| &c.children) {
                    let Some(Val::Form(f)) = child(p, "Color") else { continue };
                    let Some(c) = self.s.global(plugin, *f) else { continue };
                    let mut rgb = None;
                    self.s.peek(c, &mut |s, d| { if s == *b"CNAM" && d.len() >= 3 { rgb = Some([d[0], d[1], d[2]]) } true });
                    let [r, g, b] = rgb.unwrap_or_default();
                    let name = self.s.row(c).map_or(String::new(), |r| r.edid.to_string());
                    let x = named(ui.add(egui::Button::new("  ").small().fill(egui::Color32::from_rgb(r, g, b))), &tf!("Цвет {name}"));
                    if x.on_hover_text(&name).clicked() { open = Some(c) }
                });
                ui.end_row();
            });
        });
        if let Some(k) = open { self.open(k) }
    }
    /// Части тела: каких костей из записи нет в показанном скелете и где они.
    pub(super) fn bones_card(&mut self, ui: &mut Ui, k: Key) {
        let Some((_, _, _, _, dec, _)) = self.decoded(k) else { return };
        let Ok(d) = &*dec else { return };
        let Some(n) = tree::find(&d.nodes, "BodyParts") else { return };
        let nodes = match &self.preview.info { Some(Ok(i)) => i.nodes.clone(), _ => Default::default() };
        let mut mark = None;
        egui::CollapsingHeader::new(tf!("Кости частей тела: {}", n.children.len())).id_salt("bones").default_open(true).show(ui, |ui| {
            ui.weak(if nodes.is_empty() { t!("Откройте «Просмотр»: по модели скелета видно, есть ли в нём эти кости") } else { t!("Щелчок отмечает кость на скелете. Каркас и падение куклы — «Столкновения» и «Падение» в «Просмотре»") });
            egui::Grid::new("bones").striped(true).show(ui, |ui| {
                for t in [t!("Часть"), "Part Node", "VATS Target", "IK", "Gore"] { ui.strong(t); }
                ui.end_row();
                for p in &n.children {
                    let label = text(p, "PartName");
                    ui.label(if label.is_empty() { text(p, "PartNode") } else { label });
                    for f in ["PartNode", "VATSTarget", "IKDataStartNode", "GoreEffectsTargetBone"] {
                        let b = text(p, f);
                        if b.is_empty() { ui.weak("—"); continue }
                        let lost = !nodes.is_empty() && !nodes.iter().any(|x| x.eq_ignore_ascii_case(&b));
                        let on = self.preview.marks.iter().any(|m| m.eq_ignore_ascii_case(&b));
                        let r = named(ui.selectable_label(on, if lost { RichText::new(&b).color(ERR) } else { RichText::new(&b) }), &tf!("Кость {b}"));
                        if r.on_hover_text(if lost { t!("Такой кости в скелете нет") } else { t!("Отметить на скелете") }).clicked() { mark = Some(if on { vec![] } else { vec![b] }) }
                    }
                    ui.end_row();
                }
            });
        });
        if let Some(m) = mark { self.preview.marks = m; self.show_pane(Pane::Preview); }
    }
}
