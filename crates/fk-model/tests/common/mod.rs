//! Маленькая голова из трёх точек и файл морфов к ней: настоящих файлов игры в проекте нет.
fn u(o: &mut Vec<u8>, v: u32) { o.extend(v.to_le_bytes()) }
fn f(o: &mut Vec<u8>, v: &[f32]) { v.iter().for_each(|x| o.extend(x.to_le_bytes())) }
fn text(o: &mut Vec<u8>, s: &str) { u(o, s.len() as u32); o.extend(s.as_bytes()) }
const EYE: [f32; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

/// Модель части головы: кость, форма, кожа, шейдер вида `kind`, набор текстур.
pub fn part(kind: u32, points: &[[f32; 3]]) -> Vec<u8> {
    let node = |name: u32, t: [f32; 3], kids: &[u32]| {
        let mut b = vec![];
        for v in [name, 0, u32::MAX, 14] { u(&mut b, v) }
        f(&mut b, &t);
        f(&mut b, &EYE);
        f(&mut b, &[1.0]);
        u(&mut b, u32::MAX);
        u(&mut b, kids.len() as u32);
        kids.iter().for_each(|k| u(&mut b, *k));
        u(&mut b, 0);
        b
    };
    let n = points.len();
    let mut shape = vec![];
    for v in [2, 0, u32::MAX, 14] { u(&mut shape, v) }
    f(&mut shape, &[0.0, 0.0, 120.0]);
    f(&mut shape, &EYE);
    f(&mut shape, &[1.0]);
    u(&mut shape, u32::MAX);
    f(&mut shape, &[0.0, 0.0, 0.0, 9.0]);
    for v in [3, 6, u32::MAX] { u(&mut shape, v) }
    // Описание вершины: одни кости, место вершин лежит отдельно.
    let desc = 3u64 | 1 << 46 << 4;
    shape.extend(desc.to_le_bytes());
    shape.extend(0u16.to_le_bytes());
    shape.extend((n as u16).to_le_bytes());
    u(&mut shape, 0);
    u(&mut shape, 0);
    u(&mut shape, n as u32 * 16);
    for p in points { f(&mut shape, p); f(&mut shape, &[0.5]) }
    let mut skin = vec![];
    for v in [4, 5, 0, 1, 1, 1] { u(&mut skin, v) }
    skin.extend([0, 1, 230, 0]);
    let mut data = vec![];
    f(&mut data, &EYE);
    f(&mut data, &[0.0, 0.0, 0.0, 1.0]);
    u(&mut data, 1);
    data.push(1);
    f(&mut data, &EYE);
    f(&mut data, &[0.0, 0.0, 0.0, 1.0]);
    f(&mut data, &[0.0; 4]);
    data.extend((n as u16).to_le_bytes());
    for i in 0..n { data.extend((i as u16).to_le_bytes()); f(&mut data, &[1.0]) }
    let mut cut = vec![];
    for v in [0, 0, 0, 0, 0] { u(&mut cut, v) }
    let mut shader = vec![];
    for v in [kind, u32::MAX, 0, u32::MAX, 0x8240_1703, 0x8021] { u(&mut shader, v) }
    f(&mut shader, &[0.0, 0.0, 1.0, 1.0]);
    u(&mut shader, 7);
    f(&mut shader, &[0.0, 0.0, 0.0, 1.0]);
    u(&mut shader, 3);
    f(&mut shader, &[1.0, 0.0, 33.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0]);
    if matches!(kind, 5 | 6) { f(&mut shader, &[1.0, 1.0, 1.0]) }
    let mut set = vec![];
    u(&mut set, 9);
    for i in 0..9 { text(&mut set, if i < 2 { ["textures\\old.dds", "textures\\old_n.dds"][i] } else { "" }) }
    let blocks = [("NiNode", node(0, [0.0; 3], &[1, 2])), ("NiNode", node(1, [0.0, -1.5, 120.0], &[])), ("BSDynamicTriShape", shape), ("BSDismemberSkinInstance", skin), ("NiSkinData", data), ("NiSkinPartition", cut), ("BSLightingShaderProperty", shader), ("BSShaderTextureSet", set)];
    file(&blocks, &["Scene", "NPC Head [Head]", "HeadShape"])
}
/// Файл морфов: каждый сдвигает все точки на одно и то же.
pub fn tri(points: usize, morphs: &[(&str, [i16; 3])]) -> Vec<u8> {
    let mut o = b"FRTRI003".to_vec();
    for v in [points, 0, 0, 0, 0, 0, 0, morphs.len(), 0, 0, 0, 0, 0, 0] { u(&mut o, v as u32) }
    (0..points).for_each(|_| f(&mut o, &[0.0; 3]));
    for (n, d) in morphs {
        u(&mut o, n.len() as u32 + 1);
        o.extend(n.as_bytes());
        o.push(0);
        f(&mut o, &[0.01]);
        (0..points).for_each(|_| d.iter().for_each(|x| o.extend(x.to_le_bytes())));
    }
    o
}
/// Неподвижная модель из квадрата 100 на 100 с двумя текстурами.
#[allow(dead_code)]
pub fn slab() -> Vec<u8> {
    let mut node = vec![];
    for v in [0, 0, u32::MAX, 14] { u(&mut node, v) }
    f(&mut node, &[0.0; 3]);
    f(&mut node, &EYE);
    f(&mut node, &[1.0]);
    for v in [u32::MAX, 1, 1, 0] { u(&mut node, v) }
    let mut shape = vec![];
    for v in [1, 0, u32::MAX, 14] { u(&mut shape, v) }
    f(&mut shape, &[0.0, 0.0, 10.0]);
    f(&mut shape, &EYE);
    f(&mut shape, &[2.0]);
    u(&mut shape, u32::MAX);
    f(&mut shape, &[0.0, 0.0, 0.0, 71.0]);
    for v in [u32::MAX, 2, u32::MAX] { u(&mut shape, v) }
    shape.extend(0x0001_B000_0065_0407u64.to_le_bytes());
    shape.extend([2, 0, 4, 0]);
    u(&mut shape, 4 * 28 + 12);
    for (x, y) in [(0.0, 0.0), (50.0, 0.0), (50.0, 50.0), (0.0, 50.0)] {
        f(&mut shape, &[x, y, 0.0, 0.0]);
        shape.extend([0, 0, 0, 0x3C, 128, 128, 255, 255, 255, 128, 128, 128]);
    }
    for i in [0u16, 1, 2, 0, 2, 3] { shape.extend(i.to_le_bytes()) }
    u(&mut shape, 0);
    let mut shader = vec![];
    for v in [0, u32::MAX, 0, u32::MAX, 0x8040_0000, 5] { u(&mut shader, v) }
    f(&mut shader, &[0.0, 0.0, 1.0, 1.0]);
    u(&mut shader, 3);
    f(&mut shader, &[0.0, 0.0, 0.0, 1.0]);
    u(&mut shader, 3);
    f(&mut shader, &[1.0, 0.0, 33.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0]);
    let mut set = vec![];
    u(&mut set, 9);
    for i in 0..9 { text(&mut set, if i < 2 { ["textures\\lod\\wall.dds", "textures\\lod\\wall_n.dds"][i] } else { "" }) }
    file(&[("NiNode", node), ("BSTriShape", shape), ("BSLightingShaderProperty", shader), ("BSShaderTextureSet", set)], &["Scene", "Slab"])
}
/// Коробка с картинкой и настоящим телом Havok; дно на нуле. `layer` — слой столкновений: 1 — стены, 4 — мелкие вещи.
#[allow(dead_code)]
pub fn brick(size: [f32; 3], layer: u8, picture: &str) -> Vec<u8> {
    let half = size.map(|x| x / 2.0);
    let node = {
        let mut o = vec![];
        for v in [0, 0, u32::MAX, 14] { u(&mut o, v) }
        f(&mut o, &[0.0; 3]);
        f(&mut o, &EYE);
        f(&mut o, &[1.0]);
        for v in [4, 1, 1, 0] { u(&mut o, v) }
        o
    };
    let mut shape = vec![];
    for v in [1, 0, u32::MAX, 14] { u(&mut shape, v) }
    f(&mut shape, &[0.0; 3]);
    f(&mut shape, &EYE);
    f(&mut shape, &[1.0]);
    u(&mut shape, u32::MAX);
    f(&mut shape, &[0.0, 0.0, half[2], half.iter().map(|x| x * x).sum::<f32>().sqrt()]);
    for v in [u32::MAX, 2, u32::MAX] { u(&mut shape, v) }
    shape.extend(0x0001_B000_0065_0407u64.to_le_bytes());
    shape.extend([12, 0, 24, 0]);
    u(&mut shape, 24 * 28 + 72);
    let byte = |x: f32| ((x + 1.0) * 127.5).round() as u8;
    // Грань: ось, на которую она смотрит, и две оси рисунка.
    let faces: Vec<([f32; 3], [f32; 3], [f32; 3])> = (0..3).flat_map(|k| [1.0f32, -1.0].map(|s| {
        let axis = |i: usize, v: f32| std::array::from_fn(|j| if j == i { v } else { 0.0 });
        (axis(k, s), axis((k + 1) % 3, s), axis((k + 2) % 3, 1.0))
    })).collect();
    for (n, a, b) in &faces {
        for (x, y) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p: [f32; 3] = std::array::from_fn(|i| (n[i] + a[i] * x + b[i] * y) * half[i] + if i == 2 { half[2] } else { 0.0 });
            f(&mut shape, &[p[0], p[1], p[2], b[0]]);
            for v in [x, y] { shape.extend((if v > 0.0 { 0x4000u16 } else { 0 }).to_le_bytes()) }
            shape.extend([byte(n[0]), byte(n[1]), byte(n[2]), byte(b[1]), byte(a[0]), byte(a[1]), byte(a[2]), byte(b[2])]);
        }
    }
    for i in 0..6u16 { for k in [0, 1, 2, 0, 2, 3] { shape.extend((i * 4 + k).to_le_bytes()) } }
    u(&mut shape, 0);
    let mut shader = vec![];
    for v in [0, u32::MAX, 0, u32::MAX, 0x8040_0000, 5] { u(&mut shader, v) }
    f(&mut shader, &[0.0, 0.0, 1.0, 1.0]);
    u(&mut shader, 3);
    f(&mut shader, &[0.0, 0.0, 0.0, 1.0]);
    u(&mut shader, 3);
    f(&mut shader, &[1.0, 0.0, 33.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0]);
    let mut set = vec![];
    u(&mut set, 9);
    for i in 0..9 { text(&mut set, if i == 0 { picture } else { "" }) }
    let mut hit = vec![];
    u(&mut hit, 0);
    hit.extend(129u16.to_le_bytes());
    u(&mut hit, 5);
    let mut body = vec![];
    u(&mut body, 6);
    body.extend([layer, 0, 0, 0]);
    body.extend([0; 44]);
    f(&mut body, &[0.0, 0.0, half[2] / 69.99125, 0.0, 0.0, 0.0, 0.0, 1.0]);
    body.extend([0; 96]);
    f(&mut body, &[if layer == 1 { 0.0 } else { 10.0 }, 0.1, 0.05, 1.0, 1.0, 0.5, 0.0, 0.3, 104.4, 31.57, 0.15]);
    body.extend([if layer == 1 { 7 } else { 2 }, 1, 1, 1]);
    body.extend([0; 16]);
    u(&mut body, 0);
    body.extend([0, 0]);
    let mut form = vec![];
    u(&mut form, 0);
    f(&mut form, &[0.0, 0.0, 0.0]);
    f(&mut form, &half.map(|x| x / 69.99125));
    f(&mut form, &[0.0]);
    file(&[("NiNode", node), ("BSTriShape", shape), ("BSLightingShaderProperty", shader), ("BSShaderTextureSet", set), ("bhkCollisionObject", hit), ("bhkRigidBodyT", body), ("bhkBoxShape", form)], &["Scene", "Box"])
}
/// Модель кадра камеры: узел едет от одного места к другому за `long` секунд.
#[allow(dead_code)]
pub fn dolly(from: [f32; 3], to: [f32; 3], long: f32) -> Vec<u8> {
    let node = |name: u32, ctl: u32, t: [f32; 3], kids: &[u32]| {
        let mut o = vec![];
        for v in [name, 0, ctl, 14] { u(&mut o, v) }
        f(&mut o, &t);
        f(&mut o, &EYE);
        f(&mut o, &[1.0]);
        u(&mut o, u32::MAX);
        u(&mut o, kids.len() as u32);
        kids.iter().for_each(|k| u(&mut o, *k));
        u(&mut o, 0);
        o
    };
    let mut ctl = vec![];
    u(&mut ctl, u32::MAX);
    ctl.extend(0x000Cu16.to_le_bytes());
    f(&mut ctl, &[1.0, 0.0, 0.0, long]);
    for v in [1, 3] { u(&mut ctl, v) }
    let mut interp = vec![];
    f(&mut interp, &[from[0], from[1], from[2], 1.0, 0.0, 0.0, 0.0, 1.0]);
    u(&mut interp, 4);
    let mut keys = vec![];
    for v in [0, 2, 1] { u(&mut keys, v) }
    f(&mut keys, &[0.0, from[0], from[1], from[2], long, to[0], to[1], to[2]]);
    u(&mut keys, 0);
    file(&[("NiNode", node(0, u32::MAX, [0.0; 3], &[1])), ("NiNode", node(1, 2, from, &[])), ("NiTransformController", ctl), ("NiTransformInterpolator", interp), ("NiTransformData", keys)], &["Scene Root", "Camera01"])
}
/// Неподвижная камера: в файле один узел и больше ничего.
#[allow(dead_code)]
pub fn tripod(name: &str, at: [f32; 3]) -> Vec<u8> {
    let mut o = vec![];
    for v in [0, 0, u32::MAX, 14] { u(&mut o, v) }
    f(&mut o, &at);
    f(&mut o, &EYE);
    f(&mut o, &[1.0]);
    for v in [u32::MAX, 0, 0] { u(&mut o, v) }
    file(&[("NiNode", o)], &[name])
}
fn file(blocks: &[(&str, Vec<u8>)], names: &[&str]) -> Vec<u8> {
    let mut o = b"Gamebryo File Format, Version 20.2.0.7\n".to_vec();
    u(&mut o, 0x1402_0007);
    o.push(1);
    for v in [12, blocks.len() as u32, 100] { u(&mut o, v) }
    o.extend([1, 0, 1, 0, 1, 0]);
    o.extend((blocks.len() as u16).to_le_bytes());
    blocks.iter().for_each(|b| text(&mut o, b.0));
    (0..blocks.len()).for_each(|i| o.extend((i as u16).to_le_bytes()));
    blocks.iter().for_each(|b| u(&mut o, b.1.len() as u32));
    u(&mut o, names.len() as u32);
    u(&mut o, 15);
    names.iter().for_each(|n| text(&mut o, n));
    u(&mut o, 0);
    blocks.iter().for_each(|b| o.extend(&b.1));
    u(&mut o, 1);
    u(&mut o, 0);
    o
}
