//! Папки внутри типа записи, как в дереве Object Window: квесты — по «Object Window Filter», NPC — по расе,
//! остальное, у чего есть модель, — по папке модели.
use crate::plugin::{cut, u32at};
use crate::schema::{schema, Item};
use crate::session::{Key, Session};
use crate::Sig;
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Раскладываются ли записи этого типа по папкам.
pub fn grouped(sig: Sig) -> bool {
    match &sig {
        b"QUST" | b"NPC_" => true,
        _ => schema().get(sig).is_some_and(|d| d.items.iter().any(|i| matches!(i, Item::Sub { sig, field, .. } if *sig == *b"MODL" && field.key == "Model"))),
    }
}

/// Папка с тем, что внутри. Имена различаются без учёта регистра, показывается первое встреченное.
#[derive(Default, Debug, Clone, PartialEq)]
pub struct Branch {
    pub name: String,
    /// Полный путь строчными буквами: им пользуется поиск `folder:`.
    pub path: String,
    /// Записей вместе с вложенными папками.
    pub count: usize,
    pub kids: BTreeMap<String, Branch>,
}
/// Папки одного типа. Записи мастеров не меняются, поэтому читаются один раз.
#[derive(Default, Clone)]
pub struct Folders {
    base: Arc<FxHashMap<Key, Arc<str>>>,
    pub root: Branch,
}

impl Session {
    /// Папка записи: части разделены `\`. `None` — записи негде лежать, она стоит прямо в типе.
    pub fn folder(&self, k: Key) -> Option<String> {
        let sig = self.sig_of(k)?;
        let want: &Sig = match &sig { b"QUST" => b"FLTR", b"NPC_" => b"RNAM", _ => b"MODL" };
        let mut raw = vec![];
        let (p, _) = self.peek(k, &mut |s, d| { let here = s == *want; if here { raw = d.to_vec() } !here })?;
        let t = match &sig {
            b"NPC_" => self.row(self.global(p, (raw.len() >= 4).then(|| u32at(&raw, 0))?)?)?.edid.to_string(),
            b"QUST" => crate::strings::decode(cut(&raw)),
            _ => { let t = crate::strings::decode(cut(&raw)); t.rsplit_once(['\\', '/'])?.0.to_string() }
        };
        let t = t.split(['\\', '/']).map(str::trim).filter(|x| !x.is_empty()).collect::<Vec<_>>().join("\\");
        // «meshes» в начале пути ставят по ошибке: игра его не ждёт, но папку это не меняет.
        let t = if t.get(..7).is_some_and(|x| x.eq_ignore_ascii_case("meshes\\")) { t[7..].to_string() } else { t };
        (!t.is_empty()).then_some(t)
    }
    /// Дерево папок типа. `old` — прежнее: из него берутся записи мастеров.
    pub fn folders(&self, sig: Sig, old: Option<&Folders>) -> Folders {
        let mine = |k: &Key| self.active.records.contains_key(k);
        let base = old.map_or_else(|| {
            let v: Vec<Key> = self.base.entries.iter().filter(|e| e.sig == sig).map(|e| e.key).collect();
            Arc::new(v.into_par_iter().filter(|k| !mine(k)).filter_map(|k| Some((k, Arc::from(self.folder(k)?)))).collect::<FxHashMap<Key, Arc<str>>>())
        }, |o| o.base.clone());
        let mut root = Branch::default();
        for r in self.rows.iter().filter(|r| r.alive && r.sig == sig) {
            // Запись мастера, которую отменой вернули к прежней версии, могла не попасть в общий список: спросим её отдельно.
            let own = if r.active || !base.contains_key(&r.key) { self.folder(r.key) } else { None };
            let t = match &own { Some(t) => t.as_str(), None => match base.get(&r.key) { Some(t) if !r.active => t, _ => continue } };
            let mut at = &mut root;
            at.count += 1;
            for part in t.split('\\') {
                let path = if at.path.is_empty() { part.to_lowercase() } else { format!("{}\\{}", at.path, part.to_lowercase()) };
                at = at.kids.entry(part.to_lowercase()).or_insert_with(|| Branch { name: part.to_string(), path, ..Default::default() });
                at.count += 1;
            }
        }
        Folders { base, root }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::Query;
    use crate::session::{ActiveSpec, EOp, EVal};
    use crate::tree::Val;

    #[test]
    fn records_lie_in_folders_like_in_ck() {
        let t = tempfile::tempdir().unwrap();
        let mut s = Session::load(t.path(), &[], ActiveSpec::New { name: "My.esp".into(), light: false, version: 1.7 }, "english").unwrap();
        let text = |p: &str, v: &str| EOp::Set(p.into(), EVal::Val(Val::Str(v.into())));
        let [a, b, c] = ["WallA", "WallB", "Bare"].map(|n| s.create(*b"STAT", n).unwrap());
        s.edit(a, &[text("Model", "Architecture\\Whiterun\\WallA.nif")]).unwrap();
        s.edit(b, &[text("Model", "meshes/architecture/Riften/WallB.nif")]).unwrap();
        let q = s.create(*b"QUST", "Story").unwrap();
        s.edit(q, &[text("ObjectWindowFilter", "My Mod\\Main\\")]).unwrap();
        let race = s.create(*b"RACE", "ElfRace").unwrap();
        let n = s.create(*b"NPC_", "Someone").unwrap();
        s.edit(n, &[EOp::Set("Race".into(), EVal::Form(Some(race)))]).unwrap();
        assert_eq!((s.folder(b).as_deref(), s.folder(c), s.folder(q).as_deref(), s.folder(n).as_deref()), (Some("architecture\\Riften"), None, Some("My Mod\\Main"), Some("ElfRace")));
        assert!(grouped(*b"STAT") && grouped(*b"ACTI") && grouped(*b"QUST") && !grouped(*b"KYWD"));
        let f = s.folders(*b"STAT", None);
        let top = &f.root.kids["architecture"];
        assert_eq!((f.root.count, top.name.as_str(), top.count, top.kids.keys().map(|k| k.as_str()).collect::<Vec<_>>()), (2, "Architecture", 2, vec!["riften", "whiterun"]));
        // Поиск внутри папки: вместе с вложенными, но не с похожими по имени.
        let find = |s: &Session, t: &str| Query::parse(t).run(s, &|x| x == *b"STAT").into_iter().map(|i| s.rows[i as usize].key).collect::<Vec<_>>();
        assert_eq!(find(&s, "folder:architecture").len(), 2);
        assert_eq!(find(&s, "folder:\"architecture\\whiterun\""), [a]);
        assert_eq!(find(&s, "folder:arch").len(), 0);
        // Перенесли модель — запись переехала; отмена вернула.
        s.edit(a, &[text("Model", "Clutter\\WallA.nif")]).unwrap();
        assert_eq!(s.folders(*b"STAT", Some(&f)).root.kids.keys().cloned().collect::<Vec<_>>(), ["architecture", "clutter"]);
        s.undo();
        assert_eq!(s.folders(*b"STAT", Some(&f)).root, f.root);
    }
}
