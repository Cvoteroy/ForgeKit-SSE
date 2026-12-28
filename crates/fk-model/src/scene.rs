//! Из блоков NIF — список форм, готовых к рисованию: вершины, материал, место, кости.
use crate::nif::{Block, Effect, Lighting, Nif, Ref, Transform, Verts};
use fk_core::dust::Dust;
use fk_core::water::Water;
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub enum Material {
    Lighting { p: Lighting, textures: Vec<String> },
    Effect(Effect),
    /// Вода; `uv` — рябь идёт по координатам модели, а не по месту в мире.
    Water { look: Box<Water>, uv: bool },
    /// Часть неба; цвета ей даёт погода.
    Sky { texture: String, kind: u32 },
    /// Этот вид материала ещё не поддержан.
    None(String),
}
impl Material {
    pub fn two_sided(&self) -> bool {
        let f = match self {
            Material::Lighting { p, .. } => p.flags[1],
            Material::Effect(e) => e.flags[1],
            Material::Water { .. } | Material::Sky { .. } | Material::None(_) => 0x10,
        };
        f & 0x10 != 0
    }
}

#[derive(Debug, Clone)]
pub struct Bone {
    pub name: String,
    /// Из пространства формы в пространство кости.
    pub offset: Transform,
    /// Место кости в самой модели, если узел есть в файле.
    pub rest: Option<Transform>,
}

#[derive(Debug, Clone)]
pub struct Mesh {
    pub name: String,
    pub world: Transform,
    pub verts: Verts,
    pub tris: Vec<[u16; 3]>,
    pub material: Material,
    /// Флаги и порог `NiAlphaProperty`.
    pub alpha: Option<(u16, u8)>,
    pub bones: Vec<Bone>,
    /// Части тела по порядку треугольников: (номер части, сколько треугольников). Пусто — не разделено.
    pub parts: Vec<(u16, usize)>,
    pub billboard: Option<Billboard>,
    /// Предмет на кости: её имя и место предмета относительно неё.
    pub hang: Option<(String, Transform)>,
    pub at: At,
}

/// Откуда форма взята: номера её блока, материала и прозрачности в файле.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct At {
    pub block: usize,
    pub shader: Ref,
    pub alpha: Ref,
    /// Это частицы: формы у них в файле нет, она меняется каждый кадр.
    pub cloud: bool,
    /// Каркас столкновений: `block` — узел, за которым он следует.
    pub wire: bool,
    /// Метка редактора: в игре её не видно.
    pub sign: bool,
    /// Начерчено программой: в файле такой формы нет, место у неё своё, и за узлами она не следует.
    pub own: bool,
}

/// Узел, который поворачивается к камере вместе со всем, что на нём висит.
#[derive(Debug, Clone, Copy)]
pub struct Billboard {
    pub node: Transform,
    /// Вид поворота из файла.
    pub mode: u16,
    /// Место формы относительно узла.
    pub local: Transform,
}

#[derive(Default, Debug)]
pub struct Scene {
    pub meshes: Vec<Mesh>,
    /// Что показать не удалось и почему.
    pub notes: Vec<String>,
    /// Кость, на которую надевается весь предмет, если он не гнётся вместе с телом.
    pub hangs_on: Option<String>,
    /// Модель травы: прозрачность вершин у неё означает силу ветра.
    pub grass: bool,
    /// Снег или мох сверху; у двухслойного — ещё и материал второй поверхности.
    pub dust: Option<std::sync::Arc<Dust>>,
    pub coat: Option<Box<Coat>>,
}
/// Материал второй поверхности: лёд, мох, свечение.
#[derive(Debug, Clone)]
pub struct Coat {
    pub p: Lighting,
    pub textures: Vec<String>,
    pub alpha: Option<(u16, u8)>,
}
/// Текстуры, которыми игра рисует снег: цвет, неровности, мелкие неровности, шум.
pub const SNOW: [&str; 4] = ["textures\\effects\\projecteddiffuse.dds", "textures\\effects\\projectednormal.dds", "textures\\effects\\projectednormaldetail.dds", "textures\\effects\\projectednoise.dds"];

/// Метки редактора: формы с таким именем и всё, что висит на узлах с таким именем.
fn signs(nif: &Nif) -> std::collections::HashSet<usize> {
    let named = |b: &Block| match b {
        Block::Node { av, .. } => av.o.name.to_lowercase().starts_with("editormarker"),
        Block::Shape(x) => x.av.o.name.to_lowercase().starts_with("editormarker"),
        _ => false,
    };
    let mut todo: Vec<usize> = nif.blocks.iter().enumerate().filter(|x| named(x.1)).map(|x| x.0).collect();
    let mut out = std::collections::HashSet::new();
    while let Some(k) = todo.pop() {
        if !out.insert(k) {
            continue;
        }
        if let Some(Block::Node { children, .. }) = nif.blocks.get(k) {
            todo.extend(children.iter().filter_map(|c| usize::try_from(*c).ok()));
        }
    }
    out
}

/// Узел или форма скрыты самим файлом.
const HIDDEN: u32 = 1;
/// Бит материала «преломление»: форма искажает картинку за собой, её текстура — не цвет.
pub const REFRACTION: u32 = 1 << 15;

impl Scene {
    /// Встроенные уровни детализации: сколько треугольников видно вблизи, на среднем расстоянии и издали. `None` — их нет.
    ///
    /// Первое из трёх чисел формы — то, что видно всегда, следующие два прибавляются по мере приближения.
    pub fn levels(&self, nif: &Nif) -> Option<[usize; 3]> {
        let mut out = [0; 3];
        let mut any = false;
        for m in &self.meshes {
            let cuts = cuts(nif, m);
            any |= cuts.is_some();
            for (i, x) in out.iter_mut().enumerate() { *x += cuts.map_or(m.tris.len(), |c| c[i].min(m.tris.len())) }
        }
        any.then_some(out)
    }
    /// Оставить только то, что видно на этом уровне: 0 — вблизи, 2 — издали.
    pub fn detail(&mut self, nif: &Nif, level: usize) {
        for m in &mut self.meshes {
            if let Some(c) = cuts(nif, m) { m.tris.truncate(c[level.min(2)]) }
        }
        self.meshes.retain(|m| !m.tris.is_empty() || m.at.cloud);
    }
    /// Добавить каркас или пол: вершины заданы в пространстве `world`, цвет один на всю форму.
    pub fn sketch(&mut self, name: &str, world: Transform, pos: Vec<[f32; 3]>, tris: Vec<[u16; 3]>, color: [f32; 4], at: At) {
        let n = pos.len();
        let at = At { own: !at.wire, ..at };
        let verts = Verts { pos, normal: vec![[0.0, 0.0, 1.0]; n], uv: vec![[0.0; 2]; n], color: vec![color; n], ..Default::default() };
        self.meshes.push(Mesh { name: name.into(), world, verts, tris, material: Material::None(String::new()), alpha: None, bones: vec![], parts: vec![], billboard: None, hang: None, at });
    }
    /// Пути всех текстур модели.
    pub fn textures(&self) -> Vec<&str> {
        self.meshes.iter().flat_map(|m| match &m.material {
            Material::Lighting { textures, .. } => textures.iter().map(|t| t.as_str()).collect(),
            Material::Effect(e) => vec![e.source.as_str(), e.greyscale.as_str()],
            Material::Water { look, .. } => look.textures.iter().map(|t| t.as_str()).collect::<Vec<_>>(),
            Material::Sky { texture, .. } => vec![texture.as_str()],
            Material::None(_) => vec![],
        }).chain(self.dust.iter().flat_map(|_| SNOW)).chain(self.coat.iter().flat_map(|c| c.textures.iter().map(|t| t.as_str()))).filter(|t| !t.is_empty()).collect()
    }
    /// Покрыть модель снегом или мхом. `read` читает модель, в которой лежит материал второй поверхности.
    pub fn cover(&mut self, d: std::sync::Arc<Dust>, read: impl FnOnce(&str) -> Option<Nif>) {
        self.coat = None;
        if !d.single {
            // Куски NIF прямо в записи важнее модели: CK кладёт в них то, что действует.
            let part = |n: &Nif| -> Option<Coat> {
                let p = n.blocks.iter().find_map(|b| if let Block::Lighting(p) = b { Some((**p).clone()) } else { None })?;
                let textures = n.blocks.iter().find_map(|b| if let Block::Textures(t) = b { Some(t.clone()) } else { None }).unwrap_or_default();
                let alpha = n.blocks.iter().find_map(|b| if let Block::Alpha { flags, threshold, .. } = b { Some((*flags, *threshold)) } else { None });
                Some(Coat { p, textures, alpha })
            };
            let parts: Vec<Nif> = d.parts.iter().filter_map(|b| Nif::read(b).ok()).collect();
            let mut c = parts.iter().find_map(part);
            if let Some(c) = &mut c {
                c.alpha = c.alpha.or_else(|| parts.iter().find_map(|n| n.blocks.iter().find_map(|b| if let Block::Alpha { flags, threshold, .. } = b { Some((*flags, *threshold)) } else { None })));
            }
            if c.as_ref().is_none_or(|c| c.textures.iter().all(|t| t.is_empty())) && !d.model.is_empty() {
                c = read(&d.model).as_ref().and_then(part).or(c);
            }
            match c {
                Some(c) => self.coat = Some(Box::new(c)),
                None => { self.notes.push(t!("материал покрытия не прочитан: снег или мох сверху не показан").into()); return }
            }
        }
        self.dust = Some(d);
    }
    /// Вся вода модели — такой, как в записи.
    pub fn pour(&mut self, w: &Water) {
        for m in &mut self.meshes {
            if let Material::Water { look, .. } = &mut m.material {
                **look = w.clone();
            }
        }
    }
    pub fn new(nif: &Nif) -> Scene {
        Scene::flooded(nif, None)
    }
    /// `water` — чем рисовать формы без материала: у дальней земли это вода.
    pub fn flooded(nif: &Nif, water: Option<&Water>) -> Scene {
        let mut s = Scene::default();
        for (i, e) in &nif.broken {
            s.notes.push(tf!("блок {i}: {e}"));
        }
        s.hangs_on = nif.roots.iter().filter_map(|r| if let Some(Block::Node { av, .. }) = nif.get(*r) { Some(&av.o.extra) } else { None }).flatten().find_map(|e| match nif.get(*e) {
            Some(Block::Text { name, value }) if name.eq_ignore_ascii_case("prn") => Some(value.clone()),
            _ => None,
        });
        // Место каждого узла нужно костям, даже если сам узел скрыт.
        let (at, spots) = walk(nif, &Default::default(), &Default::default(), &Default::default());
        let shapes: Vec<_> = spots.into_iter().filter(|x| x.seen).map(|x| (x.block, x.world, x.billboard)).collect();
        let signs = signs(nif);
        for (k, world, billboard) in shapes {
            let x = match &nif.blocks[k] {
                Block::Shape(x) => x,
                Block::Particles(p) => {
                    if let Some(material) = material(nif, p.shader) {
                        // Прямоугольники частиц строятся сразу на своих местах.
                        s.meshes.push(Mesh { name: p.av.o.name.clone(), world: Transform::default(), verts: Verts::default(), tris: vec![], material, alpha: alpha(nif, p.alpha), bones: vec![], parts: vec![], billboard: None, hang: None, at: At { block: k, shader: p.shader, alpha: p.alpha, cloud: true, wire: false, own: false, sign: signs.contains(&k) } });
                    }
                    continue;
                }
                _ => continue,
            };
            // Предположение: без материала форма служебная, и игра её не рисует. В моделях это плоскости течения
            // («CurrentPlane») и области; с картинкой игры не сверено.
            if nif.get(x.shader).is_none() && water.is_none() {
                continue;
            }
            let (mut verts, mut tris) = (x.verts.clone(), x.tris.clone());
            if let Some(Block::Geometry { verts: v, tris: t }) = nif.get(x.data) {
                (verts, tris) = ((**v).clone(), t.clone());
            }
            let (mut bones, mut split) = (vec![], vec![]);
            if let Some(Block::SkinInstance { data, partition, bones: refs, parts: body, .. }) = nif.get(x.skin) {
                if let Some(Block::SkinPartition { verts: v, parts }) = nif.get(*partition) {
                    // Special Edition хранит вершины фигур с костями в разделах кожи; у лиц там всё, кроме самих мест вершин.
                    if !v.pos.is_empty() || !v.uv.is_empty() || !v.skin.is_empty() {
                        let pos = std::mem::take(&mut verts.pos);
                        verts = (**v).clone();
                        if !pos.is_empty() {
                            if v.pos.is_empty() {
                                verts.bitangent.iter_mut().zip(&x.side).for_each(|(b, s)| b[0] = *s);
                            }
                            verts.pos = pos;
                        }
                        tris = parts.iter().flat_map(|p| p.tris.iter().copied()).collect();
                        split = parts.iter().map(|p| p.tris.len()).collect();
                    } else if nif.bs < 100 && !body.is_empty() && parts.iter().all(|p| !p.map.is_empty()) {
                        // В старом формате треугольники раздела считают вершины внутри него.
                        let whole: Option<Vec<_>> = parts.iter().flat_map(|p| p.tris.iter().map(|t| Some([*p.map.get(t[0] as usize)?, *p.map.get(t[1] as usize)?, *p.map.get(t[2] as usize)?]))).collect();
                        if let Some(t) = whole {
                            tris = t;
                            split = parts.iter().map(|p| p.tris.len()).collect();
                        }
                    }
                    // Без номеров частей раздел ничего не говорит о теле.
                    if split.len() != body.len() {
                        split.clear();
                    }
                }
                if let Some(Block::SkinData { bones: b, .. }) = nif.get(*data) {
                    bones = b.iter().zip(refs).map(|(b, r)| Bone {
                        name: if let Some(Block::Node { av, .. }) = nif.get(*r) { av.o.name.clone() } else { String::new() },
                        offset: b.tr,
                        rest: usize::try_from(*r).ok().and_then(|r| at.get(r).copied().flatten()),
                    }).collect();
                    if verts.skin.is_empty() {
                        verts.skin = weights(verts.pos.len(), b);
                    }
                }
            }
            if verts.pos.is_empty() || tris.is_empty() {
                continue;
            }
            let n = verts.pos.len();
            let before = tris.len();
            if signs.contains(&k) {
                s.notes.push(tf!("«{}»: метка редактора, в игре её не видно", x.av.o.name));
            }
            let mut at = 0;
            for k in &mut split {
                let whole = *k;
                *k = tris[at..at + whole].iter().filter(|t| t.iter().all(|i| (*i as usize) < n)).count();
                at += whole;
            }
            tris.retain(|t| t.iter().all(|i| (*i as usize) < n));
            if tris.len() != before {
                s.notes.push(tf!("«{}»: {} треугольников ссылаются на несуществующие вершины", x.av.o.name, before - tris.len()));
            }
            let flood = || water.map(|w| Material::Water { look: Box::new(w.clone()), uv: false });
            let Some(material) = material(nif, x.shader).or_else(flood) else { continue };
            if let Material::None(k) = &material {
                s.notes.push(tf!("«{}»: материал {k} пока не показывается", x.av.o.name));
            }
            s.meshes.push(Mesh { name: x.av.o.name.clone(), world, verts, tris, material, alpha: alpha(nif, x.alpha), bones, parts: body_parts(nif, x.skin).iter().copied().zip(split).collect(), billboard, hang: None, at: At { block: k, shader: x.shader, alpha: x.alpha, cloud: false, wire: false, own: false, sign: signs.contains(&k) } });
        }
        s
    }
}

/// Сколько треугольников формы видно на каждом уровне, от ближнего к дальнему.
fn cuts(nif: &Nif, m: &Mesh) -> Option<[usize; 3]> {
    if m.at.own || m.at.wire || m.at.cloud { return None }
    let Some(Block::Shape(x)) = nif.blocks.get(m.at.block) else { return None };
    let [far, mid, near] = x.cuts?.map(|n| n as usize);
    Some([far.saturating_add(mid).saturating_add(near), far.saturating_add(mid), far])
}
fn material(nif: &Nif, shader: Ref) -> Option<Material> {
    Some(match nif.get(shader)? {
        Block::Lighting(p) => {
            let textures = if let Some(Block::Textures(t)) = nif.get(p.textures) { t.clone() } else { vec![] };
            let mut p = (**p).clone();
            // Материал PBR не ставит признак свечения: о нём говорит сама карта на третьем месте.
            if p.pbr() && textures.get(2).is_some_and(|t| !t.is_empty()) {
                p.flags[1] |= 1 << 6;
            }
            Material::Lighting { p, textures }
        }
        Block::Effect(e) => Material::Effect((**e).clone()),
        Block::Sky { texture, kind } => Material::Sky { texture: texture.clone(), kind: *kind },
        Block::Water(f) => Material::Water { look: Default::default(), uv: f >> 8 & 1 != 0 },
        _ => Material::None(nif.kinds[shader as usize].clone()),
    })
}
fn alpha(nif: &Nif, r: Ref) -> Option<(u16, u8)> {
    if let Some(Block::Alpha { flags, threshold, .. }) = nif.get(r) { Some((*flags, *threshold)) } else { None }
}

/// Форма или частицы на своём месте.
pub struct Spot {
    pub block: usize,
    pub world: Transform,
    pub seen: bool,
    pub billboard: Option<Billboard>,
}
/// Пройти модель от корней. `moved` и `shown` — узлы, у которых место или видимость сейчас не такие, как в файле.
/// `held` — узлы, чьё место в модели уже известно: их держит физика.
/// Возвращает места всех узлов и формы по порядку блоков.
///
/// Своё место корня не читается: на него игра и CK ставят место из записи — и сдвиг, и поворот, и масштаб. Проверено на
/// габаритах, которые CK записал в плагины: без места корня они сходятся с моделью, с ним расходятся в разы.
pub fn walk(nif: &Nif, moved: &HashMap<usize, Transform>, shown: &HashMap<usize, bool>, held: &HashMap<usize, Transform>) -> (Vec<Option<Transform>>, Vec<Spot>) {
    let mut at: Vec<Option<Transform>> = vec![None; nif.blocks.len()];
    let mut todo: Vec<(Ref, Transform, bool, Option<Billboard>)> = nif.roots.iter().map(|r| (*r, Transform::default(), true, None)).collect();
    let mut spots = vec![];
    while let Some((r, up, seen, bill)) = todo.pop() {
        let Some(b) = nif.get(r) else { continue };
        let k = r as usize;
        // Повторный заход означает петлю в файле.
        if at[k].is_some() {
            continue;
        }
        let av = match b {
            Block::Node { av, .. } => av,
            Block::Shape(x) => &x.av,
            Block::Particles(p) => &p.av,
            _ => continue,
        };
        let own = if nif.roots.contains(&r) { Transform::default() } else { av.tr };
        let local = moved.get(&k).unwrap_or(&own);
        let world = held.get(&k).copied().unwrap_or_else(|| up.then(local));
        at[k] = Some(world);
        let seen = seen && shown.get(&k).copied().unwrap_or(av.flags & HIDDEN == 0);
        let bill = bill.map(|b| Billboard { local: b.local.then(local), ..b });
        if let Block::Node { children, billboard, only, .. } = b {
            let bill = billboard.map(|mode| Billboard { node: world, mode, local: Transform::default() }).or(bill);
            for (i, c) in children.iter().enumerate() {
                todo.push((*c, world, seen && only.is_none_or(|o| o == i), bill));
            }
        } else {
            spots.push(Spot { block: k, world, seen, billboard: bill });
        }
    }
    spots.sort_by_key(|x| x.block);
    (at, spots)
}

fn body_parts(nif: &Nif, skin: Ref) -> &[u16] {
    if let Some(Block::SkinInstance { parts, .. }) = nif.get(skin) { parts } else { &[] }
}

/// Веса по костям → до четырёх самых сильных на вершину, в сумме единица.
fn weights(n: usize, bones: &[crate::nif::Bone]) -> Vec<([f32; 4], [u8; 4])> {
    if bones.iter().all(|b| b.weights.is_empty()) {
        return vec![];
    }
    let mut v = vec![([0.0f32; 4], [0u8; 4]); n];
    for (k, b) in bones.iter().enumerate().take(256) {
        for &(i, w) in &b.weights {
            let Some(x) = v.get_mut(i as usize) else { continue };
            let (m, low) = x.0.iter().copied().enumerate().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
            if w > low {
                (x.0[m], x.1[m]) = (w, k as u8);
            }
        }
    }
    for x in &mut v {
        let s: f32 = x.0.iter().sum();
        if s > 0.0 {
            x.0.iter_mut().for_each(|w| *w /= s);
        }
    }
    v
}

impl Mesh {
    /// Направление из пространства формы в мир модели; у фигур с костями — вместе с ними.
    pub fn turned(&self, vertex: usize, d: [f32; 3]) -> [f32; 3] {
        let Some((w, k)) = self.verts.skin.get(vertex).filter(|_| !self.bones.is_empty()) else { return self.world.rot(d) };
        let mut q = [0.0; 3];
        for j in 0..4 {
            if let Some(b) = self.bones.get(k[j] as usize).filter(|_| w[j] > 0.0) {
                let x = b.rest.unwrap_or(self.world).rot(b.offset.rot(d));
                (0..3).for_each(|a| q[a] += x[a] * w[j]);
            }
        }
        let l = q.iter().map(|x| x * x).sum::<f32>().sqrt();
        if l > 1e-6 { q.map(|x| x / l) } else { self.world.rot(d) }
    }
    /// Вершины на своих местах в модели: у фигур с костями — в позе, записанной в файле.
    pub fn placed(&self) -> Vec<[f32; 3]> {
        let bones: Vec<Transform> = self.bones.iter().map(|b| b.rest.unwrap_or(self.world).then(&b.offset)).collect();
        self.verts.pos.iter().enumerate().map(|(i, p)| {
            let Some((w, k)) = self.verts.skin.get(i).filter(|x| x.0.iter().sum::<f32>() > 0.0 && !bones.is_empty()) else { return self.world.point(*p) };
            let mut q = [0.0; 3];
            for j in 0..4 {
                if let Some(b) = bones.get(k[j] as usize).filter(|_| w[j] > 0.0) {
                    let x = b.point(*p);
                    (0..3).for_each(|a| q[a] += x[a] * w[j]);
                }
            }
            q
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Место корня из файла не читается: и сдвиг, и поворот, и масштаб предмету даёт запись. Иначе у четверти наборов
    /// Солитьюда стены и их столкновения вставали бы поперёк проходов.
    #[test]
    fn the_place_of_the_root_is_ignored() {
        use crate::nif::{Av, Object};
        let node = |tr: Transform, children: Vec<Ref>| Block::Node { av: Av { o: Object::default(), flags: 0, tr, collision: -1 }, children, billboard: None, only: None };
        let odd = Transform { t: [5.0, 0.0, 0.0], r: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]], s: 0.5 };
        let nif = Nif { bs: 100, blocks: vec![node(odd, vec![1]), node(odd, vec![2]), node(odd, vec![])], kinds: vec!["BSFadeNode".into(), "NiNode".into(), "NiNode".into()], roots: vec![0], names: vec![], unread: vec![], broken: vec![] };
        let none = HashMap::new();
        let (at, _) = walk(&nif, &none, &HashMap::new(), &none);
        // У вложенного узла место своё, и от поворота корня оно не меняется.
        assert_eq!((at[0], at[1]), (Some(Transform::default()), Some(odd)));
        // Дальше узлы складываются: масштаб 0,5·0,5, сдвиг ребёнка повёрнут и уменьшен.
        let deep = at[2].unwrap();
        assert!(deep.s == 0.25 && (0..3).all(|i| (deep.point([0.0; 3])[i] - [5.0, 2.5, 0.0][i]).abs() < 1e-5 && (deep.point([4.0, 0.0, 0.0])[i] - [4.0, 2.5, 0.0][i]).abs() < 1e-5));
        // Сдвинутый анимацией корень двигается.
        let moved = [(0, Transform { t: [0.0, 0.0, 9.0], ..Default::default() })].into();
        assert_eq!(walk(&nif, &moved, &HashMap::new(), &none).0[1].unwrap().t, [5.0, 0.0, 9.0]);
    }
    /// Три числа формы — это части одного списка треугольников: издали видна только первая, вблизи все.
    #[test]
    fn built_in_levels_cut_the_triangles() {
        use crate::nif::{Av, Object, Shape};
        let av = |n: &str| Av { o: Object { name: n.into(), ..Default::default() }, flags: 0, tr: Transform::default(), collision: -1 };
        let verts = Verts { pos: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], ..Default::default() };
        let shape = |n: &str, cuts| Block::Shape(Box::new(Shape { av: av(n), skin: -1, shader: 3, alpha: -1, data: -1, verts: verts.clone(), tris: vec![[0, 1, 2]; 6], cuts, ..Default::default() }));
        let nif = Nif { bs: 100, blocks: vec![Block::Node { av: av("Корень"), children: vec![1, 2], billboard: None, only: None }, shape("Крона", Some([0, 2, 4])), shape("Ствол", None), Block::Lighting(Default::default())],
            kinds: ["BSFadeNode", "BSMeshLODTriShape", "BSTriShape", "BSLightingShaderProperty"].map(String::from).to_vec(), roots: vec![0], names: vec![], unread: vec![], broken: vec![] };
        let whole = Scene::new(&nif);
        assert_eq!(whole.levels(&nif), Some([12, 8, 6]));
        for (level, want) in [(0, vec![6, 6]), (1, vec![2, 6]), (2, vec![6])] {
            let mut s = Scene::new(&nif);
            s.detail(&nif, level);
            assert_eq!(s.meshes.iter().map(|m| m.tris.len()).collect::<Vec<_>>(), want, "уровень {level}");
        }
        // Без встроенных уровней выбирать нечего.
        let plain = Nif { blocks: vec![Block::Node { av: av("Корень"), children: vec![1], billboard: None, only: None }, shape("Ствол", None), Block::Lighting(Default::default()), Block::Lighting(Default::default())], ..nif };
        assert_eq!(Scene::new(&plain).levels(&plain), None);
    }
}
