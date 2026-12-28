//! Набор шагов (`FSTS`): в записи все шаги лежат одним списком, а рядом пять счётчиков — сколько из них для ходьбы, бега, рывка, скрытного
//! шага и плавания. Править такой список по одному нельзя: счётчик не изменится, и все следующие шаги съедут к чужому движению.
use crate::session::{EOp, EVal, Key, Session};
use crate::tree::{find, Val};
use anyhow::{ensure, Result};

pub const WAYS: usize = 5;
const COUNTS: [&str; WAYS] = ["WalkingCount", "RunningCount", "SprintingCount", "SneakingCount", "SwimmingCount"];
pub fn way_title(i: usize) -> &'static str {
    [t!("Ходьба"), t!("Бег"), t!("Рывок"), t!("Скрытный шаг"), t!("Плавание")][i]
}

impl Session {
    /// Шаги набора по видам движения.
    pub fn paces(&self, k: Key) -> [Vec<Option<Key>>; WAYS] {
        let Ok((p, d)) = self.decode_winner(k) else { return Default::default() };
        let mut all = find(&d.nodes, "Footsteps").map_or(vec![], |n| n.children.iter().map(|c| if let Some(Val::Form(f)) = c.val() { self.global(p, *f) } else { None }).collect::<Vec<_>>()).into_iter();
        std::array::from_fn(|i| {
            let n = match find(&d.nodes, &format!("FootstepCounts.{}", COUNTS[i])).and_then(|n| n.val()) { Some(Val::Int(n)) => *n as usize, _ => 0 };
            // Последнему виду достаётся и то, что счётчики потеряли.
            if i + 1 == WAYS { all.by_ref().collect() } else { all.by_ref().take(n).collect() }
        })
    }
    pub fn set_steps(&mut self, k: Key, v: &[Vec<Option<Key>>; WAYS]) -> Result<()> {
        ensure!(self.sig_of(k) == Some(*b"FSTS"), t!("это не набор шагов"));
        let had: usize = self.paces(k).iter().map(|x| x.len()).sum();
        let all: Vec<Option<Key>> = v.iter().flatten().copied().collect();
        let mut ops: Vec<EOp> = (all.len()..had).rev().map(|i| EOp::Remove(format!("Footsteps[{i}]"))).collect();
        ops.extend((had..all.len()).map(|_| EOp::Add("Footsteps".into())));
        ops.extend(all.iter().enumerate().map(|(i, f)| EOp::Set(format!("Footsteps[{i}]"), EVal::Form(*f))));
        ops.extend(COUNTS.iter().zip(v).map(|(n, x)| EOp::Set(format!("FootstepCounts.{n}"), EVal::Val(Val::Int(x.len() as i64)))));
        self.edit(k, &ops)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::ActiveSpec;
    #[test]
    fn steps_stay_with_their_kind_of_movement() {
        let t = tempfile::tempdir().unwrap();
        let mut s = Session::load(t.path(), &[], ActiveSpec::New { name: "My.esp".into(), light: false, version: 1.7 }, "english").unwrap();
        let f: Vec<Option<Key>> = (0..4).map(|i| Some(s.create(*b"FSTP", &format!("Step{i}")).unwrap())).collect();
        let k = s.create(*b"FSTS", "Steps").unwrap();
        s.set_steps(k, &[vec![f[0], f[1]], vec![f[2]], vec![], vec![f[3]], vec![]]).unwrap();
        assert_eq!(s.paces(k), [vec![f[0], f[1]], vec![f[2]], vec![], vec![f[3]], vec![]]);
        // Шаг добавлен к ходьбе — бег и скрытный шаг остались при своих.
        s.set_steps(k, &[vec![f[0], f[1], f[3]], vec![f[2]], vec![], vec![f[3]], vec![]]).unwrap();
        s.set_steps(k, &[vec![f[1]], vec![f[2]], vec![], vec![f[3]], vec![]]).unwrap();
        assert_eq!(s.paces(k), [vec![f[1]], vec![f[2]], vec![], vec![f[3]], vec![]]);
        // Прямая правка списка не рвёт запись: сумма счётчиков всегда равна его длине.
        let sum = |s: &Session| COUNTS.iter().map(|n| s.int_at(k, &format!("FootstepCounts.{n}")).unwrap()).sum::<i64>();
        s.edit(k, &[EOp::Add("Footsteps".into())]).unwrap();
        assert_eq!(sum(&s), 4);
        s.edit(k, &[EOp::Remove("Footsteps[0]".into()), EOp::Remove("Footsteps[0]".into())]).unwrap();
        assert_eq!(sum(&s), 2);
        assert!(!crate::clip::loose(*b"FSTS", "Footsteps"));
    }
    /// Комната и её соседи, течение и его скорости: счётчик лежит отдельно от списка и обязан за ним успевать.
    #[test]
    fn counters_kept_apart_follow_their_lists() {
        use crate::edit::{apply, Op};
        use crate::plugin::Sub;
        use crate::tree::Cx;
        let def = crate::schema::schema().get(*b"REFR").unwrap();
        let first = |v: &[Sub], sig: &[u8; 4]| v.iter().find(|x| x.sig == *sig).unwrap().data[0];
        let mut v = vec![Sub::new(b"NAME", vec![0; 4]), Sub::new(b"XRMR", vec![0; 4]), Sub::new(b"XWCN", vec![1, 0, 0, 0]), Sub::new(b"XWCU", vec![0; 16]), Sub::new(b"DATA", vec![0; 24])];
        for _ in 0..2 { v = apply(def, v, &Op::Add("BoundData.LinkedRooms".into()), &Cx::plain()).unwrap() }
        v = apply(def, v, &Op::Add("WaterCurrentVelocities.Velocities".into()), &Cx::plain()).unwrap();
        assert_eq!((first(&v, b"XRMR"), first(&v, b"XWCN")), (2, 2));
        v = apply(def, v, &Op::Remove("BoundData.LinkedRooms[0]".into()), &Cx::plain()).unwrap();
        assert_eq!(first(&v, b"XRMR"), 1);
    }
    /// У слоя столкновений счётчик равен длине списка во всех 55 записях игры.
    #[test]
    fn a_collision_layer_counts_its_neighbours() {
        let t = tempfile::tempdir().unwrap();
        let mut s = Session::load(t.path(), &[], ActiveSpec::New { name: "My.esp".into(), light: false, version: 1.7 }, "english").unwrap();
        let (a, b) = (s.create(*b"COLL", "LayerA").unwrap(), s.create(*b"COLL", "LayerB").unwrap());
        for i in 0..2 { s.edit(a, &[EOp::Add("CollidesWith".into()), EOp::Set(format!("CollidesWith[{i}]"), EVal::Form(Some(b)))]).unwrap(); }
        assert_eq!(s.int_at(a, "InteractablesCount"), Some(2));
        s.edit(a, &[EOp::Remove("CollidesWith[0]".into())]).unwrap();
        assert_eq!(s.int_at(a, "InteractablesCount"), Some(1));
    }
}
