//! Настройки игры (`GMST`), которые знает сам движок, и их значения по умолчанию. В CK это окно «Game Settings».
//!
//! Таблица прочитана из `SkyrimSE.exe` 1.7.104, сверяет её `fk-audit engine`. Запись в плагине меняет такое значение,
//! а запись с именем, которого движок не знает, ничего не делает. У текстов значения нет: это тексты самой игры.
use crate::session::{Key, Session};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setting {
    pub name: &'static str,
    /// Число по умолчанию; у текстов пусто.
    pub value: Option<f64>,
}
/// Все настройки по алфавиту, без разницы между большими и малыми буквами.
pub fn all() -> &'static [Setting] {
    static ALL: OnceLock<Vec<Setting>> = OnceLock::new();
    ALL.get_or_init(|| {
        include_str!("../schema/settings.txt").lines().map(|l| {
            let (name, value) = l.split_once(' ').unwrap_or((l, ""));
            Setting { name, value: value.parse().ok() }
        }).collect()
    })
}
pub fn find(name: &str) -> Option<&'static Setting> {
    let low = name.to_ascii_lowercase();
    all().binary_search_by_key(&low, |s| s.name.to_ascii_lowercase()).ok().map(|i| &all()[i])
}
impl Setting {
    /// Содержимое `DATA`; у текстов его здесь нет.
    pub(crate) fn bytes(&self) -> Option<[u8; 4]> {
        let v = self.value?;
        Some(if self.name.starts_with(['f', 'F']) { (v as f32).to_le_bytes() } else { (v as i32).to_le_bytes() })
    }
}
impl Session {
    /// Действующие числа настроек: из записи, а если её нет — из движка.
    pub fn settings<const N: usize>(&self, names: [&str; N]) -> [f64; N] {
        let mut out = names.map(|n| find(n).and_then(|s| s.value).unwrap_or(0.0));
        let mine = |k: Key| self.decode_winner(k).ok().and_then(|(_, d)| match crate::tree::find(&d.nodes, "Value")?.val()? {
            crate::tree::Val::F32(x) => Some(*x as f64),
            crate::tree::Val::Int(i) => Some(*i as f64),
            _ => None,
        });
        for r in self.rows.iter().filter(|r| r.alive && r.sig == *b"GMST") {
            if let (Some(i), Some(v)) = (names.iter().position(|n| r.edid.eq_ignore_ascii_case(n)), mine(r.key)) { out[i] = v }
        }
        out
    }
}
