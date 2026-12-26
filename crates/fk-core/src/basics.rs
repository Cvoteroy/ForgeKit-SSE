//! Объекты по умолчанию (`DOBJ`): какую запись движок берёт, когда ему нужны «золото», «отмычка» или «действие: прыжок».
//!
//! Запись одна на игру, внутри — пары «код из четырёх букв, номер записи». Списки плагинов складываются по порядку загрузки, строка за строкой:
//! в Skyrim.esm их 303, а у Update и дополнений — только свои, от 12 до 27. Действуй один последний список, в игре не было бы ни золота, ни действий.
//! CK пишет у дополнений и пустые места (пары нулей) — столько, сколько назначений знает; без них список тоже годен, такие плагины есть среди модов.
use crate::plugin::{u32at, Sub};
use crate::schema::{schema, Item, Ty};
use crate::session::{key_plugin, Key, Session};
use crate::Sig;
use anyhow::{ensure, Context, Result};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Basic {
    pub code: u32,
    pub title: String,
    pub key: Option<Key>,
    /// Номер записи есть, а самой записи среди загруженных нет.
    pub lost: Option<u32>,
    /// Какого типа бывает эта запись: по тому, что стояло здесь в любом из плагинов.
    pub kind: Option<Sig>,
    /// Плагин, который задал нынешнее значение.
    pub from: Option<u16>,
    /// Что было до него.
    pub was: Option<Key>,
}
fn code_text(c: u32) -> String {
    let b = c.to_le_bytes();
    if b.iter().all(|b| b.is_ascii_graphic()) { String::from_utf8_lossy(&b).into() } else { format!("{c:08X}") }
}
/// Все назначения, которые знает схема.
fn titles() -> Vec<(u32, &'static str)> {
    let def = schema().get(*b"DOBJ").and_then(|d| d.items.iter().find_map(|i| match i { Item::Sub { sig: [b'D', b'N', b'A', b'M'], field, .. } => Some(&field.ty), _ => None }));
    let Some(Ty::Array(t)) = def else { return vec![] };
    let Ty::Struct(f) = &**t else { return vec![] };
    match f.first().map(|f| &f.ty) {
        Some(Ty::Enum(_, e)) => e.items.iter().filter(|x| x.0 != 0).map(|(c, n)| (*c as u32, n.as_str())).collect(),
        _ => vec![],
    }
}
impl Session {
    /// Запись со списком: в игре она одна.
    pub fn basics_record(&self) -> Option<Key> {
        self.rows.iter().find(|r| r.alive && r.sig == *b"DOBJ").map(|r| r.key)
    }
    fn basics_of(&self, k: Key, plugin: u16) -> Vec<(u32, u32)> {
        let Some(subs) = self.rec(k, plugin).and_then(|r| r.subs().ok()) else { return vec![] };
        subs.iter().filter(|s| s.sig == *b"DNAM").flat_map(|s| s.data.chunks_exact(8).map(|c| (u32at(c, 0), u32at(c, 4)))).filter(|x| x.0 != 0).collect()
    }
    pub fn basics(&self) -> Vec<Basic> {
        let Some(k) = self.basics_record() else { return vec![] };
        let lists: Vec<(u16, HashMap<u32, u32>)> = self.versions(k).into_iter().map(|p| (p, self.basics_of(k, p).into_iter().collect())).collect();
        let names = titles();
        let mut codes: Vec<(u32, String)> = names.iter().map(|(c, n)| (*c, n.to_string())).collect();
        // Код, которого в описании нет, всё равно показываем: буквами.
        for c in lists.iter().flat_map(|l| l.1.keys()) { if !codes.iter().any(|x| x.0 == *c) { codes.push((*c, code_text(*c))) } }
        let mut v: Vec<Basic> = codes.into_iter().map(|(code, title)| {
            let values: Vec<(u16, u32, Option<Key>)> = lists.iter().filter_map(|(p, m)| { let f = *m.get(&code)?; Some((*p, f, if f == 0 { None } else { self.global(*p, f) })) }).collect();
            // Действует строка того, кто загружен последним из назвавших этот код.
            let now = values.last().copied();
            let target = now.and_then(|x| x.2);
            let key = target.filter(|k| self.exists(*k));
            // Кто первым поставил нынешнее значение: дальше его только повторяли.
            let from = values.iter().rev().take_while(|x| x.2 == target).last().map(|x| x.0);
            let was = values.iter().rev().find(|x| x.2 != target).and_then(|x| x.2);
            Basic {
                code, title, key,
                lost: now.map(|x| x.1).filter(|f| *f != 0 && key.is_none()),
                kind: values.iter().rev().filter_map(|x| x.2).find_map(|k| self.sig_of(k)),
                from, was,
            }
        }).collect();
        v.sort_by_cached_key(|b| b.title.to_lowercase());
        v
    }
    /// Своя запись со списком. Чужие строки в неё не копируются: они и так действуют, а вместе с ними пришли бы лишние мастера.
    fn own_basics(&mut self, k: Key) -> Result<()> {
        if self.active.records.contains_key(&k) { return Ok(()) }
        let plugin = *self.versions(k).last().context(t!("записи нет"))?;
        let r = self.rec(k, plugin).context(t!("записи нет"))?;
        let mut subs = r.subs()?;
        // Незнакомое содержимое переносим целиком, как у любой другой записи.
        if subs.iter().any(|s| !matches!(&s.sig, b"EDID" | b"DNAM")) { return self.ensure_active(k).map(drop) }
        subs.iter_mut().filter(|s| s.sig == *b"DNAM").for_each(|s| s.data.clear());
        let mut out = r.with_subs(&subs);
        out.h.form_id = self.local_or_add(k)?;
        out.h.vcs = 0;
        self.put(k, Some(out));
        Ok(())
    }
    /// Назначить объект; `None` — оставить назначение пустым. В активный плагин попадает только эта строка; если она совпала с тем,
    /// что действует и без него, своя строка убирается.
    pub fn set_basic(&mut self, code: u32, to: Option<Key>) -> Result<()> {
        let k = self.basics_record().context(t!("в загруженных плагинах нет записи с объектами по умолчанию: она лежит в Skyrim.esm"))?;
        ensure!(code != 0, t!("назначение не выбрано"));
        let title = titles().iter().find(|x| x.0 == code).map_or_else(|| code_text(code), |x| x.1.to_string());
        let me = self.active.idx;
        // Что действовало бы без активного плагина; снаружи `None` — код не назвал никто.
        let under = self.versions(k).into_iter().rev().filter(|p| *p != me).find_map(|p| self.basics_of(k, p).into_iter().find(|x| x.0 == code).map(|x| if x.1 == 0 { None } else { self.global(p, x.1) }));
        self.txn(tf!("Объект по умолчанию: {title}"), None, |s| {
            s.own_basics(k)?;
            // Мастер для новой записи сдвигает номера, поэтому сначала он, а список читается после.
            let f = match to { Some(t) => s.local_or_add(t)?, None => 0 };
            let r = s.ensure_active(k)?;
            let mut subs = r.subs()?;
            if !subs.iter().any(|x| x.sig == *b"DNAM") { subs.push(Sub::new(b"DNAM", vec![])) }
            let d = &mut subs.iter_mut().find(|x| x.sig == *b"DNAM").unwrap().data;
            ensure!(d.len().is_multiple_of(8), t!("список объектов повреждён: его длина не делится на 8"));
            let at = d.chunks_exact(8).position(|c| u32at(c, 0) == code);
            if under == Some(to) {
                // Свободное место остаётся парой нулей: так его оставляет и CK.
                if let Some(i) = at { d[i * 8..i * 8 + 8].fill(0) }
                if key_plugin(k) != me && d.chunks_exact(8).all(|c| u32at(c, 0) == 0) { s.put(k, None); return Ok(()) }
            } else {
                let i = at.or_else(|| d.chunks_exact(8).position(|c| u32at(c, 0) == 0)).unwrap_or(d.len() / 8);
                d.resize(d.len().max(i * 8 + 8), 0);
                d[i * 8..i * 8 + 4].copy_from_slice(&code.to_le_bytes());
                d[i * 8 + 4..i * 8 + 8].copy_from_slice(&f.to_le_bytes());
            }
            s.put(k, Some(r.with_subs(&subs)));
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::ActiveSpec;
    #[test]
    fn objects_are_named_set_and_traced_to_their_plugin() {
        let t = tempfile::tempdir().unwrap();
        let mut s = Session::load(t.path(), &[], ActiveSpec::New { name: "Base.esm".into(), light: false, version: 1.7 }, "english").unwrap();
        assert!(s.basics().is_empty() && s.set_basic(1, None).is_err());
        s.create(*b"DOBJ", "DefaultObjects").unwrap();
        let gold = s.create(*b"MISC", "Gold").unwrap();
        let code = titles().iter().find(|x| x.1.contains("Gold")).expect("золото есть среди назначений").0;
        assert_eq!(code_text(code), "GOLD");
        let one = |s: &Session, c: u32| s.basics().into_iter().find(|b| b.code == c).unwrap();
        assert_eq!((one(&s, code).key, one(&s, code).from, titles().len()), (None, None, s.basics().len()));
        s.set_basic(code, Some(gold)).unwrap();
        s.set_basic(0x3131_5A5A, Some(gold)).unwrap();
        let b = one(&s, code);
        assert_eq!((b.key, b.kind, b.from, b.was), (Some(gold), Some(*b"MISC"), Some(s.active.idx), None));
        assert_eq!(one(&s, 0x3131_5A5A).title, "ZZ11");
        s.save(t.path().join("backups").as_path(), true).unwrap();
        // Другой плагин меняет одно назначение, остальные повторяет.
        let mut s = Session::load(t.path(), &["Base.esm".into()], ActiveSpec::New { name: "My.esp".into(), light: false, version: 1.7 }, "english").unwrap();
        let coin = s.create(*b"MISC", "Coin").unwrap();
        s.set_basic(code, Some(coin)).unwrap();
        let b = one(&s, code);
        assert_eq!((b.key, b.was.and_then(|k| s.row(k)).map(|r| r.edid.to_string()), b.from), (Some(coin), Some("Gold".into()), Some(s.active.idx)));
        assert_eq!(one(&s, 0x3131_5A5A).from.map(|p| s.plugin(p).name.clone()), Some("Base.esm".into()));
        s.set_basic(code, None).unwrap();
        assert_eq!((one(&s, code).key, one(&s, code).kind), (None, Some(*b"MISC")));
        s.undo();
        assert_eq!(one(&s, code).key, Some(coin));
    }
    /// Так устроены файлы самой игры: в Skyrim.esm 303 строки, в дополнениях — только свои 12–27, остальные места пустые.
    #[test]
    fn lists_of_all_plugins_add_up() {
        let t = tempfile::tempdir().unwrap();
        let spec = |n: &str| ActiveSpec::New { name: n.into(), light: false, version: 1.7 };
        let mut s = Session::load(t.path(), &[], spec("Base.esm"), "english").unwrap();
        s.create(*b"DOBJ", "DefaultObjects").unwrap();
        let (gold, pick) = (s.create(*b"MISC", "Gold").unwrap(), s.create(*b"MISC", "Pick").unwrap());
        let code = |t: &str| u32::from_le_bytes(t.as_bytes().try_into().unwrap());
        s.set_basic(code("GOLD"), Some(gold)).unwrap();
        s.set_basic(code("LKPK"), Some(pick)).unwrap();
        s.save(t.path().join("backups").as_path(), true).unwrap();
        // Дополнение меняет одно и добавляет другое.
        let mut s = Session::load(t.path(), &["Base.esm".into()], spec("Addon.esm"), "english").unwrap();
        let coin = s.create(*b"MISC", "Coin").unwrap();
        s.set_basic(code("GOLD"), Some(coin)).unwrap();
        s.set_basic(code("ZZ11"), Some(coin)).unwrap();
        let k = s.basics_record().unwrap();
        assert_eq!(s.basics_of(k, s.active.idx).len(), 2, "в плагине только свои строки");
        s.save(t.path().join("backups").as_path(), true).unwrap();

        let mut s = Session::load(t.path(), &["Base.esm".into(), "Addon.esm".into()], spec("My.esp"), "english").unwrap();
        let one = |s: &Session, c: &str| s.basics().into_iter().find(|b| b.code == code(c)).unwrap();
        let name = |s: &Session, k: Option<Key>| k.and_then(|k| s.row(k)).map(|r| r.edid.to_string());
        let from = |s: &Session, c: &str| one(s, c).from.map(|p| s.plugin(p).name.clone());
        assert_eq!((name(&s, one(&s, "GOLD").key), from(&s, "GOLD"), name(&s, one(&s, "GOLD").was)), (Some("Coin".into()), Some("Addon.esm".into()), Some("Gold".into())));
        assert_eq!((name(&s, one(&s, "LKPK").key), from(&s, "LKPK")), (Some("Pick".into()), Some("Base.esm".into())), "строки, которой нет в последнем списке, хватает из прежнего");
        assert_eq!(name(&s, one(&s, "ZZ11").key), Some("Coin".into()));
        // Чужие строки в плагин не переносятся, и лишний мастер из-за них не появляется.
        let mine = s.create(*b"MISC", "Mine").unwrap();
        s.set_basic(code("LKPK"), Some(mine)).unwrap();
        let k = s.basics_record().unwrap();
        assert_eq!(s.basics_of(k, s.active.idx).len(), 1);
        assert_eq!(s.active.masters.iter().map(|p| s.plugin(*p).name.clone()).collect::<Vec<_>>(), ["Base.esm"]);
        assert_eq!(one(&s, "GOLD").key, one(&s, "ZZ11").key, "остальное действует как прежде");
        // Пустое назначение записывается: иначе вернулось бы прежнее.
        s.set_basic(code("GOLD"), None).unwrap();
        assert_eq!((one(&s, "GOLD").key, one(&s, "GOLD").lost, s.basics_of(k, s.active.idx).len()), (None, None, 2));
        // Возврат прежнего убирает свою строку, а с последней уходит и сама запись.
        let was = one(&s, "GOLD").was;
        s.set_basic(code("GOLD"), was).unwrap();
        assert_eq!((from(&s, "GOLD"), s.basics_of(k, s.active.idx).len()), (Some("Addon.esm".into()), 1));
        let was = one(&s, "LKPK").was;
        s.set_basic(code("LKPK"), was).unwrap();
        assert!(!s.versions(k).contains(&s.active.idx), "своих строк не осталось");
        s.undo();
        assert_eq!(one(&s, "LKPK").key, Some(mine));
    }
}
