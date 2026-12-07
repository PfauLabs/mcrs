use mcrs_minecraft_nbt::nbt_tag::NbtTag;

#[derive(Clone, Debug)]
pub enum Bound {
    Int(i32),
    Double(f64),
}

#[derive(Clone, Debug)]
pub enum V {
    Unit,
    Bool(bool),
    Byte(i8),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Str(String),
    Id(i32),
    Text(NbtTag),
    Nbt(NbtTag),
    Pos([i32; 3]),
    Bounds(Option<Bound>, Option<Bound>),
    Opt(Option<Box<V>>),
    List(Vec<V>),
    Set(Vec<V>),
    Record(Vec<V>),
    Map(Vec<(V, V)>),
    Keyed(Vec<(bool, i32, V)>),
    Ref(i32),
    Inline(Box<V>),
    Tag(String),
    Ids(Vec<i32>),
    Case(usize, Box<V>),
    Stack {
        item: i32,
        count: i32,
        set: Vec<(i32, V)>,
        removed: Vec<i32>,
    },
    Typed(i32, NbtTag),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Order {
    Kept,
    MapsFree,
    Ignored,
}

pub fn same(left: &V, right: &V) -> bool {
    equal(left, right, Order::Ignored)
}

pub fn same_in_order(left: &V, right: &V) -> bool {
    equal(left, right, Order::Kept)
}

pub fn same_maps_free(left: &V, right: &V) -> bool {
    equal(left, right, Order::MapsFree)
}

fn equal(left: &V, right: &V, order: Order) -> bool {
    use V::*;
    let same = |a: &V, b: &V| equal(a, b, order);
    match (left, right) {
        (Unit, Unit) => true,
        (Bool(a), Bool(b)) => a == b,
        (Byte(a), Byte(b)) => a == b,
        (Int(a), Int(b)) | (Id(a), Id(b)) | (Ref(a), Ref(b)) => a == b,
        (Long(a), Long(b)) => a == b,
        (Float(a), Float(b)) => a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan()),
        (Double(a), Double(b)) => a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan()),
        (Str(a), Str(b)) | (Tag(a), Tag(b)) => a == b,
        (Text(a), Text(b)) => nbt_eq(a, b),
        (Nbt(a), Nbt(b)) => nbt_eq(a, b),
        (Typed(a, x), Typed(b, y)) => a == b && nbt_eq(x, y),
        (Pos(a), Pos(b)) => a == b,
        (Bounds(a, b), Bounds(c, d)) => {
            bound_eq(a.as_ref(), c.as_ref()) && bound_eq(b.as_ref(), d.as_ref())
        }
        (Opt(a), Opt(b)) => match (a, b) {
            (Some(a), Some(b)) => same(a, b),
            (None, None) => true,
            _ => false,
        },
        (List(a), List(b)) | (Record(a), Record(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same(x, y))
        }
        (Ids(a), Ids(b)) => a == b,
        (Set(a), Set(b)) => in_order(set_order(order), a, b, |x, y| same(x, y)),
        (Map(a), Map(b)) => in_order(order, a, b, |(k, v), (l, w)| same(k, l) && same(v, w)),
        (Keyed(a), Keyed(b)) => in_order(order, a, b, |(p, k, v), (q, l, w)| {
            p == q && k == l && same(v, w)
        }),
        (Inline(a), Inline(b)) => same(a, b),
        (Case(i, a), Case(j, b)) => i == j && same(a, b),
        (
            Stack {
                item,
                count,
                set,
                removed,
            },
            Stack {
                item: other_item,
                count: other_count,
                set: other_set,
                removed: other_removed,
            },
        ) => {
            item == other_item
                && count == other_count
                && in_order(order, set, other_set, |(t, v), (u, w)| t == u && same(v, w))
                && in_order(order, removed, other_removed, |a, b| a == b)
        }
        _ => false,
    }
}

fn bound_eq(left: Option<&Bound>, right: Option<&Bound>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(Bound::Int(a)), Some(Bound::Int(b))) => a == b,
        (Some(Bound::Double(a)), Some(Bound::Double(b))) => a.to_bits() == b.to_bits(),
        _ => false,
    }
}

fn set_order(order: Order) -> Order {
    match order {
        Order::MapsFree => Order::Kept,
        other => other,
    }
}

fn in_order<T>(order: Order, left: &[T], right: &[T], eq: impl Fn(&T, &T) -> bool) -> bool {
    match order {
        Order::Kept => left.len() == right.len() && left.iter().zip(right).all(|(x, y)| eq(x, y)),
        Order::MapsFree | Order::Ignored => unordered(left, right, eq),
    }
}

pub fn unordered<T>(left: &[T], right: &[T], eq: impl Fn(&T, &T) -> bool) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut used = vec![false; right.len()];
    left.iter().all(|x| {
        let found = right
            .iter()
            .enumerate()
            .find(|(index, y)| !used[*index] && eq(x, y));
        match found {
            Some((index, _)) => {
                used[index] = true;
                true
            }
            None => false,
        }
    })
}

pub fn nbt_eq(left: &NbtTag, right: &NbtTag) -> bool {
    match (left, right) {
        (NbtTag::Compound(a), NbtTag::Compound(b)) => {
            unordered(&a.child_tags, &b.child_tags, |(k, v), (l, w)| {
                k == l && nbt_eq(v, w)
            })
        }
        (NbtTag::List(a), NbtTag::List(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| nbt_eq(x, y))
        }
        (NbtTag::Float(a), NbtTag::Float(b)) => {
            a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
        }
        (NbtTag::Double(a), NbtTag::Double(b)) => {
            a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
        }
        _ => left == right,
    }
}
