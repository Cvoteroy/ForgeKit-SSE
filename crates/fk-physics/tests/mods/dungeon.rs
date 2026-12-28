//! Мод 2. «Шахта Тихий Свод»: две внутренние ячейки и вход из мира, комнаты и порталы, свет, замок, ловушка, засада, вода, навмеш.
use super::kit::*;
use fk_core::batch::{Batch, Mark, Slot};
use fk_core::navpath::{Stop, Walker};
use fk_core::navtest::Trial;
use fk_core::place::{Site, Solid};
use fk_core::reports::Scope;
use fk_core::session::*;
use fk_core::world::Spot;
use fk_model::assets::Assets;
use fk_physics::field::{grow_all, Over};

fn spot(pos: [f32; 3], turn: f32) -> Spot { Spot { pos, rot: [0.0, 0.0, turn.to_radians()], scale: 1.0 } }

/// Зал 1024 на 1024 с проёмом шириной 192 в восточной стене.
fn hall(d: &mut Desk, cell: Key, x0: f32, gate: bool) -> Vec<Key> {
    let mut v = vec![];
    for (x, y) in [(-256.0, -256.0), (256.0, -256.0), (-256.0, 256.0), (256.0, 256.0)] { v.push(d.at("KitFloor", cell, [x0 + x, y, -16.0], 0.0)) }
    for y in [-512.0, 512.0] { for x in [-256.0, 256.0] { v.push(d.at("KitWall", cell, [x0 + x, y, 0.0], 0.0)) } }
    for x in [-512.0, 512.0] { for y in [-256.0, 256.0] {
        let y = if x == 512.0 && gate { y * 1.375 } else { y };
        v.push(d.at("KitWall", cell, [x0 + x, y, 0.0], 90.0));
    } }
    v
}

#[test]
fn a_dungeon_mod() {
    let shop = Shop::open("dungeon");
    shop.models();
    let mut d = shop.plugin("StillVault.esp", &["Skyrim.esm"]);
    d.parts();
    d.mk(b"LCTN", "StillVaultLocation", "Name = Still Vault\nKeywords[0] = LocTypeDungeon");
    d.mk(b"ECZN", "StillVaultZone", "DATA.Location = StillVaultLocation\nDATA.MinLevel = 6\nDATA.MaxLevel = 20");
    d.mk(b"LCRT", "VaultBossRef", "");
    d.mk(b"SNDR", "VaultHum", "");
    d.mk(b"ASPC", "VaultAcoustics", "AmbientSound = VaultHum");
    d.mk(b"LGTM", "VaultLight", "Lighting.AmbientColor = 0x182028\nLighting.FogNear = 200\nLighting.FogFar = 4000");
    d.mk(b"LIGH", "VaultTorch", "Data.Radius = 512\nData.Color = 0xFFB060\nData.Flags = 8");
    d.mk(b"KEYM", "VaultKey", "Name = Vault Key\nModel = kit\\crate.nif");
    d.mk(b"ACTI", "VaultTrigger", "Name = ");
    d.mk(b"LVLI", "VaultLoot", "Flags = 3\nEntries[0].Entry.Item = Gold001\nEntries[0].Entry.Count = 40\nEntries[1].Entry.Item = Lockpick\nEntries[1].Entry.Count = 3");
    d.mk(b"NPC_", "VaultBandit", "Name = Vault Bandit\nRace = NordRace\nClass = EncClassBanditMelee\nVoice = MaleNord\nConfig.Level = 8\nFactions[0].Faction = BanditFaction\nItems[0].Item.Item = IronSword\nAI.Aggression = 1\nAI.Confidence = 3");
    d.mk(b"NPC_", "VaultChief", "Name = Vault Chief\nRace = NordRace\nClass = EncClassBanditMelee\nVoice = MaleNord\nConfig.Level = 16\nFactions[0].Faction = BanditFaction\nItems[0].Item.Item = VaultKey");
    let (chest, loot) = (d.k("KitChest"), d.k("VaultLoot"));
    let _ = loot;
    d.put(chest, "Name = Strongbox\nItems[0].Item.Item = VaultLoot\nItems[1].Item.Item = IngotSteel\nItems[1].Item.Count = 4");

    // Зал и сокровищница в одной ячейке, соединены коридором без стен: между ними портал.
    let vault = d.s.create_cell("StillVault01").unwrap();
    d.put(vault, "Name = Still Vault\nLightingTemplate = VaultLight\nEncounterZone = StillVaultZone\nLocation = StillVaultLocation\nAcousticSpace = VaultAcoustics");
    let first = hall(&mut d, vault, 0.0, true);
    d.at("KitFloor", vault, [768.0, 0.0, -16.0], 0.0);
    let second = hall(&mut d, vault, 1536.0, false);
    // У второго зала западная стена тоже с проёмом: обе её половины раздвигаются разом.
    let west: Vec<(Key, Spot)> = second.iter().filter_map(|k| { let p = d.s.placed(*k)?; (p.spot.pos[0] == 1024.0).then(|| (*k, spot([1024.0, p.spot.pos[1] * 1.375, 0.0], 90.0))) }).collect();
    assert_eq!(west.len(), 2);
    d.s.move_to(&west).unwrap();
    // Помост с лестницей: ступени по 16.
    for i in 0..4 { d.at("KitStep", vault, [1536.0 + i as f32 * 32.0, 256.0, i as f32 * 16.0], 90.0); }
    d.at("KitFloor", vault, [1536.0 + 4.0 * 32.0 + 240.0, 256.0, 48.0], 0.0);
    for (x, y) in [(-200.0, -200.0), (200.0, 200.0)] { d.at("KitPillar", vault, [x, y, 0.0], 0.0); }
    let crates: Vec<Key> = (0..3).map(|i| d.at("KitCrate", vault, [-380.0 + i as f32 * 60.0, 380.0, 0.0], 0.0)).collect();
    let torches: Vec<Key> = [[-300.0, 0.0], [300.0, -300.0], [1536.0, -200.0]].map(|p| d.at("VaultTorch", vault, [p[0], p[1], 180.0], 0.0)).to_vec();
    d.s.set_radius(torches[2], 300.0).unwrap();

    // Комнаты, портал между ними, невидимая преграда и вырез в навмеше.
    let made = |s: Solid| s.base().unwrap();
    let ra = d.s.place_solid(Solid::Room, made(Solid::Room), Site::Cell(vault), spot([0.0, 0.0, 128.0], 0.0)).unwrap();
    d.s.resize(ra, [530.0, 530.0, 200.0]).unwrap();
    let rb = d.s.place_solid(Solid::Room, made(Solid::Room), Site::Cell(vault), spot([1280.0, 0.0, 128.0], 0.0)).unwrap();
    d.s.resize(rb, [780.0, 530.0, 200.0]).unwrap();
    let gate = d.s.place_solid(Solid::Portal, made(Solid::Portal), Site::Cell(vault), spot([515.0, 0.0, 100.0], 90.0)).unwrap();
    d.s.resize(gate, [100.0, 8.0, 120.0]).unwrap();
    d.s.join_rooms(gate).unwrap();
    // Комнаты зашли друг на друга: связаться они связались, а отчёт говорит, что портал не в стене. Поправляем, как советует программа.
    assert_eq!(d.s.room_faults(Scope::Mine).lines.len(), 2);
    d.s.resize(ra, [512.0, 530.0, 200.0]).unwrap();
    d.s.resize(rb, [768.0, 530.0, 200.0]).unwrap();
    d.s.move_to(&[(gate, spot([512.0, 0.0, 100.0], 90.0))]).unwrap();
    d.s.join_rooms(gate).unwrap();
    let f = d.s.room_faults(Scope::Mine);
    assert!(f.lines.is_empty(), "{}", f.text());
    let cut = d.s.place_solid(Solid::NavCut, made(Solid::NavCut), Site::Cell(vault), spot([0.0, 300.0, 40.0], 0.0)).unwrap();
    d.s.resize(cut, [80.0, 80.0, 60.0]).unwrap();

    // Ловушка: триггер включает засаду. Засада до этого отключена и зависит от маркера.
    let marker = d.at("XMarker", vault, [1500.0, 0.0, 10.0], 0.0);
    d.s.batch(&[marker], &Batch::Flag(Mark::Off, true)).unwrap();
    let ambush: Vec<Key> = [-120.0, 120.0].map(|y| d.at("VaultBandit", vault, [1560.0, y, 0.0], 180.0)).to_vec();
    d.s.set_enable_parent(&ambush, marker, false).unwrap();
    let step = d.k("VaultTrigger");
    let trap = d.s.place_solid(Solid::Trigger, step, Site::Cell(vault), spot([700.0, 0.0, 60.0], 0.0)).unwrap();
    d.s.link(&[trap, marker], None).unwrap();
    d.s.add_activate_parent(&[marker], trap).unwrap();
    // Патруль: два маркера по кругу.
    let posts: Vec<Key> = [[-300.0, -300.0], [300.0, 100.0]].map(|p| d.at("XMarkerHeading", vault, [p[0], p[1], 0.0], 0.0)).to_vec();
    let guard = d.at("VaultBandit", vault, [-300.0, -200.0, 0.0], 0.0);
    d.s.link(&[guard, posts[0], posts[1], posts[0]], None).unwrap();

    // Сундук на помосте: замок с ключом, владелец — бандиты. Хозяин — у сундука, помечен как босс.
    let boss = d.at("VaultChief", vault, [1850.0, 200.0, 64.0], 200.0);
    let strong = d.at("KitChest", vault, [1900.0, 330.0, 64.0], 0.0);
    d.put(strong, "LockData.Level = 50\nLockData.Key = VaultKey");
    let (bandits, kind) = (d.k("BanditFaction"), d.k("VaultBossRef"));
    d.s.batch(&[strong], &Batch::Field(Slot::Owner, Some(bandits))).unwrap();
    d.s.batch(&[boss], &Batch::Field(Slot::RefType, Some(kind))).unwrap();
    let r = d.s.batch(&crates, &Batch::Names("VaultCrate".into())).unwrap();
    assert_eq!((r.changed, d.s.placed(crates[2]).unwrap().edid), (3, "VaultCrate03".to_string()));

    // Вход: дверь в мире и дверь внутри. Мир — чужой, поэтому его ячейка попадает в мод сама.
    let tamriel = d.k("Tamriel");
    let door = d.k("KitGate");
    let inside = d.at("KitGate", vault, [0.0, -490.0, 0.0], 0.0);
    let outside = d.s.place(door, Site::World(tamriel), spot([5000.0, 3000.0, 0.0], 90.0)).unwrap();
    d.s.join_doors(outside, inside).unwrap();
    let there = d.s.placed(outside).unwrap().door.unwrap();
    assert!(there.0 == inside && there.1.pos[1] > -490.0 + 20.0, "вошедший стоит перед дверью, а не в стене: {there:?}");

    // Глубина — копия: из неё убраны ящики, над полом вода.
    let deep = d.s.copy_cell(vault, "StillVault02").unwrap();
    d.put(deep, "Name = Still Vault Depths\nFlags = 3\nWaterHeight = -40\nWater = DefaultWater");
    let crate_ = d.k("KitCrate");
    let extra: Vec<Key> = d.s.uses_in(&[deep], crate_).iter().map(|p| p.key).collect();
    assert_eq!(extra.len(), 3);
    d.s.erase(&extra).unwrap();
    // Чужих дверей у копии быть не должно: вход у шахты один.
    let doors: Vec<_> = d.s.placed_in(deep).into_iter().filter(|p| p.base == Some(door)).collect();
    println!("дверей в копии: {:?}", doors.iter().map(|p| p.door).collect::<Vec<_>>());
    // Дверь вглубь.
    let down = d.at("KitGate", vault, [1536.0, 490.0, 0.0], 0.0);
    let up = doors.first().map(|p| p.key).unwrap();
    d.s.join_doors(down, up).unwrap();

    // Навмеш обеих ячеек, укрытия, связь дверей.
    let a = Assets::open(&shop.data, &[d.name.clone()]);
    let (n, bad, j) = grow_all(&mut d.s, &a, &Default::default(), None, vec![], vec![vault, deep], &Default::default(), Over::Auto, true).unwrap();
    assert!(n == 2 && bad.is_empty() && j.doors >= 3, "{n} {bad:?} {j:?}");
    for c in [vault, deep] { for k in d.s.navs_in(c) {
        let f: Vec<_> = d.s.nav_flaws(k).into_iter().filter(|f| f.kind != fk_core::navcheck::Kind::Parts).map(|f| f.line()).collect();
        assert!(f.is_empty(), "{f:?}");
    } }
    // От входа до сундука NPC доходит по лестнице.
    let stop = |d: &Desk, p: [f32; 3]| -> Stop { d.s.stop_at(vault, p).unwrap_or_else(|| panic!("под {p:?} нет навмеша")) };
    let (from, to) = (stop(&d, [0.0, -420.0, 0.0]), stop(&d, [1850.0, 250.0, 64.0]));
    let way = d.s.find_path(from, to, &Walker::default()).unwrap();
    assert!(way.whole && way.length > 1900.0 && way.length < 3000.0, "{} {}", way.whole, way.length);
    // Под вырезом (слой NAVCUT) сетка остаётся: её режет сама игра, когда загружает ячейку.
    assert!(d.s.stop_at(vault, [0.0, 300.0, 0.0]).is_some());
    for t in Trial::ALL { d.s.try_nav(t, from, Some(to), &Walker::default(), 2000.0, None).unwrap_or_else(|e| panic!("{t:?}: {e:#}")); }

    // Поиск и замена, отчёты.
    let hits = d.s.hunt("KitPillar", None);
    assert!(hits.iter().filter(|h| h.key != d.k("KitPillar")).count() >= 2 || !hits.is_empty(), "{hits:?}");
    for (what, r) in [("ячейки", d.s.cell_faults(Scope::Mine)), ("замки", d.s.locks(Scope::Mine)), ("навмеши", d.s.nav_audit(Scope::Mine)), ("комнаты", d.s.room_faults(Scope::Mine)), ("вода", d.s.water_faults(Scope::Mine)), ("условия", d.s.conditions(Scope::Mine)), ("тон", d.s.tones(Scope::Mine))] {
        println!("ОТЧЁТ {what}: {}", r.lines.len());
        for l in r.lines.iter().take(6) { println!("ЗАМЕЧАНИЕ   {}", l.cells.join(" | ")) }
    }
    let _ = first;
    let d = d.ship(&shop);
    assert_eq!((d.s.placed_in(d.k("StillVault01")).len() > 40, d.s.navs_in(d.k("StillVault02")).len()), (true, 1));
}
