use crate::terminal::Listable;
use cursive::Cursive;
use cursive::event::Key::Esc;
use cursive::traits::Scrollable;
use cursive::views::{Dialog, OnEventView, SelectView};
pub use tbr_core::list::ListIterator;

pub(crate) fn list_dialog<'a, F, I, T: Listable>(
    title: &str,
    iterator: I,
    current_value: usize,
    callback: F,
) -> OnEventView<Dialog>
where
    F: Fn(&mut Cursive, usize) + Send + Sync + 'static,
    I: Iterator<Item = T>,
{
    let mut select_view = SelectView::new().on_submit(move |s, v| {
        s.pop_layer();
        callback(s, *v);
    });
    let mut selected = 0;
    for (idx, info) in iterator.enumerate() {
        let id = info.id();
        select_view.add_item(info.title(), id);
        if current_value == id {
            selected = idx;
        }
    }
    let mut scroll_view = select_view
        .selected(selected)
        .scrollable()
        .show_scrollbars(false);
    scroll_view.scroll_to_important_area();

    OnEventView::new(Dialog::around(scroll_view).title(title))
        .on_event('q', |s| {
            s.pop_layer();
        })
        .on_event(Esc, |s| {
            s.pop_layer();
        })
}
