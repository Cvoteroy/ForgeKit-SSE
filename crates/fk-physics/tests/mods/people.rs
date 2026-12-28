//! Мод 4. «Спутница Эйра»: своя раса, внешность из частей и ползунков, готовое лицо, распорядок дня, стиль боя, отряд по уровню.
use super::kit::*;
use fk_core::face;
use fk_core::place::Site;
use fk_core::race::RaceWith;
use fk_core::reports::Scope;
use fk_core::session::*;
use fk_core::tree::Val;
use fk_core::world::Spot;
use fk_model::assets::Assets;
use fk_model::facegen::{self, Shop as Studio};

const POINTS: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];

#[test]
fn a_companion_mod() {
    let shop = Shop::open("people");
    shop.models();
    let put = |p: &str, b: Vec<u8>| { let p = shop.data.join(p); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, b).unwrap() };
    put("meshes/eira/head.nif", crate::common::part(4, &POINTS));
    put("meshes/eira/hair.nif", crate::common::part(6, &POINTS));
    put("meshes/eira/races.tri", crate::common::tri(3, &[("NordRace", [100, 0, 0]), ("EiraRace", [100, 0, 0])]));
    put("meshes/eira/head.tri", crate::common::tri(3, &[("Aah", [9000, 0, 0]), ("SkinnyMorph", [0, 100, 0])]));
    put("meshes/eira/chargen.tri", crate::common::tri(3, &[("NoseShort", [0, 0, 100]), ("NoseLong", [0, 0, -100])]));
    shop.picture("textures/eira/mask.dds", [255, 255, 255]);
    let mut d = shop.plugin("Eira.esp", &["Skyrim.esm"]);
    d.parts();

    // Раса — копия нордской со своим именем и способностью. Списки частей головы основы дополняются сами.
    let nord = d.k("NordRace");
    let list = d.mk(b"FLST", "HeadPartsNordish", "Forms[0] = NordRace");
    d.mk(b"HDPT", "NordBraid", "Name = Nord Braid\nFlags = 5\nType = 3\nModel = eira\\hair.nif\nValidRaces = HeadPartsNordish");
    let (race, touched) = d.s.create_race("EiraRace", nord, RaceWith { heads: true }).unwrap();
    println!("раса: списков дополнено {touched}");
    assert_eq!(d.s.form_of(list, "Forms[1]"), Some(race));
    d.mk(b"MGEF", "FrostBlood", "Name = Frost Blood\nData.ActorValue = 43\nData.CastType = 0\nData.Delivery = 0");
    d.mk(b"SPEL", "EiraBlood", "Name = Frost Blood\nData.Type = 4\nData.CastType = 0\nData.Delivery = 0\nEffects[0].Effect = FrostBlood\nEffects[0].Data.Magnitude = 50");
    d.put(race, "Name = Daughter of Frost\nActorEffects[0] = EiraBlood\nDATA.StartingHealth = 120\nDATA.FemaleHeight = 1.04");
    d.put(race, "HeadData.FemaleHeadData.TintMasks[0].Index = 1\nHeadData.FemaleHeadData.TintMasks[0].FileName = eira\\mask.dds\nHeadData.FemaleHeadData.TintMasks[0].MaskType = 6");

    // Внешность: голова и причёска со своими цветами.
    d.mk(b"CLFM", "EiraHairColor", "Name = Ash\nCNAM = 0x8A8078");
    d.mk(b"TXST", "EiraHeadSkin", "Diffuse = eira\\head.dds\nNormalGloss = eira\\head_n.dds");
    d.mk(b"HDPT", "EiraHead", "Name = Head\nFlags = 5\nType = 1\nModel = eira\\head.nif\nTextureSet = EiraHeadSkin\nValidRaces = HeadPartsNordish\nParts[0].PartType = 0\nParts[0].Filename = eira\\races.tri\nParts[1].PartType = 1\nParts[1].Filename = eira\\head.tri\nParts[2].PartType = 2\nParts[2].Filename = eira\\chargen.tri");
    d.mk(b"HDPT", "EiraHair", "Name = Braid\nFlags = 5\nType = 3\nModel = eira\\hair.nif\nValidRaces = HeadPartsNordish");

    // Класс, стиль боя, фракции, голос.
    d.mk(b"CLAS", "EiraClass", "Name = Frost Warden\nData.OneHanded = 3\nData.Block = 2\nData.Restoration = 1\nData.HealthWeight = 3\nData.MagickaWeight = 1\nData.StaminaWeight = 2");
    d.mk(b"CSTY", "EiraStyle", "General.Offensive = 0.4\nGeneral.Defensive = 0.8\nGeneral.Melee = 2\nMeleeData.Bash = 1.5");
    d.mk(b"FACT", "EiraFriends", "Name = Eira's Friends\nRelations[0].Faction = BanditFaction\nRelations[0].Reaction = 1");
    d.mk(b"VTYP", "FemaleEira", "Flags = 3");
    d.mk(b"ARMA", "EiraCoatAA", "Body.Slots = 4\nRace = DefaultRace\nRaces[0] = NordRace\nRaces[1] = EiraRace\nFemaleModel = armor\\eira\\coat_1.nif\nData.FemaleSlider = 2");
    d.mk(b"ARMO", "EiraCoat", "Name = Frost Coat\nBody.Slots = 4\nBody.ArmorType = 0\nRace = DefaultRace\nArmorRating = 24\nArmature[0] = EiraCoatAA\nFemaleModel = kit\\crate.nif");
    d.mk(b"OTFT", "EiraOutfit", "Items[0] = EiraCoat");

    // Распорядок: образец пакета с одним входом «место» и два пакета по нему.
    let q = d.mk(b"QUST", "EiraQuest", "Name = Eira\nGeneral.Flags = 0x11\nReferenceAlias[0].AliasName = Eira");
    let home = d.s.create_cell("EiraHome").unwrap();
    d.put(home, "Name = Eira's Hut");
    for (x, y) in [(-256.0, -256.0), (256.0, -256.0), (-256.0, 256.0), (256.0, 256.0)] { d.at("KitFloor", home, [x, y, -16.0], 0.0); }
    let bed = d.at("XMarkerHeading", home, [200.0, 200.0, 0.0], 0.0);
    d.s.edit(bed, &[EOp::Set("EditorID".into(), EVal::Val(Val::Str("EiraBed".into())))]).unwrap();
    let t = d.mk(b"PACK", "EiraStayTemplate", "PackData.Type = 19\nCounter.DataInputCount = 1\nPackageData.DataInputValues[0].Type = Location\nPackageData.DataInputValues[0].Location.Type = 0\nPackageData.DataInputValues[0].Location.Radius = 500\nPackageData.Indexes[0] = 0\nNextIndex = 1\nProcedureTree[0].BranchType = Sequence\nProcedureTree[0].Root.BranchCount = 1\nProcedureTree[1].BranchType = Procedure\nProcedureTree[1].ProcedureType = Sandbox\nProcedureTree[1].DataInputIndexes[0] = 0\nDataInputs[0].Index = 0\nDataInputs[0].Name = Place\nDataInputs[0].Public = 1");
    println!("шаги образца: {:?}", d.s.steps(t).unwrap().len());
    assert!(d.s.pack_round_trip(t).unwrap());
    d.s.set_persistent(&[bed], true).unwrap();
    for (n, from, long) in [("EiraNight", 22, 8), ("EiraDay", 6, 16)] {
        let p = d.s.new_package(q, n).unwrap();
        d.s.apply_template(p, t).unwrap();
        d.put(p, &format!("Schedule.Hour = {from}\nSchedule.DurationHours = {long}\nPackageData.DataInputValues[0].Location.Type = 0\nPackageData.DataInputValues[0].Location.Radius = {}", if from == 22 { 64 } else { 800 }));
        // Объект мира выбирают щелчком, а не по имени.
        d.s.edit(p, &[EOp::Set("PackageData.DataInputValues[0].Location.LocationValue".into(), EVal::Form(Some(bed)))]).unwrap();
        assert_eq!(d.s.form_of(p, "Counter.PackageTemplate"), Some(t));
    }

    // Сама Эйра: уровень растёт с игроком, черты лица ползунками, тон кожи слоем.
    let eira = d.mk(b"NPC_", "Eira", "Name = Eira\nShortName = Eira\nConfig.Flags = 0xA3\nConfig.Level = 1.1\nConfig.MinLevel = 6\nConfig.MaxLevel = 60\nRace = EiraRace\nClass = EiraClass\nVoice = FemaleEira\nCombatStyle = EiraStyle\nFactions[0].Faction = EiraFriends\nHeadParts[0] = EiraHead\nHeadParts[1] = EiraHair\nHairColor = EiraHairColor\nDefaultOutfit = EiraOutfit\nItems[0].Item.Item = IronSword\nSpells[0] = EiraBlood\nPackages[0] = EiraNight\nPackages[1] = EiraDay\nAI.Aggression = 0\nAI.Confidence = 4\nAI.Assistance = 2\nWeight = 40\nTints[0].Index = 1\nTints[0].Color = 0xF0D8C8\nTints[0].Value = 0.7");
    assert_eq!(d.val(eira, "Config.Level"), Some(Val::Div(1.1)), "множитель уровня игрока");
    assert_eq!(d.s.tones(Scope::Mine).lines.len(), 1);
    assert_eq!(d.s.fix_tones(&[eira]).unwrap(), 1);
    // Здоровье и навыки по правилам игры.
    d.s.write_auto(&[eira]).unwrap();
    assert!(d.s.auto(eira).iter().all(|x| x.have == x.want));

    // Место в мире: стоит дома, связана с алиасом.
    let me = d.s.place(eira, Site::Cell(home), Spot { pos: [0.0, 0.0, 0.0], ..Default::default() }).unwrap();
    d.s.set_persistent(&[me], true).unwrap();
    d.s.edit(q, &[EOp::Set("ReferenceAlias[0].Reference".into(), EVal::Form(Some(me)))]).unwrap();

    // Враги по уровню: список NPC и ссылка на него.
    for (n, l) in [("FrostRaider", 5), ("FrostRaiderVeteran", 20)] { d.mk(b"NPC_", n, &format!("Name = Raider\nRace = NordRace\nClass = EncClassBanditMelee\nVoice = MaleNord\nConfig.Level = {l}\nFactions[0].Faction = BanditFaction")); }
    d.mk(b"LVLN", "FrostRaiders", "Entries[0].Entry.Level = 1\nEntries[0].Entry.Npc = FrostRaider\nEntries[1].Entry.Level = 18\nEntries[1].Entry.Npc = FrostRaiderVeteran\nFlags = 1");
    d.mk(b"NPC_", "LvlFrostRaider", "Template = FrostRaiders\nConfig.TemplateFlags = 0x7FF\nRace = NordRace\nClass = EncClassBanditMelee\nVoice = MaleNord");
    d.at("LvlFrostRaider", home, [-300.0, -300.0, 0.0], 0.0);
    // Отчёт о том, кого и какого уровня поставит игра, идёт по зонам.
    d.mk(b"ECZN", "FrostZone", "DATA.MinLevel = 6\nDATA.MaxLevel = 30");
    d.put(home, "EncounterZone = FrostZone");
    let r = d.s.spawns(30);
    assert!(r.lines.iter().any(|l| l.cells.iter().any(|c| c.contains("LvlFrostRaider"))), "{}", r.text());

    let d = d.ship(&shop);
    // Лицо: файлы собираются по записи, и их два — голова и тон.
    let need = face::needed(&d.s);
    // Файл нужен каждому, кто не берёт внешность у шаблона, даже с головой своей расы: иначе в игре у него будет тёмное лицо.
    assert_eq!(need.iter().map(|n| n.0).collect::<Vec<_>>(), ["Eira", "FrostRaider", "FrostRaiderVeteran"].map(|n| d.k(n)));
    let a = Assets::open(&shop.data, &[d.name.clone()]);
    let studio = Studio::new(&a);
    let f = &need[0].1;
    let head = studio.head(f).unwrap();
    assert!(head.notes.is_empty(), "{:?}", head.notes);
    let (skin, notes) = studio.skin(f);
    println!("замечания к тону: {notes:?}");
    for (p, b) in [(f.model(), head.nif), (f.tint(), facegen::pack(skin))] { let to = shop.data.join(p.replace('\\', "/")); std::fs::create_dir_all(to.parent().unwrap()).unwrap(); std::fs::write(to, b).unwrap(); }
    assert!(shop.data.join(f.model().replace('\\', "/")).is_file(), "{}", f.model());
}
