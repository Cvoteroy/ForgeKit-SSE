//! Общее для всех модов: папка, заменитель главного файла и запись полей текстом, как в таблице «Массовая правка».
use fk_core::edit::Bulk;
use fk_core::schema::Ty;
use fk_core::session::*;
use fk_core::tree::{find, Kind, Val};
use std::path::{Path, PathBuf};

/// Папка Data. Без `FORGEKIT_MODS` — временная.
pub struct Shop {
    pub data: PathBuf,
    _hold: Option<tempfile::TempDir>,
}
impl Shop {
    pub fn open(name: &str) -> Shop {
        let (root, hold) = match std::env::var_os("FORGEKIT_MODS") {
            Some(d) => (PathBuf::from(d).join(name), None),
            None => { let t = tempfile::tempdir().unwrap(); (t.path().to_path_buf(), Some(t)) }
        };
        let data = root.join("Data");
        if data.exists() { std::fs::remove_dir_all(&data).unwrap() }
        std::fs::create_dir_all(&data).unwrap();
        master(&data);
        Shop { data, _hold: hold }
    }
    /// Новый плагин поверх этих мастеров.
    pub fn plugin(&self, name: &str, masters: &[&str]) -> Desk {
        let order: Vec<String> = masters.iter().map(|m| m.to_string()).collect();
        let s = Session::load(&self.data, &order, ActiveSpec::New { name: name.into(), light: false, version: 1.7 }, "english").unwrap();
        Desk { s, name: name.into(), order, data: self.data.clone() }
    }
    pub fn edit(&self, name: &str, masters: &[&str]) -> Desk {
        let mut order: Vec<String> = masters.iter().map(|m| m.to_string()).collect();
        order.push(name.into());
        let s = Session::load(&self.data, &order, ActiveSpec::Existing(name.into()), "english").unwrap_or_else(|e| panic!("{name}: {e:#}"));
        order.pop();
        Desk { s, name: name.into(), order, data: self.data.clone() }
    }
}
/// Набор построек: пол, стена, ступень, ящик… Модели сделаны здесь же, у каждой настоящее тело Havok.
pub const PARTS: [(&str, [f32; 3], u8, [u8; 3]); 9] = [
    ("Floor", [512.0, 512.0, 16.0], 1, [110, 100, 90]), ("Wall", [512.0, 32.0, 256.0], 1, [120, 115, 110]), ("Step", [256.0, 32.0, 16.0], 1, [90, 85, 80]), ("Pillar", [64.0, 64.0, 256.0], 1, [140, 135, 120]),
    ("Crate", [48.0, 48.0, 48.0], 4, [130, 90, 50]), ("Gate", [128.0, 16.0, 192.0], 1, [80, 50, 30]), ("Chest", [72.0, 40.0, 40.0], 1, [100, 70, 40]), ("Rock", [600.0, 500.0, 300.0], 1, [100, 100, 105]), ("Trunk", [40.0, 40.0, 500.0], 1, [90, 70, 50]),
];
impl Shop {
    pub fn models(&self) {
        std::fs::create_dir_all(self.data.join("meshes/kit")).unwrap();
        std::fs::create_dir_all(self.data.join("textures/kit")).unwrap();
        for (n, size, layer, c) in PARTS {
            let low = n.to_lowercase();
            std::fs::write(self.data.join(format!("meshes/kit/{low}.nif")), crate::common::brick(size, layer, &format!("textures\\kit\\{low}.dds"))).unwrap();
            self.picture(&format!("textures/kit/{low}.dds"), c);
        }
    }
    /// Картинка с лёгким узором, чтобы на снимке были видны швы.
    pub fn picture(&self, path: &str, c: [u8; 3]) {
        const N: usize = 64;
        let px = (0..N * N).map(|i| { let (x, y) = (i % N, i / N); let edge = x < 2 || y < 2; let k = if edge { 0.6 } else { 0.9 + 0.1 * (((x * 7 + y * 13) % 17) as f32 / 17.0) }; let [r, g, b] = c.map(|v| (v as f32 * k) as u8); [r, g, b, 255] }).collect();
        let to = self.data.join(path);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::write(to, fk_model::dds::write(px, N, 7, false)).unwrap();
    }
}
impl Desk {
    /// Записи для набора построек: статики, дверь, сундук и подвижный ящик.
    pub fn parts(&mut self) {
        for (n, size, ..) in PARTS {
            let sig = match n { "Gate" => b"DOOR", "Chest" => b"CONT", "Crate" => b"MSTT", _ => b"STAT" };
            let h = size.map(|x| (x / 2.0) as i32);
            self.mk(sig, &format!("Kit{n}"), &format!("Model = kit\\{}.nif\nBounds.X1 = {}\nBounds.Y1 = {}\nBounds.Z1 = 0\nBounds.X2 = {}\nBounds.Y2 = {}\nBounds.Z2 = {}", n.to_lowercase(), -h[0], -h[1], h[0], h[1], size[2]));
        }
    }
    pub fn at(&mut self, base: &str, cell: Key, pos: [f32; 3], turn: f32) -> Key {
        let b = self.k(base);
        self.s.place(b, fk_core::place::Site::Cell(cell), fk_core::world::Spot { pos, rot: [0.0, 0.0, turn.to_radians()], scale: 1.0 }).unwrap_or_else(|e| panic!("{base}: {e:#}"))
    }
}
/// Рабочее место: открытый плагин.
pub struct Desk {
    pub s: Session,
    pub name: String,
    pub order: Vec<String>,
    pub data: PathBuf,
}
impl Desk {
    pub fn k(&self, edid: &str) -> Key {
        self.s.resolve(edid).unwrap_or_else(|e| panic!("{edid}: {e:#}"))
    }
    /// Новая запись и её поля: по строке на поле, `Effects[0].Data.Magnitude = 15`. Списки и пустые части добавляются сами, как кнопкой «+».
    pub fn mk(&mut self, sig: &[u8; 4], edid: &str, fields: &str) -> Key {
        let k = self.s.create(*sig, edid).unwrap_or_else(|e| panic!("{edid}: {e:#}"));
        self.put(k, fields);
        k
    }
    pub fn put(&mut self, k: Key, fields: &str) {
        for l in fields.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let (p, v) = l.split_once('=').map_or((l, None), |(p, v)| (p.trim(), Some(v.trim())));
            self.grow(k, p);
            let Some(v) = v else { continue };
            let me = self.s.describe(k);
            // Функцию и знак условия, цвет в форме выбирают мышью: в массовой правке их нет.
            let kind = find(&self.s.decode_winner(k).unwrap().1.nodes, p).map(|n| n.kind.clone());
            if let Some(Kind::Leaf(ty @ (Ty::CondOp | Ty::CondFn | Ty::Rgba | Ty::CondParam(_)), _)) = &kind {
                let n = v.strip_prefix("0x").map_or_else(|| v.parse::<i64>().ok(), |h| i64::from_str_radix(h, 16).ok());
                let to = match (ty, n) {
                    (Ty::Rgba, Some(c)) => EVal::Val(Val::Bytes(vec![(c >> 16) as u8, (c >> 8) as u8, c as u8, 0])),
                    (_, Some(n)) => EVal::Val(Val::Int(n)),
                    (_, None) => EVal::Form(Some(self.k(v))),
                };
                self.s.edit(k, &[EOp::Set(p.into(), to)]).unwrap_or_else(|e| panic!("{me} {p} = {v}: {e:#}"));
                continue;
            }
            let r = self.s.bulk(&[k], p, &Bulk::Assign(v.into())).unwrap_or_else(|e| panic!("{me} {p} = {v}: {e:#}"));
            assert!(r.changed + r.skipped == 1 && r.errors.is_empty(), "{me} {p}");
            // Пропуск бывает, когда значение уже такое. Если поля нет, пропуск — ошибка.
            let (_, d) = self.s.decode_winner(k).unwrap();
            assert!(matches!(find(&d.nodes, p).map(|n| &n.kind), Some(Kind::Leaf(..))), "{me}: поля {p} нет");
        }
    }
    /// Добавить всё, чего не хватает на пути к полю.
    fn grow(&mut self, k: Key, path: &str) {
        let mut at = String::new();
        for part in path.split('.') {
            let (name, i) = part.strip_suffix(']').and_then(|p| p.split_once('[')).map_or((part, None), |(n, i)| (n, Some(i.parse::<usize>().unwrap())));
            if !at.is_empty() { at.push('.') }
            at.push_str(name);
            let look = |s: &Session| -> Option<(bool, usize)> { let (_, d) = s.decode_winner(k).ok()?; let n = find(&d.nodes, &at)?; Some((matches!(n.kind, Kind::Missing(_)), n.children.len())) };
            let me = self.s.describe(k);
            for _ in 0..200 {
                let Some((missing, n)) = look(&self.s) else { panic!("{me}: нет места {at}") };
                if !missing && i.is_none_or(|i| n > i) { break }
                self.s.edit(k, &[EOp::Add(at.clone())]).unwrap_or_else(|e| panic!("{me}: добавить {at}: {e:#}"));
            }
            if let Some(i) = i { at.push_str(&format!("[{i}]")) }
        }
    }
    pub fn get(&self, k: Key, path: &str) -> String {
        let (p, d) = self.s.decode_winner(k).unwrap();
        match &find(&d.nodes, path).unwrap_or_else(|| panic!("{}: нет {path}", self.s.describe(k))).kind { Kind::Leaf(t, v) => self.s.fmt_val(p, t, v), x => format!("{x:?}") }
    }
    pub fn val(&self, k: Key, path: &str) -> Option<Val> {
        let (_, d) = self.s.decode_winner(k).ok()?;
        find(&d.nodes, path)?.val().cloned()
    }
    /// Сохранить, открыть заново и убедиться, что программа читает то же самое и замечаний к плагину нет.
    pub fn ship(mut self, shop: &Shop) -> Desk {
        let bad: Vec<String> = self.s.validate().into_iter().map(|i| format!("{:?} {}: {}", i.sev, i.key.map_or(String::new(), |k| self.s.describe(k)), i.text)).collect();
        assert!(bad.is_empty(), "{}: замечания\n{}", self.name, bad.join("\n"));
        self.s.tend_locations(false).unwrap();
        let one = self.s.build().unwrap();
        self.s.save(&self.data.join("../backups"), false).unwrap();
        assert_eq!(std::fs::read(self.data.join(&self.name)).unwrap(), one, "записано не то, что собрано");
        let order: Vec<&str> = self.order.iter().map(|s| s.as_str()).collect();
        let d = shop.edit(&self.name, &order);
        assert!(d.s.unknown().is_empty(), "{}: нераспознанное {:?}", self.name, d.s.unknown());
        assert_eq!(d.s.build().unwrap(), one, "{}: перечитанный плагин собирается иначе", self.name);
        d
    }
}

/// Заменитель `Skyrim.esm`: только то, без чего мод не сделать. Номера игрока, маркеров и главного мира — как в игре.
fn master(data: &Path) {
    let s = Session::load(data, &[], ActiveSpec::New { name: "Base.esm".into(), light: false, version: 1.71 }, "english").unwrap();
    let mut d = Desk { s, name: "Base.esm".into(), order: vec![], data: data.into() };
    let mut ids: Vec<(Key, u32)> = vec![];
    let mut known = |d: &mut Desk, sig: &[u8; 4], id: u32, edid: &str, fields: &str| { let k = d.mk(sig, edid, fields); ids.push((k, id)); k };
    known(&mut d, b"MISC", 0xF, "Gold001", "Name = Gold\nData.Value = 1");
    known(&mut d, b"MISC", 0xA, "Lockpick", "Name = Lockpick\nData.Value = 2");
    for (id, e) in [(0x10, "MapMarker"), (0x17, "PlaneMarker"), (0x1F, "RoomMarker"), (0x20, "PortalMarker"), (0x34, "XMarkerHeading"), (0x3B, "XMarker")] { known(&mut d, b"STAT", id, e, "Model = marker.nif"); }
    known(&mut d, b"STAT", 0x21, "CollisionMarker", "Model = marker.nif");
    known(&mut d, b"RACE", 0x19, "DefaultRace", "Name = Default");
    let nord = known(&mut d, b"RACE", 0x13746, "NordRace", "Name = Nord\nDATA.Flags = 3\nDATA.StartingHealth = 50\nDATA.StartingMagicka = 50\nDATA.StartingStamina = 50\nMaleSkeletalModel = actors\\character\\skeleton.nif\nFemaleSkeletalModel = actors\\character\\skeleton female.nif");
    let _ = nord;
    known(&mut d, b"CLAS", 0x13176, "EncClassBanditMelee", "Name = Bandit\nData.OneHanded = 3\nData.HeavyArmor = 1");
    known(&mut d, b"VTYP", 0x13AD2, "MaleNord", "Flags = 1");
    known(&mut d, b"VTYP", 0x13AE7, "FemaleNord", "Flags = 1");
    known(&mut d, b"NPC_", 0x7, "Player", "Name = Prisoner\nRace = NordRace\nClass = EncClassBanditMelee\nVoice = MaleNord");
    for (id, e) in [(0x1E711, "WeapTypeSword"), (0x1E718, "WeapMaterialIron"), (0x1E719, "WeapMaterialSteel"), (0x8F958, "VendorItemWeapon"), (0x6BBD5, "ArmorCuirass"), (0x6BBE3, "ArmorMaterialIron"), (0x6BBD2, "ArmorHeavy"), (0x88105, "CraftingSmithingForge"), (0x88108, "CraftingSmithingSharpeningWheel"), (0xADB78, "CraftingSmithingArmorTable"), (0x130DD, "LocTypeInn"), (0x18EF1, "LocTypeDungeon")] { known(&mut d, b"KYWD", id, e, ""); }
    for (id, e, w) in [(0x5ACE4, "IngotIron", 1), (0x5ACE5, "IngotSteel", 1), (0xDB5D2, "LeatherStrips", 0)] { known(&mut d, b"MISC", id, e, &format!("Name = {e}\nData.Value = 7\nData.Weight = {w}")); }
    known(&mut d, b"EQUP", 0x13F42, "RightHand", "");
    known(&mut d, b"EQUP", 0x13F43, "LeftHand", "");
    known(&mut d, b"EQUP", 0x13F44, "EitherHand", "Parents[0] = RightHand\nParents[1] = LeftHand");
    known(&mut d, b"WEAP", 0x12EB7, "IronSword", "Name = Iron Sword\nGame.Damage = 7\nGame.Value = 25\nGame.Weight = 9\nData.Skill = 6\nCritical.Damage = 3\nEquipType = EitherHand\nKeywords[0] = WeapTypeSword\nKeywords[1] = WeapMaterialIron\nKeywords[2] = VendorItemWeapon\nModel = weapons\\iron\\longsword.nif\nBounds.X1 = -4\nBounds.X2 = 4");
    known(&mut d, b"FACT", 0x13794, "PlayerFaction", "Name = Player");
    known(&mut d, b"FACT", 0x1BCC0, "BanditFaction", "Name = Bandits\nRelations[0].Faction = PlayerFaction\nRelations[0].Reaction = 1");
    known(&mut d, b"MGEF", 0x12FCD, "FireDamageFFAimed", "Name = Fire Damage\nData.Flags = 5\nData.ActorValue = 24\nData.Skill = 20\nData.Resist = 41\nData.Delivery = 2\nData.CastType = 1\nData.BaseCost = 0.4\nDescription = Deals <mag> points of fire damage.");
    known(&mut d, b"AVIF", 0x450, "AVSmithing", "Name = Smithing\nAbbreviation = Smith\nSkillCategory = 1\nSkill.SkillUseMult = 1");
    known(&mut d, b"SMEN", 0x5BB6C, "SMEventChangeLocation", "");
    known(&mut d, b"CLMT", 0x15F, "DefaultClimate", "");
    known(&mut d, b"WTHR", 0x15E, "DefaultWeather", "");
    known(&mut d, b"WATR", 0x18, "DefaultWater", "");
    known(&mut d, b"DOBJ", 0x31, "DefaultObjects", "");
    known(&mut d, b"LTEX", 0xC16, "LDirt01", "");
    let w = d.s.create_world("Tamriel").unwrap();
    d.put(w, "Name = Skyrim");
    ids.push((w, 0x3C));
    // Ячейка, в которой игра держит самого игрока.
    let hold = d.s.create_cell("Elsweyr").unwrap();
    let player = d.k("Player");
    let r = d.s.place(player, fk_core::place::Site::Cell(hold), Default::default()).unwrap();
    d.s.set_persistent(&[r], true).unwrap();
    ids.push((r, 0x14));
    d.s.renumber(&ids).unwrap_or_else(|e| panic!("номера: {e:#}"));
    assert!(d.s.validate().is_empty(), "{:?}", d.s.validate().iter().map(|i| &i.text).collect::<Vec<_>>());
    d.s.save(&data.join("../backups"), false).unwrap();
    // Общая карта навмешей: создать её в программе нельзя, она одна на всю игру. Здесь — пустая, перед группой ячеек.
    let mut b = std::fs::read(data.join("Base.esm")).unwrap();
    let u = |b: &[u8], at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
    let mut at = 24 + u(&b, 4) as usize;
    while &b[at + 8..at + 12] != b"CELL" { at += u(&b, at + 4) as usize }
    let mut navi = b"GRUP".to_vec();
    for v in [58u32, u32::from_le_bytes(*b"NAVI"), 0, 0, 0] { navi.extend(v.to_le_bytes()) }
    navi.extend(b"NAVI");
    for v in [10u32, 0, 0x1_2FB4, 0, 44] { navi.extend(v.to_le_bytes()) }
    navi.extend(b"NVER\x04\0\x0C\0\0\0");
    b.splice(at..at, navi);
    // Заголовок HEDR стоит первым: версия, затем число записей вместе с группами.
    let n = u(&b, 34) + 2;
    b[34..38].copy_from_slice(&n.to_le_bytes());
    std::fs::write(data.join("Skyrim.esm"), b).unwrap();
    std::fs::remove_file(data.join("Base.esm")).unwrap();
}
