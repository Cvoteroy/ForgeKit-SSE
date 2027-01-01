//! Настройки игры (`GMST`) из загруженных плагинов.
use crate::session::{Key, Session};

impl Session {
    /// Действующие числа настроек: из записи, а если её нет — значение по умолчанию.
    pub fn settings<const N: usize>(&self, ask: [(&str, f64); N]) -> [f64; N] {
        let (names, mut out) = (ask.map(|a| a.0), ask.map(|a| a.1));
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
