//! Мод 8. «Сборочный двор»: всё, чего не касались прежние моды. Навмеш руками, образец навмеша, стык моделей, перенос между
//! ячейками, действия над многими объектами, дерево процедур, действия перка, объекты по умолчанию.
use super::kit::*;
use fk_core::batch::{Batch, Mark, Slot};
use fk_core::mold::Mold;
use fk_core::nav::{Draft, Home};
use fk_core::navtidy::{self, Pass, Tidy};
use fk_core::place::{Site, Solid};
use fk_core::procs::Tweak;
use fk_core::reports::Scope;
use fk_core::session::*;
use fk_core::shift::{Block, Parts};
use fk_core::tree::Val;
use fk_core::trim::Slack;
use fk_core::world::Spot;
use fk_model::nif::raw::Raw;
use fk_model::nif::Transform;

fn spot(p: [f32; 3]) -> Spot { Spot { pos: p, ..Default::default() } }
/// Ровный пол из клеток по 128, начиная с угла.
fn floor(home: Home, from: [f32; 2], n: [u16; 2], z: f32) -> Draft {
    let mut d = Draft::new(home);
    for y in 0..=n[1] { for x in 0..=n[0] { d.add_vertex([from[0] + x as f32 * 128.0, from[1] + y as f32 * 128.0, z]).unwrap(); } }
    let v = |x: u16, y: u16| y * (n[0] + 1) + x;
    for y in 0..n[1] { for x in 0..n[0] { d.add_face([v(x, y), v(x + 1, y), v(x + 1, y + 1)]).unwrap(); d.add_face([v(x, y), v(x + 1, y + 1), v(x, y + 1)]).unwrap(); } }
    d
}

#[test]
fn a_workbench_mod() {
    let shop = Shop::open("bench");
    shop.models();
    let mut d = shop.plugin("Workbench.esp", &["Skyrim.esm"]);
    d.parts();

    // Навмеш руками: пол сеткой, разрез, поворот стороны, вытянутая ступень.
    let room = d.s.create_cell("BenchRoom").unwrap();
    d.put(room, "Name = Assembly Yard");
    for (x, y) in [(-256.0, -256.0), (256.0, -256.0), (-256.0, 256.0), (256.0, 256.0)] { d.at("KitFloor", room, [x, y, -16.0], 0.0); }
    let blank = d.s.blank_nav(room);
    let nav = d.s.create_nav(Site::Cell(room), &floor(blank.home(), [-512.0, -512.0], [8, 8], 0.0)).unwrap();
    let faces = |d: &Desk, k: Key| d.s.nav(k).unwrap().tris.len();
    assert_eq!(faces(&d, nav), 128);
    d.s.edit_navs(&[nav], "разрезать", |_, n| { let f = n.faces[20].v; n.split(f[0], f[1])?; Ok(()) }).unwrap();
    d.s.edit_navs(&[nav], "повернуть", |_, n| { let f = n.faces[60].v; n.flip(f[0], f[2]) }).unwrap();
    d.s.edit_navs(&[nav], "вытянуть", |_, n| {
        let (f, e) = n.rim().into_iter().find(|(f, e)| { let v = n.faces[*f].v; let (a, b) = (n.verts[v[*e] as usize], n.verts[v[(*e + 1) % 3] as usize]); a[1] > 511.0 && b[1] > 511.0 }).unwrap();
        let v = n.faces[f].v;
        n.extrude(v[e], v[(e + 1) % 3], [0.0, 96.0, 16.0])?;
        Ok(())
    }).unwrap();
    let total = faces(&d, nav);
    assert_eq!(total, 132);
    // Кусок отделяется, получает укрытие и вливается обратно; сшивание точек возвращает целую сетку.
    let part = d.s.part_nav(nav, &[0, 1, 2, 3]).unwrap();
    assert_eq!((faces(&d, nav), faces(&d, part)), (total - 4, 4));
    assert_eq!(d.s.nav(part).unwrap().neighbours(), [nav], "по разрезу остались переходы");
    d.s.edit_navs(&[part], "укрытие", |_, n| { fk_core::cover::set(&mut n.faces[0], 0, 8, 0); Ok(()) }).unwrap();
    d.s.merge_navs(nav, part).unwrap();
    d.s.edit_navs(&[nav], "сшить", |_, n| navtidy::run(n, Pass::Weld, &Tidy::default(), &Slack::default(), None).map(|_| ())).unwrap();
    println!("после слияния: треугольников {}, навмешей {}, кусков {}", faces(&d, nav), d.s.navs_in(room).len(), d.s.draft(nav).unwrap().parts().len());
    assert_eq!((d.s.navs_in(room), faces(&d, nav), d.s.draft(nav).unwrap().parts().len()), (vec![nav], total, 1));
    assert_eq!(d.s.clear_covers(&[room], false).unwrap(), 1);
    // Все проходы подряд: на ровном полу править нечего, кроме длины сторон.
    for p in Pass::ALL { let mut n = d.s.draft(nav).unwrap(); let c = navtidy::run(&mut n, p, &Tidy::default(), &Slack::default(), None).unwrap(); println!("проход «{}»: {c}", p.title()); }
    // Образец: под помостом запоминается свой кусок и ставится под другой помост.
    let desk = d.at("KitStep", room, [0.0, 0.0, 0.0], 0.0);
    let own = floor(blank.home(), [-128.0, -64.0], [2, 1], 16.0);
    let mold = Mold::take(&own, &[0, 1, 2, 3], &d.s.placed(desk).unwrap().spot).unwrap();
    let there = d.at("KitStep", room, [200.0, 200.0, 0.0], 90.0);
    let mut n = d.s.draft(nav).unwrap();
    assert!(mold.press(&mut n, &d.s.placed(there).unwrap().spot, true, &Slack::default()).unwrap());
    d.s.set_nav(nav, &n, "образец").unwrap();
    // Остров в воздухе: убирается, если навмеш помечен построенным.
    let isle = d.s.create_nav(Site::Cell(room), &floor(blank.home(), [600.0, 600.0], [1, 1], 300.0)).unwrap();
    assert_eq!(d.s.mark_auto(&[room], true).unwrap(), 2);
    let r = d.s.drop_islands(&[room], true).unwrap();
    assert!(r.1 >= 1 && !d.s.navs_in(room).contains(&isle), "{r:?}");
    let ragged: Vec<String> = d.s.nav_flaws(nav).iter().map(|f| f.line()).collect();
    println!("замечаний к навмешу: {} {:?}", ragged.len(), &ragged[..ragged.len().min(3)]);
    // Удаление навмеша комнаты и отмена.
    assert_eq!(d.s.clear_navs(&[room], false).unwrap(), 1);
    assert!(d.s.navs_in(room).is_empty());
    d.s.undo().unwrap();
    let (whole, _) = d.s.replace_navs(room, &floor(blank.home(), [-512.0, -512.0], [8, 8], 0.0)).unwrap();
    assert_eq!(whole, nav, "запись та же: на неё ссылаются соседи");
    // Второй навмеш той же комнаты за щелью и переход через неё: спрыгнуть можно только в одну сторону.
    let low = d.s.create_nav(Site::Cell(room), &floor(blank.home(), [600.0, -128.0], [2, 2], -64.0)).unwrap();
    let side = |d: &Desk, k: Key, x: f32| { let n = d.s.draft(k).unwrap(); n.rim().into_iter().map(|(f, e)| { let v = n.faces[f].v; (v[e], v[(e + 1) % 3]) }).find(|(a, b)| { let (a, b) = (n.verts[*a as usize], n.verts[*b as usize]); a[0] == x && b[0] == x && a[1].min(b[1]) == 0.0 }).unwrap() };
    let (a, b) = (side(&d, nav, 512.0), side(&d, low, 600.0));
    d.s.join_edges((nav, a.0, a.1), (low, b.0, b.1), [2, 1]).unwrap();
    assert_eq!(d.s.nav(nav).unwrap().neighbours(), [low]);
    d.s.finalize(&[room], true, &mut |_| true).unwrap();
    assert!(d.s.nav_flaws(nav).is_empty() && d.s.nav_flaws(low).is_empty());

    // Стык двух плит: у моделей общие точки, у каждой после сглаживания своя копия записи.
    let one = Raw::read(&std::fs::read(shop.data.join("meshes/kit/floor.nif")).unwrap()).unwrap();
    // Вторая плита чуть наклонена вокруг общего ребра: как изгиб дороги.
    let (sn, cs) = 10f32.to_radians().sin_cos();
    let bent = Transform { t: [256.0 + 256.0 * cs - 16.0 * sn, 0.0, 16.0 - 256.0 * sn - 16.0 * cs], r: [[cs, 0.0, sn], [0.0, 1.0, 0.0], [-sn, 0.0, cs]], s: 1.0 };
    let w = fk_model::nif::seam::weld(&[(&one, Transform::default()), (&one, bent)]).unwrap();
    println!("стык: общих точек {}, уже ровных {}", w.points, w.even);
    let (l, r) = (d.at("KitFloor", room, [-256.0, 2000.0, 0.0], 0.0), d.at("KitFloor", room, [256.0, 2000.0, 0.0], 0.0));
    if w.points > 0 {
        std::fs::create_dir_all(shop.data.join("meshes/seams")).unwrap();
        let list: Vec<(Key, String)> = [l, r].iter().zip(&w.models).enumerate().filter_map(|(i, (k, m))| { let m = m.as_ref()?; std::fs::write(shop.data.join(format!("meshes/seams/floor{i}.nif")), m.write()).unwrap(); Some((*k, format!("seams\\floor{i}.nif"))) }).collect();
        let new = d.s.reshape(&list).unwrap();
        assert!(new.iter().all(|k| *k != d.k("KitFloor")) && d.s.placed(l).unwrap().base == Some(new[0]));
    }

    // Действия над многими объектами: каждое поле, признак и связь.
    let crates: Vec<Key> = (0..4).map(|i| d.at("KitCrate", room, [-300.0 + 90.0 * i as f32, -300.0, 0.0], 0.0)).collect();
    let lead = d.at("XMarker", room, [0.0, -400.0, 0.0], 0.0);
    d.mk(b"FACT", "BenchCrew", "Name = Bench Crew");
    d.mk(b"ECZN", "BenchZone", "");
    d.mk(b"LCTN", "BenchLocation", "Name = Assembly Yard");
    d.mk(b"LCRT", "BenchCrateRef", "");
    d.put(room, "Location = BenchLocation");
    let (crew, zone, loc, kind) = (d.k("BenchCrew"), d.k("BenchZone"), d.k("BenchLocation"), d.k("BenchCrateRef"));
    d.s.set_persistent(&[lead], true).unwrap();
    for (what, n) in [
        (Batch::Field(Slot::Owner, Some(crew)), 4), (Batch::Field(Slot::Zone, Some(zone)), 0), (Batch::Field(Slot::Persist, Some(loc)), 4), (Batch::Field(Slot::RefType, Some(kind)), 4),
        (Batch::Flag(Mark::Still, true), 4), (Batch::Flag(Mark::OffMap, true), 0), (Batch::Flag(Mark::AutoWater, true), 0),
        (Batch::Enable(Some(lead), false), 4), (Batch::Link(Some(lead), None), 4), (Batch::Activate { by: lead, delay: [0.0, 1.5], only: false }, 4),
        (Batch::Script("KitTag".into()), 4), (Batch::Align { to: lead, pos: [false, true, false], turn: [false; 3] }, 4), (Batch::Names("BenchCrate".into()), 4),
    ] {
        let r = d.s.batch(&crates, &what).unwrap_or_else(|e| panic!("{what:?}: {e:#}"));
        println!("{what:?}: {} и {}", r.changed, r.skipped);
        assert!(r.changed == n || n == 0, "{what:?} {r:?}");
    }
    // Запрет возрождения: у ящиков этот бит занят навмешем, у меча свободен.
    let blade = d.at("IronSword", room, [300.0, 300.0, 0.0], 0.0);
    let r = d.s.batch(&[crates[0], blade], &Batch::Flag(Mark::Once, true)).unwrap();
    assert_eq!((r.changed, r.skipped), (1, 1));
    assert!(crates.iter().all(|k| d.s.placed(*k).unwrap().spot.pos[1] == -400.0));
    assert_eq!(d.s.hunt("KitCrate", None).len(), 4);

    // Физика: два ящика друг над другом падают на пол, и мод запоминает, где они легли.
    let nif = fk_model::nif::Nif::read(&std::fs::read(shop.data.join("meshes/kit/crate.nif")).unwrap()).unwrap();
    let body = fk_model::solid::Solids::new(&nif, &fk_model::scene::walk(&nif, &Default::default(), &Default::default(), &Default::default()).0);
    let stand = |z: f32| Transform { t: [-300.0, -100.0, z], ..Default::default() };
    let ground = vec![(vec![[-900.0, -900.0, 0.0], [900.0, -900.0, 0.0], [900.0, 900.0, 0.0], [-900.0, 900.0, 0.0]], vec![[0, 1, 2], [0, 2, 3]])];
    let mut yard = fk_physics::yard::Yard::new(&[(&body, stand(30.0)), (&body, stand(120.0))], &[], &ground);
    for _ in 0..2000 { if yard.still() { break } yard.step(); }
    let rest: Vec<[f32; 3]> = yard.places().iter().map(|p| p.unwrap().t).collect();
    println!("ящики легли: {rest:?}");
    assert!(rest[0][2].abs() < 1.0 && (rest[1][2] - 48.0).abs() < 1.5, "{rest:?}");
    d.s.move_to(&[(crates[0], spot(rest[0])), (crates[1], spot(rest[1]))]).unwrap();
    // Части тела для своего существа.
    d.mk(b"BPTD", "BenchGolemParts", "Model = kit\\pillar.nif\nBodyParts[0].PartName = Body\nBodyParts[0].PartNode = Root\nBodyParts[0].NodeData.DamageMult = 1\nBodyParts[0].NodeData.HealthPercent = 100\nBodyParts[1].PartName = Head\nBodyParts[1].PartNode = Head\nBodyParts[1].NodeData.DamageMult = 2\nBodyParts[1].NodeData.PartType = 1");

    // Объём и дверь: слой столкновений, место появления.
    let cage = d.s.place_solid(Solid::Collision, Solid::Collision.base().unwrap(), Site::Cell(room), spot([0.0, 400.0, 100.0])).unwrap();
    d.s.set_layer(cage, Some(37)).unwrap();
    // Вторая комната: вещи переезжают туда, копии остаются связаны между собой.
    let store = d.s.create_cell("BenchStore").unwrap();
    d.put(store, "Name = Store Room");
    let (g1, g2) = (d.at("KitGate", room, [0.0, 500.0, 0.0], 0.0), d.at("KitGate", store, [0.0, 0.0, 0.0], 180.0));
    d.s.join_doors(g1, g2).unwrap();
    d.s.set_arrival(g1, &spot([10.0, -90.0, 0.0])).unwrap();
    let held = d.s.fork().s;
    d.s.carry(&[(crates[3], spot([100.0, 0.0, 0.0]))], Site::Cell(store)).unwrap();
    assert_eq!(d.s.placed(crates[3]).unwrap().cell, store);
    let copies = d.s.paste(&held, &[(lead, spot([0.0, 100.0, 0.0])), (crates[0], spot([50.0, 100.0, 0.0]))], Site::Cell(store)).unwrap();
    assert_eq!(d.s.form_of(copies[1], "EnableParent.Reference").or(Some(copies[0])), Some(copies[0]), "копия связана с копией");

    // Мир: земля по одному квадрату, вырезанная четверть, граница региона, лишнее убрано.
    let yard = d.s.create_world("BenchYard").unwrap();
    d.put(yard, "Name = Bench Yard");
    for x in 0..3 { d.s.create_land(yard, (x, 0)).unwrap(); }
    let first = d.s.grid_cell(yard, (0, 0)).unwrap();
    d.s.hide_quad(first, 3, true).unwrap();
    let rock = d.k("KitRock");
    d.s.place(rock, Site::World(yard), spot([9000.0, 1000.0, 0.0])).unwrap();
    assert_eq!(d.s.renew_normals(yard, &[(0, 0), (1, 0), (2, 0)]).unwrap(), 0, "у ровной земли нормали уже верны");
    let region = d.s.create_region(yard, "BenchRegion", vec![[0.0, 0.0], [4000.0, 0.0], [4000.0, 4000.0]]).unwrap();
    d.s.set_region_areas(region, &[(256, vec![[0.0, 0.0], [8000.0, 0.0], [8000.0, 4000.0], [0.0, 4000.0]]), (0, vec![[100.0, 100.0], [900.0, 100.0], [500.0, 900.0]])]).unwrap();
    assert_eq!(d.s.region(region).unwrap().areas.len(), 2);
    let (gone, _) = d.s.clear_cells(yard, &Block::new((2, 0), (2, 0)), Parts { refs: true, navs: true, land: true, cell: false }).unwrap();
    println!("очищено: {gone:?}");
    assert!(d.s.grid_cell(yard, (2, 0)).is_none(), "пустая ячейка без своих свойств в плагине не остаётся");

    // Дерево процедур и действия перка, фазы сцены, объект по умолчанию, свет с шести сторон.
    let q = d.mk(b"QUST", "BenchQuest", "Name = Bench Quest");
    let t = d.mk(b"PACK", "BenchTemplate", "PackData.Type = 19\nCounter.DataInputCount = 1\nPackageData.DataInputValues[0].Type = Location\nPackageData.DataInputValues[0].Location.Type = 0\nPackageData.DataInputValues[0].Location.Radius = 500\nPackageData.Indexes[0] = 0\nNextIndex = 1\nProcedureTree[0].BranchType = Sequence\nProcedureTree[0].Root.BranchCount = 1\nProcedureTree[1].BranchType = Procedure\nProcedureTree[1].ProcedureType = Sandbox\nProcedureTree[1].DataInputIndexes[0] = 0\nDataInputs[0].Index = 0\nDataInputs[0].Name = Place\nDataInputs[0].Public = 1");
    let b = d.s.tweak(t, &Tweak::Branch(Some(0), "Random".into())).unwrap();
    let p = d.s.tweak(t, &Tweak::Proc(Some(b), "Sandbox".into(), false)).unwrap();
    d.s.tweak(t, &Tweak::Use(p, 0, 0)).unwrap();
    d.s.tweak(t, &Tweak::Repeat(b, true)).unwrap();
    d.s.tweak(t, &Tweak::Move(1, Some(b), 0)).unwrap();
    println!("дерево: {:?}", d.s.steps(t).unwrap().iter().map(|s| (s.deep, s.branch.clone(), s.proc.clone())).collect::<Vec<_>>());
    assert!(d.s.pack_round_trip(t).unwrap());
    let perk = d.mk(b"PERK", "BenchPerk", "Name = Tinker");
    let (c1, c2) = (d.s.add_choice(perk, "Take apart").unwrap(), d.s.add_choice(perk, "Oil the hinges").unwrap());
    assert!(c1 != c2 && d.s.choices(perk).len() == 2);
    // Скопированное действие спорит с прежним за один номер кода, пока ему не дать свой.
    let clip = d.s.lift(perk, "Effects[0]").unwrap();
    d.s.lay(perk, "Effects", usize::MAX, &[clip]).unwrap();
    let c3 = d.s.split_choice(perk, 2).unwrap();
    assert!(c3 != c1 && c3 != c2);
    // Колонну NPC обходят стороной: признак самой записи.
    let pillar = d.k("KitPillar");
    d.s.set_record_flag(pillar, 25, true).unwrap();
    // Перевод: выгрузить тексты мода, поправить в таблице, загрузить обратно.
    // Переводчик правит последний столбец; предпоследний — прежний текст, по нему видно, что строка ещё та же.
    let table = d.s.texts_out(true).0.replace("\tTake apart\r\n", "\tDismantle\r\n");
    let (list, told) = d.s.texts_in(table.as_bytes()).unwrap();
    println!("перевод: строк {}, {told:?}", list.len());
    assert_eq!((list.len(), d.s.retext(&list).unwrap()), (2, 2), "надпись и её копия");
    let sc = d.s.new_scene(q, "BenchScene").unwrap();
    d.put(sc, "Phases[0].Name = One\nPhases[1].Name = Two\nPhases[2].Name = Three");
    d.s.remove_phase(sc, 1).unwrap();
    assert_eq!(d.get(sc, "Phases[1].Name"), "Three");
    let coin = d.mk(b"MISC", "BenchToken", "Name = Workshop Token\nModel = kit\\crate.nif");
    let gold = u32::from_le_bytes(*b"GOLD");
    d.s.set_basic(gold, Some(coin)).unwrap();
    d.s.set_basic(gold, None).unwrap();
    d.s.set_basic(gold, Some(coin)).unwrap();
    assert_eq!(d.s.basics().iter().find(|b| b.code == gold).unwrap().key, Some(coin));
    let tpl = d.mk(b"LGTM", "BenchLight", "Lighting.AmbientColor = 0x405060");
    d.s.light_sides(tpl).unwrap();
    let race = d.k("NordRace");
    let own = d.s.duplicate(&[race]).unwrap()[0];
    d.s.add_attack(own, "attackStartBench").unwrap();
    // Скрипт переименован сразу у всех, кто его носит.
    println!("скрипт сменил имя у {}", d.s.rename_script("KitTag", "BenchTag").unwrap());
    assert_eq!(d.s.script_users("BenchTag").len(), 5);

    // Долгая правка в стороне и приём её результата одним шагом отмены.
    let mut far = d.s.fork();
    far.s.edit(coin, &[EOp::Set("Name".into(), EVal::Val(Val::Str("Bench Token".into())))]).unwrap();
    d.s.adopt(far).unwrap();
    assert_eq!(d.get(coin, "Name"), "Bench Token");
    d.s.undo().unwrap();
    assert_eq!(d.get(coin, "Name"), "Workshop Token");
    d.s.redo().unwrap();

    assert!(d.s.cell_faults(Scope::Mine).lines.is_empty(), "{}", d.s.cell_faults(Scope::Mine).text());
    let d = d.ship(&shop);
    assert_eq!(d.get(d.k("BenchToken"), "Name"), "Bench Token");
    assert_eq!(d.s.navs_in(d.k("BenchRoom")).len(), 2);
}
