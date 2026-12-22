//! Arranges a page as a stack of blocks. A skin names its tiles block by block; whatever a page has
//! and the skin does not name goes into a grid at the end, so a new tile can never get lost.

use eframe::egui::{Rect, pos2, vec2};

use super::{Page, Plan};
use crate::pages::Tile;

pub enum Block {
    Hero(Hero),
    Keys(Keys),
    /// Side by side with these weights; stacked where the page is narrower than `min_w`.
    Side { min_w: f32, parts: Vec<(f32, Vec<Block>)> },
}

/// The page's main picture. It shows only while the page has one of the tiles it stands for.
pub struct Hero {
    /// Tiles it replaces. One with an action is never replaced: it needs a place to press.
    pub shows: &'static [&'static str],
    /// Least height, and its share of the room that is left.
    pub h: f32,
    pub grow: f32,
    /// Tiles lying on it: left, top, width, height as fractions of the picture.
    pub on: Vec<(&'static str, [f32; 4])>,
}

/// Rows of tiles. Missing ones close the gap; each row is as wide as the page.
pub struct Keys {
    pub title: Option<&'static str>,
    /// Columns on a page about 620 wide; narrower ones get fewer, wider ones more.
    pub cols: usize,
    pub h: f32,
    pub max_h: f32,
    /// Tile and the columns it takes.
    pub of: Vec<(&'static str, usize)>,
}

/// A skin's measures for all its pages.
#[derive(Clone, Copy)]
pub struct Grid {
    /// Between tiles, and between the blocks of a page.
    pub gap: f32,
    pub block: f32,
    /// Least width of one column.
    pub min_w: f32,
    /// Room for a group's title, and around its tiles.
    pub title: f32,
    pub pad: f32,
}

pub fn hero(shows: &'static [&'static str], h: f32) -> Block {
    Block::Hero(Hero { shows, h, grow: 1.0, on: Vec::new() })
}

pub fn keys(cols: usize, h: f32, max_h: f32, of: &[(&'static str, usize)]) -> Block {
    Block::Keys(Keys { title: None, cols, h, max_h, of: of.to_vec() })
}

pub fn group(title: &'static str, cols: usize, h: f32, max_h: f32, of: &[(&'static str, usize)]) -> Block {
    Block::Keys(Keys { title: Some(title), cols, h, max_h, of: of.to_vec() })
}

/// A block with its tiles found and its columns settled.
enum Node {
    Hero { h: f32, grow: f32, on: Vec<(Tile, [f32; 4])> },
    Keys { title: Option<&'static str>, h: f32, max_h: f32, rows: Vec<Vec<(Tile, usize)>> },
    Side { parts: Vec<(f32, Vec<Node>)> },
}

fn take(pool: &mut Vec<Tile>, label: &str) -> Option<Tile> {
    pool.iter().position(|t| t.label == label).map(|i| pool.remove(i))
}

/// Fills rows with at most `cols` columns, in order. Returns them and how many columns stay empty.
fn fill(tiles: &[(Tile, usize)], cols: usize) -> (Vec<Vec<(Tile, usize)>>, usize) {
    let mut rows: Vec<Vec<(Tile, usize)>> = Vec::new();
    let mut used = cols;
    let mut empty = 0;
    for (t, w) in tiles {
        let w = (*w).clamp(1, cols);
        if used + w > cols {
            empty += cols - used;
            rows.push(Vec::new());
            used = 0;
        }
        used += w;
        if let Some(row) = rows.last_mut() {
            row.push((*t, w));
        }
    }
    (rows, empty + cols - used)
}

/// The rows with the fewest gaps, near the wanted number of columns.
fn rows(tiles: &[(Tile, usize)], cols: usize, width: f32, g: &Grid) -> Vec<Vec<(Tile, usize)>> {
    let most = (((width + g.gap) / (g.min_w + g.gap)).floor() as usize).max(1);
    let want = if width > 800.0 { (cols as f32 * width / 700.0).round() as usize } else { cols }.min(most);
    [want, want.saturating_sub(1), want + 1]
        .into_iter()
        .filter(|c| *c == want || (*c >= 2 && *c <= most))
        .map(|c| fill(tiles, c))
        .min_by_key(|(_, empty)| *empty)
        .map(|(rows, _)| rows)
        .unwrap_or_default()
}

fn resolve(blocks: Vec<Block>, width: f32, pool: &mut Vec<Tile>, g: &Grid) -> Vec<Node> {
    let mut out = Vec::new();
    for b in blocks {
        match b {
            Block::Hero(b) => {
                let before = pool.len();
                pool.retain(|t| t.action.is_some() || !b.shows.contains(&t.label));
                if pool.len() == before && !b.shows.is_empty() {
                    continue;
                }
                let on = b.on.into_iter().filter_map(|(l, at)| Some((take(pool, l)?, at))).collect();
                out.push(Node::Hero { h: b.h, grow: b.grow, on });
            }
            Block::Keys(k) => {
                let tiles: Vec<(Tile, usize)> = k.of.iter().filter_map(|(l, w)| Some((take(pool, l)?, *w))).collect();
                if !tiles.is_empty() {
                    let width = if k.title.is_some() { width - 2.0 * g.pad } else { width };
                    out.push(Node::Keys { title: k.title, h: k.h, max_h: k.max_h, rows: rows(&tiles, k.cols, width, g) });
                }
            }
            Block::Side { min_w, parts } => {
                if width < min_w {
                    for (_, blocks) in parts {
                        out.extend(resolve(blocks, width, pool, g));
                    }
                    continue;
                }
                let total: f32 = parts.iter().map(|p| p.0).sum();
                let free = width - g.block * (parts.len() - 1) as f32;
                let parts: Vec<_> =
                    parts.into_iter().map(|(w, b)| (w, resolve(b, free * w / total, pool, g))).filter(|(_, n)| !n.is_empty()).collect();
                if !parts.is_empty() {
                    out.push(Node::Side { parts });
                }
            }
        }
    }
    out
}

impl Node {
    /// Height without its rows' own: gaps, and the frame of a titled group.
    fn frame(rows: usize, title: bool, g: &Grid) -> f32 {
        (rows.max(1) - 1) as f32 * g.gap + if title { g.title + g.pad } else { 0.0 }
    }

    /// Least and greatest height, and the share of spare room.
    fn range(&self, g: &Grid) -> (f32, f32, f32) {
        match self {
            Node::Hero { h, grow, .. } => (*h, if *grow > 0.0 { f32::INFINITY } else { *h }, *grow),
            Node::Keys { title, h, max_h, rows } => {
                let frame = Node::frame(rows.len(), title.is_some(), g);
                (rows.len() as f32 * h + frame, rows.len() as f32 * max_h + frame, 0.35 * rows.len() as f32)
            }
            Node::Side { parts } => {
                let (mut low, mut high, mut grow) = (0.0f32, 0.0f32, 0.0f32);
                for (_, nodes) in parts {
                    let r: Vec<_> = nodes.iter().map(|n| n.range(g)).collect();
                    let gaps = (r.len() - 1) as f32 * g.block;
                    low = low.max(r.iter().map(|r| r.0).sum::<f32>() + gaps);
                    high = high.max(r.iter().map(|r| r.1).sum::<f32>() + gaps);
                    grow = grow.max(r.iter().map(|r| r.2).sum());
                }
                (low, high, grow)
            }
        }
    }
}

/// Places a stack of blocks into `r`; the spare height goes to those that may still grow.
fn place(nodes: Vec<Node>, r: Rect, g: &Grid, plan: &mut Plan) -> f32 {
    let ranges: Vec<_> = nodes.iter().map(|n| n.range(g)).collect();
    let mut heights: Vec<f32> = ranges.iter().map(|x| x.0).collect();
    let mut spare = r.height() - heights.iter().sum::<f32>() - nodes.len().saturating_sub(1) as f32 * g.block;
    // a few points too high: the picture gives way, so nothing has to scroll for a sliver;
    // not one with keys on it, they would get too small to press
    if let Some(k) = nodes.iter().position(|n| matches!(n, Node::Hero { on, .. } if on.is_empty())) {
        if spare < 0.0 && -spare <= heights[k] * 0.12 {
            heights[k] += spare;
        }
    }
    while spare > 0.5 {
        let open: Vec<usize> = (0..nodes.len()).filter(|k| ranges[*k].2 > 0.0 && heights[*k] < ranges[*k].1 - 0.01).collect();
        let total: f32 = open.iter().map(|k| ranges[*k].2).sum();
        if open.is_empty() {
            break;
        }
        let mut given = 0.0;
        for k in open {
            let more = (spare * ranges[k].2 / total).min(ranges[k].1 - heights[k]);
            heights[k] += more;
            given += more;
        }
        spare -= given;
    }
    let mut y = r.top();
    for (node, h) in nodes.into_iter().zip(heights) {
        let at = Rect::from_min_size(pos2(r.left(), y), vec2(r.width(), h));
        y += h + g.block;
        match node {
            Node::Hero { on, .. } => {
                plan.heroes.push(at);
                for (t, [x, y, w, h]) in on {
                    let min = at.min + at.size() * vec2(x, y);
                    plan.tiles.push((t, Rect::from_min_size(min, at.size() * vec2(w, h))));
                }
            }
            Node::Keys { title, rows, .. } => {
                let mut inner = at;
                if let Some(title) = title {
                    plan.groups.push((title, at));
                    inner = Rect::from_min_max(pos2(at.left() + g.pad, at.top() + g.title), pos2(at.right() - g.pad, at.bottom() - g.pad));
                }
                plan.blocks.push(inner);
                let row_h = (inner.height() - (rows.len() - 1) as f32 * g.gap) / rows.len() as f32;
                for (k, row) in rows.into_iter().enumerate() {
                    let units: usize = row.iter().map(|t| t.1).sum();
                    let unit = (inner.width() - (units - 1) as f32 * g.gap) / units as f32;
                    let mut x = inner.left();
                    for (t, w) in row {
                        let size = vec2(unit * w as f32 + g.gap * (w - 1) as f32, row_h);
                        plan.tiles.push((t, Rect::from_min_size(pos2(x, inner.top() + k as f32 * (row_h + g.gap)), size)));
                        x += size.x + g.gap;
                    }
                }
            }
            Node::Side { parts } => {
                let total: f32 = parts.iter().map(|p| p.0).sum();
                let free = at.width() - g.block * (parts.len() - 1) as f32;
                let mut x = at.left();
                for (w, nodes) in parts {
                    let w = free * w / total;
                    place(nodes, Rect::from_min_size(pos2(x, at.top()), vec2(w, at.height())), g, plan);
                    x += w + g.block;
                }
            }
        }
    }
    y - g.block - r.top()
}

/// Arranges the page; `rest` says how tiles no block names look (columns, least and greatest height).
pub fn arrange(page: Page, blocks: Vec<Block>, rest: (usize, f32, f32), g: &Grid) -> Plan {
    let mut pool = page.tiles;
    let mut nodes = resolve(blocks, page.room.x, &mut pool, g);
    if !pool.is_empty() {
        let tiles: Vec<(Tile, usize)> = pool.into_iter().map(|t| (t, t.w as usize)).collect();
        nodes.push(Node::Keys { title: None, h: rest.1, max_h: rest.2, rows: rows(&tiles, rest.0, page.room.x, g) });
    }
    let mut plan = Plan::default();
    plan.height = place(nodes, Rect::from_min_size(pos2(0.0, 0.0), page.room), g, &mut plan);
    plan
}
