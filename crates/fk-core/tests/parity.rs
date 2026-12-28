//! Сверка с Creation Kit: наши правила против того, что CK записал в настоящие моды. FORGEKIT_CORPUS — папка с ними.
//! Файлов игры в наборе нет: вместо мастеров — пустые плагины, поэтому проверяется то, что лежит в самом моде.
use fk_core::plugin::*;
use fk_core::session::*;
use fk_core::tree::{Kind, Node, Val};
use fk_core::Sig;
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn files(d: &Path, v: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() { files(&p, v) } else if p.extension().is_some_and(|x| ["esp", "esm", "esl"].iter().any(|y| x.eq_ignore_ascii_case(y))) { v.push(p) }
    }
}
/// Пустой мастер-файл с этим именем.
fn blank(dir: &Path, name: &str) {
    let mut b = b"TES4".to_vec();
    b.extend(18u32.to_le_bytes());
    b.extend(1u32.to_le_bytes());
    b.extend([0; 8]);
    b.extend(44u16.to_le_bytes());
    b.extend([0; 2]);
    b.extend(b"HEDR");
    b.extend(12u16.to_le_bytes());
    b.extend(1.7f32.to_le_bytes());
    b.extend(0u32.to_le_bytes());
    b.extend(0x800u32.to_le_bytes());
    std::fs::write(dir.join(name), b).unwrap();
}
/// Каждый мод набора по разу, открытый как активный плагин. Повторы одного файла пропускаются.
fn each<R: Send>(f: impl Fn(&str, &mut Session) -> R + Sync) -> Vec<R> {
    let Ok(dir) = std::env::var("FORGEKIT_CORPUS") else { return vec![] };
    let mut all = vec![];
    files(Path::new(&dir), &mut all);
    all.sort();
    let mut seen = std::collections::HashSet::new();
    let all: Vec<(PathBuf, Vec<u8>)> = all.into_iter().filter_map(|p| { let b = std::fs::read(&p).ok()?; seen.insert(b.clone()).then_some((p, b)) }).collect();
    all.par_iter().filter_map(|(p, b)| {
        let t = tempfile::tempdir().unwrap();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        std::fs::write(t.path().join(&name), b).unwrap();
        let (h, _) = Header::read(b).ok()?;
        for m in &h.masters { if !t.path().join(m).exists() { blank(t.path(), m) } }
        let list: Vec<String> = h.masters.iter().cloned().chain([name.clone()]).collect();
        let mut s = Session::load(t.path(), &list, ActiveSpec::Existing(name.clone()), "english").ok()?;
        Some(f(&name, &mut s))
    }).collect()
}
/// Все поля записи с путями.
fn leaves(n: &[Node], up: &str, idx: bool, f: &mut dyn FnMut(&str, &Node)) {
    for (i, x) in n.iter().enumerate() {
        let p = if idx { format!("{up}[{i}]") } else if up.is_empty() { x.key.to_string() } else { format!("{up}.{}", x.key) };
        if let Kind::Leaf(..) = x.kind { f(&p, x) }
        leaves(&x.children, &p, matches!(x.kind, Kind::List(_) | Kind::Array(..)), f);
    }
}
type Tally = BTreeMap<String, (usize, usize, String)>;
fn sum(v: Vec<Tally>) -> Tally {
    let mut all = Tally::new();
    for t in v { for (k, (a, b, w)) in t { let e = all.entry(k).or_default(); e.0 += a; e.1 += b; if e.2.is_empty() { e.2 = w } } }
    all
}

/// Число, за которым стоит алиас, стадия, фаза или ранг, есть в нашем списке: значит, список собран оттуда же, откуда его брал CK.
#[test]
fn numbers_written_by_ck_have_a_name_in_our_lists() {
    let all = sum(each(|name, s| {
        let mut t = Tally::new();
        let keys: Vec<(Key, Sig)> = s.active.records.iter().map(|(k, r)| (*k, r.h.sig)).collect();
        for (k, sig) in keys {
            let Ok((_, d)) = s.decode_winner(k) else { continue };
            leaves(&d.nodes, "", false, &mut |p, n| {
                if !fk_core::names::maybe(sig, p) { return }
                let Some(Val::Int(v)) = n.val() else { return };
                let Some(names) = s.names_at(k, p) else { return };
                // Квест или фракция из мастера, которого в наборе нет: спросить не у кого.
                if names.list.is_empty() { return }
                let ok = names.name(*v).is_some() || names.none == Some(*v);
                let key = format!("{} {}", String::from_utf8_lossy(&sig), p.split('.').map(|x| x.split('[').next().unwrap()).collect::<Vec<_>>().join("."));
                let e = t.entry(key).or_default();
                if ok { e.0 += 1 } else { e.1 += 1; if e.2.is_empty() { e.2 = format!("{name} {} {p} = {v}", s.describe(k)) } }
            });
        }
        t
    }));
    for (k, (a, b, w)) in &all { println!("{k}: названо {a}, без имени {b} {w}") }
    if all.is_empty() { return }
    // Одно условие в моде указывает на алиас, которого в его квесте уже нет.
    let (named, lost) = all.values().fold((0, 0), |x, v| (x.0 + v.0, x.1 + v.1));
    assert!(named > 3200 && lost <= 1, "названо {named}, без имени {lost}");
}

/// У каждого алиаса — поля одного способа заполнения. Смена способа туда и обратно оставляет только нужные.
#[test]
fn every_alias_of_ck_is_filled_in_one_known_way() {
    use fk_core::alias::{fill_fields, fill_of, Fill};
    let all = sum(each(|name, s| {
        let mut t = Tally::new();
        let quests: Vec<Key> = s.active.records.iter().filter(|r| r.1.h.sig == *b"QUST").map(|r| *r.0).collect();
        for q in quests {
            let Ok((_, d)) = s.decode_winner(q) else { continue };
            for (list, loc) in [("ReferenceAlias", false), ("LocationAlias", true)] {
                let n = fk_core::tree::find(&d.nodes, list).map_or(0, |n| n.children.len());
                for i in 0..n {
                    let path = format!("{list}[{i}]");
                    let have = |s: &Session| -> Vec<&'static str> {
                        let (_, d) = s.decode_winner(q).unwrap();
                        let a = fk_core::tree::find(&d.nodes, &path).unwrap();
                        fill_fields(loc).into_iter().filter(|k| a.children.iter().any(|c| c.key == *k && !matches!(c.kind, Kind::Missing(_)))).collect()
                    };
                    let (was, fill) = (have(s), fill_of(fk_core::tree::find(&d.nodes, &path).unwrap(), loc));
                    // То же самое ещё раз — ничего не меняется: лишних полей рядом нет, нужные на месте.
                    let rev = s.revision;
                    s.set_fill(q, &path, fill).unwrap();
                    let e = t.entry(format!("{list} {fill:?}")).or_default();
                    if s.revision == rev && have(s) == was { e.0 += 1 } else { e.1 += 1; if e.2.is_empty() { e.2 = format!("{name} {} {path}: было {was:?}, стало {:?}", s.describe(q), have(s)) } }
                    // Через «создать» и обратно в «пусто»: полей способа не остаётся.
                    if !loc { s.set_fill(q, &path, Fill::Create).unwrap(); assert_eq!(have(s), ["Object", "Alias3", "Level"]); }
                    s.set_fill(q, &path, Fill::Empty).unwrap();
                    assert!(have(s).is_empty());
                }
            }
        }
        t
    }));
    for (k, (a, b, w)) in &all { println!("{k}: {a}, не узнано {b} {w}") }
    if all.is_empty() { return }
    assert!(all.values().map(|v| v.0).sum::<usize>() >= 700 && all.values().all(|v| v.1 == 0));
}
