//! Взять готовое из другой записи: свет из ячейки в шаблон, недостающие материалы в набор ударов, новую текстуру для формы модели.
//! В CK это кнопки «Get values from cell», «Set From Ambient», «Fill from default» и окно «Model Data».
use crate::session::{EOp, EVal, Key, Session};
use crate::tree::{find, Kind, Val};
use anyhow::{ensure, Context, Result};
use rustc_hash::FxHashSet;

/// Поля света ячейки и те же поля шаблона.
const SAME: [&str; 11] = ["AmbientColor", "DirectionalColor", "FogColorNear", "FogNear", "FogFar", "DirectionalRotationXY", "DirectionalRotationZ", "DirectionalFade", "FogPower", "FogColorFar", "FogMax"];
const OTHER: [(&str, &str); 3] = [("Lighting.FogClipDistance", "Lighting.FogClipDist"), ("Lighting.LightFadeBegin", "Lighting.LightFadeDistances.Start"), ("Lighting.LightFadeEnd", "Lighting.LightFadeDistances.End")];
const SIDES: [&str; 6] = ["X", "X2", "Y", "Y2", "Z", "Z2"];

impl Session {
    fn value(&self, k: Key, path: &str) -> Option<Val> {
        find(&self.decode_winner(k).ok()?.1.nodes, path)?.val().cloned()
    }
    /// У нового шаблона раздела с шестью сторонами ещё нет: добавить его, если в нём нужда.
    fn need_sides(&self, template: Key) -> Vec<EOp> {
        if self.value(template, "DirectionalAmbientLightingColors.Directional.X").is_some() { vec![] } else { vec![EOp::Add("DirectionalAmbientLightingColors".into())] }
    }
    /// Записать в шаблон освещения свет ячейки.
    pub fn light_from_cell(&mut self, template: Key, cell: Key) -> Result<()> {
        ensure!(self.sig_of(template) == Some(*b"LGTM") && self.sig_of(cell) == Some(*b"CELL"), t!("нужны шаблон освещения и ячейка"));
        ensure!(self.value(cell, "Lighting.AmbientColor").is_some(), t!("у этой ячейки нет своего света"));
        let names = SAME.iter().map(|n| (format!("Lighting.{n}"), format!("Lighting.{n}"))).chain(OTHER.iter().map(|(a, b)| (a.to_string(), b.to_string())))
            .chain(SIDES.iter().map(|s| format!("Directional.{s}")).chain(["Specular".into(), "FresnelPower".into()]).map(|s| (format!("Lighting.AmbientColors.{s}"), format!("DirectionalAmbientLightingColors.{s}"))));
        let ops: Vec<EOp> = self.need_sides(template).into_iter().chain(names.filter_map(|(from, to)| Some(EOp::Set(to, EVal::Val(self.value(cell, &from)?))))).collect();
        self.edit(template, &ops)
    }
    /// Шесть сторон рассеянного света — одного цвета с ним.
    pub fn light_sides(&mut self, template: Key) -> Result<()> {
        let c = self.value(template, "Lighting.AmbientColor").context(t!("у шаблона нет рассеянного света"))?;
        let ops: Vec<EOp> = self.need_sides(template).into_iter().chain(SIDES.map(|s| EOp::Set(format!("DirectionalAmbientLightingColors.Directional.{s}"), EVal::Val(c.clone())))).collect();
        self.edit(template, &ops)
    }
    /// Дополнить набор ударов материалами, которых в нём нет, из другого набора. Возвращает, сколько добавлено.
    pub fn impacts_from(&mut self, set: Key, from: Key) -> Result<usize> {
        ensure!([set, from].iter().all(|k| self.sig_of(*k) == Some(*b"IPDS")) && set != from, t!("нужны два разных набора ударов"));
        let of = |s: &Session, k: Key| -> Result<Vec<Option<Key>>> {
            let (p, d) = s.decode_winner(k)?;
            Ok(find(&d.nodes, "Data").map_or(vec![], |n| n.children.iter().map(|c| match find(&c.children, "Material").and_then(|n| n.val()) { Some(Val::Form(f)) => s.global(p, *f), _ => None }).collect()))
        };
        let have: FxHashSet<Key> = of(self, set)?.into_iter().flatten().collect();
        let clips = of(self, from)?.into_iter().enumerate().filter(|(_, m)| m.is_some_and(|m| !have.contains(&m))).map(|(i, _)| self.lift(from, &format!("Data[{i}]"))).collect::<Result<Vec<_>>>()?;
        if !clips.is_empty() { self.lay(set, "Data", usize::MAX, &clips)? }
        Ok(clips.len())
    }
    /// Замены текстур в этом списке записи: имя формы, её номер и набор текстур.
    pub fn swaps(&self, k: Key, list: &str) -> Vec<(String, i64, Option<Key>)> {
        let Ok((p, d)) = self.decode_winner(k) else { return vec![] };
        find(&d.nodes, list).filter(|n| !matches!(n.kind, Kind::Missing(_))).map_or(vec![], |n| n.children.iter().map(|c| {
            let v = |key: &str| find(&c.children, key).and_then(|n| n.val());
            (if let Some(Val::Str(t)) = v("Name") { t.clone() } else { String::new() }, if let Some(Val::Int(i)) = v("Index") { *i } else { 0 }, if let Some(Val::Form(f)) = v("Texture") { self.global(p, *f) } else { None })
        }).collect())
    }
    /// Дать форме модели другой набор текстур; `None` — вернуть её собственные.
    pub fn set_swap(&mut self, k: Key, list: &str, shape: &str, index: i64, to: Option<Key>) -> Result<()> {
        let now = self.swaps(k, list);
        // Одинаковых имён в модели бывает несколько: тогда решает номер.
        let at = now.iter().position(|s| s.0.eq_ignore_ascii_case(shape) && s.1 == index).or_else(|| now.iter().position(|s| s.0.eq_ignore_ascii_case(shape) && now.iter().filter(|x| x.0.eq_ignore_ascii_case(shape)).count() == 1));
        match (at, to) {
            (None, None) => Ok(()),
            // Последняя замена уходит вместе со всем списком.
            (Some(_), None) if now.len() == 1 => self.edit(k, &[EOp::Remove(list.into())]),
            (Some(i), None) => self.edit(k, &[EOp::Remove(format!("{list}[{i}]"))]),
            (Some(i), Some(t)) => self.edit(k, &[EOp::Set(format!("{list}[{i}].Texture"), EVal::Form(Some(t))), EOp::Set(format!("{list}[{i}].Index"), EVal::Val(Val::Int(index)))]),
            (None, Some(t)) => {
                let n = now.len();
                self.edit(k, &[EOp::Add(list.into()), EOp::Set(format!("{list}[{n}].Name"), EVal::Val(Val::Str(shape.into()))), EOp::Set(format!("{list}[{n}].Texture"), EVal::Form(Some(t))), EOp::Set(format!("{list}[{n}].Index"), EVal::Val(Val::Int(index)))])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::ActiveSpec;
    fn mine() -> (tempfile::TempDir, Session) {
        let t = tempfile::tempdir().unwrap();
        let s = Session::load(t.path(), &[], ActiveSpec::New { name: "My.esp".into(), light: false, version: 1.7 }, "english").unwrap();
        (t, s)
    }
    fn rgba(c: [u8; 3]) -> Val { Val::Bytes(vec![c[0], c[1], c[2], 0]) }
    #[test]
    fn light_moves_from_a_cell_to_a_template() {
        let (_t, mut s) = mine();
        let c = s.create_cell("MyCave").unwrap();
        let l = s.create(*b"LGTM", "MyLight").unwrap();
        let _ = s.edit(c, &[EOp::Add("Lighting".into())]);
        let set = |p: &str, v: Val| EOp::Set(p.into(), EVal::Val(v));
        s.edit(c, &[set("Lighting.AmbientColor", rgba([1, 2, 3])), set("Lighting.FogFar", Val::F32(700.0)), set("Lighting.FogClipDistance", Val::F32(900.0)), set("Lighting.LightFadeEnd", Val::F32(5000.0)), set("Lighting.AmbientColors.Directional.Y2", rgba([9, 8, 7]))]).unwrap();
        s.light_from_cell(l, c).unwrap();
        let v = |s: &Session, p: &str| s.value(l, p).unwrap();
        assert_eq!((v(&s, "Lighting.AmbientColor"), v(&s, "Lighting.FogFar"), v(&s, "Lighting.FogClipDist"), v(&s, "Lighting.LightFadeDistances.End")), (rgba([1, 2, 3]), Val::F32(700.0), Val::F32(900.0), Val::F32(5000.0)));
        assert_eq!(v(&s, "DirectionalAmbientLightingColors.Directional.Y2"), rgba([9, 8, 7]));
        s.light_sides(l).unwrap();
        assert!(SIDES.iter().all(|x| v(&s, &format!("DirectionalAmbientLightingColors.Directional.{x}")) == rgba([1, 2, 3])));
        assert!(s.light_from_cell(c, l).is_err());
        // Каждое названное поле у шаблона действительно есть.
        for n in SAME { assert!(s.value(l, &format!("Lighting.{n}")).is_some() && s.value(c, &format!("Lighting.{n}")).is_some(), "{n}"); }
    }
    #[test]
    fn missing_materials_are_added_and_present_ones_kept() {
        let (_t, mut s) = mine();
        let m: Vec<Key> = (0..3).map(|i| s.create(*b"MATT", &format!("Mat{i}")).unwrap()).collect();
        let (hit, other) = (s.create(*b"IPCT", "Hit").unwrap(), s.create(*b"IPCT", "Other").unwrap());
        let (a, b) = (s.create(*b"IPDS", "Mine").unwrap(), s.create(*b"IPDS", "Full").unwrap());
        let add = |s: &mut Session, k: Key, i: usize, m: Key, h: Key| s.edit(k, &[EOp::Add("Data".into()), EOp::Set(format!("Data[{i}].Material"), EVal::Form(Some(m))), EOp::Set(format!("Data[{i}].Impact"), EVal::Form(Some(h)))]).unwrap();
        add(&mut s, a, 0, m[1], other);
        for (i, x) in m.iter().enumerate() { add(&mut s, b, i, *x, hit) }
        assert_eq!((s.impacts_from(a, b).unwrap(), s.impacts_from(a, b).unwrap()), (2, 0));
        let of = |s: &Session, i: usize, key: &str| s.form_of(a, &format!("Data[{i}].{key}")).unwrap();
        assert_eq!([0, 1, 2].map(|i| (of(&s, i, "Material"), of(&s, i, "Impact"))), [(m[1], other), (m[0], hit), (m[2], hit)]);
        assert!(s.impacts_from(a, a).is_err());
    }
    #[test]
    fn a_shape_gets_its_own_textures_and_loses_them() {
        let (_t, mut s) = mine();
        let k = s.create(*b"STAT", "Cup").unwrap();
        s.edit(k, &[EOp::Set("Model".into(), EVal::Val(Val::Str("cup.nif".into())))]).unwrap();
        let t: Vec<Key> = (0..2).map(|i| s.create(*b"TXST", &format!("Set{i}")).unwrap()).collect();
        s.set_swap(k, "ModelTextures", "Body", 0, Some(t[0])).unwrap();
        s.set_swap(k, "ModelTextures", "Lid", 1, Some(t[0])).unwrap();
        s.set_swap(k, "ModelTextures", "Body", 0, Some(t[1])).unwrap();
        assert_eq!(s.swaps(k, "ModelTextures"), [("Body".to_string(), 0, Some(t[1])), ("Lid".to_string(), 1, Some(t[0]))]);
        s.set_swap(k, "ModelTextures", "Body", 0, None).unwrap();
        assert_eq!(s.swaps(k, "ModelTextures").len(), 1);
        s.set_swap(k, "ModelTextures", "Lid", 1, None).unwrap();
        assert!(s.swaps(k, "ModelTextures").is_empty() && !s.active.records[&k].subs().unwrap().iter().any(|x| x.sig == *b"MODS"), "пустой список не остаётся");
    }
}
