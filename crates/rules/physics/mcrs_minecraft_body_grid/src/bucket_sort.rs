use mcrs_minecraft_collision_query::GridRow;

pub(crate) fn bucket_sort(
    rows: &[GridRow],
    buckets: impl Iterator<Item = usize> + Clone,
    count: usize,
    sorted: &mut Vec<GridRow>,
    starts: &mut Vec<usize>,
) {
    starts.clear();
    starts.resize(count.saturating_add(1), 0);
    for bucket in buckets.clone() {
        if let Some(size) = starts.get_mut(bucket) {
            *size += 1;
        }
    }
    let mut total = 0;
    for start in &mut *starts {
        let size = *start;
        *start = total;
        total += size;
    }
    sorted.clear();
    sorted.extend_from_slice(rows);
    for (bucket, row) in buckets.zip(rows) {
        let Some(cursor) = starts.get_mut(bucket) else {
            continue;
        };
        if let Some(slot) = sorted.get_mut(*cursor) {
            *slot = *row;
        }
        *cursor += 1;
    }
    let mut previous = 0;
    for start in &mut *starts {
        previous = core::mem::replace(start, previous);
    }
}
