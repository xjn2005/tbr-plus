use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Orientation, Stack, Widget};

use super::{annotations, create_sidebar, library_search, load_button_image, load_icons, view};
use crate::annotations::{Anchor, Annotation, AnnotationColor, AnnotationStatus, BookId};
use crate::book::Line;
use crate::color::Colors;
use crate::library::SearchHit;

fn settle_layout() {
    let main_loop = gtk4::glib::MainLoop::new(None, false);
    let pending = main_loop.clone();
    gtk4::glib::timeout_add_local_once(Duration::from_millis(120), move || pending.quit());
    main_loop.run();
}

fn assert_within_sidebar(widget: &Widget, sidebar: &Widget) {
    if !widget.is_mapped() {
        return;
    }
    let bounds = widget.compute_bounds(sidebar).unwrap();
    assert!(
        bounds.x() >= -1.0 && bounds.x() + bounds.width() <= sidebar.width() as f32 + 1.0,
        "{} overflows sidebar {} with bounds {bounds:?}",
        widget.type_().name(),
        sidebar.width(),
    );
    let mut child = widget.first_child();
    while let Some(current) = child {
        assert_within_sidebar(&current, sidebar);
        child = current.next_sibling();
    }
}

#[test]
fn sidebar_controls_fit_narrow_windows_and_follow_theme() {
    gtk4::init().expect("GUI layout tests need a display, use xvfb-run on Linux");
    let display = gtk4::gdk::Display::default().unwrap();
    let css = gtk4::CssProvider::new();
    css.load_from_string(include_str!("../../assets/gui/gtk.css"));
    gtk4::style_context_add_provider_for_display(
        &display,
        &css,
        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let theme = view::init_css(&Colors::DEFAULT_BRIGHT);
    let annotations = annotations::AnnotationPanel::new();
    let quote = "好的界面让内容清晰，也让每次操作自然。";
    let lines = vec![Line::new(quote)];
    annotations.set_annotations(vec![Annotation {
        id: 1,
        anchor: Anchor::new(0, 0, 0, 0, 0, quote.chars().count(), &lines).unwrap(),
        color: AnnotationColor::Yellow,
        note: Some(format!(
            "需要再次阅读的思考。{}",
            "LongUnbrokenText".repeat(10)
        )),
        tags: vec!["界面设计".into(), "LongUnbrokenTag".repeat(8)],
        starred: true,
        status: AnnotationStatus::Normal,
        created_at: 0,
    }]);
    let library = library_search::LibrarySearchPanel::new();
    library.connect_search(move |_| {
        vec![SearchHit {
            offset: 0,
            book_id: BookId::from_content(b"layout", "示例书籍", None),
            book_title: "很长的书籍标题".repeat(12),
            source_path: None,
            chapter: "第一章".into(),
            inner_book: 0,
            chapter_index: 0,
            line: 0,
            body: format!("{quote} {}", "LongUnbrokenContent".repeat(12)),
            note: Some("搜索结果应始终在侧栏内换行。".into()),
        }]
    });
    let entry = library
        .root()
        .first_child()
        .unwrap()
        .downcast::<gtk4::SearchEntry>()
        .unwrap();
    entry.emit_activate();
    let stack = Stack::new();
    for name in ["章节", "词典", "全文查找"] {
        let page = GtkBox::new(Orientation::Vertical, 0);
        page.set_width_request(600);
        stack.add_titled(&page, Some(name), name);
    }
    stack.add_titled(annotations.root(), Some("annotations"), "批注");
    stack.add_titled(library.root(), Some("library"), "书库");
    stack.set_visible_child_name("annotations");
    let sidebar = create_sidebar(&stack, "侧栏内容");
    let selector = sidebar
        .first_child()
        .unwrap()
        .first_child()
        .unwrap()
        .downcast::<gtk4::DropDown>()
        .unwrap();
    let window = gtk4::Window::builder()
        .default_width(280)
        .default_height(720)
        .child(&sidebar)
        .build();
    window.add_css_class("main-window");
    window.present();
    let screenshot_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/gui-preview");
    std::fs::create_dir_all(&screenshot_dir).unwrap();
    for (name, colors) in [
        ("light", Colors::DEFAULT_BRIGHT),
        ("dark", Colors::DEFAULT_DARK),
    ] {
        view::update_css(&theme, &colors);
        for width in [280, 320, 480] {
            window.set_default_size(width, 720);
            for page in ["annotations", "library"] {
                stack.set_visible_child_name(page);
                settle_layout();
                assert!(sidebar.width() <= width, "sidebar minimum exceeds {width}");
                assert_within_sidebar(sidebar.upcast_ref(), sidebar.upcast_ref());
                assert_eq!(selector.selected(), stack.pages().selection().minimum());
                if width == 280 {
                    let snapshot = gtk4::Snapshot::new();
                    gtk4::WidgetPaintable::new(Some(&sidebar)).snapshot(
                        &snapshot,
                        sidebar.width() as f64,
                        sidebar.height() as f64,
                    );
                    let node = snapshot.to_node().expect("sidebar should render");
                    window
                        .renderer()
                        .unwrap()
                        .render_texture(&node, None)
                        .save_to_png(screenshot_dir.join(format!("{name}-{page}.png")))
                        .unwrap();
                }
            }
        }
    }
    selector.set_selected(3);
    assert_eq!(stack.visible_child_name().as_deref(), Some("annotations"));
    let icons = load_icons();
    for name in ["menu.svg", "sidebar.svg", "search.svg"] {
        let image = load_button_image(name, &icons, false);
        assert_eq!(image.pixel_size(), 20);
        assert!(image.measure(Orientation::Horizontal, -1).1 <= 20);
    }
    window.close();
}
