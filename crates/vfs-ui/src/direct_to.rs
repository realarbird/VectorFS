//! The GPS's direct-to search over the flight (docs/design/m8-radio-navigation.md): the map's
//! airport search, whose source here finds radio stations too. The flight goes on under it.

use std::sync::Arc;

use vello::Scene;
use vello::kurbo::{Affine, Point, Rect, RoundedRect, Stroke};
use vello::peniko::Fill;
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};

use crate::airport_finder::{AirportSource, Finder, Words};
use crate::fonts::{TextSpec, UiFonts};
use crate::tokens;
use crate::world_map::AirportChoice;

const WORDS: Words = Words { hint: "An airport, a station or a city…", nothing: "Nothing found." };
/// The card's size, and how far under the window's top it is, below the toolbar.
const WIDTH: f64 = 440.0;
const HEIGHT: f64 = 92.0;
const TOP: f64 = 84.0;
const PADDING: f64 = 16.0;
/// One notch of a wheel that reports pixels.
const NOTCH_PX: f64 = 40.0;

/// The search, open over the flight.
pub(crate) struct DirectToPane {
    finder: Finder,
    source: Arc<dyn AirportSource>,
}

/// What an event did to the search.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Asked {
    /// Nothing: it's the flight's.
    Nothing,
    Taken,
    Closed,
    Chosen(Box<AirportChoice>),
}

/// Where the card and its box show in a window `width` wide.
fn rects(width: f64) -> [Rect; 2] {
    let wide = WIDTH.min(width - 2.0 * PADDING).max(200.0);
    let x0 = ((width - wide) * 0.5).max(0.0);
    let card = Rect::new(x0, TOP, x0 + wide, TOP + HEIGHT);
    [card, Rect::new(card.x0 + PADDING, card.y1 - PADDING - 36.0, card.x1 - PADDING, card.y1 - PADDING)]
}

impl DirectToPane {
    pub(crate) fn new(source: Arc<dyn AirportSource>) -> Self {
        let mut finder = Finder::default();
        finder.focus();
        Self { finder, source }
    }

    /// Whether `at` is on the search or its results, in a window `width` wide.
    pub(crate) fn contains(&self, at: Point, width: f64) -> bool {
        let [card, search_box] = rects(width);
        card.contains(at) || self.finder.list_rect(search_box).is_some_and(|list| list.contains(at))
    }

    /// Takes `event`, with the pointer at `at` in a window `width` wide. A press anywhere else
    /// closes the search. In the cockpit it also does what it does there, but not on the toolbar.
    pub(crate) fn handle(
        &mut self,
        event: &WindowEvent,
        modifiers: ModifiersState,
        at: Option<Point>,
        width: f64,
    ) -> Asked {
        match event {
            WindowEvent::KeyboardInput {
                event: KeyEvent { physical_key, text, state: ElementState::Pressed, .. },
                ..
            } => {
                let shortcut = modifiers.control_key() || modifiers.super_key();
                let text = text.as_deref().filter(|_| !shortcut);
                let code = if let PhysicalKey::Code(code) = physical_key { Some(*code) } else { None };
                self.key(code, text)
            }
            WindowEvent::MouseInput { button: MouseButton::Left, state: ElementState::Pressed, .. } => {
                let Some(at) = at else { return Asked::Closed };
                match self.finder.result_at(rects(width)[1], at) {
                    Some(found) => Asked::Chosen(Box::new(found.clone())),
                    None if self.contains(at, width) => Asked::Taken,
                    None => Asked::Closed,
                }
            }
            WindowEvent::MouseWheel { delta, .. } if at.is_some_and(|at| self.contains(at, width)) => {
                let steps = match delta {
                    MouseScrollDelta::LineDelta(_, y) => f64::from(*y),
                    MouseScrollDelta::PixelDelta(by) => by.y / NOTCH_PX,
                };
                self.finder.scroll(-steps.round() as isize);
                Asked::Taken
            }
            _ => Asked::Nothing,
        }
    }

    /// Takes a key, or what it typed. Every key is taken: none of them flies the aircraft.
    fn key(&mut self, code: Option<KeyCode>, text: Option<&str>) -> Asked {
        match code {
            Some(KeyCode::Escape) => return Asked::Closed,
            Some(KeyCode::Backspace) => self.finder.backspace(self.source.as_ref()),
            Some(KeyCode::ArrowDown) => self.finder.step(1),
            Some(KeyCode::ArrowUp) => self.finder.step(-1),
            Some(KeyCode::Enter | KeyCode::NumpadEnter) => {
                if let Some(found) = self.finder.highlighted() {
                    return Asked::Chosen(Box::new(found.clone()));
                }
                if self.finder.query().trim().is_empty() {
                    return Asked::Closed;
                }
            }
            _ => {
                if let Some(text) = text {
                    self.finder.type_text(text, self.source.as_ref());
                }
            }
        }
        Asked::Taken
    }

    pub(crate) fn type_text(&mut self, text: &str) -> bool {
        self.key(None, Some(text)) == Asked::Taken
    }

    pub(crate) fn draw(&self, scene: &mut Scene, fonts: &mut UiFonts, width: f64) {
        let [card, search_box] = rects(width);
        let round = RoundedRect::from_rect(card, tokens::RADIUS_SM);
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_1, None, &round);
        scene.stroke(&Stroke::new(tokens::STROKE_STRONG), Affine::IDENTITY, tokens::INK_0, None, &round);
        let title = TextSpec::ui(tokens::TYPE_13, 600, tokens::INK_0);
        fonts.draw_text(scene, "Direct to", card.x0 + PADDING, card.y0 + 12.0, title, None);
        let hint = TextSpec::ui(tokens::TYPE_11, 400, tokens::INK_1);
        fonts.draw_text_right(scene, "Enter to go, Esc to close", card.x1 - PADDING, card.y0 + 13.0, hint);
        let field = RoundedRect::from_rect(search_box, tokens::RADIUS_SM);
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_RAISED, None, &field);
        scene.stroke(&Stroke::new(tokens::HAIRLINE), Affine::IDENTITY, tokens::INK_0, None, &field);
        self.finder.draw(scene, fonts, search_box, WORDS);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::*;
    use crate::airport_finder::tests::Line60;

    fn pane() -> DirectToPane {
        DirectToPane::new(Arc::new(Line60(AtomicUsize::new(0))))
    }

    #[test]
    fn keys_type_and_choose_and_none_of_them_flies() {
        let mut pane = pane();
        // M would open the map, and Space would pause.
        for (code, text) in [(KeyCode::KeyM, "m"), (KeyCode::Space, " "), (KeyCode::F2, "")] {
            assert_eq!(pane.key(Some(code), Some(text)), Asked::Taken);
        }
        assert_eq!(pane.finder.query(), "m ");
        // Nothing found: Enter stays.
        assert_eq!(pane.key(Some(KeyCode::Enter), Some("\r")), Asked::Taken);
        for _ in 0..2 {
            pane.key(Some(KeyCode::Backspace), Some("\u{8}"));
        }
        pane.key(None, Some("number 4"));
        pane.key(Some(KeyCode::ArrowDown), None);
        let Asked::Chosen(found) = pane.key(Some(KeyCode::Enter), Some("\r")) else { panic!() };
        assert_eq!(found.icao, "LX40");
        assert_eq!(pane.key(Some(KeyCode::Escape), None), Asked::Closed);
    }

    #[test]
    fn a_press_on_a_result_chooses_it_and_one_elsewhere_closes_the_search() {
        let mut pane = pane();
        pane.key(None, Some("Field"));
        for width in [1_920.0, 1_280.0, 300.0] {
            let [card, search_box] = rects(width);
            assert!(card.x0 >= 0.0 && card.x1 <= width && search_box.y0 > card.y0);
            let list = pane.finder.list_rect(search_box).unwrap();
            let on = Point::new(list.x0 + 20.0, list.y0 + 60.0);
            assert!(pane.contains(on, width) && pane.contains(search_box.center(), width));
            assert_eq!(pane.finder.result_at(search_box, on).unwrap().icao, "LX01");
            assert!(!pane.contains(Point::new(card.x0 + 5.0, card.y0 - 5.0), width));
        }
    }
}
