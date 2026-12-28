//! Settings sections size flexible rows around fixed content and section titles.
#[cfg(test)]
use crate::geom::Rect;
use crate::ui::theme::Theme;

// Preserve the same item through successive rotations, even if a new page starts earlier.
pub(super) fn visible_anchor(anchor: usize, range: std::ops::Range<usize>) -> usize {
    if range.contains(&anchor) { anchor } else { range.start }
}

/// A title is charged once, attached to its first child. Gaps disappear at page starts.
#[derive(Clone, Copy, Default)]
pub(in crate::screens) struct Band {
    pub fixed: Option<i32>,
    pub title: i32,
    pub gap: i32,
}

pub(in crate::screens) struct Plan {
    pub row: i32,
    pub ranges: Vec<std::ops::Range<usize>>,
}

/// 44 is the control target, 48 the regular list rhythm and 56 the
/// spacious Settings category row. Fixed content never shares spare space.
pub(in crate::screens) fn pack(t: &Theme, height: i32, items: &[Band]) -> Plan {
    pack_rows(t, height, items, false)
}

pub(super) fn pack_library(t: &Theme, height: i32, items: &[Band]) -> Plan {
    pack_rows(t, height, items, true)
}

fn pack_rows(t: &Theme, height: i32, items: &[Band], avoid_single_row: bool) -> Plan {
    let (min, preferred, max) = (t.control_target(), t.px(48.), t.px(56.));
    let cost = |i: usize, start: usize, row: i32| {
        let item = items[i];
        item.fixed.unwrap_or(row) + item.title + if i == start { 0 } else { item.gap }
    };
    let minimum: i32 = (0..items.len()).map(|i| cost(i, 0, min)).sum();
    let paged = minimum > height;
    let budget = (height - if paged { min } else { 0 }).max(0);
    let mut fixed = 0;
    let mut flexible = 0;
    let mut row = preferred;
    for (i, item) in items.iter().enumerate() {
        let next_fixed = fixed + cost(i, 0, 0);
        let next_flexible = flexible + i32::from(item.fixed.is_none());
        if next_fixed + next_flexible * preferred > budget {
            let expanded = if flexible == 0 { preferred } else { ((budget - fixed) / flexible).min(max) };
            let shrunk = (budget - next_fixed) / next_flexible.max(1);
            row = if !paged {
                let n = items.iter().filter(|v| v.fixed.is_none()).count() as i32;
                min + (height - minimum) / n.max(1)
            } else if next_flexible > 0
                && shrunk >= min
                && (flexible == 0 || preferred - shrunk <= expanded - preferred)
            {
                shrunk
            } else {
                expanded
            };
            break;
        }
        fixed = next_fixed;
        flexible = next_flexible;
    }
    let distribute = |row| {
        let mut ranges = vec![];
        let (mut start, mut used) = (0, 0);
        for i in 0..items.len() {
            if i > start && used + cost(i, start, row) > budget {
                ranges.push(start..i);
                start = i;
                used = 0;
            }
            used += cost(i, start, row);
        }
        ranges.push(start..items.len());
        Plan { row, ranges }
    };
    let plan = distribute(row);
    // Keep Library's usual spacing unless a tighter layout saves a page
    // containing just one row. Never shrink below the shared tap target.
    if avoid_single_row && paged && row > min && plan.ranges.last().is_some_and(|range| range.len() == 1) {
        let compact = distribute(min);
        if compact.ranges.len() < plan.ranges.len() {
            return compact;
        }
    }
    plan
}

#[test]
fn preferred_fit_tie_breaks_and_complete_sections() {
    let t = Theme::for_dpi(300).with_reference(crate::ui::layout::ReferenceViewport::new(Rect::new(0, 0, 360, 480)));
    let items = [Band::default(); 24];
    assert_eq!(pack(&t, 436, &items[..3]).row, 48);
    assert_eq!(pack(&t, 436, &items).row, 49);
    assert_eq!(pack(&t, 452, &items).row, 45);
    for h in [316, 436] {
        let mut items = items;
        items[5] = Band { title: 32, gap: 12, fixed: None };
        items[7].fixed = Some(65);
        let plan = pack(&t, h, &items);
        assert_eq!(plan.ranges.iter().cloned().flatten().collect::<Vec<_>>(), (0..24).collect::<Vec<_>>());
        for range in &plan.ranges {
            let used: i32 = range
                .clone()
                .map(|i| {
                    items[i].title + items[i].fixed.unwrap_or(plan.row) + if i > range.start { items[i].gap } else { 0 }
                })
                .sum();
            assert!(used <= h - 44);
        }
    }
}
