//! Проходы по сетке на настоящих навмешах: FORGEKIT_CORPUS — папка с открытыми модами.
use fk_core::nav::{Draft, Home, Nav};
use fk_core::navtidy::{run, Pass, Tidy};
use fk_core::plugin::*;
use fk_core::trim::Slack;
use rayon::prelude::*;
use std::path::{Path, PathBuf};

type V3 = [f32; 3];
fn files(d: &Path, v: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() { files(&p, v) } else if p.extension().is_some_and(|x| ["esp", "esm"].iter().any(|y| x.eq_ignore_ascii_case(y))) { v.push(p) }
    }
}
fn bits(p: V3) -> [u32; 3] { p.map(f32::to_bits) }
/// Стороны с переходами и куда они ведут: проход не вправе их сдвинуть.
fn links(d: &Draft) -> Vec<([[u32; 3]; 2], String)> {
    let mut v: Vec<_> = d.faces.iter().flat_map(|f| (0..3).filter_map(move |e| { let o = f.out[e]?; let mut s = [f.v[e], f.v[(e + 1) % 3]].map(|v| bits(d.verts[v as usize])); s.sort(); Some((s, format!("{:?} {}", o.mesh, if o.own { -1 } else { o.tri }))) })).collect();
    v.sort();
    v
}
fn doors(d: &Draft) -> Vec<String> { let mut v: Vec<_> = d.faces.iter().flat_map(|f| &f.doors).map(|x| format!("{:?}", x.door)).collect(); v.sort(); v }
/// Точки на границе внешних ячеек.
fn border(d: &Draft) -> Vec<[u32; 3]> {
    if !matches!(d.home(), Home::World(..)) { return vec![] }
    let mut v: Vec<_> = d.faces.iter().flat_map(|f| f.v).map(|v| d.verts[v as usize]).filter(|p| (0..2).any(|i| (p[i] / 4096.0 - (p[i] / 4096.0).round()).abs() * 4096.0 < 0.02)).map(bits).collect();
    v.sort(); v.dedup(); v
}
fn flat(d: &Draft) -> f64 { d.faces.iter().map(|f| { let [a, b, c] = f.v.map(|v| d.verts[v as usize].map(|x| x as f64)); ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])) / 2.0 }).sum() }
fn faults(d: &Draft) -> [usize; 3] {
    use fk_core::navcheck::Kind;
    let g = d.gaps();
    [Kind::Index, Kind::Link, Kind::Shape].map(|k| g.iter().filter(|f| f.kind == k).count())
}

#[test]
fn corpus_passes_keep_doors_links_and_borders() {
    let Ok(dir) = std::env::var("FORGEKIT_CORPUS") else { return };
    let mut all = vec![];
    files(Path::new(&dir), &mut all);
    let mut navs: Vec<(String, Draft)> = vec![];
    for p in all {
        let b = std::fs::read(&p).unwrap();
        let Ok((_, at)) = Header::read(&b) else { continue };
        let _ = walk(&b, at, |e| {
            let Ev::Rec { h, payload, .. } = e else { return Ok(()) };
            if h.sig != *b"NAVM" { return Ok(()) }
            let Ok(subs) = decode_subs(&h, payload) else { return Ok(()) };
            for s in subs.iter().filter(|s| s.sig == *b"NVNM") {
                if let Ok(n) = Nav::read(&s.data, &|f| (f != 0).then_some(f as u64 as _)) { if n.tris.len() > 1 { navs.push((format!("{} {:08X}", p.file_name().unwrap().to_string_lossy(), h.form_id), Draft::of(&n, h.form_id as u64 as _))) } }
            }
            Ok(())
        });
    }
    println!("навмешей {}, треугольников {}, внешних {}", navs.len(), navs.iter().map(|n| n.1.faces.len()).sum::<usize>(), navs.iter().filter(|n| matches!(n.1.home(), Home::World(..))).count());
    let bad: Vec<String> = navs.par_iter().flat_map_iter(|(name, was)| {
        let mut out = vec![];
        let wide = Tidy { weld: 60.0, slope: 20.0, over: 256.0, short: 80.0, long: 150.0, step: 60.0, gap: 40.0 };
        for (p, size, many) in Pass::ALL.iter().flat_map(|p| [(*p, Tidy::default(), ""), (*p, wide, "крупно ")]) {
            let name = format!("{many}{name}");
            let mut d = was.clone();
            let t = std::time::Instant::now();
            let n = match run(&mut d, p, &size, &Slack::default(), None) { Ok(n) => n, Err(e) => { out.push(format!("{name} {p:?}: {e:#}")); continue } };
            let sec = t.elapsed().as_secs_f32();
            if sec > 60.0 { out.push(format!("{name} {p:?}: {sec:.1} с")) } else if sec > 1.0 { println!("долго: {name} {p:?} {sec:.1} с, мест {n}, треугольников {} из {}", d.faces.len(), was.faces.len()) }
            if n == 0 && d != *was { out.push(format!("{name} {p:?}: ответ «ничего», а сетка изменилась")) }
            if doors(&d) != doors(was) { out.push(format!("{name} {p:?}: дверей {} из {}", doors(&d).len(), doors(was).len())) }
            if links(&d) != links(was) { out.push(format!("{name} {p:?}: переходов {} из {}", links(&d).len(), links(was).len())) }
            // Проходы удаления вправе убрать треугольник у границы вместе с его точками, а сдвинуть границу — никто.
            let (a, b) = (border(&d), border(was));
            if a.iter().any(|x| !b.contains(x)) && p != Pass::Long && p != Pass::Stairs { out.push(format!("{name} {p:?}: новые точки границы")) }
            if matches!(p, Pass::Weld | Pass::Short | Pass::Turn | Pass::Long) && b.iter().any(|x| !a.contains(x)) { out.push(format!("{name} {p:?}: точек границы пропало {}", b.iter().filter(|x| !a.contains(x)).count())) }
            if matches!(p, Pass::Turn | Pass::Long) && (flat(&d) - flat(was)).abs() > flat(was).abs() * 1e-4 + 1.0 { out.push(format!("{name} {p:?}: площадь {:.0} вместо {:.0}", flat(&d), flat(was))) }
            let (x, y) = (faults(&d), faults(was));
            if (0..3).any(|i| x[i] > y[i]) { out.push(format!("{name} {p:?}: ошибок {x:?}, было {y:?}")) }
            // Второй раз тому же проходу делать почти нечего, и он кончается.
            let mut again = d.clone();
            let m = run(&mut again, p, &size, &Slack::default(), None).unwrap_or(usize::MAX);
            if m > n.max(3) { out.push(format!("{name} {p:?}: во второй раз больше: {m} против {n}")) }
        }
        out
    }).collect();
    for b in bad.iter().take(60) { println!("{b}") }
    println!("замечаний {}", bad.len());
    assert!(navs.len() > 50 && bad.is_empty());
}
