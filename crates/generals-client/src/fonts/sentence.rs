//! `Render2DSentence::Build_Sentence_Not_Centered`: integer character cells,
//! inclusive word-wrap boundary and explicit line breaks.
use super::raster::{Cache, Glyph};
use bevy::{
    prelude::*,
    text::{ComputedTextBlock, PositionedGlyph, TextLayoutInfo},
};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone)]
struct Cell {
    character: char,
    glyph: Option<Glyph>,
    section: usize,
}
#[derive(Component, Clone)]
pub(super) struct Sentence {
    cells: Arc<[Cell]>,
    height: f32,
    overlap: f32,
    pub wrap: bool,
    pub hard: bool,
    pub centered: bool,
}

impl Sentence {
    // A list box measures the same resolved font runs as its rendered cells,
    // including platform fallback for characters absent from the WND face.
    pub(super) fn wrapped_height(
        computed: &ComputedTextBlock,
        text: &str,
        horizontal_scale: f32,
        width: f32,
        hard: bool,
        cache: &mut Cache,
        images: &mut Assets<Image>,
    ) -> Result<f32, String> {
        let mut sentence = Self::shape(computed, text, horizontal_scale, cache, images)?;
        sentence.wrap = true;
        sentence.hard = hard;
        Ok(sentence.size(Some(width)).y)
    }

    pub(super) fn shape(
        computed: &ComputedTextBlock,
        text: &str,
        horizontal_scale: f32,
        cache: &mut Cache,
        images: &mut Assets<Image>,
    ) -> Result<Self, String> {
        let mut cells: BTreeMap<_, _> = text
            .char_indices()
            .map(|(index, character)| {
                (
                    index,
                    Cell {
                        character,
                        glyph: None,
                        section: 0,
                    },
                )
            })
            .collect();
        let buffer = computed.buffer();
        let mut height: f32 = 0.0;
        let mut overlap: f32 = 0.0;
        for line in buffer.lines() {
            for run in line.runs() {
                let font = run.font();
                let key = (
                    font.data.id(),
                    font.index,
                    run.font_size().to_bits(),
                    horizontal_scale.to_bits(),
                );
                for cluster in run.clusters() {
                    let section = cluster.glyphs().next().map_or(0, |glyph| {
                        buffer.styles()[glyph.style_index()].brush.section_index
                    });
                    for (_, cell) in cells.range_mut(cluster.text_range()) {
                        cell.section =
                            usize::try_from(section).expect("source text section fits usize");
                        if cell.character == '\n' || cell.character == '\r' {
                            continue;
                        }
                        let glyph = cache.glyph(key, font.data.as_ref(), cell.character, images)?;
                        height = height.max(glyph.height);
                        overlap = overlap.max(glyph.overlap);
                        cell.glyph = Some(glyph);
                    }
                }
            }
        }
        if cells
            .values()
            .any(|cell| !matches!(cell.character, '\n' | '\r') && cell.glyph.is_none())
        {
            return Err("Source character has no resolved installed font".into());
        }
        Ok(Self {
            cells: cells.into_values().collect(),
            height,
            overlap,
            wrap: false,
            hard: false,
            centered: false,
        })
    }

    fn positions(&self, width: Option<f32>) -> (Vec<(Vec2, usize)>, Vec<f32>) {
        let width = width.filter(|width| self.wrap && *width > 0.0);
        let mut positions = Vec::with_capacity(self.cells.len());
        let mut lines = Vec::new();
        let mut cursor = Vec2::ZERO;
        for (index, cell) in self.cells.iter().enumerate() {
            let advance = cell.glyph.as_ref().map_or(0.0, |glyph| glyph.advance);
            let next_word = || {
                self.cells[index + 1..]
                    .iter()
                    .take_while(|cell| cell.character > ' ')
                    .filter_map(|cell| cell.glyph.as_ref())
                    .fold(advance, |sum, glyph| sum + glyph.advance)
            };
            let word_wrap =
                cell.character == ' ' && width.is_some_and(|width| cursor.x + next_word() >= width);
            let hard_wrap = self.hard
                && cell.character != ' '
                && width.is_some_and(|width| cursor.x + advance >= width);
            if cell.character == '\n' || word_wrap || hard_wrap {
                lines.push(cursor.x);
                cursor.x = 0.0;
                cursor.y += self.height;
            }
            positions.push((cursor, lines.len()));
            // A soft separator breaks the line without indenting the next word.
            // Centered WND captions use the original two-pass extent calculation.
            if cell.character != '\n' && (!word_wrap || self.centered) {
                cursor.x += advance;
            }
        }
        lines.push(cursor.x);
        (positions, lines)
    }

    fn centered_positions(&self, width: Option<f32>, extent: f32) -> Vec<(Vec2, usize)> {
        // Build_Sentence_Centered performs its own word-count walk. In
        // particular, line_width retains the source's separator accounting;
        // block extents still come from Build_Sentence_Not_Centered.
        let width = width.filter(|width| self.wrap && *width > 0.0);
        let mut positions = vec![(Vec2::ZERO, 0); self.cells.len()];
        let mut begin = 0;
        let mut line = 0;
        let mut y = 0.0;
        while begin < self.cells.len() {
            let (count, line_width, end) = self.centered_line(begin, width);
            let mut x = ((extent - line_width) * 0.5).trunc().max(0.0);
            for _ in 0..=count {
                let Some(cell) = self.cells.get(begin) else {
                    break;
                };
                positions[begin] = (Vec2::new(x, y), line);
                begin += 1;
                if cell.character == '\n' {
                    break;
                }
                x += cell.glyph.as_ref().map_or(0.0, |glyph| glyph.advance);
            }
            if end {
                break;
            }
            line += 1;
            y += self.height;
        }
        positions
    }

    fn centered_line(&self, begin: usize, width: Option<f32>) -> (usize, f32, bool) {
        let mut word = begin;
        let mut word_width = 0.0;
        let mut line_width = 0.0;
        let mut count: usize = 0;
        let mut word_count: usize = 0;
        loop {
            let mut last_width = 0.0;
            while let Some(cell) = self.cells.get(word).filter(|cell| cell.character > ' ') {
                last_width = cell.glyph.as_ref().map_or(0.0, |glyph| glyph.advance);
                word_width += last_width;
                word_count += 1;
                word += 1;
                if self.hard && width.is_some_and(|width| word_width >= width) {
                    break;
                }
            }
            if width.is_some_and(|width| line_width + word_width >= width) {
                if count == 0 {
                    return (
                        word_count.saturating_sub(1),
                        line_width + word_width - last_width,
                        word == self.cells.len(),
                    );
                }
                return (count - 1, line_width, false);
            }
            if word == self.cells.len() {
                return (count + word_count, line_width + word_width, true);
            }
            count += word_count + 1;
            line_width += word_width;
            if self.cells[word].character != ' ' {
                return (count, line_width, false);
            }
            word_width = self.cells[word]
                .glyph
                .as_ref()
                .map_or(0.0, |glyph| glyph.advance);
            word += 1;
            word_count = 0;
            line_width += word_width;
        }
    }

    pub(super) fn size(&self, width: Option<f32>) -> Vec2 {
        let (positions, lines) = self.positions(width);
        let height = positions
            .last()
            .map_or(0.0, |(position, _)| position.y + self.height);
        Vec2::new(lines.into_iter().fold(0.0, f32::max) + self.overlap, height)
    }

    pub(super) fn draw(
        &self,
        width: Option<f32>,
        justify: Justify,
        inverse_scale: f32,
        output: &mut TextLayoutInfo,
    ) {
        let (mut positions, lines) = self.positions(width);
        let extent = lines.iter().copied().fold(0.0, f32::max) + self.overlap;
        if self.centered {
            positions = self.centered_positions(width, extent);
        }
        output.glyphs.clear();
        output.run_geometry.clear();
        for (cell, (position, line)) in self.cells.iter().zip(&positions) {
            let Some(glyph) = &cell.glyph else { continue };
            if self.centered && cell.character == ' ' {
                continue;
            }
            let available = width.unwrap_or(extent);
            let x = if self.centered {
                0.0
            } else if justify == Justify::Center {
                ((available - lines[*line]) * 0.5).floor()
            } else if justify == Justify::Right {
                available - lines[*line]
            } else {
                0.0
            };
            output.glyphs.push(PositionedGlyph {
                position: *position + Vec2::X * x + glyph.atlas.rect.size() * 0.5,
                atlas_info: glyph.atlas.clone(),
                section_index: cell.section,
                line_index: *line,
            });
        }
        output.size = self.size(width) * inverse_scale;
        output.scale_factor = inverse_scale.recip();
    }
}

impl bevy::ui::Measure for Sentence {
    fn measure(&mut self, args: bevy::ui::MeasureArgs<'_>) -> Vec2 {
        use bevy::ui::AvailableSpace;
        let width = args
            .resolve_width()
            .effective
            .or(match args.available_width {
                AvailableSpace::Definite(width) => Some(width),
                // Smallest positive device width exposes the native longest-word minimum.
                AvailableSpace::MinContent => Some(f32::MIN_POSITIVE),
                AvailableSpace::MaxContent => None,
            });
        self.size(width)
    }
}
