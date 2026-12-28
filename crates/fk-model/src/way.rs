//! Путь камеры из модели кадра (`CAMS`): какой узел движется и по каким местам он проходит.
//!
//! Во всех 76 файлах камер игры узел один, он и есть камера; зовут его как угодно (`Base`, `ExportCam`, `LSideCam01`), и он может стоять.
//! Предположение для моделей, где узлов больше: камера — узел, в имени которого есть «camera», а если такого нет — движущийся.
use crate::nif::{Block, Nif, Transform};
use crate::play::Player;
use crate::scene::Scene;

/// Замеров в секунду.
const RATE: f32 = 30.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    pub name: String,
    /// Секунды.
    pub long: f32,
    pub keys: Vec<Transform>,
}
impl Way {
    /// Где камера в этот миг; за концом она стоит на последнем месте.
    pub fn at(&self, time: f32) -> [f32; 3] {
        let last = self.keys.len() - 1;
        let k = if self.long > 0.0 { (time / self.long).clamp(0.0, 1.0) * last as f32 } else { 0.0 };
        let (a, b, k) = (self.keys[k as usize].t, self.keys[(k as usize + 1).min(last)].t, k.fract());
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)
    }
    pub fn of(nif: Nif) -> Option<Way> {
        let names: Vec<String> = nif.blocks.iter().filter_map(|b| if let Block::Node { av, .. } = b { Some(av.o.name.to_string()) } else { None }).collect();
        // Место корня просмотр не читает: предмету его даёт запись. Камере взять его больше неоткуда.
        let still = nif.blocks.iter().find_map(|b| if let Block::Node { av, .. } = b { Some(av.tr) } else { None });
        let lone = names.len() == 1 && !nif.blocks.iter().any(|b| matches!(b, Block::Shape(_)));
        // Длительность — у последовательности, а без неё — у самого долгого контроллера.
        let stop = nif.blocks.iter().filter_map(|b| if let Block::Ctl(c) = b { Some(c.time.stop) } else { None }).filter(|x| x.is_finite()).fold(0.0, f32::max);
        let mut s = Scene::new(&nif);
        let mut p = Player::any(nif, &mut s);
        let first = p.sequences().first().map(|x| x.1.to_string());
        let run = p.choose(first.as_deref());
        let long = run.unwrap_or(stop).clamp(0.0, 120.0);
        let eye = ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
        let n = (long * RATE).ceil() as usize;
        let frames: Vec<_> = (0..=n).map(|i| {
            let t = if n == 0 { 0.0 } else { long * i as f32 / n as f32 };
            // Без последовательности просмотр показывает модель «разогретой» на две секунды вперёд.
            p.at(if run.is_some() { t } else { t - crate::play::WARM }, eye).nodes
        }).collect();
        let place = |f: &std::collections::HashMap<String, Transform>, n: &str| f.get(n).or_else(|| f.get(&n.to_lowercase())).copied();
        let moves = |n: &str| { let a = place(&frames[0], n); frames.iter().any(|f| place(f, n).map(|t| t.t) != a.map(|t| t.t)) };
        let cam = |n: &&String| n.to_lowercase().contains("camera");
        let name = names.first().filter(|_| lone).or_else(|| names.iter().filter(cam).find(|n| moves(n))).or_else(|| names.iter().find(|n| moves(n))).or_else(|| names.iter().find(cam))?.clone();
        let mut keys: Vec<Transform> = frames.iter().filter_map(|f| place(f, &name)).collect();
        if lone && keys.iter().all(|k| *k == Transform::default()) { keys = still.into_iter().collect() }
        (!keys.is_empty()).then_some(Way { name, long, keys })
    }
}
