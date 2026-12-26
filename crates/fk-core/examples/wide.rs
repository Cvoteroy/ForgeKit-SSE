//! Пробный мир для проверки больших команд: `cargo run --release -p fk-core --example wide -- <папка Data> <сторона в ячейках> [имя мира]`.
use fk_core::relief::{Lay, Relief};
use fk_core::session::*;
use fk_core::shift::Block;
use std::time::Instant;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (dir, n): (&std::path::Path, i32) = (a[1].as_ref(), a[2].parse().unwrap());
    let mut s = Session::load(dir, &[], ActiveSpec::New { name: "WideDemo.esp".into(), light: false, version: 1.7 }, "english").unwrap();
    let w = s.create_world(a.get(3).map_or("DemoLand", |x| x)).unwrap();
    let mut m = Relief::flat(Block::new((-n / 2, -n / 2), (n - n / 2 - 1, n - n / 2 - 1)), 0.0);
    for y in 0..m.tall { for x in 0..m.wide {
        let (fx, fy) = (x as f32 / 32.0, y as f32 / 32.0);
        let hill = (fx * 0.9).sin() * (fy * 0.7).cos() * 1400.0 + (fx * 2.3 + 1.0).sin() * (fy * 2.9).sin() * 420.0 + 900.0;
        let river = ((fy - n as f32 / 2.0 - (fx * 0.8).sin() * 0.8).abs() / 0.45).min(1.0);
        m.h[y * m.wide + x] = -260.0 + (hill + 260.0) * river * river * (3.0 - 2.0 * river);
    } }
    let t = Instant::now();
    s.lay_relief(w, &m, None, Lay { create: true, lean: false, all: true }).unwrap();
    println!("земля {:.2} с", t.elapsed().as_secs_f32());
    let cells: Vec<_> = s.map().world(w).unwrap().grid.iter().map(|(g, c)| (*g, *c)).collect();
    let t = Instant::now();
    let tops = s.bare_tops(w, &cells);
    s.set_tops(w, &tops).unwrap();
    println!("высоты {:.2} с, ячеек {}", t.elapsed().as_secs_f32(), cells.len());
    let q = { let mut size = 32; while size < n + 8 { size *= 2 } fk_core::sight::Quads { corner: ((-n / 2).div_euclid(4) * 4, (-n / 2).div_euclid(4) * 4), size } };
    let t = Instant::now();
    let v = s.look_around(w, q, &cells, &|| true).unwrap();
    let r = s.set_sight(q, v).unwrap();
    println!("видимость {:.2} с, {r:?}, {q:?}", t.elapsed().as_secs_f32());
    if n <= 12 && a.len() < 4 { s.undo().unwrap(); s.undo().unwrap(); }
    let t = Instant::now();
    s.save(&dir.join("..").join("b"), false).unwrap();
    println!("сохранение {:.2} с", t.elapsed().as_secs_f32());
}
