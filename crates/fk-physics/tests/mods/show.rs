//! Мод 6. «Зрелища»: эффекты экрана, картинка, звуки и музыка, удары, шаги, анимации, камеры, блики, снег на камнях, сборные статики.
use super::kit::*;
use fk_core::place::Site;
use fk_core::reports::Scope;
use fk_core::session::*;
use fk_core::world::Spot;
use fk_model::nif::graft::{join, solid, split, Part};
use fk_model::nif::raw::Raw;
use fk_model::nif::Transform;
use fk_model::sound;

#[test]
fn a_showcase_mod() {
    let shop = Shop::open("show");
    shop.models();
    let mut d = shop.plugin("Spectacle.esp", &["Skyrim.esm"]);
    d.parts();

    // Экран: вспышка с нарастанием, затемнением и цветом; цветокоррекция ячейки.
    let flash = d.mk(b"IMAD", "DawnFlash", "Data.Animatable = 1\nData.Duration = 2");
    for (i, l) in fk_core::screen::lanes().iter().enumerate() {
        let v: Vec<fk_core::screen::Stop> = [(0.0f32, 1.0f32), (0.5, 0.4), (1.0, 1.0)].iter().map(|(t, k)| (*t, if l.color { [1.0, 0.8, 0.5, *k * 0.3] } else { [l.rest * k + (1.0 - k) * 0.1, 0.0, 0.0, 0.0] })).collect();
        d.s.set_lane(flash, i, &v).unwrap();
    }
    let show = d.s.show(flash).unwrap();
    assert!(show.at(0.5) != show.at(0.0), "посередине вспышка сильнее");
    d.mk(b"IMGS", "DawnLook", "HDR.EyeAdaptSpeed = 3\nHDR.BloomThreshold = 0.6\nHDR.BloomScale = 1.2\nCinematic.Saturation = 1.2\nCinematic.Brightness = 1.05\nCinematic.Contrast = 1.1\nTint.Amount = 0.1\nTint.Color.Red = 1\nDepthOfField.Range = 1000");

    // Эффекты: шейдер, искусство, вспышка на теле, опасная зона, взрыв с осколками.
    d.mk(b"EFSH", "DawnGlowShader", "FillTexture = effects\\dawn.dds\nParticleShaderTexture = effects\\spark.dds");
    d.mk(b"ARTO", "DawnHitArt", "Model = kit\\crate.nif\nArtType = 1");
    d.mk(b"RFCT", "DawnVisual", "EffectData.EffectArt = DawnHitArt\nEffectData.Shader = DawnGlowShader");
    d.mk(b"DEBR", "DawnShards", "Models[0].Data.Percentage = 100\nModels[0].Data.ModelFileName = kit\\crate.nif\nModels[0].Data.HasCollision = 1");
    d.mk(b"LIGH", "DawnFlare", "Data.Radius = 400\nData.Color = 0xFFD0A0");
    d.mk(b"SPEL", "DawnScald", "Name = Scald\nEffects[0].Effect = FireDamageFFAimed\nEffects[0].Data.Magnitude = 5\nData.Delivery = 2");
    d.mk(b"HAZD", "DawnPuddle", "Name = Burning Light\nModel = kit\\crate.nif\nImageSpace = DawnFlash\nData.Limit = 3\nData.Radius = 120\nData.Lifetime = 8\nData.Interval = 1\nData.Spell = DawnScald\nData.Light = DawnFlare");
    d.mk(b"EXPL", "DawnBurst", "Name = Dawn Burst\nImageSpace = DawnFlash\nData.Force = 15\nData.Damage = 25\nData.Radius = 300\nData.Light = DawnFlare\nData.Placed = DawnPuddle");

    // Звук: категория, выход, описание с двумя файлами, метки в музыке.
    let wave = sound::Pcm { rate: 22050, channels: 1, data: vec![0; 22050] }.wav();
    for p in ["sound/fx/dawn/a.wav", "sound/fx/dawn/b.wav", "music/dawn/loop.wav"] { let p = shop.data.join(p); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, &wave).unwrap(); }
    d.mk(b"SNCT", "DawnCategory", "Name = Dawn Effects\nStaticVolumeMultiplier = 1\nDefaultMenuValue = 1");
    d.mk(b"SOPM", "DawnOutput", "Type = 1\nAttenuationValues.MinDistance = 200\nAttenuationValues.MaxDistance = 3000");
    d.mk(b"REVB", "DawnHall", "Data.DecayTimeMs = 1800\nData.Diffusion = 100");
    let bell = d.mk(b"SNDR", "DawnBell", "Category = DawnCategory\nOutputModel = DawnOutput\nSounds[0] = fx\\dawn\\a.wav\nSounds[1] = fx\\dawn\\b.wav\nValues2.FrequencyVariance = 5");
    assert_eq!(d.get(bell, "Sounds[1]"), "fx\\dawn\\b.wav");
    d.mk(b"SOUN", "DawnBellMarker", "SoundDescriptor = DawnBell");
    d.mk(b"MUST", "DawnTrack", "TrackType = 1859641416\nDuration = 1\nTrackFileName = music\\dawn\\loop.wav\nCuePoints[0] = 0.25\nCuePoints[1] = 0.75");
    d.mk(b"MUSC", "DawnMusic", "Data.Priority = 40\nFadeDuration = 2\nMusicTracks[0] = DawnTrack");

    // Материалы, удары и шаги: набор ударов дополняется из другого, шаги раскладываются по видам движения.
    d.mk(b"MATT", "MatDawnSalt", "MaterialName = SaltDawn\nBuoyancy = 0.9");
    d.mk(b"MATT", "MatDawnStone", "MaterialName = StoneDawn\nMaterialParent = MatDawnSalt");
    d.mk(b"IPCT", "DawnSpark", "DATA.EffectDuration = 0.5\nDecalData.MinWidth = 8\nDecalData.MaxWidth = 16\nDecalData.MinHeight = 8\nDecalData.MaxHeight = 16\nDecalData.Depth = 4\nSound1 = DawnBell");
    let salt = d.mk(b"IPDS", "DawnImpactSalt", "Data[0].Material = MatDawnSalt\nData[0].Impact = DawnSpark");
    let all = d.mk(b"IPDS", "DawnImpacts", "Data[0].Material = MatDawnStone\nData[0].Impact = DawnSpark");
    assert_eq!(d.s.impacts_from(all, salt).unwrap(), 1);
    let left = d.mk(b"FSTP", "DawnStepLeft", "ImpactDataSet = DawnImpacts\nTag = FootLeft");
    let right = d.mk(b"FSTP", "DawnStepRight", "ImpactDataSet = DawnImpacts\nTag = FootRight");
    let steps = d.mk(b"FSTS", "DawnSteps", "");
    let mut v = d.s.paces(steps);
    (v[0], v[1], v[3]) = (vec![Some(left), Some(right)], vec![Some(left), Some(right)], vec![Some(left)]);
    d.s.set_steps(steps, &v).unwrap();
    assert_eq!(d.s.paces(steps), v);

    // Деревья: анимации от действия, пути камеры с двумя кадрами.
    let act = d.mk(b"AACT", "ActionDawn", "");
    let root = d.s.sprout(*b"IDLE", "DawnIdleRoot", Some(act), None).unwrap();
    let bow = d.s.sprout(*b"IDLE", "DawnBow", Some(root), None).unwrap();
    let wave_ = d.s.sprout(*b"IDLE", "DawnWave", Some(root), Some(bow)).unwrap();
    d.put(bow, "AnimationEvent = IdleBow\nFileName = Actors\\Character\\Behaviors\\0_Master.hkx");
    d.s.graft(wave_, Some(root), None).unwrap();
    assert_eq!(d.s.grove(*b"IDLE").of(Some(root)), [wave_, bow], "порядок в дереве — порядок проверки игрой");
    d.mk(b"CAMS", "DawnShotWide", "Data.MaxTime = 4\nData.MinTime = 1\nData.TimeMultipliers.Global = 1");
    d.mk(b"CAMS", "DawnShotClose", "Data.MaxTime = 2\nData.TimeMultipliers.Global = 0.5\nImageSpaceModifier = DawnFlash");
    let path = d.s.sprout(*b"CPTH", "DawnPath", None, None).unwrap();
    d.put(path, "CameraShots[0] = DawnShotWide\nCameraShots[1] = DawnShotClose");

    // Свет и небо: блик, лучи, осадки; дополнения и тряпичная кукла; слой столкновений; растение, экран загрузки.
    d.mk(b"LENS", "DawnLens", "LensFlareSprites[0].Texture = effects\\flare.dds\nLensFlareSprites[1].Texture = effects\\ring.dds\nLensFlareSprites[1].LensFlareData.Position = 0.5");
    d.mk(b"VOLI", "DawnRays", "Intensity = 1.5\nRed = 1\nGreen = 0.9\nBlue = 0.7");
    d.mk(b"SPGD", "DawnMotes", "ParticleTexture = effects\\mote.dds\nData.GravityVelocity = 60\nData.ParticleSizeX = 2\nData.ParticleSizeY = 2\nData.OfSubtexturesX = 1\nData.OfSubtexturesY = 1\nData.BoxSize = 2000\nData.ParticleDensity = 3");
    d.mk(b"WTHR", "DawnWeather", "PrecipitationType = DawnMotes\nVolumetricLighting.Day = DawnRays\nImageSpaces.Day = DawnLook");
    d.mk(b"ADDN", "DawnAddon", "Model = kit\\crate.nif\nIndex = 9001");
    d.mk(b"COLL", "L_DAWN", "Description = Dawn layer\nIndex = 60\nName = L_DAWN");
    d.mk(b"INGR", "DawnSaltPinch", "Name = Pinch of Salt\nModel = kit\\crate.nif");
    d.mk(b"FLOR", "DawnSaltBush", "Name = Salt Bush\nModel = kit\\trunk.nif\nIngredient = DawnSaltPinch");
    d.mk(b"LSCR", "DawnLoading", "Description = The sun rises over the salt.\nLoadingScreenNIF = KitPillar");
    d.mk(b"MOVT", "DawnWalk", "");
    d.mk(b"TACT", "DawnStatue", "Name = Whispering Statue\nModel = kit\\pillar.nif\nVoiceType = MaleNord");
    // Объект по умолчанию: своё золото вместо обычного — запись одна на всю игру, поэтому правится через своё окно.
    println!("объектов по умолчанию: {}", d.s.basics().len());

    // Снег на камне и сборка из четырёх плит в одну статику, а потом обратно.
    d.mk(b"MATO", "DawnSnow", "Model = kit\\rock.nif");
    let cell = d.s.create_cell("DawnStage").unwrap();
    d.put(cell, "Name = Dawn Stage\nImageSpace = DawnLook\nMusicType = DawnMusic");
    let tpl = d.mk(b"LGTM", "DawnStageLight", "");
    d.s.light_from_cell(tpl, cell).unwrap();
    let tiles: Vec<Key> = [(0.0, 0.0), (512.0, 0.0), (0.0, 512.0), (512.0, 512.0)].map(|(x, y)| d.at("KitFloor", cell, [x, y, 0.0], 0.0)).to_vec();
    assert!(tiles.iter().all(|k| d.s.unpilable(*k).is_none()));
    // Настоящая склейка: четыре плиты в одной модели, каждая со своим телом; по именам узлов её потом разбирают.
    let one = Raw::read(&std::fs::read(shop.data.join("meshes/kit/floor.nif")).unwrap()).unwrap();
    let parts: Vec<Part> = [(-256.0, -256.0), (256.0, -256.0), (-256.0, 256.0), (256.0, 256.0)].iter().enumerate().map(|(i, (x, y))| Part { model: &one, name: format!("Tile{i}"), at: Transform { t: [*x, *y, 0.0], ..Default::default() } }).collect();
    let glued = join("DawnFloor", &parts).unwrap();
    assert!(split(&glued).len() == 4 && solid(&glued));
    std::fs::create_dir_all(shop.data.join("meshes/scol/Spectacle.esp")).unwrap();
    std::fs::write(shop.data.join("meshes/scol/Spectacle.esp/DawnFloor.nif"), glued.write()).unwrap();
    let body = fk_core::pile::Body { model: "scol\\Spectacle.esp\\DawnFloor.nif".into(), bounds: [[-512.0, -512.0, 0.0], [512.0, 512.0, 16.0]], far: Default::default(), nav: None };
    let whole = d.s.pile(&tiles, "DawnFloor", &body, Spot { pos: [256.0, 256.0, 0.0], ..Default::default() }).unwrap();
    assert_eq!(d.s.placed_in(cell).len(), 1);
    let floor = d.k("KitFloor");
    // Сборку пересобрали: у всех копий сразу новая модель и новые границы.
    let base = d.s.placed(whole).unwrap().base.unwrap();
    d.s.repile(base, &fk_core::pile::Body { bounds: [[-512.0, -512.0, 0.0], [512.0, 512.0, 20.0]], ..body.clone() }).unwrap();
    assert_eq!(d.get(base, "Bounds.Z2"), "20");
    let back = d.s.unpile(whole, &[(floor, Spot::default()), (floor, Spot { pos: [512.0, 0.0, 0.0], ..Default::default() })]).unwrap();
    assert_eq!((back.len(), d.s.placed_in(cell).len()), (2, 2));
    // Дальние модели по имени.
    let rock = d.k("KitRock");
    let files = ["meshes\\lod\\kit\\rock_lod_0.nif".to_string(), "meshes\\lod\\kit\\rock_lod_1.nif".to_string()];
    let far = fk_model::lodgen::guess_far("kit\\rock.nif", &files);
    d.s.set_far(rock, &far).unwrap();
    assert_eq!(d.s.far_of(rock)[0], "lod\\kit\\rock_lod_0.nif");
    d.s.place(rock, Site::Cell(cell), Spot { pos: [0.0, 900.0, 0.0], ..Default::default() }).unwrap();

    assert!(d.s.cell_faults(Scope::Mine).lines.is_empty(), "{}", d.s.cell_faults(Scope::Mine).text());
    let d = d.ship(&shop);
    assert_eq!(d.s.paces(d.k("DawnSteps"))[1].len(), 2);
}
