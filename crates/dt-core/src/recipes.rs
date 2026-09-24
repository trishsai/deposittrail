//! What goes into each item sold: units, and the recipes read as one graph from item to
//! ingredient. Quantities are millionths, worked in whole numbers.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::ApiResult;

const MICRO: i128 = 1_000_000;

/// The measure a unit belongs to and its size in the smallest part held: femtograms,
/// femtolitres or single items.
fn unit(name: &str) -> Option<(u8, i128)> {
    const G: i128 = 1_000_000_000_000_000;
    const FL_OZ: i128 = 29_573_529_562_500_000;
    Some(match name.trim().trim_end_matches('.').to_lowercase().as_str() {
        "mg" => (0, G / 1000),
        "g" | "gram" | "grams" => (0, G),
        "kg" => (0, 1000 * G),
        "oz" | "ounce" | "ounces" => (0, 28_349_523_125_000_000),
        "lb" | "lbs" | "pound" | "pounds" => (0, 453_592_370_000_000_000),
        "ml" => (1, G),
        "l" | "litre" | "litres" | "liter" | "liters" => (1, 1000 * G),
        "tsp" => (1, FL_OZ / 6),
        "tbsp" => (1, FL_OZ / 2),
        "fl oz" | "floz" => (1, FL_OZ),
        "cup" | "cups" => (1, 8 * FL_OZ),
        "pt" | "pint" | "pints" => (1, 16 * FL_OZ),
        "qt" | "quart" | "quarts" => (1, 32 * FL_OZ),
        "gal" | "gallon" | "gallons" => (1, 128 * FL_OZ),
        "each" | "ea" | "unit" | "units" | "pc" | "pcs" => (2, 1),
        "dozen" | "doz" => (2, 12),
        _ => return None,
    })
}

/// The sizes of one `from` and one `to`, when the first can be turned into the second.
pub fn factors(from: &str, to: &str) -> Option<(i128, i128)> {
    if from.trim().eq_ignore_ascii_case(to.trim()) {
        return Some((1, 1));
    }
    let (from, to) = (unit(from)?, unit(to)?);
    (from.0 == to.0).then_some((from.1, to.1))
}

pub fn convertible(from: &str, to: &str) -> bool {
    factors(from, to).is_some()
}

/// `value * times / over`, rounded to the nearest, or nothing on overflow.
pub fn scaled(value: i128, times: i128, over: i128) -> Option<i128> {
    let product = value.checked_mul(times)?;
    let half = over / 2;
    let rounded = if product < 0 { product.checked_sub(half) } else { product.checked_add(half) };
    rounded?.checked_div(over)
}

/// Millionths of `base` in one sold item when `quantity` of `from` makes `makes` of them.
pub fn per_item(quantity: i64, from: &str, base: &str, makes: i64) -> Option<i64> {
    let (from, to) = factors(from, base)?;
    let over = to.checked_mul(i128::from(makes))?;
    let value = scaled(i128::from(quantity).checked_mul(from)?, MICRO, over)?;
    i64::try_from(value).ok().filter(|v| *v > 0)
}

/// The unit a product is kept in: the product list's, else the latest count's.
pub fn base_unit(conn: &Connection, product: i64) -> ApiResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT COALESCE(p.base_unit, (SELECT s.unit FROM inventory_snapshots s
                 WHERE s.product_id = p.id AND s.unit IS NOT NULL
                 ORDER BY s.counted_on DESC, s.id DESC LIMIT 1))
             FROM products p WHERE p.id = ?1",
            params![product],
            |r| r.get(0),
        )
        .optional()?
        .flatten())
}

struct Edge {
    item: i64,
    ingredient: i64,
    quantity: i64,
    unit: String,
}

/// Every recipe line of a business.
pub struct Book {
    edges: Vec<Edge>,
    /// Ingredient to the lines that use it.
    used_by: HashMap<i64, Vec<usize>>,
    /// Item to the lines that make it.
    made_of: HashMap<i64, Vec<usize>>,
}

impl Book {
    pub fn load(conn: &Connection, business: i64) -> ApiResult<Self> {
        let edges: Vec<Edge> = conn
            .prepare_cached(
                "SELECT item_product_id, ingredient_product_id, quantity_micro, unit
                 FROM recipe_lines WHERE business_id = ?1 ORDER BY id",
            )?
            .query_map([business], |r| {
                Ok(Edge {
                    item: r.get(0)?,
                    ingredient: r.get(1)?,
                    quantity: r.get(2)?,
                    unit: r.get(3)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        let mut used_by: HashMap<i64, Vec<usize>> = HashMap::new();
        let mut made_of: HashMap<i64, Vec<usize>> = HashMap::new();
        for (i, e) in edges.iter().enumerate() {
            used_by.entry(e.ingredient).or_default().push(i);
            made_of.entry(e.item).or_default().push(i);
        }
        Ok(Self { edges, used_by, made_of })
    }

    /// Whether `item` is `ingredient`, or is made with it at any depth.
    pub fn uses(&self, item: i64, ingredient: i64) -> bool {
        let mut seen = HashSet::new();
        let mut waiting = vec![item];
        while let Some(at) = waiting.pop() {
            if at == ingredient {
                return true;
            }
            if seen.insert(at) {
                waiting.extend(
                    self.made_of.get(&at).into_iter().flatten().map(|&i| self.edges[i].ingredient),
                );
            }
        }
        false
    }

    /// The unit recipes count an ingredient in.
    pub fn unit_of(&self, ingredient: i64) -> Option<&str> {
        let first = *self.used_by.get(&ingredient)?.first()?;
        Some(&self.edges[first].unit)
    }

    /// Whether the product goes into anything.
    pub fn is_ingredient(&self, product: i64) -> bool {
        self.used_by.contains_key(&product)
    }

    /// Every item made with the ingredient, at any depth.
    fn made_with(&self, ingredient: i64) -> BTreeSet<i64> {
        let mut out = BTreeSet::new();
        let mut waiting = vec![ingredient];
        while let Some(at) = waiting.pop() {
            for &i in self.used_by.get(&at).into_iter().flatten() {
                if out.insert(self.edges[i].item) {
                    waiting.push(self.edges[i].item);
                }
            }
        }
        out
    }

    /// One line's quantity in the unit its ingredient is counted in.
    fn quantity(&self, edge: &Edge) -> Option<i128> {
        let (from, to) = factors(&edge.unit, self.unit_of(edge.ingredient)?)?;
        scaled(i128::from(edge.quantity), from, to)
    }

    /// How much of the ingredient is in one of each item made with it, in millionths of
    /// [`Self::unit_of`]. An amount too large to hold is left out.
    pub fn per_item(&self, ingredient: i64) -> BTreeMap<i64, i64> {
        let mut known = HashMap::new();
        let mut out = BTreeMap::new();
        for item in self.made_with(ingredient) {
            if let Some(q) = self.inside(item, ingredient, &mut known, &mut HashSet::new())
                && let Some(q) = scaled(q, 1, MICRO).and_then(|q| i64::try_from(q).ok())
            {
                out.insert(item, q);
            }
        }
        out
    }

    /// Millionths of millionths of the ingredient in one `item`.
    fn inside(
        &self,
        item: i64,
        ingredient: i64,
        known: &mut HashMap<i64, Option<i128>>,
        path: &mut HashSet<i64>,
    ) -> Option<i128> {
        if item == ingredient {
            return Some(MICRO * MICRO);
        }
        if let Some(q) = known.get(&item) {
            return *q;
        }
        if !path.insert(item) {
            return None;
        }
        let mut total = Some(0_i128);
        for &i in self.made_of.get(&item).into_iter().flatten() {
            let edge = &self.edges[i];
            total = self
                .inside(edge.ingredient, ingredient, known, path)
                .zip(self.quantity(edge))
                .and_then(|(inner, q)| scaled(inner, q, MICRO))
                .zip(total)
                .and_then(|(part, sum)| sum.checked_add(part));
        }
        path.remove(&item);
        known.insert(item, total);
        total
    }

    /// Millionths of millionths of the product used by what was sold: its own sales, and the
    /// sales of everything made with it. `sold` is millionths of each product sold. Nothing on
    /// overflow.
    pub fn demand(
        &self,
        product: i64,
        sold: &HashMap<i64, i64>,
        known: &mut HashMap<i64, Option<i128>>,
    ) -> Option<i128> {
        self.demand_from(product, sold, known, &mut HashSet::new())
    }

    fn demand_from(
        &self,
        product: i64,
        sold: &HashMap<i64, i64>,
        known: &mut HashMap<i64, Option<i128>>,
        path: &mut HashSet<i64>,
    ) -> Option<i128> {
        if let Some(d) = known.get(&product) {
            return *d;
        }
        // A loop is refused on import; this only keeps the walk finite.
        if !path.insert(product) {
            return None;
        }
        let mut total = i128::from(sold.get(&product).copied().unwrap_or(0)).checked_mul(MICRO);
        for &i in self.used_by.get(&product).into_iter().flatten() {
            let edge = &self.edges[i];
            total = self
                .demand_from(edge.item, sold, known, path)
                .zip(self.quantity(edge))
                .and_then(|(of_item, q)| scaled(of_item, q, MICRO))
                .zip(total)
                .and_then(|(part, sum)| sum.checked_add(part));
        }
        path.remove(&product);
        known.insert(product, total);
        total
    }
}
