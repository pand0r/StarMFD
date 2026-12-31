//! What the BLUEPRINTS and CONTRACT pages let the player look up: the collection by groups, the
//! contracts that give what is still missing, what one blueprint takes, where a material is found,
//! and what the crafting plan takes in all. Every card is a
//! `TileView`, so each skin paints it like its own tiles.

use eframe::egui::{Rect, pos2, vec2};

use super::*;
use crate::blueprints::{catalogue, Blueprint, Catalogue, Collection, Contract, Material, Need, GROUPS};
use crate::icons;
use crate::signature::{here, Here};
use crate::tiles::TileView;

/// Where a panel is on such a page; empty at its start.
#[derive(Default)]
pub struct Browse {
    path: Vec<View>,
    /// Group the list of contracts is narrowed to.
    group: Option<usize>,
    /// The catalogue the numbers in `path` are for.
    of: Option<&'static Catalogue>,
}

#[derive(Clone, Debug, PartialEq, Hash)]
enum View {
    Group(Filter),
    Contract(usize),
    Item(usize),
    Plan,
    Materials,
    /// ... and the group its blueprints are narrowed to.
    Material(usize, Option<usize>),
    /// What was typed into the search field.
    Search(String),
}

/// What the player changed on the page.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// The blueprint is theirs, or not.
    Own(usize, bool),
    /// So many of it on the crafting plan.
    Plan(usize, u32),
    /// The nearest places first.
    Near(bool),
    /// Only places in the player's system.
    ThisSystem(bool),
}

#[derive(Clone, Debug, Default, PartialEq, Hash)]
struct Filter {
    group: usize,
    kind: Option<&'static str>,
    /// Size ("S2") or class.
    sort: Option<String>,
    missing: bool,
}

#[derive(Clone)]
enum Tap {
    Open(View),
    /// Another filter in the same view.
    Change(View),
    Narrow(Option<usize>),
    Back,
    Set(Change),
}

#[derive(Default)]
struct Card {
    label: String,
    value: String,
    on: bool,
    tap: Option<Tap>,
    look: Face,
    icon: Option<ImageSource<'static>>,
    /// Share of the collection: a bar, or a ring in the icon's place.
    level: Option<f32>,
}

#[derive(Default, PartialEq)]
enum Face {
    #[default]
    Card,
    /// Only a name.
    Key,
    /// The skin's own switch.
    Switch,
    Ring,
}

/// The page as it is laid out from top to bottom.
struct Sheet {
    w: f32,
    gap: f32,
    y: f32,
    cards: Vec<(Rect, Card)>,
    heads: Vec<(f32, String)>,
}

const HEAD_H: f32 = 28.0;

impl Sheet {
    fn row(&mut self, h: f32, cards: Vec<(f32, Card)>) {
        let total: f32 = cards.iter().map(|c| c.0).sum();
        let free = self.w - self.gap * (cards.len() as f32 - 1.0);
        let mut x = 0.0;
        for (share, card) in cards {
            let w = free * share / total;
            self.cards.push((Rect::from_min_size(pos2(x, self.y), vec2(w, h)), card));
            x += w + self.gap;
        }
        self.y += h + self.gap;
    }

    /// Equal cards, at least `min_w` wide and at most `most` side by side.
    fn grid(&mut self, min_w: f32, most: usize, h: f32, cards: Vec<Card>) {
        let cols = (((self.w + self.gap) / (min_w + self.gap)) as usize).clamp(1, most.max(1));
        let w = (self.w - self.gap * (cols - 1) as f32) / cols as f32;
        let rows = cards.len().div_ceil(cols);
        for (k, card) in cards.into_iter().enumerate() {
            let min = pos2((k % cols) as f32 * (w + self.gap), self.y + (k / cols) as f32 * (h + self.gap));
            self.cards.push((Rect::from_min_size(min, vec2(w, h)), card));
        }
        self.y += rows as f32 * (h + self.gap);
    }

    fn head(&mut self, text: String) {
        self.heads.push((self.y + HEAD_H * 0.55, text));
        self.y += HEAD_H;
    }
}

/// "17 / 159" and the share, over the blueprints `of` tells.
fn count(marks: &[bool], of: impl Fn(&Blueprint) -> bool) -> (String, f32) {
    let all = catalogue().blueprints.iter().zip(marks).filter(|(b, _)| of(b));
    let (have, n) = all.fold((0, 0), |(have, n), (_, m)| (have + *m as usize, n + 1));
    (format!("{have} / {n}"), have as f32 / n.max(1) as f32)
}

/// "Shield S2 · Industrial B"
fn about(b: &Blueprint) -> String {
    let size = b.size.map(|s| format!(" S{s}")).unwrap_or_default();
    let class = format!("{} {}", tr(b.class), b.grade);
    [format!("{}{size}", tr(b.kind)).as_str(), class.trim()].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ")
}

fn missing(c: &Contract, marks: &[bool]) -> usize {
    c.gives.iter().filter(|i| !marks[**i]).count()
}

/// "250 rep · 3 of 11 missing"
fn terms(c: &Contract, marks: &[bool]) -> String {
    let rep = (c.rep > 0).then(|| format!("{} {}", c.rep, tr("rep")));
    let chance = (c.chance < 100).then(|| format!("{} %", c.chance));
    let left = match missing(c, marks) {
        0 => tr("complete").to_string(),
        n => format!("{n} {} {} {}", tr("of"), c.gives.len(), tr("missing")),
    };
    [rep, chance, Some(left)].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// "2026-12-27" as "27 Dec" or "27.12."
fn day(iso: &str) -> String {
    let mut parts = iso.split('-').skip(1).filter_map(|p| p.parse::<usize>().ok());
    let (Some(month @ 1..=12), Some(day)) = (parts.next(), parts.next()) else { return tr("by hand").into() };
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    if i18n::is_german() { format!("{day}.{month}.") } else { format!("{day} {}", MONTHS[month - 1]) }
}

fn time(secs: u32) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    [(h, "h"), (m, "min"), (s, "s")].into_iter().filter(|(n, _)| *n > 0).map(|(n, unit)| format!("{n} {unit}")).collect::<Vec<_>>().join(" ")
}

fn group_icon(group: usize) -> ImageSource<'static> {
    match GROUPS[group] {
        "Armor" => icons::helmet(),
        "FPS weapons" => icons::blueprint("guns"),
        "Ship weapons" => icons::blueprint("gimbal"),
        "Components" => icons::blueprint("power"),
        "Industry" => icons::blueprint("mining"),
        _ => icons::blueprint("other"),
    }
}

fn item(i: usize, marks: &[bool]) -> Card {
    let b = &catalogue().blueprints[i];
    Card { label: about(b), value: b.name.into(), on: marks[i], tap: Some(Tap::Open(View::Item(i))), ..Default::default() }
}

fn back(to: &str) -> Card {
    Card { label: format!("‹ {to}"), tap: Some(Tap::Back), look: Face::Key, ..Default::default() }
}

fn chip(label: &str, value: String, on: bool, tap: Tap) -> Card {
    Card { label: tr(label).into(), value, on, tap: Some(tap), ..Default::default() }
}

/// The blueprints page before anything is chosen: how far the collection is, what came last, the groups.
fn overview(s: &mut Sheet, marks: &[bool], have: &Collection, room: f32) {
    let (text, share) = count(marks, |_| true);
    let all = Card { label: tr("Collection").into(), value: text, level: Some(share), look: Face::Ring, ..Default::default() };
    // what the log told, the newest first; then what was marked by hand
    let mut last: Vec<_> = have.owned.iter().rev().filter_map(|o| Some((o, catalogue().find(&o.name)?))).collect();
    last.sort_by(|a, b| b.0.day.cmp(&a.0.day));
    let last: Vec<Card> = last
        .into_iter()
        .take(3)
        .map(|(o, i)| Card { label: format!("{} · {}", tr("Received"), day(&o.day)), value: catalogue().blueprints[i].name.into(), tap: Some(Tap::Open(View::Item(i))), ..Default::default() })
        .collect();
    s.row(62.0, vec![(1.0, Card { label: tr("Search").into(), value: tr("Name or kind").into(), tap: Some(Tap::Open(View::Search(String::new()))), ..Default::default() })]);
    let top = s.y;
    if s.w >= 460.0 && !last.is_empty() {
        let h = 168.0;
        let w = (s.w - s.gap) / 2.0;
        s.cards.push((Rect::from_min_size(pos2(0.0, top), vec2(w, h)), all));
        let each = (h - 2.0 * s.gap) / 3.0;
        for (k, card) in last.into_iter().enumerate() {
            s.cards.push((Rect::from_min_size(pos2(w + s.gap, top + k as f32 * (each + s.gap)), vec2(w, each)), card));
        }
        s.y += h + s.gap;
    } else {
        s.row(108.0, vec![(1.0, all)]);
        s.grid(s.w, 1, 52.0, last);
    }
    let n: u32 = have.planned().iter().map(|p| p.1).sum();
    let plan = if n == 0 { tr("Empty").into() } else { format!("{n} {}", tr("to craft")) };
    s.row(
        62.0,
        vec![
            (1.0, Card { label: tr("Crafting plan").into(), value: plan, tap: Some(Tap::Open(View::Plan)), ..Default::default() }),
            (1.0, Card { label: tr("Minerals and other").into(), value: tr("Materials").into(), tap: Some(Tap::Open(View::Materials)), ..Default::default() }),
        ],
    );
    let cols = if s.w >= 800.0 { 3 } else { 2 };
    let rows = GROUPS.len().div_ceil(cols) as f32;
    let h = ((room - s.y + s.gap) / rows - s.gap).clamp(92.0, 170.0);
    let groups = GROUPS.iter().enumerate().map(|(g, name)| {
        let (text, share) = count(marks, |b| b.group == *name);
        let open = View::Group(Filter { group: g, ..Default::default() });
        Card { label: tr(name).into(), value: text, icon: Some(group_icon(g)), level: Some(share), tap: Some(Tap::Open(open)), ..Default::default() }
    });
    s.grid(1.0, cols, h, groups.collect());
}

/// One group: its kinds, its sizes or classes, and the wall of blueprints.
fn wall(s: &mut Sheet, f: &Filter, marks: &[bool]) {
    let all = &catalogue().blueprints;
    let group = GROUPS[f.group];
    let change = |f: Filter| Tap::Change(View::Group(f));
    s.row(
        56.0,
        vec![
            (2.0, back(tr(group))),
            (1.3, Card { label: tr("Missing only").into(), on: f.missing, tap: Some(change(Filter { missing: !f.missing, ..f.clone() })), look: Face::Key, ..Default::default() }),
        ],
    );
    let of_group = |b: &Blueprint| b.group == group;
    let mut kinds: Vec<&'static str> = all.iter().filter(|b| of_group(b)).map(|b| b.kind).collect();
    kinds.sort_unstable();
    kinds.dedup();
    if kinds.len() > 1 {
        let chips = kinds.iter().map(|k| {
            let on = f.kind == Some(*k);
            let to = Filter { kind: (!on).then_some(*k), sort: None, ..f.clone() };
            chip(k, count(marks, |b| of_group(b) && b.kind == *k).0, on, change(to))
        });
        s.grid(94.0, kinds.len(), 52.0, chips.collect());
    }
    let of_kind = |b: &Blueprint| of_group(b) && f.kind.is_none_or(|k| b.kind == k);
    // the sizes, where the group has any; else light, medium, heavy
    let sort = |b: &Blueprint| b.size.map(|n| format!("S{n}")).or_else(|| Some(b.class).filter(|c| !c.is_empty()).map(String::from));
    let mut sorts: Vec<String> = all.iter().filter(|b| of_kind(b)).filter_map(sort).collect();
    sorts.sort_by(|a, b| (a.len(), a).cmp(&(b.len(), b)));
    sorts.dedup();
    if sorts.len() > 1 {
        let chips = sorts.iter().map(|x| {
            let on = f.sort.as_ref() == Some(x);
            let to = Filter { sort: (!on).then(|| x.clone()), ..f.clone() };
            Card { look: Face::Key, ..chip(x, String::new(), on, change(to)) }
        });
        s.grid(58.0, sorts.len(), 46.0, chips.collect());
    }
    let mut shown: Vec<usize> =
        (0..all.len()).filter(|i| of_kind(&all[*i]) && (f.sort.is_none() || sort(&all[*i]) == f.sort) && !(f.missing && marks[*i])).collect();
    // what the player has leads; the catalogue is in order of the names
    shown.sort_by_key(|i| !marks[*i]);
    if shown.is_empty() {
        s.head(tr("Nothing is missing here").into());
    }
    s.grid(146.0, 8, 88.0, shown.into_iter().map(|i| item(i, marks)).collect());
}

/// The search: its field, lit because it takes the keyboard, and every blueprint whose name or kind has the text.
fn found(s: &mut Sheet, text: &str, marks: &[bool]) {
    s.row(56.0, vec![(1.0, back(tr("Blueprints")))]);
    // a tap changes nothing here: it makes the skins frame the field like a key, and in fullscreen it is the click that brings the keyboard
    let same = Tap::Change(View::Search(text.into()));
    s.row(62.0, vec![(1.0, Card { label: tr("Search").into(), value: format!("{text}_"), on: true, tap: Some(same), ..Default::default() })]);
    // "shield " while the next word is on its way still finds the shields
    let text = text.trim().to_lowercase();
    if text.is_empty() {
        s.head(tr("Type a name or a kind").into());
        return;
    }
    let all = &catalogue().blueprints;
    let mut shown: Vec<usize> = (0..all.len()).filter(|i| all[*i].name.to_lowercase().contains(&text) || about(&all[*i]).to_lowercase().contains(&text)).collect();
    shown.sort_by_key(|i| !marks[*i]);
    s.head(if shown.is_empty() { tr("Nothing found").into() } else { format!("{} {}", shown.len(), tr("found")) });
    s.grid(146.0, 8, 88.0, shown.into_iter().map(|i| item(i, marks)).collect());
}

fn contract_card(k: usize, marks: &[bool]) -> Card {
    let c = &catalogue().contracts[k];
    Card { label: terms(c, marks), value: c.title.into(), tap: Some(Tap::Open(View::Contract(k))), ..Default::default() }
}

/// What it takes to craft one blueprint, and where it comes from.
fn detail(s: &mut Sheet, i: usize, marks: &[bool], have: &Collection) {
    let b = &catalogue().blueprints[i];
    s.row(56.0, vec![(1.0, back(tr("Back to the list")))]);
    s.row(76.0, vec![(1.0, Card { label: about(b), value: b.name.into(), ..Default::default() })]);
    let owned = if b.starter {
        Card { label: tr("I have it").into(), value: tr("From the start").into(), ..Default::default() }
    } else {
        Card { label: tr("I have it").into(), value: tr(if marks[i] { "Yes" } else { "No" }).into(), on: marks[i], tap: Some(Tap::Set(Change::Own(i, !marks[i]))), look: Face::Switch, ..Default::default() }
    };
    s.row(72.0, vec![(1.0, owned), (1.0, Card { label: tr("Crafting time").into(), value: time(b.secs), ..Default::default() })]);
    let n = have.planned().iter().find(|p| p.0 == i).map_or(0, |p| p.1);
    if n == 0 {
        let add = Card { label: tr("Add to the crafting plan").into(), tap: Some(Tap::Set(Change::Plan(i, 1))), look: Face::Key, ..Default::default() };
        s.row(56.0, vec![(1.0, add)]);
    } else {
        let card = Card { label: tr("On the crafting plan").into(), value: format!("{n} ×"), on: true, tap: Some(Tap::Open(View::Plan)), ..Default::default() };
        steps(s, i, n, card);
    }
    s.head(tr("Material").into());
    s.grid(140.0, b.needs.len(), 64.0, b.needs.iter().map(need).collect());
    let mut from: Vec<usize> = (0..catalogue().contracts.len()).filter(|k| catalogue().contracts[*k].offered && catalogue().contracts[*k].gives.contains(&i)).collect();
    // the surest first, then the one with the fewest others in its pool
    from.sort_by_key(|k| (100 - catalogue().contracts[*k].chance.min(100), catalogue().contracts[*k].gives.len()));
    s.head(if from.is_empty() && !b.starter { tr("No contract gives it at present").into() } else { format!("{} · {}", tr("Contracts"), from.len()) });
    s.grid(400.0, 3, 64.0, from.into_iter().map(|k| contract_card(k, marks)).collect());
}

fn need(n: &Need) -> Card {
    Card { label: catalogue().materials[n.material].name.into(), value: n.text(), tap: Some(Tap::Open(View::Material(n.material, None))), ..Default::default() }
}

/// A card between the keys that take one off the plan and put one more on it.
fn steps(s: &mut Sheet, i: usize, n: u32, card: Card) {
    let key = |sign: &str, n: u32| Card { label: sign.into(), tap: Some(Tap::Set(Change::Plan(i, n))), look: Face::Key, ..Default::default() };
    s.row(64.0, vec![(0.2, key("−", n - 1)), (1.0, card), (0.2, key("+", n + 1))]);
}

/// The crafting plan: what to craft, and what all of it takes.
fn plan(s: &mut Sheet, marks: &[bool], have: &Collection) {
    s.row(56.0, vec![(1.0, back(tr("Blueprints")))]);
    let items = have.planned();
    if items.is_empty() {
        s.head(tr("Open a blueprint and add it to the plan").into());
        return;
    }
    let needs = have.needs();
    let scu = Need { material: 0, n: needs.iter().filter(|n| n.scu).map(|n| n.n).sum(), scu: true };
    let secs = items.iter().map(|(i, n)| catalogue().blueprints[*i].secs * n).sum();
    s.head(format!("{} · {}", tr("Material for all of it"), scu.text()));
    s.grid(140.0, 6, 64.0, needs.iter().map(need).collect());
    s.head(format!("{} · {}", tr("To craft"), time(secs)));
    for (i, n) in items {
        // lit once the player has the blueprint
        let card = item(i, marks);
        steps(s, i, n, Card { label: format!("{n} × · {}", card.label), ..card });
    }
}

/// Every material, lit where the plan needs it.
fn materials(s: &mut Sheet, have: &Collection) {
    s.row(56.0, vec![(1.0, back(tr("Blueprints")))]);
    let needs = have.needs();
    let cards = catalogue().materials.iter().enumerate().map(|(k, m)| {
        let need = needs.iter().find(|n| n.material == k);
        let label = need.map(|n| format!("{} · {}", n.text(), tr("on the plan"))).unwrap_or_else(|| if m.method.is_empty() { tr("Other").into() } else { tr(m.method).into() });
        Card { label, value: m.name.into(), on: need.is_some(), tap: Some(Tap::Open(View::Material(k, None))), ..Default::default() }
    });
    s.grid(146.0, 6, 72.0, cards.collect());
}

/// How the player wants the places, and where they are.
#[derive(Default)]
struct Way {
    order: Order,
    here: Option<Here>,
}

/// The order of the places, and only those of the own system; nothing while the game does not tell where the player is.
fn ways(s: &mut Sheet, way: &Way) {
    let Some(h) = &way.here else { return };
    let key = |label: String, on, change| Card { label, on, tap: Some(Tap::Set(change)), look: Face::Key, ..Default::default() };
    let (near, only) = (way.order.near, way.order.this_system);
    s.row(48.0, vec![(1.0, key(tr("Nearest first").into(), near, Change::Near(!near))), (1.0, key(format!("{} {}", tr("Only"), h.system), only, Change::ThisSystem(!only)))]);
}

/// Where a material is found, in the order the player chose.
fn places(s: &mut Sheet, m: &Material, way: &Way) {
    /// The ones after them are the poorest.
    const MOST: usize = 24;
    if m.places.is_empty() {
        s.head(tr("No places known").into());
        return;
    }
    let share = if m.places.iter().any(|p| p.share.is_some()) { format!(" · {}", tr("share of the deposits there")) } else { String::new() };
    s.head(format!("{}{share}", tr("Where to find it")));
    ways(s, way);
    let places = Here::sort(way.here.as_ref(), &m.places, way.order.near, way.order.this_system);
    if places.is_empty() {
        s.head(tr("Not found in this system").into());
    }
    // "Stanton · 12 %": what share of the deposits there is of the material
    s.grid(160.0, 6, 58.0, places.iter().take(MOST).map(|p| Card { label: p.with_share(p.system), value: tr(p.name).into(), ..Default::default() }).collect());
    if let Some(rest) = places.len().checked_sub(MOST).filter(|n| *n > 0) {
        s.head(format!("+ {rest} {}", tr("more places")));
    }
}

/// Where a material is found, and what is crafted from it.
fn material(s: &mut Sheet, k: usize, group: Option<usize>, marks: &[bool], have: &Collection, way: &Way) {
    let c = catalogue();
    let m = &c.materials[k];
    s.row(56.0, vec![(1.0, back(tr("Back to the list")))]);
    let reading = |label: &str, value: String| Card { label: tr(label).into(), value, ..Default::default() };
    s.row(76.0, vec![(1.0, reading(if m.method.is_empty() { "Material" } else { m.method }, m.name.into()))]);
    let signature = m.signature.map(|x| reading("Scan signature", x.to_string()));
    let needed = have.needs().iter().find(|n| n.material == k).map(|n| Card { on: true, tap: Some(Tap::Open(View::Plan)), ..reading("For the plan", n.text()) });
    let more: Vec<(f32, Card)> = signature.into_iter().chain(needed).map(|c| (1.0, c)).collect();
    if !more.is_empty() {
        s.row(64.0, more);
    }
    places(s, m, way);
    let uses = |b: &Blueprint| b.needs.iter().find(|n| n.material == k).copied();
    let all: Vec<(usize, Need)> = c.blueprints.iter().enumerate().filter_map(|(i, b)| Some((i, uses(b)?))).collect();
    s.head(format!("{} · {}", tr("Blueprints that take it"), all.len()));
    let count = |g: usize| all.iter().filter(|(i, _)| c.blueprints[*i].group == GROUPS[g]).count();
    let groups: Vec<(usize, usize)> = (0..GROUPS.len()).map(|g| (g, count(g))).filter(|x| x.1 > 0).collect();
    if groups.len() > 1 {
        let to = |g| Tap::Change(View::Material(k, g));
        let chips = groups.iter().map(|(g, n)| chip(GROUPS[*g], n.to_string(), group == Some(*g), to((group != Some(*g)).then_some(*g))));
        s.grid(82.0, groups.len(), 52.0, chips.collect());
    }
    let mut shown: Vec<(usize, Need)> = all.into_iter().filter(|(i, _)| group.is_none_or(|g| c.blueprints[*i].group == GROUPS[g])).collect();
    shown.sort_by_key(|(i, _)| !marks[*i]);
    let cards = shown.into_iter().map(|(i, n)| Card { label: format!("{} · {}", n.text(), tr(c.blueprints[i].kind)), ..item(i, marks) });
    s.grid(146.0, 8, 88.0, cards.collect());
}

fn pool(s: &mut Sheet, gives: &[usize], marks: &[bool]) {
    let mut gives = gives.to_vec();
    gives.sort_by_key(|i| marks[*i]);
    s.grid(146.0, 8, 88.0, gives.into_iter().map(|i| item(i, marks)).collect());
}

/// The contract page below the tracked contract: what that one may give, and the others worth taking.
fn worthwhile(s: &mut Sheet, tracked: Option<&[usize]>, group: Option<usize>, marks: &[bool]) {
    if let Some(gives) = tracked {
        if gives.is_empty() {
            s.head(tr("No blueprints known for this contract").into());
        } else {
            s.head(format!("{} · {} {} {} {}", tr("One of these blueprints"), gives.iter().filter(|i| !marks[**i]).count(), tr("of"), gives.len(), tr("missing")));
            pool(s, gives, marks);
        }
    }
    let c = catalogue();
    let lacks = |x: &Contract, g: Option<usize>| x.offered && x.gives.iter().any(|i| !marks[*i] && g.is_none_or(|g| c.blueprints[*i].group == GROUPS[g]));
    s.head(tr("Contracts with blueprints you lack").into());
    let chips = std::iter::once((None, "All")).chain(GROUPS.iter().enumerate().map(|(g, n)| (Some(g), *n)));
    let chips: Vec<Card> = chips
        .map(|(g, name)| (g, name, c.contracts.iter().filter(|x| lacks(x, g)).count()))
        .filter(|x| x.2 > 0)
        .map(|(g, name, n)| chip(name, n.to_string(), g == group, Tap::Narrow(g)))
        .collect();
    s.grid(82.0, chips.len(), 52.0, chips);
    let mut list: Vec<usize> = (0..c.contracts.len()).filter(|k| lacks(&c.contracts[*k], group)).collect();
    // the key once for each: this page is built anew for every picture
    list.sort_by_cached_key(|k| std::cmp::Reverse(missing(&c.contracts[*k], marks)));
    s.grid(400.0, 3, 64.0, list.into_iter().map(|k| contract_card(k, marks)).collect());
}

impl Browse {
    /// At the start of the page, where the tracked contract shows.
    pub fn at_start(&self) -> bool {
        self.path.is_empty()
    }

    /// Keeps the scroll positions of the views apart.
    pub fn key(&self) -> impl std::hash::Hash + std::fmt::Debug + use<> {
        // a material narrowed to a group is the same view: the list it narrows is below the fold; so is a search, whatever is typed
        let view = self.path.last().cloned().map(|v| match v {
            View::Material(k, _) => View::Material(k, None),
            View::Search(_) => View::Search(String::new()),
            v => v,
        });
        (self.path.len(), view)
    }

    /// While the search is open (returned), what the keyboard typed goes into it. It is taken out, so nothing else counts it again.
    fn type_in(&mut self, ctx: &egui::Context) -> bool {
        const MOST: usize = 24;
        let Some(View::Search(text)) = self.path.last_mut() else { return false };
        ctx.input_mut(|i| {
            i.events.retain(|e| match e {
                egui::Event::Text(t) => {
                    text.extend(t.chars().filter(|c| !c.is_control()));
                    false
                }
                // a tablet's keyboard puts a suggestion in the place of what was typed
                // shortcut: a word still being composed (Android) shows only once it is done; take `Preedit` if that matters
                egui::Event::Ime(egui::ImeEvent::Commit(t)) => {
                    text.extend(t.chars().filter(|c| !c.is_control()));
                    false
                }
                egui::Event::Ime(egui::ImeEvent::DeleteSurrounding { before_chars, .. }) => {
                    for _ in 0..*before_chars {
                        text.pop();
                    }
                    false
                }
                egui::Event::Key { key: egui::Key::Backspace, pressed: true, .. } => {
                    text.pop();
                    false
                }
                egui::Event::Key { key: egui::Key::Delete, pressed: true, .. } => {
                    text.clear();
                    false
                }
                _ => true,
            })
        });
        if let Some((end, _)) = text.char_indices().nth(MOST) {
            text.truncate(end);
        }
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn sheet(&self, page: PageId, tracked: Option<&[usize]>, have: &Collection, way: &Way, w: f32, room: f32, gap: f32) -> Sheet {
        let marks = &have.marks();
        let mut s = Sheet { w, gap, y: 0.0, cards: Vec::new(), heads: Vec::new() };
        if !catalogue().note.is_empty() {
            s.head(tr(catalogue().note).into());
            return s;
        }
        match self.path.last() {
            Some(View::Group(f)) => wall(&mut s, f, marks),
            Some(View::Item(i)) => detail(&mut s, *i, marks, have),
            Some(View::Plan) => plan(&mut s, marks, have),
            Some(View::Materials) => materials(&mut s, have),
            Some(View::Material(k, group)) => material(&mut s, *k, *group, marks, have, way),
            Some(View::Search(text)) => found(&mut s, text, marks),
            Some(View::Contract(k)) => {
                let c = &catalogue().contracts[*k];
                s.row(56.0, vec![(1.0, back(tr("Contracts")))]);
                s.row(76.0, vec![(1.0, Card { label: terms(c, marks), value: c.title.into(), ..Default::default() })]);
                pool(&mut s, &c.gives, marks);
            }
            None if page == PageId::Mission => worthwhile(&mut s, tracked, self.group, marks),
            None => overview(&mut s, marks, have, room),
        }
        s
    }

    fn follow(&mut self, tap: Tap) -> Option<Change> {
        match tap {
            Tap::Open(v) => {
                // from a contract to a blueprint to a contract …: the way back need not be endless
                if self.path.len() > 20 {
                    self.path.remove(0);
                }
                self.path.push(v);
            }
            Tap::Change(v) => {
                self.path.pop();
                self.path.push(v);
            }
            Tap::Narrow(g) => self.group = g,
            Tap::Back => drop(self.path.pop()),
            Tap::Set(change) => return Some(change),
        }
        None
    }
}

impl App {
    /// Draws the page and follows a tap. Returns what it changed about a blueprint.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn browse(&self, ui: &mut Ui, nav: &mut Browse, page: PageId, th: &Theme, frame: Option<&Frame>, dim: bool, now: f64, room: f32) -> Option<Change> {
        let empty = Frame::default();
        let f = frame.unwrap_or(&empty);
        let c = catalogue();
        if !nav.of.replace(c).is_some_and(|old| std::ptr::eq(old, c)) {
            // another catalogue: the numbers mean other things there
            *nav = Browse { of: Some(c), ..Default::default() };
        }
        if page == PageId::Blueprints && nav.type_in(ui.ctx()) {
            self.typing.set(true);
        }
        let tracked = pages::contract(f).map(|t| c.gives(&t.contract_id, &t.title));
        let have = self.blueprints();
        let way = Way { order: self.order, here: here(f, c) };
        let s = nav.sheet(page, tracked.as_deref(), &have, &way, ui.available_width(), room, th.gap);
        let ctx = ui.ctx().clone();
        let data = Data::new(f, &ctx, &self.monitor, now, dim);
        let tap = self.sheet(ui, th, &data, s, nav.path.len())?;
        nav.follow(tap)
    }

    /// The places of a material for the SCAN page, or without one only their order. Returns what it changed.
    pub(super) fn places(&self, ui: &mut Ui, th: &Theme, data: &Data, here: Option<Here>, material: Option<&Material>) -> Option<Change> {
        let mut s = Sheet { w: ui.available_width(), gap: th.gap, y: 0.0, cards: Vec::new(), heads: Vec::new() };
        let way = Way { order: self.order, here };
        match material {
            Some(m) => places(&mut s, m, &way),
            None => ways(&mut s, &way),
        }
        if s.y == 0.0 {
            return None;
        }
        match self.sheet(ui, th, data, s, usize::MAX)? {
            Tap::Set(change) => Some(change),
            _ => None,
        }
    }

    /// Paints the cards and tells which one was tapped. `salt` keeps the views apart.
    fn sheet(&self, ui: &mut Ui, th: &Theme, data: &Data, s: Sheet, salt: usize) -> Option<Tap> {
        let (area, _) = ui.allocate_exact_size(vec2(s.w, (s.y - s.gap).max(0.0)), Sense::hover());
        let at = area.min.to_vec2();
        let ctx = ui.ctx().clone();
        let size = self.skin.type_size() + 2.0;
        for (y, text) in &s.heads {
            text_in(ui.painter(), pos2(area.left() + 4.0, y + at.y), egui::Align2::LEFT_CENTER, &th.word(text), size, s.w - 8.0, crate::paint::font, th.ink);
        }
        let mut tapped = None;
        for (k, (r, card)) in s.cards.into_iter().enumerate() {
            let r = r.translate(at);
            // hundreds of cards: only those in sight cost anything
            if !ui.clip_rect().intersects(r) {
                continue;
            }
            self.shown.borrow_mut().rows.push(r.top());
            let id = ui.scope_id().with(("card", salt, k));
            let resp = ui.interact(r, id, if card.tap.is_some() { Sense::click() } else { Sense::hover() });
            if resp.clicked() && self.deck.flick_at != data.now {
                tapped = card.tap.clone();
            }
            let field = matches!(card.tap, Some(Tap::Change(View::Search(_))));
            if field || matches!(card.tap, Some(Tap::Open(View::Search(_)))) {
                // iOS shows its keyboard only from within a touch, so it is asked for while the finger is still down
                let held = resp.clicked() || resp.is_pointer_button_down_on() && ctx.input(|i| i.pointer.could_any_button_be_click());
                if held {
                    self.keyboard.set(true);
                }
                // on the PC Windows' own touch keyboard stays away
                if cfg!(target_arch = "wasm32") && self.keyboard.get() && (field || held) {
                    let ime = egui::output::IMEOutput { purpose: egui::IMEPurpose::Normal, rect: r, cursor_rect: r, should_interrupt_composition: false };
                    ctx.output_mut(|o| o.ime = Some(ime));
                }
            }
            let mut t = TileView::card(r, id, card.label, card.value, card.on, card.tap.is_some());
            t.press = ctx.animate_bool_with_time(id.with("press"), resp.is_pointer_button_down_on(), 0.12);
            t.hovered = resp.hovered();
            t.icon = card.icon;
            t.level = card.level;
            match card.look {
                Face::Card => {}
                Face::Key => t.look = crate::tiles::Look::Button,
                Face::Switch => t.as_switch(),
                Face::Ring => t.as_ring(),
            }
            self.skin.tile(ui.painter(), &t, data, th);
        }
        tapped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHIELD: &str = "Larkspur Bulwark";

    /// The scroll area goes by the key: narrowed to a group, a material's list began at its top again.
    #[test]
    fn a_material_keeps_its_place_when_it_is_narrowed_to_a_group() {
        let key = |view| format!("{:?}", Browse { path: vec![View::Materials, view], ..Default::default() }.key());
        assert_eq!(key(View::Material(3, None)), key(View::Material(3, Some(1))));
        assert_ne!(key(View::Material(3, None)), key(View::Material(4, None)), "another material is another view");
    }

    #[test]
    fn every_view_leads_back() {
        let have = Collection::demo();
        let mut nav = Browse::default();
        let labels = |nav: &Browse| nav.sheet(PageId::Blueprints, None, &have, &Way::default(), 620.0, 640.0, 6.0).cards.into_iter().map(|c| c.1).collect::<Vec<_>>();
        let tap = |nav: &mut Browse, what: &str| {
            let card = labels(nav).into_iter().find(|c| c.label.contains(what) || c.value.contains(what)).unwrap_or_else(|| panic!("no {what}"));
            nav.follow(card.tap.unwrap())
        };
        assert_eq!(labels(&nav).len(), 1 + 1 + 3 + 2 + GROUPS.len());
        tap(&mut nav, "Components");
        tap(&mut nav, "Shield");
        let shields = labels(&nav).iter().filter(|c| c.label.starts_with("Shield S")).count();
        assert_eq!(shields, 5);
        tap(&mut nav, "S1");
        assert!(labels(&nav).iter().filter(|c| c.label.starts_with("Shield S")).all(|c| c.label.contains("S1")));
        tap(&mut nav, SHIELD);
        assert!(labels(&nav).iter().any(|c| c.label == "Spare part" && c.value == "58"));
        let shield = catalogue().find(SHIELD).unwrap();
        assert_eq!(tap(&mut nav, "I have it"), Some(Change::Own(shield, !have.marks()[shield])));
        tap(&mut nav, "Cargo delivery");
        assert!(labels(&nav).iter().any(|c| c.value == SHIELD));
        for left in [2, 1, 0] {
            nav.follow(Tap::Back);
            assert_eq!(nav.path.len(), left);
        }
    }

    #[test]
    fn the_plan_is_put_together_and_leads_to_the_places() {
        i18n::set_german(false);
        let mut have = Collection::default();
        let mut nav = Browse::default();
        let shield = catalogue().find(SHIELD).unwrap();
        nav.follow(Tap::Open(View::Item(shield)));
        let cards = |nav: &Browse, have: &Collection| nav.sheet(PageId::Blueprints, None, have, &Way::default(), 620.0, 640.0, 6.0).cards.into_iter().map(|c| c.1).collect::<Vec<_>>();
        let tap = |nav: &mut Browse, have: &mut Collection, what: &str| {
            let card = cards(nav, have).into_iter().find(|c| c.label == what || c.value == what).unwrap_or_else(|| panic!("no {what}"));
            if let Some(Change::Plan(i, n)) = nav.follow(card.tap.unwrap()) {
                have.set_planned(catalogue().blueprints[i].name, n);
            }
        };
        tap(&mut nav, &mut have, "Add to the crafting plan");
        tap(&mut nav, &mut have, "+");
        assert_eq!(have.planned(), [(shield, 2)]);
        tap(&mut nav, &mut have, "On the crafting plan");
        assert!(cards(&nav, &have).iter().any(|c| c.label == "Spare part" && c.value == "116"));
        tap(&mut nav, &mut have, "Quartz");
        let page = cards(&nav, &have);
        assert!(page.iter().any(|c| c.label == "For the plan" && c.value == "0.84 SCU"));
        assert!(page.iter().any(|c| c.label == "System A · 50 %" && c.value == "Moon 3"));
        tap(&mut nav, &mut have, "For the plan");
        (0..2).for_each(|_| tap(&mut nav, &mut have, "−"));
        assert!(have.planned().is_empty() && cards(&nav, &have).len() == 1);
    }

    #[test]
    fn the_search_finds_by_name_and_by_kind() {
        i18n::set_german(false);
        let have = Collection::demo();
        let mut nav = Browse::default();
        let values = |nav: &Browse| nav.sheet(PageId::Blueprints, None, &have, &Way::default(), 620.0, 640.0, 6.0).cards.into_iter().map(|c| c.1.value).collect::<Vec<_>>();
        let ctx = egui::Context::default();
        let key = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
        let press = |nav: &mut Browse, events: Vec<egui::Event>| {
            let mut open = false;
            let mut out = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| open = nav.type_in(ui.ctx()));
            out.textures_delta.clear();
            open
        };
        let text = |t: &str| vec![egui::Event::Text(t.into())];
        assert!(!press(&mut nav, text("x")), "nothing is typed while the field is closed");
        nav.follow(Tap::Open(View::Search(String::new())));
        assert!(press(&mut nav, text("BULW")));
        assert_eq!(values(&nav), ["", "BULW_", SHIELD]);
        // a tablet's keyboard takes back what was typed and puts its suggestion there
        press(&mut nav, vec![egui::Event::Ime(egui::ImeEvent::DeleteSurrounding { before_chars: 4, after_chars: 0 }), egui::Event::Ime(egui::ImeEvent::Commit("Bulwark".into()))]);
        assert_eq!(values(&nav), ["", "Bulwark_", SHIELD]);
        press(&mut nav, vec![key(egui::Key::Backspace), key(egui::Key::Delete)]);
        assert_eq!(values(&nav), ["", "_"]);
        // the kind and the size, as the cards tell them; a blueprint leads back to the list it was found in
        press(&mut nav, text("shield s1 "));
        let shields = values(&nav);
        assert!(shields.len() > 2 && shields.iter().any(|v| v == SHIELD));
        nav.follow(Tap::Open(View::Item(catalogue().find(SHIELD).unwrap())));
        assert!(!press(&mut nav, text("x")));
        nav.follow(Tap::Back);
        assert_eq!(values(&nav), shields);
        press(&mut nav, text(&"z".repeat(40)));
        assert_eq!(values(&nav)[1].chars().count(), 25, "no more than fits");
        nav.follow(Tap::Back);
        assert!(nav.at_start());
    }

    #[test]
    fn missing_only_hides_what_the_player_has() {
        let have = Collection::demo();
        let marks = have.marks();
        for g in 0..GROUPS.len() {
            let mut s = Sheet { w: 620.0, gap: 6.0, y: 0.0, cards: vec![], heads: vec![] };
            wall(&mut s, &Filter { group: g, missing: true, ..Default::default() }, &marks);
            assert!(s.cards.iter().all(|(_, c)| !matches!(c.tap, Some(Tap::Open(View::Item(i))) if marks[i])));
        }
    }

    #[test]
    fn days_and_times_read_well() {
        i18n::set_german(false);
        assert_eq!((day("2026-12-07"), day("")), ("7 Dec".into(), "by hand".into()));
        i18n::set_german(true);
        assert_eq!(day("2026-12-07"), "7.12.");
        i18n::set_german(false);
        assert_eq!((time(870), time(3600), time(95)), ("14 min 30 s".into(), "1 h".into(), "1 min 35 s".into()));
    }
}
