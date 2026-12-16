//! What Rheo draws, described without drawing it.
//!
//! A [`Scene`] serves the painter, the mouse, the keyboard and the screen
//! readers alike, so none of them can know about something the others do not.

mod theme;

use std::sync::Arc;

pub use theme::{Color, SystemColors, Theme, contrast};

/// Language of the texts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Language {
    English,
    Spanish,
}

/// Rectangle in logical units, from the top left corner of the surface.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Area {
    /// Left edge.
    pub left: f32,
    /// Top edge.
    pub top: f32,
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

impl Area {
    /// Right edge.
    pub fn right(self) -> f32 {
        self.left + self.width
    }

    /// Bottom edge.
    pub fn bottom(self) -> f32 {
        self.top + self.height
    }

    /// Whether a point is inside.
    pub fn contains(self, (x, y): (f32, f32)) -> bool {
        (self.left..self.right()).contains(&x) && (self.top..self.bottom()).contains(&y)
    }
}

/// What an element is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Only informs.
    Text,
    /// Does something when activated.
    Button,
    /// Chooses an amount, from 0 to 100. This is the current one.
    Slider(u8),
}

impl Role {
    /// Whether the user can do something with it.
    pub fn is_control(self) -> bool {
        self != Self::Text
    }
}

/// A small square picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// Pixels on each side.
    pub size: u32,
    /// Blue, green, red and opacity of each pixel, by rows. The colors are
    /// already multiplied by the opacity.
    pub pixels: Vec<u8>,
}

/// A part of a surface.
#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    /// Tells it apart from the others, also after the contents change.
    pub id: u32,
    /// Where it is.
    pub area: Area,
    /// What it is for.
    pub role: Role,
    /// Complete description, with its state, for screen readers.
    pub name: String,
    /// What is written in it.
    pub text: String,
    /// Symbol before the text, from the icon font of Windows.
    pub icon: Option<char>,
    /// Picture, instead of the symbol.
    pub image: Option<Arc<Image>>,
    /// Centered, or aligned to the left.
    pub centered: bool,
    /// Color of the text.
    pub ink: Color,
    /// Color behind the text.
    pub fill: Option<Color>,
    /// Color of the border.
    pub border: Option<Color>,
}

/// Space of a slider at each side of its line.
const SLIDER_MARGIN: f32 = 14.0;

impl Element {
    /// Space around a picture that is alone in its element.
    pub const PICTURE_MARGIN: f32 = 5.0;

    /// Where its picture goes, if there is nothing else in it.
    pub fn picture(&self) -> Option<Area> {
        if self.image.is_none() || !self.text.is_empty() {
            return None;
        }
        let side = self.area.width.min(self.area.height) - 2.0 * Self::PICTURE_MARGIN;
        Some(Area {
            left: self.area.left + (self.area.width - side) / 2.0,
            top: self.area.top + (self.area.height - side) / 2.0,
            width: side,
            height: side,
        })
    }

    /// Roundness of its corners: more in what is large.
    pub fn radius(&self) -> f32 {
        match self.area.height {
            height if height >= 50.0 => 16.0,
            height if height >= 40.0 => 10.0,
            _ => 6.0,
        }
    }

    /// Where the line of a slider starts and ends.
    pub fn slider_line(&self) -> (f32, f32) {
        let start = self.area.left + SLIDER_MARGIN;
        (start, (self.area.right() - SLIDER_MARGIN).max(start))
    }

    /// Amount that a slider has at a distance from the left edge of the
    /// surface, also beyond its ends.
    pub fn amount_at(&self, x: f32) -> u8 {
        let (start, end) = self.slider_line();
        let length = (end - start).max(1.0);
        ((x - start) / length * 100.0).round().clamp(0.0, 100.0) as u8
    }

    /// Width of the place of its symbol or picture, if it has one.
    pub fn icon_width(&self) -> f32 {
        // In tall rows there is room for a picture.
        match (
            self.icon.is_some() || self.image.is_some(),
            self.area.height,
        ) {
            (false, _) => 0.0,
            (true, height) if height > 32.0 => 30.0,
            _ => 20.0,
        }
    }
}

/// Identifier of a text that says how something went. Screen readers say it
/// as soon as it appears or changes.
pub const NOTICE: u32 = 0x7FFF_FFF0;

/// Everything on a surface, in reading order.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    /// Color behind everything.
    pub background: Color,
    /// Its parts.
    pub elements: Vec<Element>,
}

impl Scene {
    /// Makes the border of what has the focus visible also over the accent,
    /// where the usual one may not be.
    #[must_use]
    pub fn with_clear_focus(mut self, focus: Color) -> Self {
        for element in &mut self.elements {
            if element.border == Some(focus)
                && element.fill.is_some_and(|fill| contrast(focus, fill) < 3.0)
            {
                element.border = Some(element.ink);
            }
        }
        self
    }
}

/// A movement of the keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// To the next button, or the first one.
    Next,
    /// To the previous button, or the last one.
    Previous,
    /// To the first button.
    First,
    /// To the last button.
    Last,
}

/// What the user is pointing at.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Attention {
    /// Element under the mouse.
    pub hovered: Option<u32>,
    /// Element with the keyboard focus.
    pub focused: Option<u32>,
}

impl Scene {
    /// Button or slider at a point.
    pub fn button_at(&self, point: (f32, f32)) -> Option<u32> {
        let mut buttons = self.buttons();
        buttons
            .find(|element| element.area.contains(point))
            .map(|element| element.id)
    }

    /// Button that gets the focus from `current`. It goes around the ends.
    pub fn step(&self, current: Option<u32>, step: Step) -> Option<u32> {
        let ids: Vec<u32> = self.buttons().map(|element| element.id).collect();
        let count = ids.len();
        if count == 0 {
            return None;
        }
        let position = current.and_then(|id| ids.iter().position(|other| *other == id));
        let index = match (step, position) {
            (Step::First, _) | (Step::Next, None) => 0,
            (Step::Last, _) | (Step::Previous, None) => count - 1,
            (Step::Next, Some(index)) => (index + 1) % count,
            (Step::Previous, Some(index)) => (index + count - 1) % count,
        };
        ids.get(index).copied()
    }

    /// A part of the scene.
    pub fn element(&self, id: u32) -> Option<&Element> {
        self.elements.iter().find(|element| element.id == id)
    }

    /// Whether a button is still there.
    pub fn has_button(&self, id: u32) -> bool {
        self.buttons().any(|element| element.id == id)
    }

    fn buttons(&self) -> impl Iterator<Item = &Element> {
        let elements = self.elements.iter();
        elements.filter(|element| element.role.is_control())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn element(id: u32, role: Role) -> Element {
        Element {
            id,
            area: Area {
                left: id as f32 * 10.0,
                top: 0.0,
                width: 10.0,
                height: 30.0,
            },
            role,
            name: String::new(),
            text: String::new(),
            icon: None,
            image: None,
            centered: true,
            ink: Color::rgb(0),
            fill: None,
            border: None,
        }
    }

    fn scene() -> Scene {
        Scene {
            background: Color::rgb(0),
            elements: vec![
                element(0, Role::Text),
                element(1, Role::Button),
                element(2, Role::Text),
                element(3, Role::Button),
            ],
        }
    }

    #[test]
    fn only_buttons_are_reached() {
        let scene = scene();
        assert_eq!(scene.button_at((5.0, 5.0)), None);
        assert_eq!(scene.button_at((10.0, 0.0)), Some(1));
        assert_eq!(scene.button_at((20.0, 0.0)), None);
        assert_eq!(scene.button_at((15.0, 30.0)), None);
        assert!(scene.has_button(3) && !scene.has_button(2));
    }

    #[test]
    fn a_picture_alone_fills_its_place() {
        let mut button = element(1, Role::Button);
        button.area.width = 50.0;
        assert_eq!(button.picture(), None);
        button.image = Some(Arc::new(Image {
            size: 1,
            pixels: vec![0; 4],
        }));
        let place = button.picture().unwrap();
        assert_eq!((place.left, place.top), (25.0, 5.0));
        assert_eq!((place.width, place.height), (20.0, 20.0));
        button.text = "Edge".into();
        assert_eq!(button.picture(), None);
    }

    #[test]
    fn a_slider_goes_from_end_to_end() {
        let mut slider = element(1, Role::Slider(50));
        slider.area.width = 228.0;
        let amounts = [0.0, 24.0, 124.0, 174.0, 224.0, 900.0].map(|x| slider.amount_at(x));
        assert_eq!(amounts, [0, 0, 50, 75, 100, 100]);
        // Without room for it, there is still an answer.
        slider.area.width = 0.0;
        slider.amount_at(10.0);
        assert!(slider.role.is_control());
    }

    #[test]
    fn the_focus_goes_around() {
        let scene = scene();
        assert_eq!(scene.step(None, Step::Next), Some(1));
        assert_eq!(scene.step(Some(1), Step::Next), Some(3));
        assert_eq!(scene.step(Some(3), Step::Next), Some(1));
        assert_eq!(scene.step(Some(1), Step::Previous), Some(3));
        assert_eq!(scene.step(Some(99), Step::Last), Some(3));
        let empty = Scene {
            elements: Vec::new(),
            ..scene
        };
        assert_eq!(empty.step(None, Step::Next), None);
    }
}
