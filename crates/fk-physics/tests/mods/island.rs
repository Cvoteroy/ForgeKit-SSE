//! Мод 5. «Остров Утренней Соли»: новый мир с землёй, лесом, погодой, водой, навмешем и переходом из главного мира.
use super::kit::*;
use fk_core::ground::Brush;
use fk_core::place::Site;
use fk_core::relief::{self, Erosion, Noise};
use fk_core::reports::Scope;
use fk_core::session::*;
use fk_core::shift::{Block, Parts, Shift};
use fk_core::strew::{Crop, Plan};
use fk_core::world::Spot;
use fk_model::assets::Assets;
use fk_model::flow::{self, Flow};
use fk_physics::field::{grow_all, write_tops, Over};

#[test]
fn an_island_mod() {
    let shop = Shop::open("island");
    shop.models();
    for (n, c) in [("sand", [190, 175, 130]), ("grass", [80, 110, 60]), ("cliff", [110, 105, 100])] { shop.picture(&format!("textures/island/{n}.dds"), c); }
    let mut d = shop.plugin("SaltIsle.esp", &["Skyrim.esm"]);
    d.parts();

    // Материалы земли, трава, погода, климат, вода.
    d.mk(b"GRAS", "IsleTuft", "Model = kit\\crate.nif\nDATA.Density = 30\nDATA.MaxSlope = 40\nDATA.PositionRange = 32");
    for (n, t) in [("Sand", "sand"), ("Grass", "grass"), ("Cliff", "cliff")] {
        d.mk(b"TXST", &format!("Isle{n}Set"), &format!("Diffuse = island\\{t}.dds"));
        d.mk(b"LTEX", &format!("Isle{n}"), &format!("TextureSet = Isle{n}Set"));
    }
    d.mk(b"SPGD", "IsleRain", "");
    d.mk(b"WTHR", "IsleClear", "Data.WindSpeed = 60");
    d.mk(b"WTHR", "IsleStorm", "PrecipitationType = IsleRain\nData.WindSpeed = 220");
    d.mk(b"CLMT", "IsleClimate", "WeatherTypes[0].Weather = IsleClear\nWeatherTypes[0].Chance = 70\nWeatherTypes[1].Weather = IsleStorm\nWeatherTypes[1].Chance = 30\nTiming.Sunrise.Begin = 30\nTiming.Sunrise.End = 42\nTiming.Sunset.Begin = 108\nTiming.Sunset.End = 120");
    d.mk(b"WATR", "IsleSea", "Name = Morning Sea");
    d.mk(b"LCTN", "SaltIsleLocation", "Name = Isle of Morning Salt");
    d.mk(b"LCRT", "IsleCampRef", "");

    // Мир и его земля: купол из моря, шум и размыв.
    let isle = d.s.create_world("SaltIsleWorld").unwrap();
    d.put(isle, "Name = Isle of Morning Salt\nClimate = IsleClimate\nWater = IsleSea\nLODWater = IsleSea\nLandData.DefaultLandHeight = -1024\nLandData.DefaultWaterHeight = 0\nLocation = SaltIsleLocation");
    let block = Block::new((-2, -2), (1, 1));
    let mut map = d.s.relief(isle, &block).unwrap();
    let was = map.clone();
    map.draw(|x, y| { let r = (x * x + y * y).sqrt() / 7000.0; 1400.0 * (1.0 - r * r).max(-0.9) });
    let all = relief::Area::of(&map);
    map.add_noise(all, &Noise { size: 3000.0, amplitude: 180.0, ..Default::default() }, 1.0, false);
    map.erode(all, &Erosion { iterations: 4, ..Default::default() }, &|_| true);
    let laid = d.s.lay_relief(isle, &map, Some(&was), Default::default()).unwrap();
    assert_eq!((laid.cells, laid.new), (16, 16));
    let grids: Vec<(i32, i32)> = block.grids().collect();
    assert!(grids.iter().all(|g| d.s.land_of(d.s.grid_cell(isle, *g).unwrap()).is_some()));

    // Краска: песок снизу, трава наверху, скала пятном; кисть высоты рядом с лагерем.
    let (sand, turf, cliff, green) = (d.k("IsleSand"), d.k("IsleGrass"), d.k("IsleCliff"), d.k("IsleTuft"));
    d.s.edit(turf, &[EOp::Add("Grasses".into()), EOp::Set("Grasses[0]".into(), EVal::Form(Some(green)))]).unwrap();
    let mut g = d.s.open_ground(isle, &grids);
    for q in &grids { for (i, j) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] { g.set_base([(q.0 as f32 + i) * 4096.0, (q.1 as f32 + j) * 4096.0], Some(sand)); } }
    g.paint(&Brush { at: [0.0, 0.0], radius: 4200.0, falloff: 0.5 }, Some(turf), 1.0, 1.0);
    g.paint(&Brush { at: [-2500.0, 2500.0], radius: 1200.0, falloff: 0.3 }, Some(cliff), 1.0, 0.8);
    g.level(&Brush { at: [1024.0, 1024.0], radius: 700.0, falloff: 0.4 }, 1300.0, 1.0);
    g.tint(&Brush { at: [1024.0, 1024.0], radius: 500.0, falloff: 0.5 }, [200, 180, 160], 0.7);
    d.s.save_ground(&g, "Земля острова").unwrap();
    assert_eq!(d.s.open_ground(isle, &grids).texture_at([0.0, 0.0]), Some(Some(turf)));

    // Лагерь на ровном месте, метка карты, дверь на остров из главного мира.
    let (camp, h) = ([1024.0f32, 1024.0], 1300.0f32);
    let put = |d: &mut Desk, b: &str, x: f32, y: f32, z: f32| { let b = d.k(b); d.s.place(b, Site::World(isle), Spot { pos: [camp[0] + x, camp[1] + y, h + z], ..Default::default() }).unwrap() };
    put(&mut d, "KitFloor", 0.0, 0.0, -8.0);
    let chest = put(&mut d, "KitChest", 150.0, 100.0, 8.0);
    let camp_ref = d.k("IsleCampRef");
    d.s.edit(chest, &[EOp::Set("LocationRefType".into(), EVal::Form(Some(camp_ref)))]).unwrap();
    let gate = put(&mut d, "KitGate", 0.0, 200.0, 8.0);
    let mark = put(&mut d, "MapMarker", 0.0, 0.0, 20.0);
    d.put(mark, "MapMarkerData\nMapFlags = 3\nName = Salt Camp\nTNAM.Type = 28");
    d.s.set_persistent(&[mark], true).unwrap();
    let tam = d.k("Tamriel");
    let door = d.k("KitGate");
    let there = d.s.place(door, Site::World(tam), Spot { pos: [10_000.0, -20_000.0, 0.0], ..Default::default() }).unwrap();
    d.s.join_doors(gate, there).unwrap();

    // Регион: граница, погода, деревья и камни под ними, посаженные по правилам.
    let ring: Vec<[f32; 2]> = (0..12).map(|i| { let a = i as f32 / 12.0 * std::f32::consts::TAU; [5000.0 * a.cos(), 5000.0 * a.sin()] }).collect();
    let region = d.s.create_region(isle, "IsleWoods", ring).unwrap();
    d.put(region, "RegionDataEntries[0].DataHeader.Type = 3\nRegionDataEntries[0].DataHeader.Priority = 60\nRegionDataEntries[0].WeatherTypes[0].Weather = IsleStorm\nRegionDataEntries[0].WeatherTypes[0].Chance = 100");
    let (trunk, rock) = (d.k("KitTrunk"), d.k("KitRock"));
    let mut trees = Crop::new(trunk, None);
    (trees.density, trees.slope, trees.high) = (25.0, [0, 35], [100.0, 5000.0]);
    let mut stones = Crop::new(rock, Some(0));
    (stones.density, stones.radius) = (20.0, 300);
    d.s.set_plan(region, &Plan { crops: vec![trees, stones], priority: 50, alone: false }).unwrap();
    let seeds = d.s.seeds(region, &grids, 1).unwrap();
    println!("посадок по правилам региона: {}", seeds.len());
    let grown = d.s.plant(region, &seeds, &[]).unwrap();
    assert!(!grown.is_empty() && grown.len() == seeds.len());
    // Все деревья стоят на земле и внутри границы.
    let g = d.s.open_ground(isle, &grids);
    for k in &grown { let p = d.s.placed(*k).unwrap().spot.pos; let z = d.s.lands(isle, &[((p[0] / 4096.0).floor() as i32, (p[1] / 4096.0).floor() as i32)], &mut Default::default())[0].height(p[0], p[1]); assert!((p[2] - z).abs() < 60.0 && p[0].hypot(p[1]) < 5100.0, "{p:?} земля {z}"); }
    let _ = g;
    assert_eq!(d.s.weather_at(isle, [100.0, 100.0]), Some(d.k("IsleStorm")));

    // Течение воды — картинками рядом с модом.
    let mut water = Default::default();
    let at = flow::paint(&mut water, &flow::Stroke { at: [6000.0, 0.0], to: [0.0, 1.0], radius: 800.0, falloff: 0.5, power: 1.0, speed: 0.8, ripple: 0.3 }, |_| true);
    for q in &at { let p = shop.data.join(flow::path(&d.name, *q).replace('\\', "/")); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(&p, water[q].write()).unwrap(); assert!(Flow::read(&std::fs::read(&p).unwrap()).is_ok()); }

    // Навмеш всего острова с укрытиями; швы между ячейками.
    let a = Assets::open(&shop.data, &[d.name.clone()]);
    let cells: Vec<_> = grids.iter().map(|g| (*g, d.s.grid_cell(isle, *g).unwrap())).collect();
    let keys: Vec<Key> = cells.iter().map(|c| c.1).collect();
    let (n, bad, j) = grow_all(&mut d.s, &a, &Default::default(), Some(isle), cells.clone(), vec![], &Default::default(), Over::Auto, true).unwrap();
    println!("навмешей {n}, не вышло {bad:?}, связи {j:?}");
    assert!(n >= 10 && j.links > 20);
    assert!(d.s.loose_report(&keys).lines.is_empty(), "{}", d.s.loose_report(&keys).text());
    let mut flaws = vec![];
    for k in keys.iter().flat_map(|c| d.s.navs_in(*c)) { flaws.extend(d.s.nav_flaws(k).into_iter().filter(|f| f.kind != fk_core::navcheck::Kind::Parts).map(|f| f.line())); }
    assert!(flaws.is_empty(), "{} {:?}", flaws.len(), &flaws[..flaws.len().min(5)]);

    // Предрасчёты CK: наибольшие высоты, видимость дальней земли, крупные объекты.
    write_tops(&mut d.s, &a, &Default::default(), isle, &cells).unwrap();
    let q = fk_model::lodgen::quads(&d.s, &a, isle).unwrap();
    let seen = d.s.look_around(isle, q, &cells.iter().map(|c| (c.0, c.1)).collect::<Vec<_>>(), &|| true).unwrap();
    let r = d.s.set_sight(q, seen).unwrap();
    println!("видимость: ячеек {}, скрыто {:.2}", r.cells, r.hidden);
    let l = d.s.large_refs(isle);
    // Обычному плагину они не положены: игра читает их только у мастер-файлов.
    assert!(d.s.set_large(isle, &l).is_err());

    // Перенести весь восточный столбец на ячейку дальше и вернуть: всё на месте.
    let before = d.s.build().unwrap();
    let mut s = Shift { world: isle, from: Block::new((1, -2), (1, 1)), by: (3, 0), z: 100.0, what: Parts { refs: true, navs: true, land: true, cell: true }, seam: false };
    let m = d.s.shift_cells(&s).unwrap();
    assert_eq!((m.cells, m.lands), (4, 4));
    d.s.undo().unwrap();
    assert!(d.s.build().unwrap() == before, "отмена вернула файл до байта");
    (s.by, s.z) = ((0, 0), 0.0);
    assert!(d.s.shift_cells(&s).is_err() || d.s.build().unwrap() == before);

    for (what, r) in [("ячейки", d.s.cell_faults(Scope::Mine)), ("навмеши", d.s.nav_audit(Scope::Mine)), ("вода", d.s.water_faults(Scope::Mine))] { println!("ОТЧЁТ {what}: {}", r.lines.len()); for l in r.lines.iter().take(3) { println!("ЗАМЕЧАНИЕ   {}", l.cells.join(" | ")) } }
    let d = d.ship(&shop);
    // Перечитанный мод: метка карты с именем, список локации с сундуком лагеря, дверь туда и обратно.
    let isle = d.k("SaltIsleWorld");
    let camp = d.s.grid_cell(isle, (0, 0)).unwrap();
    assert!(d.s.placed_in(camp).len() > 3 && d.s.home_cell(isle).is_some_and(|c| d.s.placed_in(c).iter().any(|p| p.map.is_some())));
    assert!(fk_core::tree::find(&d.s.decode_winner(d.k("SaltIsleLocation")).unwrap().1.nodes, "MasterSpecialReferences[0].Ref").is_some());
}
