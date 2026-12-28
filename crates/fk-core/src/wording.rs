//! Что прочитает игрок о заклинании, зелье или зачаровании: описания эффектов подряд, с подставленными числами. В CK это кнопка
//! «Test concatenated effect descriptions».
use crate::session::{Key, Session};
use crate::tree::{find, Node, Val};

/// Одна фраза описания.
#[derive(Clone, Debug, PartialEq)]
pub struct Phrase {
    pub effect: Key,
    /// Пусто, если у эффекта нет описания.
    pub text: String,
    /// Почему игрок этого не увидит.
    pub hidden: bool,
}
/// Эффект скрыт в интерфейсе.
const HIDDEN: i64 = 1 << 15;

/// Число так, как его пишет игра: целое без дроби.
fn short(v: f64) -> String {
    if (v - v.round()).abs() < 0.005 { format!("{v:.0}") } else { format!("{v:.2}").trim_end_matches('0').to_string() }
}
/// Подставить числа вместо `<mag>`, `<dur>`, `<area>`. Прочее в угловых скобках (`<50>`, `<Global=…>`) — это выделенные куски: скобки
/// игрок не видит. `global` даёт значение глобальной переменной по её EditorID.
pub fn fill(text: &str, mag: f64, area: f64, dur: f64, global: &dyn Fn(&str) -> Option<f64>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find('<') {
        let Some(j) = rest[i..].find('>') else { break };
        out += &rest[..i];
        let tag = &rest[i + 1..i + j];
        match tag.to_ascii_lowercase().as_str() {
            "mag" => out += &short(mag),
            "dur" => out += &short(dur),
            "area" => out += &short(area),
            t if t.starts_with("global=") => out += &global(&tag[7..]).map_or_else(|| tag.to_string(), short),
            _ => out += tag,
        }
        rest = &rest[i + j + 1..];
    }
    out + rest
}
fn num(n: &[Node], p: &str) -> f64 {
    match find(n, p).and_then(|n| n.val()) { Some(Val::Int(i)) => *i as f64, Some(Val::F32(f)) => *f as f64, _ => 0.0 }
}

impl Session {
    /// Фразы об эффектах записи по порядку. Пусто — у записи нет эффектов.
    pub fn wording(&self, k: Key) -> Vec<Phrase> {
        let Ok((p, d)) = self.decode_winner(k) else { return vec![] };
        let global = |n: &str| self.resolve(n).ok().filter(|g| self.sig_of(*g) == Some(*b"GLOB")).and_then(|g| self.decode_winner(g).ok()).map(|(_, d)| num(&d.nodes, "Value"));
        find(&d.nodes, "Effects").into_iter().flat_map(|n| &n.children).filter_map(|c| {
            let Some(Val::Form(f)) = find(&c.children, "Effect")?.val() else { return None };
            let effect = self.global(p, *f).filter(|e| self.sig_of(*e) == Some(*b"MGEF"))?;
            let raw = self.text_at(effect, "Description");
            let hidden = self.int_at(effect, "Data.Flags").unwrap_or(0) & HIDDEN != 0;
            Some(Phrase { effect, text: fill(&raw, num(&c.children, "Data.Magnitude"), num(&c.children, "Data.Area"), num(&c.children, "Data.Duration"), &global), hidden })
        }).collect()
    }
    /// Всё описание одной строкой, как его увидит игрок. У заклинания со своим описанием игра показывает его.
    pub fn read_magic(&self, k: Key) -> String {
        self.wording(k).into_iter().filter(|p| !p.hidden && !p.text.is_empty()).map(|p| p.text).collect::<Vec<_>>().join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers_stand_where_the_marks_were() {
        let none = |_: &str| None;
        assert_eq!(fill("Causes <mag> points of poison damage for <dur> seconds.", 5.0, 0.0, 10.0, &none), "Causes 5 points of poison damage for 10 seconds.");
        assert_eq!(fill("<Mag>% within <AREA> feet, <50>% twice", 2.5, 15.0, 0.0, &none), "2.5% within 15 feet, 50% twice");
        assert_eq!(fill("a <b", 0.0, 0.0, 0.0, &none), "a <b");
        assert_eq!(fill("<Global=MyDays> days", 0.0, 0.0, 0.0, &|n| (n == "MyDays").then_some(3.0)), "3 days");
        assert_eq!(fill("<Global=Lost>", 0.0, 0.0, 0.0, &none), "Global=Lost");
    }
}
