//! «Что выпадет»: вероятности посчитаны вручную и сверены с тысячами бросков.
use fk_core::loot::Loot;
use fk_core::session::*;
use fk_core::tree::Val;

fn int(p: &str, v: i64) -> EOp { EOp::Set(p.into(), EVal::Val(Val::Int(v))) }
fn form(p: &str, k: Key) -> EOp { EOp::Set(p.into(), EVal::Form(Some(k))) }
fn new() -> (tempfile::TempDir, Session) {
    let t = tempfile::tempdir().unwrap();
    let s = Session::load(t.path(), &[], ActiveSpec::New { name: "Loot.esp".into(), light: false, version: 1.7 }, "russian").unwrap();
    (t, s)
}
/// Список: шанс пустоты, флаги, записи (уровень, предмет, число).
fn list(s: &mut Session, name: &str, none: i64, flags: i64, entries: &[(i64, Key, i64)]) -> Key {
    let k = s.create(*b"LVLI", name).unwrap();
    s.edit(k, &[int("ChanceNone", none), int("Flags", flags)]).unwrap();
    for (i, (l, x, n)) in entries.iter().enumerate() {
        let e = format!("Entries[{i}].Entry");
        s.edit(k, &[EOp::Add("Entries".into()), int(&format!("{e}.Level"), *l), form(&format!("{e}.Item"), *x), int(&format!("{e}.Count"), *n)]).unwrap();
    }
    k
}
fn odds(l: &Loot, k: Key) -> (f64, f64) {
    l.shares.iter().find(|x| x.key == k).map_or((0.0, 0.0), |x| (x.chance, x.mean))
}
/// Доля бросков, где предмет выпал, и сколько его в среднем.
fn thrown(s: &Session, k: Key, level: i64, item: Key) -> (f64, f64) {
    let n = 4000;
    let mut r = (0.0, 0.0);
    for i in 0..n {
        let (l, _) = s.loot(k, level, (i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let c: u64 = l.iter().flat_map(|l| &l.sample).filter(|x| x.0 == item).map(|x| x.1).sum();
        r = (r.0 + (c > 0) as u8 as f64, r.1 + c as f64);
    }
    (r.0 / n as f64, r.1 / n as f64)
}
fn close(a: (f64, f64), b: (f64, f64), by: f64) {
    assert!((a.0 - b.0).abs() < by && (a.1 - b.1).abs() < by * (1.0 + b.1), "{a:?} вместо {b:?}");
}

#[test]
fn level_and_flags_choose_the_entries() {
    let (_t, mut s) = new();
    let [iron, steel, glass] = ["Iron", "Steel", "Glass"].map(|n| s.create(*b"WEAP", n).unwrap());
    let rows = [(1, iron, 1), (10, steel, 1), (30, glass, 1)];
    let top = list(&mut s, "Top", 0, 0, &rows);
    let any = list(&mut s, "Any", 20, 1, &rows);
    let all = list(&mut s, "All", 50, 4, &rows);
    // Только самый высокий подходящий уровень.
    let l = &s.loot(top, 12, 1).0[0];
    assert_eq!((odds(l, iron), odds(l, steel), odds(l, glass), l.nothing), ((0.0, 0.0), (1.0, 1.0), (0.0, 0.0), 0.0));
    // Любой не выше уровня: 80% делятся пополам.
    let l = &s.loot(any, 12, 1).0[0];
    close(odds(l, iron), (0.4, 0.4), 1e-9);
    close(odds(l, steel), (0.4, 0.4), 1e-9);
    close((l.nothing, 0.0), (0.2, 0.0), 1e-9);
    // Всё сразу, каким бы ни был уровень.
    let l = &s.loot(all, 1, 1).0[0];
    close(odds(l, glass), (0.5, 0.5), 1e-9);
    // Ниже первого уровня пусто.
    assert_eq!(s.loot(any, 0, 1).0[0].nothing, 1.0);
    // Шанс из глобальной переменной важнее числа.
    let g = s.create(*b"GLOB", "None75").unwrap();
    s.edit(g, &[EOp::Set("Value".into(), EVal::Val(Val::F32(75.0)))]).unwrap();
    s.edit(any, &[form("Global", g)]).unwrap();
    close((s.loot(any, 12, 1).0[0].nothing, 0.0), (0.75, 0.0), 1e-9);
}

#[test]
fn nested_lists_and_counts_agree_with_real_throws() {
    let (_t, mut s) = new();
    let [gold, gem, ring] = ["Gold", "Gem", "Ring"].map(|n| s.create(*b"MISC", n).unwrap());
    let same = list(&mut s, "Same", 50, 1, &[(1, gem, 1), (1, ring, 2)]);
    let each = list(&mut s, "Each", 50, 1 | 2, &[(1, gem, 1), (1, ring, 2)]);
    let chest = s.create(*b"CONT", "Chest").unwrap();
    for (i, (k, n)) in [(gold, 7), (same, 3), (each, 3)].into_iter().enumerate() {
        s.edit(chest, &[EOp::Add("Items".into()), form(&format!("Items[{i}].Item.Item"), k), int(&format!("Items[{i}].Item.Count"), n)]).unwrap();
    }
    let l = s.loot(chest, 5, 1).0.remove(0);
    close(odds(&l, gold), (1.0, 7.0), 1e-9);
    // Один бросок на три штуки: четверть. Три отдельных: 1 − 0,75³. Вместе не выпало — произведение.
    close(odds(&l, gem), (1.0 - 0.75 * 0.75f64.powi(3), 0.25 * 3.0 * 2.0), 1e-9);
    close(odds(&l, ring), (1.0 - 0.75 * 0.75f64.powi(3), 0.25 * 2.0 * 3.0 * 2.0), 1e-9);
    assert_eq!(l.nothing, 0.0);
    for k in [gold, gem, ring] { close(thrown(&s, chest, 5, k), odds(&l, k), 0.04); }
    // Вес и цена: в среднем — по шансам, в примере — ровно то, что в нём лежит.
    let num = |p: &str, v: f32| EOp::Set(p.into(), EVal::Val(Val::F32(v)));
    for (k, v, w) in [(gold, 1, 0.0), (gem, 100, 0.5), (ring, 40, 0.25)] { s.edit(k, &[int("Data.Value", v), num("Data.Weight", w)]).unwrap(); }
    let l = s.loot(chest, 5, 1).0.remove(0);
    let [one, mean] = s.burden(&l);
    let (gems, rings) = (0.25 * 3.0 * 2.0, 0.25 * 2.0 * 3.0 * 2.0);
    close((mean.value, mean.weight), (7.0 + gems * 100.0 + rings * 40.0, gems * 0.5 + rings * 0.25), 1e-6);
    let count = |k: Key| l.sample.iter().filter(|x| x.0 == k).map(|x| x.1 as f64).sum::<f64>();
    close((one.value, one.weight), (count(gold) + count(gem) * 100.0 + count(ring) * 40.0, count(gem) * 0.5 + count(ring) * 0.25), 1e-6);
}

#[test]
fn a_list_inside_itself_is_named() {
    let (_t, mut s) = new();
    let gold = s.create(*b"MISC", "Gold").unwrap();
    let a = list(&mut s, "A", 0, 1, &[(1, gold, 1)]);
    let b = list(&mut s, "B", 0, 1, &[(1, a, 1)]);
    s.edit(a, &[EOp::Add("Entries".into()), form("Entries[1].Entry.Item", b), int("Entries[1].Entry.Count", 1), int("Entries[1].Entry.Level", 1)]).unwrap();
    let (l, notes) = s.loot(a, 1, 1);
    assert!(notes.len() == 1 && notes[0].contains("содержит сам себя"), "{notes:?}");
    close(odds(&l[0], gold), (0.5, 0.5), 1e-9);
}

#[test]
fn npc_answers_in_parts_and_borrows_from_the_template() {
    let (_t, mut s) = new();
    let [sword, boots, bone] = [s.create(*b"WEAP", "Sword").unwrap(), s.create(*b"ARMO", "Boots").unwrap(), s.create(*b"MISC", "Bone").unwrap()];
    let death = list(&mut s, "Death", 0, 4, &[(1, bone, 2)]);
    let outfit = s.create(*b"OTFT", "Outfit").unwrap();
    s.edit(outfit, &[EOp::Add("Items".into()), form("Items[0]", boots)]).unwrap();
    let base = s.create(*b"NPC_", "Base").unwrap();
    s.edit(base, &[EOp::Add("Items".into()), form("Items[0].Item.Item", sword), int("Items[0].Item.Count", 1), form("DefaultOutfit", outfit), form("DeathItem", death)]).unwrap();
    let titles = |l: &[Loot]| l.iter().map(|l| (l.title, l.shares[0].key)).collect::<Vec<_>>();
    assert_eq!(titles(&s.loot(base, 1, 1).0), [("Вещи", sword), ("Одежда", boots), ("Добыча при смерти", bone)]);
    // Потомок берёт у шаблона только вещи и одежду.
    let heir = s.create(*b"NPC_", "Heir").unwrap();
    s.edit(heir, &[form("Template", base), int("Config.TemplateFlags", 1 << 8)]).unwrap();
    assert_eq!(titles(&s.loot(heir, 1, 1).0), [("Вещи", sword), ("Одежда", boots)]);
    assert!(s.loot(sword, 1, 1).0.is_empty());
}

#[test]
fn auto_numbers_are_written_at_once_and_undone() {
    let (_t, mut s) = new();
    let f = |p: &str, v: f32| EOp::Set(p.into(), EVal::Val(Val::F32(v)));
    let fire = s.create(*b"MGEF", "Fire").unwrap();
    s.edit(fire, &[f("Data.BaseCost", 1.2)]).unwrap();
    let effect = |s: &mut Session, k: Key, i: usize, mag: f32, dur: i64| s.edit(k, &[EOp::Add("Effects".into()), form(&format!("Effects[{i}].Effect"), fire), f(&format!("Effects[{i}].Data.Magnitude"), mag), int(&format!("Effects[{i}].Data.Duration"), dur)]).unwrap();
    // Две цены округляются вниз по отдельности: 23,6 и 11,5.
    let bolt = s.create(*b"SPEL", "Bolt").unwrap();
    effect(&mut s, bolt, 0, 15.0, 0);
    effect(&mut s, bolt, 1, 8.0, 0);
    s.edit(bolt, &[int("Data.CastType", 1), int("Data.Flags", 0), int("Data.Cost", 5)]).unwrap();
    let a = s.auto(bolt);
    assert_eq!((a.len(), a[0].have, a[0].want), (1, 5, 23 + 11));
    // У непрерывного заклинания длительность не участвует.
    let stream = s.create(*b"SPEL", "Stream").unwrap();
    effect(&mut s, stream, 0, 15.0, 1);
    s.edit(stream, &[int("Data.CastType", 2), int("Data.Flags", 0)]).unwrap();
    assert_eq!(s.auto(stream)[0].want, 23);
    // Ручная стоимость не трогается.
    let hand = s.create(*b"SPEL", "Hand").unwrap();
    s.edit(hand, &[int("Data.Flags", 1), int("Data.Cost", 7)]).unwrap();
    assert!(s.auto(hand).is_empty());
    // NPC шестого уровня: 50 очков поровну между здоровьем, магией и силами, +5 здоровья за уровень и смещения.
    let class = s.create(*b"CLAS", "Fighter").unwrap();
    s.edit(class, &[int("Data.HealthWeight", 1), int("Data.MagickaWeight", 1), int("Data.StaminaWeight", 1), int("Data.OneHanded", 1), int("Data.Block", 3)]).unwrap();
    let race = s.create(*b"RACE", "Folk").unwrap();
    s.edit(race, &[f("DATA.StartingHealth", 50.0), f("DATA.StartingMagicka", 60.0), f("DATA.StartingStamina", 70.0)]).unwrap();
    let npc = s.create(*b"NPC_", "Guard").unwrap();
    s.edit(npc, &[form("Class", class), form("Race", race), int("Config.Flags", 16), int("Config.Level", 6), int("Config.HealthOffset", -10)]).unwrap();
    let want = |s: &Session, p: &str| s.auto(npc).iter().find(|x| x.path == p).unwrap().want;
    assert_eq!(["Stats.Health", "Stats.Magicka", "Stats.Stamina"].map(|p| want(&s, p)), [50 + 16 + 25 - 10, 60 + 17, 70 + 17]);
    assert_eq!((want(&s, "Stats.Skills.OneHanded") - 15, want(&s, "Stats.Skills.Block") - 15, want(&s, "Stats.Skills.Sneak")), (10, 30, 15));
    let before = s.revision;
    assert_eq!(s.write_auto(&[bolt, stream, hand, npc]).unwrap(), 3);
    assert!([bolt, stream, npc].iter().all(|k| s.auto(*k).iter().all(|x| x.have == x.want)));
    assert_eq!(s.write_auto(&[bolt, stream, hand, npc]).unwrap(), 0);
    s.undo();
    assert_eq!((s.auto(bolt)[0].have, s.auto(npc)[0].have == want(&s, "Stats.Health")), (5, false));
    assert!(s.revision > before);
}

#[test]
fn a_zone_counts_what_can_be_taken_from_its_cells() {
    use fk_core::place::Site;
    use fk_core::world::Spot;
    let (_t, mut s) = new();
    let gold = s.create(*b"MISC", "Gold").unwrap();
    let gem = s.create(*b"MISC", "Gem").unwrap();
    s.edit(gem, &[int("Data.Value", 100), EOp::Set("Data.Weight".into(), EVal::Val(Val::F32(0.5)))]).unwrap();
    s.edit(gold, &[int("Data.Value", 1)]).unwrap();
    let l = list(&mut s, "Gems", 50, 1, &[(1, gem, 1), (30, gem, 4)]);
    let chest = s.create(*b"CONT", "Chest").unwrap();
    for (i, (k, n)) in [(gold, 7), (l, 1)].into_iter().enumerate() { s.edit(chest, &[EOp::Add("Items".into()), form(&format!("Items[{i}].Item.Item"), k), int(&format!("Items[{i}].Item.Count"), n)]).unwrap(); }
    let zone = s.create(*b"ECZN", "Zone").unwrap();
    s.edit(zone, &[int("DATA.MinLevel", 5), int("DATA.MaxLevel", 20)]).unwrap();
    let (room, other) = (s.create_cell("Room").unwrap(), s.create_cell("Other").unwrap());
    s.edit(room, &[EOp::Add("EncounterZone".into()), form("EncounterZone", zone)]).unwrap();
    for (c, k) in [(room, chest), (room, chest), (room, gem), (other, chest)] { s.place(k, Site::Cell(c), Spot::default()).unwrap(); }
    let h = s.zone_loot(zone, 50);
    // Уровень не выше предела зоны, поэтому четыре камня с тридцатого уровня не выпадают.
    assert_eq!((h.cells, h.level), (1, 20));
    assert_eq!(h.from.iter().map(|x| (x.0, x.1, x.2)).collect::<Vec<_>>(), [("Сундуки и ящики", 2, 2.0 * (7.0 + 50.0)), ("Жители", 0, 0.0), ("Лежит на виду", 1, 100.0)]);
    assert_eq!((h.items[0], h.items[1]), ((gem, 2.0, 200.0), (gold, 14.0, 14.0)));
    assert_eq!((h.value, h.weight), (214.0, 1.0));
    assert_eq!(s.zone_loot(zone, 1).level, 5);
}

/// Состояние вещи в сундуке попадает в отчёт в процентах, обычные вещи — нет.
#[test]
fn conditions_of_items_are_listed() {
    use fk_core::reports::Scope;
    let (_t, mut s) = new();
    let (sword, bow, chest) = (s.create(*b"WEAP", "Sword").unwrap(), s.create(*b"WEAP", "Bow").unwrap(), s.create(*b"CONT", "Chest").unwrap());
    for (i, k) in [sword, bow].into_iter().enumerate() { s.edit(chest, &[EOp::Add("Items".into()), form(&format!("Items[{i}].Item.Item"), k), int(&format!("Items[{i}].Item.Count"), 1)]).unwrap() }
    assert!(s.conditions(Scope::Mine).lines.is_empty());
    s.edit(chest, &[EOp::Add("Items[1].Extra".into()), EOp::Set("Items[1].Extra.Condition".into(), EVal::Val(Val::F32(1.25)))]).unwrap();
    let r = s.conditions(Scope::Mine);
    assert_eq!(r.lines.len(), 1, "{r:?}");
    assert!(r.lines[0].key == Some(chest) && r.lines[0].cells[1].contains("Bow") && r.lines[0].cells[2..] == ["125", ""], "{r:?}");
}
/// Тело получает цвет слоя «тон кожи» с его силой; остальные слои на него не влияют.
#[test]
fn body_tone_follows_the_face() {
    use fk_core::reports::Scope;
    use fk_core::tone::blend;
    assert_eq!((blend([227, 127, 27, 0], 50), blend([0, 255, 10, 0], 100), blend([0, 255, 10, 0], 0)), ([177, 127, 77], [0, 255, 10], [127; 3]));
    let (_t, mut s) = new();
    let race = s.create(*b"RACE", "Folk").unwrap();
    let head = "HeadData.MaleHeadData";
    s.edit(race, &[int("DATA.Flags", 2), EOp::Add("HeadData".into()), EOp::Add(head.into())]).unwrap();
    for (i, (index, kind)) in [(3, 1), (7, 6)].into_iter().enumerate() {
        s.edit(race, &[EOp::Add(format!("{head}.TintMasks")), int(&format!("{head}.TintMasks[{i}].Index"), index), int(&format!("{head}.TintMasks[{i}].MaskType"), kind)]).unwrap();
    }
    let mut npc = |n: &str, layers: &[(i64, [u8; 4], f64)]| {
        let k = s.create(*b"NPC_", n).unwrap();
        s.edit(k, &[form("Race", race)]).unwrap();
        for (i, (index, c, v)) in layers.iter().enumerate() {
            s.edit(k, &[EOp::Add("Tints".into()), int(&format!("Tints[{i}].Index"), *index), EOp::Set(format!("Tints[{i}].Color"), EVal::Val(Val::Bytes(c.to_vec()))), EOp::Set(format!("Tints[{i}].Value"), EVal::Val(Val::Div(*v)))]).unwrap();
        }
        k
    };
    let (a, plain) = (npc("Alva", &[(3, [9, 9, 9, 0], 1.0), (7, [227, 127, 27, 0], 0.5)]), npc("Plain", &[(3, [9, 9, 9, 0], 1.0)]));
    // У нового NPC тон ровный серый, как в CK; у сделанных другими программами его может не быть совсем.
    assert_eq!(s.tone(a).map(|t| (t.have, t.want)), Some((Some([127; 3]), [177, 127, 77])));
    // Вырезаем поле из самого файла и открываем его снова.
    s.save(&_t.path().join("bak"), false).unwrap();
    let file = _t.path().join("Loot.esp");
    let mut b = std::fs::read(&file).unwrap();
    let at = b.windows(5).position(|w| w == b"Alva\0").unwrap() - 6;
    let (head, cut) = (at - 24, at + b[at..].windows(4).position(|w| w == b"QNAM").unwrap());
    let group = b[..head].windows(12).rposition(|w| w.starts_with(b"GRUP") && w.ends_with(b"NPC_")).unwrap();
    b.drain(cut..cut + 18);
    for i in [head + 4, group + 4] { let n = u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) - 18; b[i..i + 4].copy_from_slice(&n.to_le_bytes()); }
    std::fs::write(&file, b).unwrap();
    let mut s = Session::load(_t.path(), &["Loot.esp".into()], ActiveSpec::Existing("Loot.esp".into()), "russian").unwrap();
    assert_eq!(s.tone(a).map(|t| (t.have, t.want)), Some((None, [177, 127, 77])));
    assert!(s.tone(plain).is_none(), "слоя тона нет — трогать нечего");
    assert_eq!(s.tones(Scope::Mine).lines.iter().map(|l| l.key).collect::<Vec<_>>(), [Some(a)]);
    let was = s.revision;
    assert_eq!(s.fix_tones(&[a, plain]).unwrap(), 1);
    assert_eq!(s.tone(a).unwrap().have, Some([177, 127, 77]));
    assert_eq!((s.fix_tones(&[a, plain]).unwrap(), s.tones(Scope::Mine).lines.len()), (0, 0));
    s.undo();
    assert!(s.tone(a).unwrap().have.is_none() && s.revision > was, "отмена одна");
}

/// «Особая добыча»: уровень случайный. Доли посчитаны по формуле движка отдельно, простым перебором случайных чисел.
#[test]
fn special_loot_reaches_above_the_level() {
    let (_t, mut s) = new();
    let v: Vec<Key> = ["Iron", "Steel", "Glass", "Ebony"].iter().map(|n| s.create(*b"WEAP", n).unwrap()).collect();
    let rows: Vec<(i64, Key, i64)> = [1, 20, 30, 40].into_iter().zip(&v).map(|(l, k)| (l, *k, 1)).collect();
    let list_ = list(&mut s, "Special", 0, 8, &rows);
    // Границы, степень и ступени → доля каждой ступени.
    let by_hand = |low: f64, high: f64| {
        let n = 200_000;
        let mut got = [0.0; 4];
        for i in 0..n {
            let level = (((i as f64 + 0.5) / n as f64).powi(4) * (high - low) + low) as i64;
            if let Some(j) = (0..4).rev().find(|j| [1, 20, 30, 40][*j] <= level) { got[j] += 1.0 / n as f64 }
        }
        got
    };
    let check = |s: &Session, level: i64, low: f64, high: f64| {
        let l = &s.loot(list_, level, 1).0[0];
        for (k, want) in v.iter().zip(by_hand(low, high)) { close(odds(l, *k), (want, want), 1e-3) }
        assert_eq!(l.nothing, 0.0);
    };
    // Без записей действуют значения движка: 0,5 и 0,5, сверху 1 и 1,5.
    check(&s, 20, 20.0, 50.0);
    // С теми же настройками, что в файлах игры.
    for (n, x) in [("fSpecialLootMinPCLevelMult", 0.6), ("fSpecialLootMinZoneLevelMult", 0.4), ("fspeciallootmaxzonelevelmult", 1.0)] {
        let k = s.create(*b"GMST", n).unwrap();
        s.edit(k, &[EOp::Set("Value".into(), EVal::Val(Val::F32(x)))]).unwrap();
    }
    check(&s, 20, 20.0, 40.0);
    check(&s, 29, 29.0, 58.0);
    close(thrown(&s, list_, 20, v[2]), odds(&s.loot(list_, 20, 1).0[0], v[2]), 0.03);
    // «Со всех уровней»: уровень места урезан до верхней строки, выбирается любая строка не выше выпавшего.
    let low = list(&mut s, "Low", 0, 8 | 1, &rows[..2]);
    let l = &s.loot(low, 50, 1).0[0];
    close(odds(l, v[0]), (0.5, 0.5), 1e-9);
    // Вложенный список бросает свой уровень сам.
    let nest = list(&mut s, "Nest", 50, 0, &[(1, list_, 2)]);
    let (a, b) = (s.loot(nest, 20, 1).0.remove(0), s.loot(list_, 20, 1).0.remove(0));
    close(odds(&a, v[2]), (odds(&b, v[2]).0 / 2.0, odds(&b, v[2]).0), 1e-9);
}

#[test]
fn flags_give_way_as_in_the_engine() {
    let (_t, mut s) = new();
    let [a, b] = ["A", "B"].map(|n| s.create(*b"MISC", n).unwrap());
    // Строку с уровнем 0 игра не берёт никогда, «использовать все» выдаёт и её.
    let zero = list(&mut s, "Zero", 0, 1, &[(0, a, 1), (1, b, 1)]);
    let whole = list(&mut s, "Whole", 0, 4, &[(0, a, 1), (1, b, 1)]);
    assert_eq!((odds(&s.loot(zero, 9, 1).0[0], a).0, odds(&s.loot(zero, 9, 1).0[0], b).0, odds(&s.loot(whole, 9, 1).0[0], a).0), (0.0, 1.0, 1.0));
    // «Для каждого предмета» важнее, чем «использовать все»: бросок даёт одну запись.
    let both = list(&mut s, "Both", 0, 1 | 2 | 4, &[(1, a, 1), (1, b, 1)]);
    close(odds(&s.loot(both, 9, 1).0[0], a), (0.5, 0.5), 1e-9);
    // Порядок строк в файле не важен: игра расставляет их по уровню сама.
    let mixed = list(&mut s, "Mixed", 0, 0, &[(20, b, 1), (1, a, 1)]);
    assert_eq!(odds(&s.loot(mixed, 9, 1).0[0], a).0, 1.0);
}

/// Списки заклинаний NPC: решает навык в школе, а не уровень.
#[test]
fn spells_follow_the_skill_of_the_school() {
    let (_t, mut s) = new();
    let num = |p: &str, v: f32| EOp::Set(p.into(), EVal::Val(Val::F32(v)));
    let spell = |s: &mut Session, name: &str, kind: i64, effects: &[(i64, f32)]| {
        let k = s.create(*b"SPEL", name).unwrap();
        s.edit(k, &[int("Data.Type", kind)]).unwrap();
        for (i, (skill, cost)) in effects.iter().enumerate() {
            let m = s.create(*b"MGEF", &format!("{name}Effect{i}")).unwrap();
            s.edit(m, &[int("Data.Skill", *skill), num("Data.BaseCost", *cost)]).unwrap();
            s.edit(k, &[EOp::Add("Effects".into()), form(&format!("Effects[{i}].Effect"), m), num(&format!("Effects[{i}].Data.Magnitude"), 10.0)]).unwrap();
        }
        k
    };
    const FIRE: i64 = 20;
    const HEAL: i64 = 22;
    let flames = spell(&mut s, "Flames", 0, &[(FIRE, 1.0)]);
    // Школу задаёт самый дорогой эффект.
    let bolt = spell(&mut s, "Bolt", 0, &[(HEAL, 1.0), (FIRE, 5.0)]);
    let ball = spell(&mut s, "Ball", 0, &[(FIRE, 9.0)]);
    let heal = spell(&mut s, "Heal", 0, &[(HEAL, 2.0)]);
    let power = spell(&mut s, "Power", 2, &[(FIRE, 2.0)]);
    assert_eq!([flames, bolt, heal, power].map(|k| s.school(k)), [Some(2), Some(2), Some(4), None]);
    let charms = |s: &mut Session, name: &str, none: i64, flags: i64, rows: &[(i64, Key)]| {
        let k = s.create(*b"LVSP", name).unwrap();
        s.edit(k, &[int("ChanceNone", none), int("Flags", flags)]).unwrap();
        for (i, (l, x)) in rows.iter().enumerate() {
            let e = format!("Entries[{i}].Entry");
            s.edit(k, &[EOp::Add("Entries".into()), int(&format!("{e}.Level"), *l), form(&format!("{e}.Spell"), *x), int(&format!("{e}.Count"), 1)]).unwrap();
        }
        k
    };
    let steps = charms(&mut s, "Steps", 0, 0, &[(1, flames), (20, bolt), (50, ball)]);
    let mage = s.create(*b"NPC_", "Mage").unwrap();
    s.edit(mage, &[EOp::Add("Spells".into()), form("Spells[0]", steps), int("Stats.Skills.Destruction", 30), int("Stats.Offsets.Destruction", 25), int("Config.Flags", 16)]).unwrap();
    let knows = |s: &Session, k: Key, level: i64| -> Vec<(Key, f64)> {
        let (v, notes) = s.loot(k, level, 1);
        assert!(notes.is_empty(), "{notes:?}");
        let l = v.iter().find(|l| l.title == "Заклинания").unwrap();
        assert!(l.sample.iter().all(|x| l.shares.iter().any(|y| y.key == x.0)));
        l.shares.iter().map(|x| (x.key, x.chance)).collect()
    };
    // Навык 30 при любом уровне игрока.
    assert_eq!((knows(&s, mage, 1), knows(&s, mage, 90)), (vec![(bolt, 1.0)], vec![(bolt, 1.0)]));
    // Без авторасчёта к навыку прибавляется смещение.
    s.edit(mage, &[int("Config.Flags", 0)]).unwrap();
    assert_eq!(knows(&s, mage, 1), [(ball, 1.0)]);
    // Кто растёт с игроком, у того растут и навыки: 15 + 8 очков за уровень, все в разрушение.
    let (class, race) = (s.create(*b"CLAS", "MageClass").unwrap(), s.create(*b"RACE", "MageRace").unwrap());
    s.edit(class, &[int("Data.Destruction", 1)]).unwrap();
    s.edit(mage, &[int("Config.Flags", 16 | 128), EOp::Set("Config.Level".into(), EVal::Val(Val::Div(1.0))), form("Class", class), form("Race", race)]).unwrap();
    assert_eq!([1, 2, 6].map(|l| knows(&s, mage, l)[0].0), [flames, bolt, ball]);
    // Отдельно открытый список считает число навыком.
    assert_eq!([19, 20].map(|l| s.loot(steps, l, 1).0[0].shares[0].key), [flames, bolt]);

    // В смешанном списке игра останавливается на первой строке чужой школы.
    let mixed = charms(&mut s, "Mixed", 0, 1, &[(1, flames), (1, bolt), (1, heal)]);
    let l = s.loot(mixed, 50, 1).0.remove(0);
    close(odds(&l, flames), (0.5, 0.5), 1e-9);
    assert_eq!((odds(&l, heal).0, l.nothing), (0.0, 0.0));
    // «Использовать все» выдаёт всё, даже силу, и не смотрит ни на школу, ни на шанс пустоты. Вложенный список остаётся списком.
    let half = charms(&mut s, "Half", 50, 1, &[(1, ball), (1, flames)]);
    let all = charms(&mut s, "All", 100, 4, &[(1, bolt), (90, heal), (1, power), (1, half)]);
    let l = s.loot(all, 5, 1).0.remove(0);
    assert_eq!(([bolt, heal, power].map(|k| odds(&l, k).0), l.nothing), ([1.0; 3], 0.0));
    close(odds(&l, ball), (0.25, 0.25), 1e-9);
    // Бросок и расчёт согласны.
    let n = (0..4000u64).filter(|i| s.loot(half, 5, i.wrapping_mul(0x9E37_79B9_7F4A_7C15)).0[0].sample.iter().any(|x| x.0 == ball)).count();
    assert!((n as f64 / 4000.0 - 0.25).abs() < 0.03, "{n}");
    // Силу из обычного списка NPC не получит: об этом сказано.
    let bad = charms(&mut s, "Bad", 0, 0, &[(1, power)]);
    let (v, notes) = s.loot(bad, 5, 1);
    assert!(v[0].shares.is_empty() && v[0].nothing == 1.0 && notes.len() == 1 && notes[0].contains("нет школы магии"), "{notes:?}");
    // И список внутри самого себя не вешает расчёт.
    s.edit(half, &[EOp::Add("Entries".into()), int("Entries[2].Entry.Level", 1), form("Entries[2].Entry.Spell", half), int("Entries[2].Entry.Count", 1)]).unwrap();
    assert!(s.loot(half, 5, 1).1[0].contains("содержит сам себя"));
}

/// Таблица настроек движка: имя находится в любом написании, новая запись начинается со значения движка.
#[test]
fn engine_settings_are_known() {
    use fk_core::settings::{all, find};
    let (_t, mut s) = new();
    assert!(all().len() > 3500 && all().iter().all(|x| find(x.name) == Some(x)), "таблица не по алфавиту");
    assert!(all().iter().all(|x| x.value.is_none() == x.name.starts_with(['s', 'S'])), "у числа нет значения");
    // В `Skyrim.esm` у этой настройки 76: там её уже поменяли.
    for (n, want) in [("fjumpheightmin", Val::F32(64.0)), ("iMaxCharacterLevel", Val::Int(20)), ("bRegenNPCMagickaDuringCast", Val::Int(1)), ("fNobodyKnowsThis", Val::F32(0.0))] {
        let k = s.create(*b"GMST", n).unwrap();
        let v = fk_core::tree::find(&s.decode_winner(k).unwrap().1.nodes, "Value").unwrap().val().cloned();
        assert_eq!(v, Some(want), "{n}");
    }
    assert_eq!(s.settings(["fJumpHeightMin", "fMinBuyMult", "fNobodyKnowsThis"]), [64.0, 1.0, 0.0]);
    let k = s.resolve("fJumpHeightMin").unwrap();
    s.edit(k, &[EOp::Set("Value".into(), EVal::Val(Val::F32(90.0)))]).unwrap();
    assert_eq!(s.settings(["fJumpHeightMin"]), [90.0]);
}

/// Названия условий — как в CK и в игре: по другим их не найти ни в справке CK, ни в чужих уроках.
#[test]
fn conditions_are_called_as_in_the_ck() {
    let s = fk_core::schema::schema();
    for (id, n) in [(519, "GetIsLockBroken"), (680, "GetActivationHeight"), (681, "EPModSkillUsage_IsAdvanceSkill"), (725, "GetKnockStateEnum"), (732, "IsFlyingMountPatrolQueued"), (638, "IsInFriendStatewithPlayer")] {
        assert_eq!(s.func(id).unwrap().name, n);
    }
    assert!(matches!(s.func(497).unwrap().params[0], fk_core::schema::ParamKind::Form), "у CanPayCrimeGold есть фракция");
}
