//! The subtopic filter of an opened folder section: always one row, however deep the topics go. It starts with the
//! path picked so far ("Alle › Projekte › Datenmigration", each part leads back up) followed by the subtopics of
//! that level; what does not fit the width sits in a "+3" menu.

use crate::entries::FolderInfo;
use crate::select::{MenuEntry, menu};
use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::model::Topic;

const GAP: f32 = 4.25;
/// Longest chip label before it is cut, in rem.
const LABEL_MAX: f32 = 12.;

/// Which of the chips (given by width) fit into `avail`, in order; `keep` always stays. If any is left out, room for
/// the "+N" button (`more`) is reserved.
fn fit(widths: &[f32], avail: f32, more: f32, keep: Option<usize>) -> Vec<usize> {
    let total: f32 = widths.iter().map(|w| w + GAP).sum();
    if total - GAP <= avail {
        return (0..widths.len()).collect();
    }
    let mut left = avail - more - keep.map_or(0., |k| widths[k] + GAP);
    let mut full = false;
    (0..widths.len())
        .filter(|i| {
            if Some(*i) == keep {
                return true;
            }
            left -= widths[*i] + GAP;
            full |= left < 0.;
            !full
        })
        .collect()
}

/// Width of a chip label (t_xs, medium), cut at LABEL_MAX.
fn label_width(text: &str, cx: &App) -> f32 {
    let mut f = font("Funnel Sans");
    f.weight = FontWeight::MEDIUM;
    let ts = cx.text_system();
    let (id, size) = (ts.resolve_font(&f), r(0.765));
    let w: f32 = text.chars().map(|c| ts.advance(id, size, c).map_or(f32::from(size), |a| f32::from(a.width))).sum();
    w.min(LABEL_MAX * crate::REM)
}

/// Chip width: padding, label, and `extras` icons or counts with their gaps.
fn chip_width(label: &str, extras: &[f32], cx: &App) -> f32 {
    crate::REM + label_width(label, cx) + extras.iter().map(|w| w + 0.375 * crate::REM).sum::<f32>() + 1.
}

impl Workspace {
    /// Shows only the subtopic `pick` in the section of `section` (None = everything).
    fn pick_subtopic(&mut self, section: &str, pick: Option<String>, cx: &mut Context<Self>) {
        let pick = pick.filter(|p| p != section);
        self.update_ui(|u| match pick {
            Some(p) => {
                u.folder_pick.insert(section.to_string(), p);
            }
            None => {
                u.folder_pick.remove(section);
            }
        }, cx);
    }

    /// One part of the path or one subtopic.
    fn subtopic_chip(&self, section: &str, key: &str, label: &str, active: bool, pick: Option<String>, f: Option<&FolderInfo>, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = cx.tokens().clone();
        let sid = section.to_string();
        button(SharedString::from(format!("chip-{section}-{key}")), if active { BtnVariant::Secondary } else { BtnVariant::GhostMuted }, BtnSize::Xs, cx)
            .when(active, |b| b.border_color(t.border))
            .when_some(f, |b, f| b.child(lucide(&topic_icon_name(f.topic.icon.as_deref(), active)).size_3p5()))
            .child(div().max_w(rems(LABEL_MAX)).truncate().child(label.to_string()))
            .when_some(f, |b, f| {
                b.when(f.urgent, |b| b.child(priority_icon(4, 12.75, cx)))
                    .child(div().opacity(0.6).child(f.sub.len().to_string()))
            })
            .on_click(cx.listener(move |ws, _, _, cx| ws.pick_subtopic(&sid, pick.clone(), cx)))
    }

    /// The row of the section `topic`. `path`: the picked subtopics from below the section down to the shown level;
    /// `kids`: the subtopics of that level; `leaf`: the picked one among them, if it has none of its own.
    pub(crate) fn subtopic_row(&self, topic: &Topic, path: &[&Topic], kids: &[FolderInfo], leaf: Option<&str>, cx: &mut Context<Self>) -> Option<AnyElement> {
        if kids.is_empty() && path.is_empty() {
            return None;
        }
        let t = cx.tokens().clone();
        let icon = 0.875 * crate::REM;
        let avail = self.page_width.get();
        let widths: Vec<f32> = kids
            .iter()
            .map(|k| {
                let mut extras = vec![icon, label_width(&k.sub.len().to_string(), cx)];
                extras.extend(k.urgent.then_some(12.75));
                chip_width(&k.topic.name, &extras, cx)
            })
            .collect();
        let leaf_at = leaf.and_then(|l| kids.iter().position(|k| k.topic.id == l));
        // path: earlier parts move into a "…" menu until the picked subtopic (or a first one) has room after it; the
        // last part stays while it is the picked one
        let sep_w = 12.75 + GAP;
        let part_w: Vec<f32> = path.iter().map(|p| chip_width(&p.name, &[], cx) + GAP + sep_w).collect();
        let more_w = chip_width("+99", &[icon], cx) + GAP;
        let all_w = chip_width(tr!("Alle", "All"), &[], cx) + GAP;
        let need = widths.get(leaf_at.unwrap_or(0)).map_or(0., |w| w + GAP + more_w);
        let path_w = |hidden: usize| all_w + part_w[hidden..].iter().sum::<f32>() + if hidden > 0 { more_w + sep_w } else { 0. } + if path.is_empty() { 0. } else { sep_w };
        let most = if leaf.is_some() { path.len() } else { path.len().saturating_sub(1) };
        let hidden = (0..most).find(|h| path_w(*h) + need <= avail).unwrap_or(most);
        let sep = || lucide("chevron-right").size_3().flex_shrink_0().text_color(a(t.muted_foreground, 0.6));

        let at_root = path.is_empty() && leaf.is_none();
        let mut row = div().mx(px(-GAP)).flex().min_w_0().items_center().gap_1().px_1().py_0p5();
        row = row.child(self.subtopic_chip(&topic.id, "all", tr!("Alle", "All"), at_root, None, None, cx));
        if hidden > 0 {
            let items = path[..hidden]
                .iter()
                .map(|p| {
                    let (sid, id) = (topic.id.clone(), p.id.clone());
                    MenuEntry::item("folder", p.name.clone(), move |ws, cx| ws.pick_subtopic(&sid, Some(id.clone()), cx))
                })
                .collect();
            let trigger = button(SharedString::from(format!("path-more-{}", topic.id)), BtnVariant::GhostMuted, BtnSize::Xs, cx).child(lucide("ellipsis").size_3p5());
            row = row.child(sep()).child(menu(SharedString::from(format!("path-menu-{}", topic.id)), trigger, items, rems(13.), cx));
        }
        for (i, p) in path.iter().enumerate().skip(hidden) {
            let current = i + 1 == path.len() && leaf.is_none();
            // a click on the current part takes it back, like the other toggles
            let pick = if current { p.parent_id.clone() } else { Some(p.id.clone()) };
            row = row.child(sep()).child(self.subtopic_chip(&topic.id, &p.id, &p.name, current, pick, None, cx));
        }
        if !path.is_empty() && !kids.is_empty() {
            row = row.child(sep());
        }

        let shown = fit(&widths, avail - path_w(hidden), more_w, leaf_at);
        for i in &shown {
            let k = &kids[*i];
            let on = leaf == Some(k.topic.id.as_str());
            let pick = if on { k.topic.parent_id.clone() } else { Some(k.topic.id.clone()) };
            row = row.child(self.subtopic_chip(&topic.id, &k.topic.id, &k.topic.name, on, pick, Some(k), cx));
        }
        let rest: Vec<&FolderInfo> = kids.iter().enumerate().filter(|(i, _)| !shown.contains(i)).map(|(_, k)| k).collect();
        if !rest.is_empty() {
            let trigger = button(SharedString::from(format!("chips-more-{}", topic.id)), BtnVariant::GhostMuted, BtnSize::Xs, cx)
                .child(format!("+{}", rest.len()))
                .child(lucide("chevron-down").size_3p5().opacity(0.5));
            let items = rest
                .iter()
                .map(|k| {
                    let (sid, id) = (topic.id.clone(), k.topic.id.clone());
                    MenuEntry::item(if k.urgent { "prio:4" } else { "folder" }, k.topic.name.clone(), move |ws, cx| ws.pick_subtopic(&sid, Some(id.clone()), cx)).detail(k.sub.len().to_string())
                })
                .collect();
            row = row.child(menu(SharedString::from(format!("chips-menu-{}", topic.id)), trigger, items, rems(13.), cx));
        }
        Some(row.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::fit;

    #[test]
    fn chips_that_do_not_fit_are_left_out() {
        let w = [100.; 5];
        assert_eq!(fit(&w, 600., 40., None), [0, 1, 2, 3, 4]);
        assert_eq!(fit(&w, 360., 40., None), [0, 1, 2]);
        // the picked one stays, at the cost of another
        assert_eq!(fit(&w, 360., 40., Some(4)), [0, 1, 4]);
        // a later, narrower chip does not jump the queue
        assert_eq!(fit(&[200., 200., 10.], 300., 40., None), [0]);
        assert_eq!(fit(&w, 10., 40., None), [] as [usize; 0]);
    }
}
