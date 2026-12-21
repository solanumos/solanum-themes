use ratatui::buffer::Buffer;
use ratatui::layout::Rect as Area;
use solanum_common::theme::Theme;
use themes_core::scene::{Place, Rect, Shape, scene};

use super::ink::ink;

struct Pen<'a> {
    buffer: &'a mut Buffer,
    area: Area,
    theme: &'a Theme,
}

impl Pen<'_> {
    fn each(&mut self, at: Rect, mut act: impl FnMut(&mut ratatui::buffer::Cell, i32, i32)) {
        for y in 0..at.high {
            for x in 0..at.wide {
                let (Ok(left), Ok(down)) = (u16::try_from(at.x + x), u16::try_from(at.y + y))
                else {
                    continue;
                };
                if left < self.area.width && down < self.area.height {
                    let spot = (self.area.x + left, self.area.y + down);
                    if let Some(cell) = self.buffer.cell_mut(spot) {
                        act(cell, x, y);
                    }
                }
            }
        }
    }

    fn edge(&mut self, at: Rect, key: &str) {
        let colour = ink(self.theme.colour(key));
        let (right, bottom) = (at.wide - 1, at.high - 1);
        self.each(at, |cell, x, y| {
            let part = match (x, y) {
                (0, 0) => '┌',
                (0, y) if y == bottom => '└',
                (x, 0) if x == right => '┐',
                (x, y) if x == right && y == bottom => '┘',
                (x, _) if x == 0 || x == right => '│',
                (_, y) if y == 0 || y == bottom => '─',
                _ => return,
            };
            cell.set_char(part).set_fg(colour);
        });
    }

    fn words(&mut self, at: Rect, place: Place, text: &str, key: &str) {
        let colour = ink(self.theme.colour(key));
        let letters: Vec<char> = text.chars().take(at.wide.max(0) as usize).collect();
        let slack = at.wide - letters.len() as i32;
        let start = match place {
            Place::Start => 0,
            Place::Middle => slack / 2,
            Place::End => slack,
        };
        self.each(at, |cell, x, _| {
            let letter = usize::try_from(x - start).ok();
            if let Some(letter) = letter.and_then(|at| letters.get(at)) {
                cell.set_char(*letter).set_fg(colour);
            }
        });
    }

    fn draw(&mut self, shape: &Shape) {
        match shape {
            Shape::Fill(at, key) => {
                let colour = ink(self.theme.colour(key));
                self.each(*at, |cell, _, _| {
                    cell.set_char(' ').set_bg(colour);
                });
            }
            Shape::Dither(at, key) => {
                let colour = ink(self.theme.colour(key));
                self.each(*at, |cell, _, _| {
                    cell.set_char('░').set_fg(colour);
                });
            }
            Shape::Edge(at, key) => self.edge(*at, key),
            Shape::Words {
                at,
                place,
                text,
                ink,
                ..
            } => self.words(*at, *place, text, ink),
            Shape::Rule(..) => {}
        }
    }
}

pub fn paint(buffer: &mut Buffer, area: Area, theme: &Theme) {
    let mut pen = Pen {
        buffer,
        area,
        theme,
    };
    let shapes = scene(i32::from(area.width), i32::from(area.height));
    shapes.iter().for_each(|shape| pen.draw(shape));
}
