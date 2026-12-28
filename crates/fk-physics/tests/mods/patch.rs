//! Мод 7. Правка чужих модов: спор двух авторов за одну запись, перестановка и отключение чужих вещей, перевод в лёгкий плагин и мастер-файл.
use super::kit::*;
use fk_core::batch::{Batch, Mark};
use fk_core::place::Site;
use fk_core::reports::Scope;
use fk_core::session::*;
use fk_core::tree::Val;
use fk_core::world::Spot;
use fk_model::assets::Assets;
use fk_physics::field::{grow_all, Over};

fn spot(x: f32, y: f32) -> Spot { Spot { pos: [x, y, 0.0], ..Default::default() } }

#[test]
fn a_patch_mod() {
    let shop = Shop::open("patch");
    shop.models();
    // Первый автор: таверна с вещами, меч и список добычи.
    let mut a = shop.plugin("Tavern.esp", &["Skyrim.esm"]);
    a.parts();
    let inn = a.s.create_cell("OldTavern").unwrap();
    a.put(inn, "Name = Old Tavern");
    for (x, y) in [(-256.0, -256.0), (256.0, -256.0), (-256.0, 256.0), (256.0, 256.0)] { a.at("KitFloor", inn, [x, y, -16.0], 0.0); }
    for i in 0..4 { a.at("KitCrate", inn, [-300.0 + 80.0 * i as f32, 300.0, 0.0], 0.0); }
    let pillar = a.at("KitPillar", inn, [0.0, 0.0, 0.0], 0.0);
    let _ = pillar;
    a.mk(b"WEAP", "TavernBlade", "Name = Tavern Blade\nGame.Damage = 9\nGame.Value = 40\nData.Speed = 1");
    a.mk(b"LVLI", "TavernLoot", "Entries[0].Entry.Item = Gold001");
    a.mk(b"NPC_", "TavernKeeper", "Name = Keeper\nRace = NordRace\nClass = EncClassBanditMelee\nVoice = MaleNord\nItems[0].Item.Item = TavernBlade");
    let keeper = a.k("TavernKeeper");
    a.s.place(keeper, Site::Cell(inn), spot(100.0, 100.0)).unwrap();
    let f = Assets::open(&shop.data, &["Tavern.esp".into()]);
    grow_all(&mut a.s, &f, &Default::default(), None, vec![], vec![inn], &Default::default(), Over::Auto, false).unwrap();
    a.ship(&shop);
    // Второй автор делает тот же меч сильнее и дороже.
    let mut b = shop.plugin("SharpBlades.esp", &["Skyrim.esm", "Tavern.esp"]);
    let k = b.k("TavernBlade");
    b.put(k, "Game.Damage = 13\nGame.Value = 90");
    b.ship(&shop);

    // Мы: заплатка поверх обоих. Имя берём у первого, урон у второго, цену ставим свою.
    let mut d = shop.plugin("Patch.esp", &["Skyrim.esm", "Tavern.esp", "SharpBlades.esp"]);
    let (blade, inn) = (d.k("TavernBlade"), d.k("OldTavern"));
    assert_eq!(d.s.versions(blade).len(), 2, "за запись спорят двое");
    d.put(blade, "Game.Value = 65\nName = Keeper's Blade");
    assert_eq!((d.get(blade, "Game.Damage"), d.get(blade, "Game.Value")), ("13".into(), "65".into()), "основой стала последняя версия");
    // Чужой список добычи дополняем, торговца вооружаем.
    let (loot, keeper) = (d.k("TavernLoot"), d.k("TavernKeeper"));
    d.put(loot, "Entries[1].Entry.Item = TavernBlade\nEntries[1].Entry.Level = 4");
    d.put(keeper, "Items[1].Item.Item = Gold001\nItems[1].Item.Count = 25");
    // Таверна: колонну убираем, ящик двигаем, два ящика отключаем, ставим своё.
    let here = d.s.placed_in(inn);
    let of = |n: &str| here.iter().filter(|p| p.base == Some(d.k(n))).map(|p| p.key).collect::<Vec<_>>();
    let (pillars, crates) = (of("KitPillar"), of("KitCrate"));
    let e = d.s.erase(&pillars).unwrap();
    println!("удаление чужого: {e:?}");
    let p = d.s.placed(pillars[0]).unwrap();
    assert!(p.disabled() && !p.deleted(), "чужое не удаляется, а отключается: другие моды могут на него ссылаться");
    d.s.move_to(&[(crates[0], spot(-100.0, -300.0))]).unwrap();
    d.s.batch(&crates[1..3], &Batch::Flag(Mark::Off, true)).unwrap();
    let chest = d.k("KitChest");
    let mine = d.s.place(chest, Site::Cell(inn), spot(300.0, 0.0)).unwrap();
    // Заменить оставшийся ящик камнем и вернуть отменой.
    let rock = d.k("KitRock");
    d.s.swap_base(&crates[3..], rock).unwrap();
    d.s.undo().unwrap();
    // Правка, которая не понадобилась, убирается из мода целиком: чужая запись снова чужая.
    let race = d.k("NordRace");
    d.s.make_override(&[race]).unwrap();
    assert_eq!(d.s.remove(&[race]).unwrap(), 1);
    assert!(!d.s.active.records.contains_key(&race));
    // Навмеш таверны перестраивается: сундук теперь на пути.
    let f = Assets::open(&shop.data, &["Tavern.esp".into()]);
    let nav = d.s.navs_in(inn);
    grow_all(&mut d.s, &f, &Default::default(), None, vec![], vec![inn], &Default::default(), Over::All, false).unwrap();
    assert_eq!(d.s.navs_in(inn).iter().filter(|k| !d.s.nav_buried(**k)).count(), 1);
    println!("навмеш был {nav:X?}, стал {:X?}", d.s.navs_in(inn));
    assert!(d.s.stop_at(inn, [300.0, 0.0, 0.0]).is_none(), "под сундуком хода нет");
    assert!(d.s.cell_faults(Scope::Mine).lines.is_empty(), "{}", d.s.cell_faults(Scope::Mine).text());
    let _ = mine;
    let mut d = d.ship(&shop);

    // Лёгкий плагин: номера ужимаются, место в порядке загрузки не тратится.
    let big = d.s.create(*b"MISC", "FarNumber").unwrap();
    d.s.renumber(&[(big, 0x12345)]).unwrap();
    assert!(d.s.set_meta("Ssicaham", "Tavern patch", true).is_err() || d.s.validate().iter().any(|i| i.sev == Severity::Error), "номер за пределами лёгкого плагина");
    assert!(d.s.compact().unwrap() >= 1);
    d.s.set_meta("Ssicaham", "Tavern patch", true).unwrap();
    let d = d.ship(&shop);
    assert!(is_light("Patch.esp", d.s.active.header.h.flags) && key_id(d.k("FarNumber")) <= 0xFFF);

    // Мастер-файл с правкой чужих временных объектов: игра заметит их, только если они перечислены в заголовке.
    let mut m = shop.plugin("TavernPlus.esm", &["Skyrim.esm", "Tavern.esp"]);
    let inn = m.k("OldTavern");
    let c = m.s.placed_in(inn).iter().find(|p| p.base == Some(m.k("KitCrate"))).unwrap().key;
    m.s.move_to(&[(c, spot(0.0, -200.0))]).unwrap();
    let w = m.s.create_world("BigStones").unwrap();
    m.put(w, "Name = Big Stones");
    let rock = m.k("KitRock");
    for i in 0..3 { m.s.place(rock, Site::World(w), spot(i as f32 * 5000.0, 100.0)).unwrap(); }
    let l = m.s.large_refs(w);
    m.s.set_large(w, &l).unwrap();
    let m = m.ship(&shop);
    assert!(matches!(m.val(m.k("BigStones"), "Name"), Some(Val::Str(_))));
}
