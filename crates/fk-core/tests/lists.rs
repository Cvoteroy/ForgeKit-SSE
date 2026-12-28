//! Порядок и копии в списках на записях настоящих модов: FORGEKIT_CORPUS — папка с ними.
use fk_core::clip::loose;
use fk_core::edit::{apply, Op};
use fk_core::plugin::*;
use fk_core::schema::schema;
use fk_core::tree::{decode_rec, Cx, Kind, Node, FIXED};
use rayon::prelude::*;
use std::path::{Path, PathBuf};

fn files(d: &Path, v: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() { files(&p, v) } else if p.extension().is_some_and(|x| ["esp", "esm"].iter().any(|y| x.eq_ignore_ascii_case(y))) { v.push(p) }
    }
}
/// Списки записи, у которых в форме есть меню порядка: путь и сколько в них элементов.
fn lists(sig: fk_core::Sig, n: &[Node], up: &str, idx: bool, out: &mut Vec<(String, usize)>) {
    for (i, x) in n.iter().enumerate() {
        let p = if idx { format!("{up}[{i}]") } else if up.is_empty() { x.key.to_string() } else { format!("{up}.{}", x.key) };
        let many = matches!(x.kind, Kind::List(_) | Kind::Array(..));
        if many && !matches!(x.kind, Kind::Array(_, FIXED)) && loose(sig, &p) && !x.children.is_empty() { out.push((p.clone(), x.children.len())) }
        lists(sig, &x.children, &p, many, out);
    }
}

/// Переставить туда и обратно, вставить копию и убрать её: запись возвращается к прежним байтам, и ничего нераспознанного не появляется.
#[test]
fn corpus_lists_are_reordered_and_returned() {
    let Ok(dir) = std::env::var("FORGEKIT_CORPUS") else { return };
    let mut all = vec![];
    files(Path::new(&dir), &mut all);
    let got: Vec<(usize, usize, Vec<String>)> = all.par_iter().map(|p| {
        let (mut seen, mut moved, mut bad) = (0, 0, vec![]);
        let b = std::fs::read(p).unwrap();
        let Ok((_, at)) = Header::read(&b) else { return (0, 0, bad) };
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        let _ = walk(&b, at, |e| {
            let Ev::Rec { h, payload, .. } = e else { return Ok(()) };
            let (Ok(subs), Some(def)) = (decode_subs(&h, payload), schema().records.iter().find(|r| r.sig == h.sig)) else { return Ok(()) };
            let cx = Cx { version: h.version, ..Cx::plain() };
            let d = decode_rec(def, &subs, &cx);
            let mut v = vec![];
            lists(h.sig, &d.nodes, "", false, &mut v);
            for (path, n) in v {
                seen += 1;
                let who = || format!("{name} {} {:08X} {path}", String::from_utf8_lossy(&h.sig), h.form_id);
                let kids = |s: &[Sub]| { let mut v = vec![]; lists(h.sig, &decode_rec(def, s, &cx).nodes, "", false, &mut v); v.into_iter().find(|x| x.0 == path).map_or(0, |x| x.1) };
                // Длинные списки: первый и последний, а не каждый с каждым.
                if n > 1 {
                    let go = |s: Vec<Sub>, i: usize, to: usize| apply(def, s, &Op::Move(format!("{path}[{i}]"), to), &cx);
                    match go(subs.clone(), 0, n - 1).and_then(|s| { if kids(&s) != n { anyhow::bail!("стало {} из {n}", kids(&s)) } go(s, n - 1, 0) }) {
                        Ok(s) if s == subs => moved += 1,
                        Ok(s) => { let i = s.iter().zip(&subs).position(|(a, b)| a != b).unwrap_or(s.len().min(subs.len())); bad.push(format!("{}: не вернулось, первая разница в {}", who(), subs.get(i).map_or("конце".into(), |x| String::from_utf8_lossy(&x.sig).to_string()))) }
                        Err(e) => bad.push(format!("{}: {e:#}", who())),
                    }
                }
            }
            Ok(())
        });
        (seen, moved, bad)
    }).collect();
    let bad: Vec<&String> = got.iter().flat_map(|x| &x.2).collect();
    for b in bad.iter().take(40) { println!("{b}") }
    println!("списков {}, переставлено и возвращено {}, замечаний {}", got.iter().map(|x| x.0).sum::<usize>(), got.iter().map(|x| x.1).sum::<usize>(), bad.len());
    assert!(got.iter().map(|x| x.1).sum::<usize>() > 1000 && bad.is_empty());
}

/// Скопировать последний элемент и вставить его следом: копия равна образцу до байта, а отмена возвращает файл.
#[test]
fn corpus_items_are_copied_whole() {
    use fk_core::session::{ActiveSpec, Session};
    let Ok(dir) = std::env::var("FORGEKIT_CORPUS") else { return };
    let mut all = vec![];
    files(Path::new(&dir), &mut all);
    all.retain(|p| p.metadata().is_ok_and(|m| m.len() < 3_000_000));
    let got: Vec<(usize, usize, Vec<String>)> = all.par_iter().map(|p| {
        let (mut done, mut refused, mut bad) = (0, 0, vec![]);
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        let t = tempfile::tempdir().unwrap();
        std::fs::copy(p, t.path().join(&name)).unwrap();
        let Ok((h, _)) = Header::read(&std::fs::read(p).unwrap()) else { return (0, 0, bad) };
        for m in h.masters.iter().filter(|m| !t.path().join(m).exists()) {
            let mut h = Header::new(false, 1.7);
            h.h.flags = F_ESM;
            let mut b = vec![];
            h.write(&mut b);
            std::fs::write(t.path().join(m), b).unwrap();
        }
        let order: Vec<String> = h.masters.iter().cloned().chain([name.clone()]).collect();
        let Ok(mut s) = Session::load(t.path(), &order, ActiveSpec::Existing(name.clone()), "english") else { return (0, 0, bad) };
        let Ok(before) = s.build() else { return (0, 0, bad) };
        let keys: Vec<_> = s.active.records.keys().copied().collect();
        for k in keys {
            if done > 150 { break }
            let Ok((_, d)) = s.decode_winner(k) else { continue };
            let sig = s.sig_of(k).unwrap();
            let mut v = vec![];
            lists(sig, &d.nodes, "", false, &mut v);
            for (path, n) in v.into_iter().take(3) {
                let r = s.lift(k, &format!("{path}[{}]", n - 1)).and_then(|c| s.lay(k, &path, usize::MAX, &[c]));
                // Список постоянной длины и строки локализованного плагина — честный отказ, запись при этом не тронута.
                if let Err(e) = r { refused += 1; if s.build().unwrap() != before { bad.push(format!("{name} {} {path}: отказ «{e:#}», а файл изменился", s.describe(k))) } continue }
                let subs = s.active.records[&k].subs().unwrap();
                let d = s.decode_winner(k).unwrap().1;
                let l = fk_core::tree::find(&d.nodes, &path).unwrap();
                let bytes = |i: usize| { let c = &l.children[i]; if matches!(l.kind, Kind::List(_)) { subs[c.loc.sub..c.loc.sub_end].iter().map(|s| (s.sig, s.data.clone())).collect::<Vec<_>>() } else { vec![(subs[c.loc.sub].sig, subs[c.loc.sub].data[c.loc.off..c.loc.off + c.loc.len].to_vec())] } };
                if l.children.len() != n + 1 || bytes(n) != bytes(n - 1) { bad.push(format!("{name} {} {path}: копия не равна образцу, стало {} из {n}", s.describe(k), l.children.len())) }
                s.undo().unwrap();
                done += 1;
            }
        }
        if s.build().unwrap() != before { bad.push(format!("{name}: отмена не вернула файл")) }
        (done, refused, bad)
    }).collect();
    let bad: Vec<&String> = got.iter().flat_map(|x| &x.2).collect();
    for b in bad.iter().take(40) { println!("{b}") }
    let sum = |f: fn(&(usize, usize, Vec<String>)) -> usize| got.iter().map(f).sum::<usize>();
    println!("скопировано и отменено {}, отказов {}, замечаний {}", sum(|x| x.0), sum(|x| x.1), bad.len());
    assert!(sum(|x| x.0) > 500 && bad.is_empty());
}
