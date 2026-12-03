//! Ready-made controls built from the basic blocks, drawn with the current theme. They have no behaviour of their own:
//! each takes the state to show (hovered, focused, checked ...) and an id, and the app reacts to `Event`s.
use crate::node::{col, row, spacer, text as label, Node};
use crate::style::{Align, Justify};
use crate::theme::Theme;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ButtonKind {
    Primary,
    Normal,
    Danger,
}

/// A surface in the theme's material: glass in a glass style, otherwise a flat fill.
pub fn surface(t: &Theme, n: Node, radius: f32) -> Node {
    match t.glass() {
        Some(g) => n.glass(g.clone()).radius(radius),
        None => n.bg(t.role("window")).radius(radius),
    }
}

/// How hovered something is: `true`/`false`, or 0 to 1 while an animation eases it in and out.
pub trait HoverAmount {
    fn amount(self) -> f32;
}
impl HoverAmount for bool {
    fn amount(self) -> f32 {
        if self { 1.0 } else { 0.0 }
    }
}
impl HoverAmount for f32 {
    fn amount(self) -> f32 {
        self.clamp(0.0, 1.0)
    }
}

pub fn button(t: &Theme, id: &str, text: &str, kind: ButtonKind, hovered: impl HoverAmount, enabled: bool) -> Node {
    let hover = hovered.amount();
    let (mut bg, mut fg) = match kind {
        ButtonKind::Primary => (t.role("accent"), t.role("accent_text")),
        ButtonKind::Normal => (t.role("raised"), t.role("text")),
        ButtonKind::Danger => (t.role("raised"), t.role("err")),
    };
    if enabled && hover > 0.0 {
        bg = bg.lighten(0.12 * hover);
    }
    if !enabled {
        bg = bg.faded(0.5);
        fg = t.role("disabled");
    }
    let n = row().pad_xy(16.0, 7.0).align(Align::Center).justify(Justify::Center).radius(t.num("radius_ctl")).bg(bg)
        .scale(1.0 + 0.02 * hover)
        .child(label(text).size(t.num("text_md")).color(fg));
    if enabled {
        n.id(id)
    } else {
        n
    }
}

/// A one-line text field. `focused` shows a caret after the text.
pub fn text_input(t: &Theme, id: &str, value: &str, placeholder: &str, focused: bool) -> Node {
    let shown = if value.is_empty() {
        label(placeholder).size(t.num("text_md")).color(t.role("muted"))
    } else {
        label(value).size(t.num("text_md")).color(t.role("text"))
    };
    let mut r = row().id(id).h(32.0).pad_xy(12.0, 0.0).gap(1.0).align(Align::Center).clip().bg(t.role("input_bg"))
        .radius(t.num("radius_ctl").min(16.0))
        .border(1.0, if focused { t.role("accent") } else { t.role("border") });
    if focused && !value.is_empty() {
        r = r.child(shown).child(col().w(1.0).h(16.0).bg(t.role("accent")));
    } else if focused {
        r = r.child(col().w(1.0).h(16.0).bg(t.role("accent"))).child(shown);
    } else {
        r = r.child(shown);
    }
    r
}

pub fn checkbox(t: &Theme, id: &str, checked: bool, text: &str) -> Node {
    let boxed = if checked {
        col().w(16.0).h(16.0).radius(4.0).bg(t.role("accent")).align(Align::Center).justify(Justify::Center)
            .child(crate::icons::icon("check", 11.0, t.role("accent_text")))
    } else {
        col().w(16.0).h(16.0).radius(4.0).border(1.0, t.role("muted")).bg(t.role("input_bg"))
    };
    row().id(id).gap(8.0).align(Align::Center).child(boxed).child(label(text).size(t.num("text_md")).color(t.role("text")))
}

pub fn switch(t: &Theme, id: &str, on: bool) -> Node {
    switch_at(t, id, if on { 1.0 } else { 0.0 })
}

/// A switch that is `amount` of the way on (0 to 1): the knob slides and the track changes colour as it goes.
pub fn switch_at(t: &Theme, id: &str, amount: f32) -> Node {
    let k = amount.clamp(0.0, 1.0);
    let knob = col().w(18.0).h(18.0).radius(9.0).bg(crate::style::Color::rgb(0xffffff)).translate(16.0 * amount, 0.0);
    row().id(id).w(38.0).h(22.0).pad(2.0).radius(11.0).align(Align::Center).justify(Justify::Start).bg(t.role("raised").mix(t.role("accent"), k)).child(knob)
}

/// A progress bar of `fraction` (0 to 1).
pub fn progress(t: &Theme, fraction: f32, width: f32) -> Node {
    let f = fraction.clamp(0.0, 1.0);
    row().w(width).h(8.0).radius(4.0).bg(t.role("raised")).clip().child(col().w((width * f).max(0.0)).h(8.0).bg(t.role("accent")))
}

/// A modal dialog over a dimmed scrim, centred in its parent. Put the result as the LAST child of a box that fills the window.
pub fn dialog(t: &Theme, title: &str, body: Node, buttons: Vec<Node>, width: f32) -> Node {
    dialog_at(t, title, body, buttons, width, 1.0)
}

/// A dialog that is `open` of the way open: 0 is gone, 1 is fully shown. The scrim and card fade, and the card grows
/// from slightly smaller and rises into place. Values above 1 (from an overshooting curve) make it pop a little past.
pub fn dialog_at(t: &Theme, title: &str, body: Node, buttons: Vec<Node>, width: f32, open: f32) -> Node {
    let card = surface(
        t,
        col().w(width).pad(18.0).gap(14.0)
            .child(label(title).bold().size(t.num("text_lg")).color(t.role("text")))
            .child(body)
            .child(row().gap(8.0).child(spacer()).children(buttons)),
        t.num("radius_card").min(20.0),
    )
    .scale(0.9 + 0.1 * open)
    .translate(0.0, (1.0 - open) * 16.0);
    col().overlay().id("scrim").opacity(open).bg(crate::style::Color::rgba(0, 0, 0, 120)).align(Align::Center).justify(Justify::Center).child(card)
}
