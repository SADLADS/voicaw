//! Tables: each column as wide as what's in it needs, as browsers have it (`table-layout: auto`).

use gpui::px;
use voicaw_client::book::{Cell, Flow, Length, Sides, Table, What};

use super::laying::{Area, Count, Lays, Whole};

/// Between cells that don't share their lines.
const BETWEEN: f32 = 2.;
/// Nobody makes one with more.
const MOST_COLUMNS: usize = 500;

const TOP: usize = 0;
const RIGHT: usize = 1;
const BOTTOM: usize = 2;
const LEFT: usize = 3;

pub struct Laid {
    /// In the table's piece.
    pub left: f32,
    pub height: f32,
    pub cells: Vec<Placed>,
}

pub struct Placed {
    pub area: Area,
    pub lines: Sides<f32>,
    /// Where what's in it starts, from the same corner as `area`.
    pub inside: (f32, f32),
    pub whole: Whole,
}

/// Where a cell is in the grid.
struct Spot<'a> {
    cell: &'a Cell,
    row: usize,
    column: usize,
    columns: usize,
    rows: usize,
}

fn spots(table: &Table) -> (Vec<Spot<'_>>, usize) {
    let mut spots = Vec::new();
    // Until which row each column's taken by one from above.
    let mut taken: Vec<usize> = Vec::new();
    for (row, cells) in table.rows.iter().enumerate() {
        let mut column = 0;
        for cell in cells {
            while taken.get(column).is_some_and(|until| *until > row) {
                column += 1;
            }
            if column >= MOST_COLUMNS {
                break;
            }
            let columns = cell.columns.min(MOST_COLUMNS - column);
            let rows = cell.rows.min(table.rows.len() - row);
            taken.resize(taken.len().max(column + columns), 0);
            taken[column..column + columns].fill(row + rows);
            spots.push(Spot { cell, row, column, columns, rows });
            column += columns;
        }
    }
    (spots, taken.len())
}

/// What's round what's in it: beside it, and above and below.
fn around(cell: &Cell) -> (f32, f32) {
    let side = |at: usize| cell.padding[at] + cell.lines[at];
    (side(LEFT) + side(RIGHT), side(TOP) + side(BOTTOM))
}

/// Gives what's missing to those from `start` on, each its share.
fn stretch(all: &mut [f32], wanted: f32) {
    let missing = wanted - all.iter().sum::<f32>();
    if missing > 0. && !all.is_empty() {
        let share = missing / all.len() as f32;
        all.iter_mut().for_each(|one| *one += share);
    }
}

/// How wide each column is, by the least and the most that each needs. `room`: for all of them.
fn shared(least: &[f32], most: &[f32], room: f32, is_wide: bool) -> Vec<f32> {
    let (narrowest, widest): (f32, f32) = (least.iter().sum(), most.iter().sum());
    if widest <= room {
        let more = if is_wide && widest > 0. { room / widest } else { 1. };
        return most.iter().map(|one| one * more).collect();
    }
    if narrowest >= room {
        return least.to_vec();
    }
    let part = (room - narrowest) / (widest - narrowest);
    least.iter().zip(most).map(|(least, most)| least + (most - least) * part).collect()
}

impl Lays<'_> {
    /// The least and the most that it needs. `room`: more than it's going to have.
    fn widths(&self, flow: &Flow, room: f32, count: &mut Count) -> (f32, f32) {
        let mut widths = (0_f32, 0_f32);
        for piece in &flow.pieces {
            let (least, most) = match &piece.what {
                What::Text(text) => {
                    let Some(line) = self.line(text, room, count) else { continue };
                    let objects = self.objects(&line);
                    let (least, most) = line.paragraph.widths(&objects, self.window, self.cx);
                    // A letter less than there's room for would go to the next row.
                    (f32::from(least).ceil(), f32::from(most).ceil())
                }
                What::Table(table) => {
                    let (_, least, most) = self.columns(table, room, count);
                    (least.iter().sum(), most.iter().sum())
                }
                What::Nothing => (0., 0.),
            };
            let beside = piece.left.pixels + piece.right.pixels;
            widths = (widths.0.max(least + beside), widths.1.max(most + beside));
        }
        widths
    }

    fn columns<'a>(
        &self,
        table: &'a Table,
        room: f32,
        count: &mut Count,
    ) -> (Vec<Spot<'a>>, Vec<f32>, Vec<f32>) {
        let (spots, columns) = spots(table);
        let (mut least, mut most) = (vec![0_f32; columns], vec![0_f32; columns]);
        let mut wide = Vec::new();
        for spot in &spots {
            let beside = around(spot.cell).0;
            let own = self.widths(&spot.cell.flow, room, count);
            let mut own = (own.0 + beside, own.1 + beside);
            match spot.cell.width {
                Length::Pixels(width) => own.1 = own.0.max(width + beside),
                Length::Part(_) | Length::Auto | Length::Em(_) | Length::Rem(_) => {}
            }
            if spot.columns == 1 {
                least[spot.column] = least[spot.column].max(own.0);
                most[spot.column] = most[spot.column].max(own.1);
            } else {
                wide.push((spot.column..spot.column + spot.columns, own));
            }
        }
        for (range, own) in wide {
            stretch(&mut least[range.clone()], own.0);
            stretch(&mut most[range], own.1);
        }
        (spots, least, most)
    }

    /// `width`: what there is for it.
    pub fn table(&self, table: &Table, width: f32, count: &mut Count) -> Laid {
        let mut again = *count;
        let (spots, least, mut most) = self.columns(table, width, &mut again);
        let columns = most.len();
        let widest_line =
            spots.iter().flat_map(|spot| spot.cell.lines).fold(0_f32, |most, line| most.max(line));
        // Those that share their lines lie over each other by as much.
        let between = if table.is_joined { -widest_line } else { BETWEEN };
        let outside = if table.is_joined { 0. } else { BETWEEN };
        let gaps = between * columns.saturating_sub(1) as f32 + 2. * outside;
        let room = (width - gaps).max(0.);
        let mut is_wide = table.is_wide;
        for spot in spots.iter().filter(|spot| spot.columns == 1) {
            if let Length::Part(part) = spot.cell.width {
                // Of the whole, which has to be that large then.
                most[spot.column] = least[spot.column].max(part * room);
                is_wide = true;
            }
        }
        let widths = shared(&least, &most, room, is_wide);
        let lefts: Vec<f32> = widths
            .iter()
            .scan(outside, |left, width| {
                let own = *left;
                *left += width + between;
                Some(own)
            })
            .collect();
        let over = |all: &[f32], from: usize, count: usize| {
            all[from..from + count].iter().sum::<f32>() + between * (count - 1) as f32
        };

        let mut heights = vec![0_f32; table.rows.len()];
        let mut wholes = Vec::with_capacity(spots.len());
        for spot in &spots {
            let (beside, above) = around(spot.cell);
            let width = over(&widths, spot.column, spot.columns);
            let whole = self.whole(&spot.cell.flow, (width - beside).max(1.), count);
            if spot.rows == 1 {
                heights[spot.row] = heights[spot.row].max(whole.height + above);
            }
            wholes.push((width, whole, above));
        }
        for (spot, (_, whole, above)) in spots.iter().zip(&wholes).filter(|(spot, _)| spot.rows > 1)
        {
            let missing = whole.height + above - over(&heights, spot.row, spot.rows);
            if missing > 0. {
                heights[spot.row + spot.rows - 1] += missing;
            }
        }
        let tops: Vec<f32> = heights
            .iter()
            .scan(outside, |top, height| {
                let own = *top;
                *top += height + between;
                Some(own)
            })
            .collect();
        let cells = spots.iter().zip(wholes).map(|(spot, (width, whole, above))| {
            let cell = spot.cell;
            let height = over(&heights, spot.row, spot.rows);
            let (left, top) = (lefts[spot.column], tops[spot.row]);
            let free = (height - whole.height - above).max(0.) * cell.down;
            let inside = (
                left + cell.lines[LEFT] + cell.padding[LEFT],
                top + cell.lines[TOP] + cell.padding[TOP] + free,
            );
            Placed { area: (left, top, width, height), lines: cell.lines, inside, whole }
        });
        let cells = cells.collect();
        let whole = widths.iter().sum::<f32>() + gaps;
        let rows = table.rows.len().saturating_sub(1) as f32;
        let height = heights.iter().sum::<f32>() + between * rows + 2. * outside;
        let left = if table.is_centred { ((width - whole) / 2.).max(0.) } else { 0. };
        Laid { left, height: f32::from(px(height.max(0.)).ceil()), cells }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_share_what_there_is() {
        let (least, most) = ([10., 20.], [100., 40.]);
        assert_eq!(shared(&least, &most, 200., false), [100., 40.]);
        assert_eq!(shared(&least, &most, 280., true), [200., 80.]);
        assert_eq!(shared(&least, &most, 85., false), [55., 30.]);
        assert_eq!(shared(&least, &most, 5., false), [10., 20.]);
        assert_eq!(shared(&[], &[], 5., true), [0_f32; 0]);
    }

    #[test]
    fn cells_over_several_rows_push_the_others_aside() {
        let cell = |columns, rows| Cell {
            flow: Flow::default(),
            columns,
            rows,
            padding: [0.; 4],
            lines: [0.; 4],
            width: Length::Auto,
            down: 0.,
        };
        let rows = vec![vec![cell(1, 2), cell(2, 1)], vec![cell(1, 9), cell(1, 1)], vec![]];
        let table = Table { rows, ..Table::default() };
        let (spots, columns) = spots(&table);
        let places: Vec<_> = spots.iter().map(|it| (it.row, it.column, it.rows)).collect();
        assert_eq!((columns, places), (3, vec![(0, 0, 2), (0, 1, 1), (1, 1, 2), (1, 2, 1)]));
    }
}
