//! Test-only samples of the card: its layouts for `screens/fit_tests.rs`
//! and the Russian word-forms pack the card offers.

use super::*;

/// The card on each tab, at both edges, with the pager where it has one.
pub(in crate::screens) fn fit_samples(t: &Theme, screen: Rect) -> Vec<crate::ui::fit::Parts> {
    use crate::{platform::Waker, store::Store, ui::fit::Parts};
    let root = std::env::temp_dir().join(format!("verso-lookup-fit-{}", std::process::id()));
    let worker = Rc::new(Worker::new(Store::at(root), Waker::new(|| {})));
    let reference = t.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
    let mut samples = vec![];
    for tab in [Tab::Dictionary, Tab::Wikipedia, Tab::Translate] {
        for expanded in [false, true] {
            let mut l = Lookup::new("word", worker.clone(), t, screen, None, Default::default(), Tabs::offline(tab));
            worker.cancel();
            l.pending = false;
            l.complete = true;
            l.state = State::Definition { entries: vec![], base_forms: None };
            l.expanded = expanded;
            l.paged = true;
            l.place(t);
            let buttons =
                l.actions.iter().map(Button::rect).chain([l.tabs.rect(), l.pager.rect()]).filter(|r| !r.is_empty());
            samples.push(
                Parts::new("Lookup", l.sheet.rect(), buttons).body(l.body, reference.px(20.)).reference(0., 0., 44.),
            );
            l.start_editing();
            l.place(t);
            samples.push(
                Parts::new("Lookup editor", screen, [l.field.rect()])
                    .body(l.heading, reference.px(18.))
                    .keyboard(l.keyboard.rect())
                    .reference(0., 0., 44.),
            );
            l.stop_typing();
            l.choose_edition();
            l.place(t);
            let chooser = &l.chooser.as_ref().unwrap().1;
            samples.push(Parts::new("Lookup editions", l.sheet.rect(), chooser.targets()).reference(0., 0., 44.));
        }
    }
    samples
}

/// The Russian word-forms pack as `Updates::offer` returns it.
pub(crate) fn forms_pack() -> Module {
    Module {
        id: "wordforms-ru".into(),
        name: "Russian word forms".into(),
        description: String::new(),
        download: 2_800_000,
        unpacked: 9_000_000,
        min_app: None,
        hash: String::new(),
        install: "verso/wordforms".into(),
    }
}
