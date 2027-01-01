//! Окна поверх рабочей области: какое из них сейчас впереди и как его закрывает Esc. В CK так ведут себя все диалоги.
//!
//! Esc сначала выходит из поля ввода и закрывает меню — это делает egui, — а со второго нажатия закрывает окно. Если последний
//! щелчок был мимо окон, клавиша достаётся окну мира: там она снимает выделение.
use eframe::egui::{Context, Id, Key, Modifiers, Order, Popup, WidgetText, Window};

#[derive(Clone, Default)]
struct Stack {
    pass: u64,
    /// Открытые окна в порядке, в котором к ним обращались, и кадр, где окно показывали последний раз.
    open: Vec<(Id, u64)>,
    front: Option<Id>,
    /// Окно, которое закрывается в этом кадре.
    kill: Option<Id>,
    /// В прошлом кадре печатали или было открыто меню.
    busy: bool,
}
fn stack<R>(ctx: &Context, f: impl FnOnce(&mut Stack) -> R) -> R {
    ctx.data_mut(|d| f(d.get_temp_mut_or_default::<Stack>(Id::unique("windows"))))
}
/// В начале кадра, до всех окон.
pub fn begin(ctx: &Context) {
    let press = ctx.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten());
    let under = press.map(|p| ctx.layer_id_at(p));
    let esc = ctx.input(|i| i.modifiers.is_none() && i.key_pressed(Key::Escape));
    let kill = stack(ctx, |s| {
        s.pass += 1;
        let last = s.pass - 1;
        s.open.retain(|x| x.1 >= last);
        // Закрылось то, что было впереди: дальше — предыдущее, как в Windows.
        if s.front.is_some_and(|f| !s.open.iter().any(|x| x.0 == f)) { s.front = s.open.last().map(|x| x.0) }
        match under {
            // Меню и подсказки принадлежат окну, из которого открыты.
            Some(Some(l)) if !matches!(l.order, Order::Middle | Order::Background) => {}
            Some(l) => {
                s.front = l.map(|l| l.id).filter(|id| s.open.iter().any(|x| x.0 == *id));
                if let Some(i) = s.open.iter().position(|x| Some(x.0) == s.front) { let x = s.open.remove(i); s.open.push(x) }
            }
            None => {}
        }
        s.kill = s.front.filter(|_| esc && !s.busy);
        s.kill.is_some()
    });
    if kill { ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)); }
}
/// В конце кадра: egui снимает ввод с поля раньше, чем окна успеют спросить, поэтому это помнится с прошлого кадра.
pub fn end(ctx: &Context) {
    let busy = ctx.egui_wants_keyboard_input() || Popup::is_any_open(ctx);
    stack(ctx, |s| s.busy = busy);
}
/// Закрыть окно, которое впереди; `false` — окон нет или последний щелчок был мимо них.
pub fn shut(ctx: &Context) -> bool {
    stack(ctx, |s| { s.kill = s.front; s.front.is_some() })
}
/// Окно с крестиком и Esc. Остальное — размеры, место — настраивается, как у обычного окна egui.
pub fn window<'a>(ctx: &Context, title: impl Into<WidgetText>, id: Id, open: &'a mut bool) -> Window<'a> {
    stack(ctx, |s| {
        let pass = s.pass;
        match s.open.iter_mut().find(|x| x.0 == id) {
            Some(x) => x.1 = pass,
            None => { s.open.push((id, pass)); s.front = Some(id) }
        }
        if s.kill == Some(id) { *open = false }
    });
    Window::new(title).id(id).open(open)
}
