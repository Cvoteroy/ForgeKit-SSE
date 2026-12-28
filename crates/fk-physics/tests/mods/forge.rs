//! Мод 1. «Кузница Рассвета»: меч, броня, стрелы, рецепты, магия, крик, перки в созвездии, добыча.
use super::kit::*;
use fk_core::stars;
use fk_core::tree::Val;

/// Строка условия: функция, параметр, знак и число.
fn cond(at: &str, func: i64, param: &str, op: &str, value: f32) -> String {
    let p = if param.is_empty() { String::new() } else { format!("{at}.Condition.Param1 = {param}\n") };
    format!("{at}.Condition.Function = {func}\n{p}{at}.Condition.Op = {op}\n{at}.Condition.Value = {value}\n")
}

#[test]
fn a_forge_mod() {
    let shop = Shop::open("forge");
    let mut d = shop.plugin("DawnForge.esp", &["Skyrim.esm"]);

    // Меч — копия железного: меняются имя, урон и материал, остальное как у образца.
    let iron = d.k("IronSword");
    let sword = d.s.duplicate(&[iron]).unwrap()[0];
    d.put(sword, "EditorID = DawnSword\nName = Dawnblade\nGame.Damage = 14\nGame.Value = 320\nCritical.Damage = 7\nDescription = Forged at first light.");
    let (km, steel) = (d.k("WeapMaterialIron"), d.k("WeapMaterialSteel"));
    d.s.bulk_list(&[sword], "Keywords", km, false).unwrap();
    d.s.bulk_list(&[sword], "Keywords", steel, true).unwrap();
    assert_eq!((d.get(sword, "Name"), d.get(sword, "Data.Skill"), d.get(iron, "Game.Damage")), ("Dawnblade".into(), d.get(iron, "Data.Skill"), "7".into()));
    // Ещё два клинка и массовая правка: цена ×1,5 сразу у трёх.
    let more = d.s.duplicate(&[sword, sword]).unwrap();
    for (k, n) in more.iter().zip(["DawnDagger", "DawnGreatsword"]) { d.put(*k, &format!("EditorID = {n}\nName = {n}")); }
    let all = [sword, more[0], more[1]];
    let r = d.s.bulk(&all, "Game.Value", &fk_core::edit::Bulk::Mul(1.5)).unwrap();
    assert_eq!((r.changed, d.get(more[1], "Game.Value")), (3, "480".into()));
    d.s.undo().unwrap();
    assert_eq!(d.get(sword, "Game.Value"), "320");
    d.s.redo().unwrap();

    // Другой набор текстур той же модели.
    let set = d.mk(b"TXST", "DawnTextures", "Diffuse = weapons\\dawn\\blade.dds\nNormalGloss = weapons\\dawn\\blade_n.dds");
    d.s.set_swap(sword, "ModelTextures", "Blade", 0, Some(set)).unwrap();
    assert_eq!(d.s.swaps(sword, "ModelTextures"), [("Blade".to_string(), 0, Some(set))]);

    // Броня с надетой моделью.
    let worn = d.mk(b"ARMA", "DawnCuirassAA", "Body.Slots = 4\nBody.ArmorType = 1\nRace = DefaultRace\nMaleModel = armor\\dawn\\cuirass_1.nif\nFemaleModel = armor\\dawn\\cuirassf_1.nif\nRaces[0] = NordRace");
    let armor = d.mk(b"ARMO", "DawnCuirass", "Name = Dawn Cuirass\nBody.Slots = 4\nBody.ArmorType = 1\nRace = DefaultRace\nArmorRating = 31.5\nData.Value = 250\nData.Weight = 30\nArmature[0] = DawnCuirassAA\nKeywords[0] = ArmorCuirass\nKeywords[1] = ArmorHeavy\nMaleModel = armor\\dawn\\cuirassgnd.nif");
    assert_eq!(d.s.form_of(armor, "Armature[0]"), Some(worn));
    assert_eq!(d.val(armor, "ArmorRating"), Some(Val::Div(31.5)));

    // Рецепты: выковать и заточить. Условие — перк, а у заточки ещё «зачаровано» с «или».
    let perk = d.mk(b"PERK", "DawnSmithing", "Name = Dawn Smithing\nDescription = You can forge Dawn weapons.\nData.Ranks = 1\nConditions[0].Condition.Function = 277\nConditions[0].Condition.Param1 = 10\nConditions[0].Condition.Op = 0x60\nConditions[0].Condition.Value = 40");
    let forge = d.mk(b"COBJ", "RecipeDawnSword", &("Result = DawnSword\nWorkbench = CraftingSmithingForge\nItems[0].Item.Item = IngotSteel\nItems[0].Item.Count = 3\nItems[1].Item.Item = LeatherStrips\nItems[1].Item.Count = 1\n".to_string() + &cond("Conditions[0]", 448, "DawnSmithing", "0", 1.0)));
    let temper = d.mk(b"COBJ", "TemperDawnSword", &("Result = DawnSword\nWorkbench = CraftingSmithingSharpeningWheel\nItems[0].Item.Item = IngotSteel\n".to_string() + &cond("Conditions[0]", 659, "", "0x21", 1.0) + &cond("Conditions[1]", 448, "DawnSmithing", "0", 1.0)));
    // Рецепт брони повторяет условие меча: копия через буфер.
    let plate = d.mk(b"COBJ", "RecipeDawnCuirass", "Result = DawnCuirass\nWorkbench = CraftingSmithingForge\nItems[0].Item.Item = IngotSteel\nItems[0].Item.Count = 5");
    let c = d.s.lift(forge, "Conditions[0]").unwrap();
    d.s.lay(plate, "Conditions", usize::MAX, &[c]).unwrap();
    assert_eq!(d.s.form_of(plate, "Conditions[0].Condition.Param1"), Some(perk));
    d.s.shift_item(forge, "Items[1]", 0).unwrap();
    assert_eq!((d.get(forge, "Items[1].Item.Count"), d.get(temper, "Conditions[1].Condition.Function")), ("3".into(), d.get(forge, "Conditions[0].Condition.Function")));

    // Магия: эффект, заклинание, зачарование, зелье, ингредиент, свиток, том заклинания, камень душ.
    let light = d.mk(b"LIGH", "DawnGlow", "Data.Radius = 256\nData.Color = 0xFFC880");
    let boom = d.mk(b"EXPL", "DawnBlast", "Name = Dawn Blast\nData.Force = 20\nData.Damage = 10\nData.Radius = 200");
    let bolt = d.mk(b"PROJ", "DawnBolt", "Name = Dawn Bolt\nData.Type = 1\nData.Speed = 2500\nData.Range = 8000\nData.Explosion = DawnBlast\nData.Light = DawnGlow\nModel = magic\\dawnbolt.nif");
    let burn = d.mk(b"MGEF", "DawnBurn", "Name = Dawnfire\nData.Flags = 5\nData.ActorValue = 24\nData.Skill = 20\nData.Resist = 41\nData.Delivery = 2\nData.CastType = 1\nData.BaseCost = 0.5\nData.Projectile = DawnBolt\nData.MinSkill = 25\nDescription = Dawnfire burns for <mag> points for <dur> seconds.");
    let heal = d.mk(b"MGEF", "DawnMend", "Name = Mend\nData.Flags = 0\nData.ActorValue = 24\nData.Skill = 22\nData.Delivery = 0\nData.CastType = 1\nData.BaseCost = 0.3\nDescription = Restores <mag> points of Health.");
    let fx = |e: &str, m: i32, t: i32| format!("Effects[0].Effect = {e}\nEffects[0].Data.Magnitude = {m}\nEffects[0].Data.Duration = {t}\n");
    let spell = d.mk(b"SPEL", "DawnfireSpell", &("Name = Dawnfire\nData.CastType = 1\nData.Delivery = 2\nEquipType = EitherHand\nData.HalfCostPerk = DawnSmithing\n".to_string() + &fx("DawnBurn", 25, 4)));
    assert_eq!(d.s.read_magic(spell), "Dawnfire burns for 25 points for 4 seconds.");
    let ench = d.mk(b"ENCH", "DawnBladeEnch", &("Name = Dawn's Edge\nData.CastType = 1\nData.Delivery = 1\nData.Type = 6\nData.Amount = 500\n".to_string() + &fx("DawnBurn", 10, 2)));
    // У зачарования доставка «касанием», а эффект «прицельный»: в CK такой эффект в список не попал бы.
    d.put(ench, "Data.Delivery = 2");
    d.put(sword, "Enchantment = DawnBladeEnch\nEnchantCharge = 1000");
    let potion = d.mk(b"ALCH", "DawnPotion", &("Name = Dawn Draught\nData.Value = 60\nWeight = 0.5\nModel = clutter\\potions\\dawn.nif\n".to_string() + &fx("DawnMend", 50, 0)));
    d.mk(b"INGR", "DawnPetal", "Name = Dawn Petal\nData.Value = 8\nData.Weight = 0.1\nModel = plants\\dawnpetal.nif\nEffects[0].Effect = DawnMend\nEffects[0].Data.Magnitude = 5\nEffects[1].Effect = DawnBurn\nEffects[1].Data.Magnitude = 2\nEffects[2].Effect = FireDamageFFAimed\nEffects[2].Data.Magnitude = 1\nEffects[3].Effect = DawnMend\nEffects[3].Data.Magnitude = 1\nEffects[3].Data.Duration = 5");
    let scroll = d.mk(b"SCRL", "DawnScroll", &("Name = Scroll of Dawnfire\nData.CastType = 1\nData.Delivery = 2\nItem.Value = 90\nItem.Weight = 0.5\nModel = clutter\\scroll.nif\n".to_string() + &fx("DawnBurn", 25, 4)));
    d.mk(b"BOOK", "DawnTome", "Name = Spell Tome: Dawnfire\nData.Flags = 4\nData.Teaches = DawnfireSpell\nData.Value = 200\nData.Weight = 1\nText = \nModel = clutter\\books\\tome.nif");
    let skill = d.mk(b"BOOK", "DawnManual", "Name = The Smith at Dawn\nData.Flags = 1\nData.Teaches = 10\nData.Value = 60\nData.Weight = 1\nText = <font face='$HandwrittenFont'>Wait for the light.</font>[pagebreak]Then strike.");
    d.mk(b"SLGM", "DawnGemFull", "Name = Dawn Gem\nSoul = 5\nCapacity = 5\nData.Value = 100\nData.Weight = 0.5");
    d.mk(b"SLGM", "DawnGem", "Name = Dawn Gem\nSoul = 0\nCapacity = 5\nData.Value = 60\nData.Weight = 0.5\nLinkedTo = DawnGemFull");
    d.mk(b"KEYM", "DawnKey", "Name = Forge Key\nData.Value = 1\nModel = clutter\\key.nif");
    d.mk(b"AMMO", "DawnArrow", "Name = Dawn Arrow\nData.Projectile = DawnBolt\nData.Damage = 16\nData.Value = 4\nModel = weapons\\dawn\\arrow.nif");

    // Крик из трёх слов, каждое сильнее прежнего.
    for (i, (w, t)) in [("SOL", "Sun"), ("NAH", "Fury"), ("RIIS", "Rise")].iter().enumerate() {
        d.mk(b"WOOP", &format!("DawnWord{i}"), &format!("Name = {w}\nTranslation = {t}"));
        d.mk(b"SPEL", &format!("DawnShout{i}"), &(format!("Name = Dawn Voice\nData.Type = 11\nData.CastType = 1\nData.Delivery = 2\n") + &fx("DawnBurn", 20 * (i as i32 + 1), 0)));
    }
    let shout = d.mk(b"SHOU", "DawnVoice", &("Name = Dawn Voice\nDescription = The sun answers.\n".to_string() + &(0..3).map(|i| format!("Words[{i}].Word = DawnWord{i}\nWords[{i}].Spell = DawnShout{i}\nWords[{i}].Recovery = {}\n", 15 * (i + 1))).collect::<String>()));
    assert_eq!(d.get(shout, "Words[2].Recovery"), "45");

    // Перки: множитель урона с условием на оружие в руке, второй ранг следующей записью, способность.
    let ability = d.mk(b"SPEL", "DawnAbility", &("Name = Dawn Blessing\nData.Type = 4\nData.CastType = 0\nData.Delivery = 0\n".to_string() + "Effects[0].Effect = DawnMend\nEffects[0].Data.Magnitude = 1"));
    let _ = ability;
    d.mk(b"PERK", "DawnMastery02", "Name = Dawn Mastery\nDescription = Dawn weapons do 50% more damage.\nData.Ranks = 1\nEffects[0].Header.Type = 2\nEffects[0].Effect.EntryPoint = 35\nEffects[0].Effect.Function = 3\nEffects[0].Param = 1.5");
    let mastery = d.mk(b"PERK", "DawnMastery01", "Name = Dawn Mastery\nDescription = Dawn weapons do 25% more damage.\nData.Ranks = 2\nNext = DawnMastery02\nEffects[0].Header.Type = 2\nEffects[0].Effect.EntryPoint = 35\nEffects[0].Effect.Function = 3\nEffects[0].Param = 1.25\nEffects[1].Header.Type = 1\nEffects[1].Effect = DawnAbility");
    // Созвездие кузнечного дела: корень, перк и ещё один над ним.
    let skill_av = d.k("AVSmithing");
    let mut v = d.s.stars(skill_av).unwrap();
    let a = stars::add(&mut v, perk, [2.0, 1.0], skill_av).unwrap();
    let b = stars::add(&mut v, mastery, [2.0, 2.0], skill_av).unwrap();
    stars::link(&mut v, a, b, true).unwrap();
    d.s.set_stars(skill_av, "Созвездие", &v).unwrap();
    d.s.require_perk(mastery, perk).unwrap();
    let flaws = d.s.star_flaws(&d.s.stars(skill_av).unwrap());
    println!("ЗАМЕЧАНИЯ созвездия: {flaws:?}");

    // Добыча: список по уровням, список в списке, сундук, костюм.
    d.mk(b"LVLI", "LItemDawn", "Flags = 1\nChanceNone = 10\nEntries[0].Entry.Level = 1\nEntries[0].Entry.Item = IronSword\nEntries[1].Entry.Level = 10\nEntries[1].Entry.Item = DawnSword\nEntries[2].Entry.Level = 10\nEntries[2].Entry.Item = DawnPotion\nEntries[2].Entry.Count = 2");
    d.mk(b"LVLI", "LItemDawnAll", "Flags = 4\nEntries[0].Entry.Item = DawnCuirass\nEntries[1].Entry.Item = LItemDawn");
    let chest = d.mk(b"CONT", "DawnChest", "Name = Smith's Chest\nModel = furniture\\chest.nif\nItems[0].Item.Item = Gold001\nItems[0].Item.Count = 50\nItems[1].Item.Item = LItemDawnAll\nItems[2].Item.Item = DawnKey");
    d.mk(b"OTFT", "DawnOutfit", "Items[0] = DawnCuirass");
    // Пусто в 10 % случаев; остальное поровну между тремя, потому что список берёт и всё, что ниже уровня.
    for (level, swords) in [(1, 0.0), (20, 0.3)] {
        let (got, notes) = d.s.loot(chest, level, 7);
        let part = got[0].shares.iter().find(|x| x.key == sword).map_or(0.0, |x| x.chance);
        assert!((part - swords).abs() < 0.01 && notes.is_empty(), "уровень {level}: {part} {notes:?}");
    }

    // Глобальная переменная, настройка игры, список форм.
    d.mk(b"GLOB", "DawnPriceMult", "Type = 102\nValue = 1.25");
    d.mk(b"GMST", "fDawnSmithBonus", "Value = 0.2");
    d.mk(b"FLST", "DawnWeapons", "Forms[0] = DawnSword\nForms[1] = DawnDagger\nForms[2] = DawnGreatsword");

    // Авторасчёт цен по правилам игры.
    let magic = [spell, ench, potion, scroll];
    let before: Vec<_> = magic.iter().map(|k| d.s.auto(*k)).collect();
    assert!(before.iter().flatten().any(|s| s.have != s.want), "{before:?}");
    d.s.write_auto(&magic).unwrap();
    assert!(magic.iter().flat_map(|k| d.s.auto(*k)).all(|s| s.have == s.want));
    let _ = (light, boom, bolt, burn, heal, skill);

    let d = d.ship(&shop);
    assert_eq!(d.s.read_magic(d.k("DawnfireSpell")), "Dawnfire burns for 25 points for 4 seconds.");
    assert_eq!(d.s.stars(d.k("AVSmithing")).unwrap().len(), 3);
}
