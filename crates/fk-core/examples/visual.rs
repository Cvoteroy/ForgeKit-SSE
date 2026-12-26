//! Пробный плагин для наглядных редакторов: навык с деревом перков, анимации, пути камеры, объекты по умолчанию, погода, эффект экрана.
//! Файлов игры в нём нет. cargo run -p fk-core --example visual -- <папка Data>
use fk_core::session::*;
use fk_core::stars;
use fk_core::tree::Val;

/// Квадратная картинка без сжатия; цвет — от места, где края — ±1.
fn dds(n: usize, f: &dyn Fn(f32, f32) -> [u8; 4]) -> Vec<u8> {
    let mut b = b"DDS ".to_vec();
    for v in [124u32, 0x100F, n as u32, n as u32, n as u32 * 4, 0, 1].into_iter().chain([0; 11]).chain([32, 0x41, 0, 32, 0x00FF_0000, 0xFF00, 0xFF, 0xFF00_0000]).chain([0x1000, 0, 0, 0, 0]) { b.extend(v.to_le_bytes()) }
    for y in 0..n { for x in 0..n { let at = |i: usize| (i as f32 + 0.5) / n as f32 * 2.0 - 1.0; let [r, g, bl, a] = f(at(x), at(y)); b.extend([bl, g, r, a]) } }
    b
}

fn main() -> anyhow::Result<()> {
    let dir = std::env::args().nth(1).expect("укажите папку");
    let dir = std::path::Path::new(&dir);
    std::fs::create_dir_all(dir)?;
    let mut s = Session::load(dir, &[], ActiveSpec::New { name: "Visual.esp".into(), light: false, version: 1.7 }, "english")?;
    let text = |t: &str| EVal::Val(Val::Str(t.into()));
    let skill = s.create(*b"AVIF", "AVForging")?;
    s.edit(skill, &[EOp::Set("Name".into(), text("Forging")), EOp::Set("Description".into(), text("How well you work the anvil."))])?;
    let list = [
        ("Apprentice", "Apprentice", [2.0, 0.0], 0, "Items you forge are 20% better."), ("Journeyman", "Journeyman", [2.0, 1.1], 25, "Items you forge are 40% better."),
        ("SteelHand", "Steel Hand", [1.0, 2.0], 30, "Steel armor weighs a quarter less."), ("KeenEdge", "Keen Edge", [3.2, 2.1], 30, "Blades keep their edge longer."),
        ("HeavyHammer", "Heavy Hammer", [0.8, 3.2], 50, "Tempering costs fewer ingots."), ("StarMetal", "Star Metal", [2.1, 3.4], 70, "You can work meteoric iron."),
        ("Whetstone", "Whetstone", [3.5, 3.3], 50, "Sharpening lasts twice as long."), ("Master", "Master of the Anvil", [2.0, 4.6], 100, "Forged items count as legendary."),
    ];
    let mut v = vec![];
    let mut keys = vec![];
    for (id, name, at, _, about) in list {
        let k = s.create(*b"PERK", id)?;
        s.edit(k, &[EOp::Set("Name".into(), text(name)), EOp::Set("Description".into(), text(about))])?;
        stars::add(&mut v, k, at, skill)?;
        keys.push(k);
    }
    for (a, b) in [(1, 2), (2, 3), (2, 4), (3, 5), (3, 6), (4, 6), (4, 7), (6, 8)] {
        stars::link(&mut v, a, b, true)?;
        if (a, b) != (4, 7) { s.require_perk(keys[b as usize - 1], keys[a as usize - 1])? }
    }
    s.set_stars(skill, "demo", &v)?;
    s.create(*b"AVIF", "AVPatience")?;
    // Анимации: действие, под ним ветви.
    let act = s.create(*b"AACT", "ActionForge")?;
    let root = s.sprout(*b"IDLE", "ForgeRoot", Some(act), None)?;
    let mut last = None;
    for n in ["ForgeHeat", "ForgeHammer", "ForgeQuench", "ForgePolish"] { last = Some(s.sprout(*b"IDLE", n, Some(root), last)?) }
    let mut deep = None;
    for n in ["HammerLight", "HammerHeavy"] { deep = Some(s.sprout(*b"IDLE", n, s.resolve("ForgeHammer").ok(), deep)?) }
    let k = s.resolve("HammerHeavy")?;
    s.edit(k, &[EOp::Set("AnimationEvent".into(), text("IdleHammerHeavy"))])?;
    // Камера.
    let shots = ["ShotWide", "ShotClose"].map(|n| s.create(*b"CAMS", n)).into_iter().collect::<anyhow::Result<Vec<_>>>()?;
    let path = s.sprout(*b"CPTH", "ForgeCamera", None, None)?;
    for (i, c) in shots.iter().enumerate() { s.edit(path, &[EOp::Add("CameraShots".into()), EOp::Set(format!("CameraShots[{i}]"), EVal::Form(Some(*c)))])? }
    s.sprout(*b"CPTH", "ForgeCameraNight", None, Some(path))?;
    // Объекты по умолчанию.
    s.create(*b"DOBJ", "DefaultObjects")?;
    let gold = s.create(*b"MISC", "DemoCoin")?;
    s.set_basic(u32::from_le_bytes(*b"GOLD"), Some(gold))?;
    // Эффект экрана: вспышка и угасание.
    let fx = s.create(*b"IMAD", "ForgeFlash")?;
    s.edit(fx, &[EOp::Set("Data.Duration".into(), EVal::Val(Val::F32(3.0)))])?;
    use fk_core::screen::*;
    s.set_lane(fx, FADE, &[(0.0, [1.0, 0.8, 0.4, 0.9]), (0.2, [1.0, 0.7, 0.3, 0.0]), (1.0, [0.0, 0.0, 0.0, 0.0])])?;
    s.set_lane(fx, TINT, &[(0.0, [1.0, 0.5, 0.2, 0.6]), (0.6, [1.0, 0.6, 0.3, 0.3]), (1.0, [1.0, 1.0, 1.0, 0.0])])?;
    s.set_lane(fx, BLUR, &[(0.0, [6.0; 4]), (0.5, [1.0; 4]), (1.0, [0.0; 4])])?;
    s.set_lane(fx, PAIRS, &[(0.0, [0.2; 4]), (1.0, [1.0; 4])])?;
    // Погода.
    s.create(*b"WTHR", "ForgeDusk")?;
    // Записи без моделей: вода, блик, осадки, шейдер эффекта, набор текстур.
    let f = |x: f32| EVal::Val(Val::F32(x));
    let disk = |k: f32, ring: bool| dds(64, &|x, y| { let r = x.hypot(y); let a = if ring { (1.0 - ((r - 0.8) * 8.0).abs()).max(0.0) } else { (1.0 - r).max(0.0).powf(k) }; [255, 255, 255, (a * 255.0) as u8] });
    let put = |n: &str, b: &[u8]| -> anyhow::Result<()> { let p = dir.join("textures/demo").join(n); std::fs::create_dir_all(p.parent().unwrap())?; Ok(std::fs::write(p, b)?) };
    put("glow.dds", &disk(2.0, false))?;
    put("ring.dds", &disk(1.0, true))?;
    put("flake.dds", &disk(0.6, false))?;
    put("weave.dds", &dds(64, &|x, y| { let k = ((x * 12.0).sin() * (y * 12.0).sin() * 0.5 + 0.5) * 255.0; [k as u8, k as u8, k as u8, 255] }))?;
    let lens = s.create(*b"LENS", "ForgeLens")?;
    for (i, (t, size, at, c)) in [("glow", 0.6, 0.0, [1.0, 0.9, 0.7]), ("ring", 0.25, 0.35, [0.4, 0.7, 1.0]), ("glow", 0.12, 0.6, [1.0, 0.5, 0.3]), ("ring", 0.4, 1.0, [0.6, 1.0, 0.7])].into_iter().enumerate() {
        let p = |x: &str| format!("LensFlareSprites[{i}].{x}");
        s.edit(lens, &[EOp::Add("LensFlareSprites".into()), EOp::Set(p("Texture"), text(&format!("demo\\{t}.dds"))), EOp::Set(p("LensFlareData.Width"), f(size)), EOp::Set(p("LensFlareData.Height"), f(size)), EOp::Set(p("LensFlareData.Position"), f(at)), EOp::Set(p("LensFlareData.Tint.Red"), f(c[0])), EOp::Set(p("LensFlareData.Tint.Green"), f(c[1])), EOp::Set(p("LensFlareData.Tint.Blue"), f(c[2]))])?;
    }
    let snow = s.create(*b"SPGD", "ForgeSnow")?;
    s.edit(snow, &[EOp::Set("ParticleTexture".into(), text("demo\\flake.dds")), EOp::Set("Data.GravityVelocity".into(), f(60.0)), EOp::Set("Data.ParticleSizeX".into(), f(6.0)), EOp::Set("Data.ParticleSizeY".into(), f(6.0)), EOp::Set("Data.Type".into(), EVal::Val(Val::Int(1))), EOp::Set("Data.BoxSize".into(), EVal::Val(Val::Int(400))), EOp::Set("Data.ParticleDensity".into(), f(8.0))])?;
    let fx = s.create(*b"EFSH", "ForgeGlowShader")?;
    let c = |r: u8, g: u8, b: u8| EVal::Val(Val::Bytes(vec![r, g, b, 0]));
    let d = |x: &str| format!("DATA.{x}");
    s.edit(fx, &[EOp::Set("FillTexture".into(), text("demo\\weave.dds")), EOp::Set(d("FillTextureEffectColorKey1"), c(255, 120, 30)), EOp::Set(d("FillTextureEffectAlphaFadeInTime"), f(1.0)), EOp::Set(d("FillTextureEffectFullAlphaTime"), f(1.0)), EOp::Set(d("FillTextureEffectFullAlphaRatio"), f(0.8)), EOp::Set(d("FillTextureEffectPersistentAlphaRatio"), f(0.4)), EOp::Set(d("FillTextureEffectTextureAnimationSpeedV"), f(0.3)), EOp::Set(d("EdgeEffectColor"), c(80, 160, 255)), EOp::Set(d("EdgeEffectFallOff"), f(1.5)), EOp::Set(d("EdgeEffectFullAlphaRatio"), f(1.0)), EOp::Set(d("EdgeEffectPersistentAlphaRatio"), f(1.0))])?;
    let set = s.create(*b"TXST", "ForgeSet")?;
    s.edit(set, &[EOp::Set("Diffuse".into(), text("demo\\weave.dds")), EOp::Set("NormalGloss".into(), text("demo\\ring.dds")), EOp::Set("GlowDetailMap".into(), text("demo\\missing.dds"))])?;
    s.create(*b"WATR", "ForgeWater")?;
    s.create(*b"IMGS", "ForgeLook")?;
    s.save(&dir.join("backups"), true)?;
    println!("записей: {}", s.active.records.len());
    Ok(())
}
