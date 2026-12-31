use mcrs_minecraft_nbt::{Budget, MAX_DEPTH};

const SIZE: [u8; 16] = [0, 1, 2, 4, 8, 4, 8, 1, 0, 0, 0, 4, 8, 0, 0, 0];

#[derive(Clone, Copy)]
pub(crate) struct Left {
    pub(crate) bytes: i64,
    pub(crate) tags: i64,
}

impl Left {
    #[inline(always)]
    pub(crate) fn of(budget: Budget) -> Self {
        let left = |amount| i64::try_from(amount).unwrap_or(i64::MAX);
        Self {
            bytes: left(budget.bytes),
            tags: left(budget.tags),
        }
    }

    #[inline(always)]
    pub(crate) fn over(&self) -> bool {
        (self.bytes | self.tags) < 0
    }
}

#[inline(always)]
pub(crate) fn size(id: u8) -> usize {
    match SIZE.get(usize::from(id & 15)) {
        Some(&size) => size.into(),
        None => 0,
    }
}

#[inline(always)]
fn short(input: &[u8]) -> Option<usize> {
    Some(u16::from_be_bytes(*input.first_chunk()?) as usize)
}

#[inline(always)]
fn long(input: &[u8]) -> Option<usize> {
    Some(u32::from_be_bytes(*input.first_chunk()?) as usize)
}

#[inline(always)]
pub(crate) fn value<'a, const C: bool>(
    input: &'a [u8],
    id: u8,
    level: u32,
    left: &mut Left,
) -> Option<&'a [u8]> {
    match id {
        1..=6 => {
            if C {
                left.bytes -= size(id) as i64;
            }
            input.get(size(id)..)
        }
        8 => {
            let length = short(input)?;
            if C {
                left.bytes -= 2 * length as i64;
            }
            input.get(2 + length..)
        }
        7 | 11 | 12 => {
            let length = long(input)? * size(id);
            if C {
                left.bytes -= length as i64;
            }
            input.get(4 + length..)
        }
        9 => list::<C>(input, level, left),
        10 => compound::<C>(input, level, left),
        _ => None,
    }
}

#[inline(never)]
pub(crate) fn compound<'a, const C: bool>(
    mut input: &'a [u8],
    level: u32,
    left: &mut Left,
) -> Option<&'a [u8]> {
    let mut level = level + 1;
    let floor = level;
    if level > MAX_DEPTH {
        return None;
    }
    loop {
        let Some(&[id, high, low]) = input.first_chunk::<3>() else {
            let (&id, rest) = input.split_first()?;
            if id != 0 {
                return None;
            }
            if C {
                left.bytes -= 1;
            }
            if level == floor {
                return Some(rest);
            }
            level -= 1;
            input = rest;
            continue;
        };
        if C {
            left.bytes -= 1;
        }
        if id == 0 {
            input = input.get(1..)?;
            if level == floor {
                return Some(input);
            }
            level -= 1;
            continue;
        }
        let key = usize::from(u16::from_be_bytes([high, low]));
        if C {
            left.bytes -= 2 * key as i64;
            left.tags -= 1;
        }
        if id <= 6 {
            if C {
                left.bytes -= size(id) as i64;
            }
            input = input.get(3 + key + size(id)..)?;
            continue;
        }
        let rest = input.get(3 + key..)?;
        input = match id {
            10 => {
                level += 1;
                if level > MAX_DEPTH {
                    return None;
                }
                rest
            }
            9 => list::<C>(rest, level, left)?,
            _ => value::<C>(rest, id, level, left)?,
        };
    }
}

#[inline(always)]
pub(crate) fn list<'a, const C: bool>(
    input: &'a [u8],
    level: u32,
    left: &mut Left,
) -> Option<&'a [u8]> {
    let (&[element, a, b, c, d], mut rest) = input.split_first_chunk::<5>()?;
    let count = u32::from_be_bytes([a, b, c, d]) as usize;
    if level >= MAX_DEPTH {
        return None;
    }
    if C {
        left.bytes -= 5 + 4 * count as i64;
        left.tags -= count as i64;
    }
    if count == 0 {
        return Some(rest);
    }
    if element == 8 {
        for _ in 0..count {
            let length = short(rest)?;
            if C {
                left.bytes -= 2 * length as i64;
            }
            rest = rest.get(2 + length..)?;
        }
        return Some(rest);
    }
    if matches!(element, 1..=6) {
        let length = count * size(element);
        if C {
            left.bytes -= length as i64;
        }
        return rest.get(length..);
    }
    nested::<C>(rest, element, count, level + 1, left)
}

#[inline(never)]
fn nested<'a, const C: bool>(
    mut rest: &'a [u8],
    element: u8,
    count: usize,
    level: u32,
    left: &mut Left,
) -> Option<&'a [u8]> {
    if element == 0 || element > 12 || count > rest.len() {
        return None;
    }
    for _ in 0..count {
        rest = match element {
            10 => compound::<C>(rest, level, left)?,
            9 => list::<C>(rest, level, left)?,
            _ => value::<C>(rest, element, level, left)?,
        };
    }
    Some(rest)
}
