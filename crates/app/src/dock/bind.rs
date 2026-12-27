//! Ties every icon to the pointer with composition expressions, so the
//! magnification runs in Windows' compositor and not on the UI thread.
use super::view::View;
use azr_core::dock::expr::icons_used;
use azr_core::dock::layout::{layout, Metrics, Slot};
use windows::UI::Composition::{
    CompositionObject, CompositionPropertySet, Compositor, ExpressionAnimation,
};
use windows_core::{Interface, Result, HSTRING};

pub type Make<'a> = dyn Fn(&str) -> Result<ExpressionAnimation> + 'a;

pub struct Icons<'a> {
    pub comp: &'a Compositor,
    pub props: &'a CompositionPropertySet,
    pub slots: &'a [Slot],
    pub views: &'a [View],
    pub m: &'a Metrics,
    /// Window width.
    pub area: f32,
    pub pad_side: f32,
}

/// `card` receives the expressions for the card's x and width.
pub fn bind(icons: &Icons, card: impl FnOnce(&Make, &str, &str) -> Result<()>) -> Result<()> {
    let Icons {
        comp,
        slots,
        views,
        m,
        area,
        ..
    } = *icons;
    let n = views.len();
    let (icon, gap, sep) = (m.icon, m.gap, m.separator);
    let rest = layout(slots, None, area, m);
    let is_item = |i: usize| slots[i] == Slot::Item;
    let nodes: Vec<CompositionObject> = views
        .iter()
        .map(|v| v.node.cast::<CompositionObject>())
        .collect::<Result<_>>()?;
    let names: Vec<HSTRING> = (0..n).map(|j| HSTRING::from(format!("n{j}"))).collect();
    let props: CompositionObject = icons.props.cast()?;
    let pointer = HSTRING::from("p");
    let make = |text: &str| -> Result<ExpressionAnimation> {
        let e = comp.CreateExpressionAnimationWithExpression(&HSTRING::from(text))?;
        e.SetReferenceParameter(&pointer, &props)?;
        for j in icons_used(text) {
            e.SetReferenceParameter(&names[j], &nodes[j])?;
        }
        Ok(e)
    };
    let const_total = slots.iter().filter(|s| **s == Slot::Separator).count() as f32 * sep
        + gap * (n as f32 - 1.0);
    // The icon width is factored out: Windows refuses a text that is too long.
    let widths = |upto: usize| -> String {
        let list: Vec<String> = (0..upto)
            .filter(|j| is_item(*j))
            .map(|j| format!("n{j}.Scale.X"))
            .collect();
        if list.is_empty() {
            String::new()
        } else {
            format!("+{icon:.3}*({})", list.join("+"))
        }
    };
    let total = format!("{const_total:.3}{}", widths(n));
    let start = format!("({area:.3} - ({total}))/2");
    let reach = m.reach.max(1.0);
    let amp = m.max_scale - 1.0;
    let (offset_x, scale_x, scale_y) = (
        HSTRING::from("Offset.X"),
        HSTRING::from("Scale.X"),
        HSTRING::from("Scale.Y"),
    );
    let mut seps_before = 0.0;
    for i in 0..n {
        let prefix = format!("{:.3}{}", seps_before * sep + gap * i as f32, widths(i));
        let (w_i, base_w) = if is_item(i) {
            (format!("{icon:.3}*n{i}.Scale.X"), icon)
        } else {
            (format!("{sep:.3}"), sep)
        };
        let box_x = format!("({start} + ({prefix}))");
        let left = make(&format!("{box_x} + ({w_i})/2 - {:.3}", base_w / 2.0))?;
        nodes[i].StartAnimation(&offset_x, &left)?;
        if is_item(i) {
            let c = rest.cells[i].x + rest.cells[i].w / 2.0;
            let scale = make(&format!(
                "1 + {amp:.4}*p.k*0.5*(1 + Cos(3.14159265*Clamp(Abs(p.cx - {c:.3})/{reach:.3}, 0, 1)))"
            ))?;
            nodes[i].StartAnimation(&scale_x, &scale)?;
            nodes[i].StartAnimation(&scale_y, &scale)?;
        } else {
            seps_before += 1.0;
        }
        if let Some(dot) = &views[i].dot {
            let half = dot.Size()?.X / 2.0;
            let dx = make(&format!("{box_x} + ({w_i})/2 - {half:.3}"))?;
            let d: CompositionObject = dot.cast()?;
            d.StartAnimation(&offset_x, &dx)?;
        }
    }
    let card_w = format!("({total}) + {:.3}", 2.0 * icons.pad_side);
    card(&make, &format!("({area:.3} - ({card_w}))/2"), &card_w)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 26 icons and separators were already too long a text for Windows, and
    /// the whole Dock lost its live magnification.
    #[test]
    #[ignore = "needs the desktop compositor: cargo test -p azr-app forty_icons -- --ignored"]
    fn forty_icons_keep_the_live_magnification() {
        let host = azr_ui::host::Host::new().unwrap();
        let comp = &host.compositor;
        let content = comp.CreateContainerVisual().unwrap();
        let props = comp.CreatePropertySet().unwrap();
        for name in ["k", "cx"] {
            props.InsertScalar(&HSTRING::from(name), 0.0).unwrap();
        }
        let mut views = Vec::new();
        let mut slots = Vec::new();
        for i in 0..40 {
            if i == 13 || i == 37 {
                slots.push(Slot::Separator);
                views.push(View::separator(comp, &content, 20.0, 79.0).unwrap());
            } else {
                slots.push(Slot::Item);
                views.push(View::app(comp, &content, String::new(), 79.0, true, 1.75).unwrap());
            }
        }
        let icons = Icons {
            comp,
            props: &props,
            slots: &slots,
            views: &views,
            m: &Metrics {
                icon: 79.0,
                gap: 7.0,
                separator: 20.0,
                reach: 200.0,
                max_scale: 1.24,
            },
            area: 2165.0,
            pad_side: 20.0,
        };
        bind(&icons, |make, x, w| make(x).and(make(w)).map(|_| ())).unwrap();
    }
}
