use super::*;

const STREET: &str = "minecraft:street";

fn inner_street_end(c: &mut Canvas, v: Village, [x, z]: [i32; 2], side: Direction) {
    let orientation = format!("{}_up", side.name());
    c.socket_facing([x, 1, z], &orientation, STREET, &v.pool("streets"), NOTHING);
}

kit! {
    K;
    dry_farmland: block("minecraft:farmland[moisture=0]"),
}

pub fn dry_farmland() -> &'static Cell {
    &K.dry_farmland
}

fn melon_stem(age: i32) -> Cell {
    block(&format!("minecraft:melon_stem[age={age}]"))
}

pub fn field(c: &mut Canvas, runs: &[[i32; 3]]) {
    c.runs(&S.farmland, 0, runs);
    c.runs(&wheat(0), 1, runs);
}

pub fn corner_01_of(c: &mut Canvas, v: Village) {
    street(c, v, &[[7, 0], [0, 8]]);
    path(c, Z, 7, [0, 6]);
    c.rows(&S.path, 0, 7, &[[0, 8], [0, 7], [0, 2]]);
    houses(c, v, South, 8, [5, 5]);
    houses(c, v, East, 8, [6, 6]);
    decorations(c, v, GRASS, &[[10, 3], [3, 4], [13, 9], [8, 12], [3, 13]]);
}

pub fn corner_03_of(c: &mut Canvas, v: Village) {
    street(c, v, &[[3, 1], [1, 3]]);
    c.rows(&S.path, 0, 0, &[[2, 3], [1, 3], [0, 3], [0, 2]]);
}

pub fn crossroad_02_of(c: &mut Canvas, v: Village) {
    street(c, v, &[[4, 0], [0, 5], [6, 5], [4, 9]]);
    c.scatter(&S.air, 1, &[[0, 1], [1, 2], [5, 3], [2, 6]]);
    c.rows(
        &S.path,
        0,
        0,
        &[[3, 5], [3, 5], [3, 4], [3, 4], [0, 6], [0, 6]],
    );
    c.runs(&S.path, 0, &[[0, 1, 6], [4, 6, 6], [4, 5, 7]]);
    path(c, Z, 4, [8, 9]);
    decorations(c, v, GRASS, &[[1, 2], [3, 6]]);
}

pub fn crossroad_03_of(c: &mut Canvas, v: Village) {
    street(c, v, &[[2, 0], [0, 8], [15, 8], [11, 15]]);
    c.scatter(&S.air, 1, &[[4, 0], [0, 1], [1, 1], [4, 1], [1, 5]]);
    path(c, Z, 2, [0, 6]);
    path(c, X, 8, [0, 15]);
    path(c, Z, 11, [10, 15]);
    houses(c, v, North, 7, [10, 11]);
    decorations(c, v, GRASS, &[[2, 4], [8, 11], [3, 13]]);
}

pub fn crossroad_05_of(c: &mut Canvas, v: Village) {
    village_plains_streets::crossroad_05_of(c, v);
    c.place(&S.air, 0, 1, 0);
}

pub fn crossroad_06_of(c: &mut Canvas, v: Village) {
    village_plains_streets::crossroad_05_of(c, v);
    decorations(c, v, GRASS, &[[2, 2]]);
}

pub fn crossroad_07_of(c: &mut Canvas, v: Village) {
    let path = [
        12, 12, 0, 14, 14, 0, 11, 13, 1, 11, 12, 2, 11, 12, 3, 10, 11, 4, 10, 11, 5, 9, 14, 6, 9,
        13, 7, 9, 10, 8, 14, 14, 8, 9, 10, 9, 9, 10, 10, 8, 10, 11, 8, 9, 12, 7, 9, 13,
    ];
    let farmland = [
        10, 10, 1, 14, 14, 1, 9, 10, 2, 14, 14, 2, 9, 9, 3, 13, 14, 3, 9, 9, 4, 13, 14, 4, 12, 12,
        5, 14, 14, 5, 11, 11, 8, 13, 13, 8, 11, 12, 9, 14, 14, 9, 11, 14, 10, 12, 13, 11, 10, 12,
        12,
    ];
    let open = [
        13, 2, 8, 3, 10, 3, 8, 4, 12, 4, 7, 5, 8, 5, 9, 5, 13, 5, 7, 6, 12, 6, 13, 6, 7, 7, 8, 7,
        11, 7, 12, 7, 13, 7, 6, 8, 7, 8, 8, 8, 14, 8, 6, 9, 13, 9, 6, 10, 7, 10, 10, 10, 6, 11, 9,
        11, 10, 11, 11, 11, 7, 12, 9, 12, 6, 13, 9, 13,
    ];
    street(c, v, &[[13, 0], [14, 7], [8, 13]]);
    c.scatter(&S.air, 1, open.as_chunks().0);
    c.runs(&S.path, 0, path.as_chunks().0);
    c.each(&S.dirt, &[[13, 0, 0], [14, 0, 7]]);
    field(c, farmland.as_chunks().0);
    c.fill(&K.dry_farmland, 9, 0, 2..=4);
    c.scatter(&S.water, 0, &[[13, 2], [10, 3], [13, 5], [12, 8], [11, 11]]);
    c.scatter(&wheat(1), 1, &[[10, 1], [14, 2], [11, 8], [13, 8], [14, 9]]);
    c.scatter(&wheat(1), 1, &[[12, 11], [12, 12]]);
    c.scatter(
        &wheat(2),
        1,
        &[[14, 1], [14, 4], [12, 10], [13, 10], [11, 12]],
    );
    c.scatter(&melon_stem(0), 1, &[[9, 4], [12, 5]]);
    c.place(&melon_stem(1), 13, 1, 4);
    c.scatter(&melon_stem(2), 1, &[[10, 2], [11, 10]]);
    inner_street_end(c, v, [7, 13], West);
    houses(c, v, West, 9, [6, 6]);
    decorations(c, v, PATH, &[[7, 12]]);
    decorations(c, v, NOTHING, &[[12, 4], [13, 9]]);
}

pub fn split_01_of(c: &mut Canvas, v: Village) {
    street(c, v, &[[4, 0], [7, 3]]);
    inner_street_end(c, v, [1, 4], West);
    c.rows(
        &S.path,
        0,
        0,
        &[[3, 5], [3, 6], [2, 7], [1, 3], [1, 2], [1, 1]],
    );
    c.runs(&S.path, 0, &[[6, 7, 3], [7, 7, 4]]);
    decorations(c, v, GRASS, &[[4, 4]]);
}

pub fn split_02_of(c: &mut Canvas, v: Village) {
    street(c, v, &[[9, 0], [13, 4], [10, 8]]);
    c.rows(&S.path, 0, 0, &[[8, 10], [8, 10], [8, 9], [8, 9], [8, 10]]);
    c.rows(&S.path, 0, 5, &[[8, 13], [9, 12], [9, 11], [9, 11]]);
    c.runs(&S.path, 0, &[[13, 13, 3], [12, 13, 4]]);
    houses(c, v, West, 8, [4, 4]);
}

fn straight(c: &mut Canvas, v: Village, length: i32, sockets: &[[i32; 2]]) {
    street(c, v, &[[1, 0], [1, length - 1]]);
    path(c, Z, 1, [0, length - 1]);
    for range in sockets {
        houses(c, v, East, 2, *range);
    }
}

pub fn straight_02_of(c: &mut Canvas, v: Village) {
    straight(c, v, 16, &[[2, 4], [8, 11]]);
    c.scatter(&S.air, 1, &[[3, 4], [4, 12]]);
}

pub fn straight_04_of(c: &mut Canvas, v: Village) {
    straight(c, v, 9, &[[4, 4]]);
    c.place(&S.air, 2, 1, 3);
}

pub fn straight_05_of(c: &mut Canvas, v: Village) {
    straight(c, v, 17, &[[7, 10]]);
    c.solid(&S.air, [7, 1, 0], [19, 1, 16]);
}

pub fn straight_06_of(c: &mut Canvas, v: Village) {
    let path = [
        6, 8, 0, 5, 7, 1, 5, 6, 2, 5, 6, 3, 4, 5, 4, 4, 5, 5, 3, 5, 6, 3, 4, 7, 3, 4, 8, 2, 4, 9,
        1, 3, 10, 1, 2, 11, 0, 0, 12, 2, 2, 12, 0, 2, 13,
    ];
    let farmland = [
        4, 4, 1, 8, 8, 1, 3, 4, 2, 8, 8, 2, 2, 2, 3, 4, 4, 3, 8, 8, 3, 2, 3, 4, 7, 8, 4, 1, 3, 5,
        6, 6, 5, 8, 8, 5, 1, 1, 6, 6, 7, 6, 1, 2, 7, 5, 7, 7, 0, 2, 8, 5, 5, 8, 7, 8, 8, 0, 0, 9,
        5, 8, 9, 0, 0, 10, 4, 8, 10, 0, 0, 11, 3, 4, 11, 6, 7, 11, 3, 6, 12,
    ];
    let older = [
        4, 1, 8, 2, 4, 3, 6, 6, 7, 7, 1, 8, 2, 8, 5, 8, 7, 8, 8, 8, 0, 9, 8, 9, 3, 12,
    ];
    let melons = [3, 2, 7, 4, 1, 5, 2, 5, 6, 5, 7, 6, 4, 10, 3, 11];
    let ponds = [[7, 2], [3, 3], [7, 5], [2, 6], [6, 8], [1, 9], [5, 11]];
    street(c, v, &[[7, 0], [1, 13]]);
    c.runs(&S.path, 0, path.as_chunks().0);
    field(c, farmland.as_chunks().0);
    c.scatter(&S.water, 0, &ponds);
    c.place(&S.grass, 7, 0, 3);
    c.scatter(&wheat(1), 1, older.as_chunks().0);
    c.scatter(&wheat(2), 1, &[[6, 10], [5, 12]]);
    c.scatter(&melon_stem(0), 1, melons.as_chunks().0);
    c.scatter(&melon_stem(1), 1, &[[3, 5], [5, 10]]);
    c.scatter(&melon_stem(2), 1, &[[4, 2], [4, 11]]);
    c.scatter(
        &S.air,
        1,
        &[[7, 2], [3, 3], [7, 3], [6, 4], [7, 5], [5, 11], [2, 13]],
    );
    decorations(c, v, NOTHING, &[[6, 4], [1, 12]]);
}

pub fn straight_08_of(c: &mut Canvas, v: Village) {
    straight(c, v, 16, &[]);
    field(c, &[[7, 7, 0], [6, 8, 1], [6, 6, 2], [8, 8, 2], [7, 8, 3]]);
    c.scatter(&K.dry_farmland, 0, &[[7, 0], [7, 1], [8, 2]]);
    c.place(&S.water, 7, 0, 2);
    c.place(&wheat(1), 7, 1, 3);
    decorations(c, v, GRASS, &[[6, 4], [5, 6], [5, 13]]);
}

pub fn straight_09_of(c: &mut Canvas, v: Village) {
    let path = [
        8, 10, 8, 10, 9, 11, 10, 11, 10, 11, 8, 11, 10, 11, 10, 11, 10, 11, 10, 11, 10, 12, 11, 13,
        12, 13, 12, 13, 11, 13, 11, 13,
    ];
    street(c, v, &[[9, 0], [12, 15]]);
    c.scatter(&S.air, 1, &[[10, 9], [11, 14]]);
    c.rows(&S.path, 0, 0, path.as_chunks().0);
    houses(c, v, West, 8, [5, 5]);
    houses(c, v, East, 11, [5, 5]);
    houses(c, v, West, 10, [10, 10]);
    houses(c, v, East, 13, [11, 11]);
    decorations(c, v, GRASS, &[[9, 3], [11, 13]]);
}

pub fn straight_10_of(c: &mut Canvas, v: Village) {
    street(c, v, &[[4, 0], [1, 10]]);
    c.rows(
        &S.path,
        0,
        0,
        &[[3, 5], [3, 5], [2, 4], [2, 3], [2, 3], [2, 3]],
    );
    c.rows(&S.path, 0, 6, &[[1, 3], [1, 2], [1, 2], [0, 2], [0, 2]]);
    c.each(&S.dirt, &[[4, 0, 0], [1, 0, 10]]);
}

pub fn straight_11_of(c: &mut Canvas, v: Village) {
    let path = [
        0, 2, 0, 2, 0, 2, 1, 2, 1, 2, 1, 2, 0, 2, 0, 1, 0, 1, 0, 1, 0, 1, 0, 2, 1, 2, 1, 2, 1, 2,
        0, 2, 0, 2,
    ];
    let farmland = [
        9, 9, 0, 13, 13, 0, 4, 5, 1, 8, 11, 1, 13, 15, 1, 3, 4, 2, 6, 12, 2, 14, 16, 2, 3, 7, 3, 9,
        16, 3, 3, 13, 4, 15, 16, 4, 3, 3, 5, 5, 6, 5, 8, 10, 5, 12, 15, 5, 3, 8, 6, 13, 14, 6, 2,
        6, 7, 14, 14, 7, 3, 4, 8, 2, 2, 9, 2, 2, 10,
    ];
    let melons = [
        10, 1, 11, 1, 15, 1, 10, 2, 7, 4, 6, 5, 8, 5, 6, 6, 7, 6, 8, 6, 5, 7, 6, 7,
    ];
    let ponds = [[5, 2], [13, 2], [8, 3], [14, 4], [4, 5], [7, 5], [2, 8]];
    street(c, v, &[[1, 0], [1, 16]]);
    c.rows(&S.path, 0, 0, path.as_chunks().0);
    field(c, farmland.as_chunks().0);
    c.runs(
        &K.dry_farmland,
        0,
        &[[13, 15, 1], [14, 14, 2], [13, 13, 3], [16, 16, 4]],
    );
    c.scatter(&S.water, 0, &ponds);
    c.scatter(
        &wheat(1),
        1,
        &[[6, 3], [10, 3], [6, 4], [13, 5], [4, 6], [4, 7], [2, 10]],
    );
    c.scatter(&melon_stem(0), 1, melons.as_chunks().0);
    c.scatter(&melon_stem(1), 1, &[[15, 2], [5, 6]]);
    c.void([3, 1, 6], [3, 1, 7]);
    houses(c, v, East, 2, [12, 12]);
}

pub fn turn_01_of(c: &mut Canvas, v: Village) {
    street(c, v, &[[6, 0], [9, 10]]);
    c.solid(&S.air, [14, 1, 0], [18, 1, 10]);
    c.fill(&S.air, 9, 1, [7, 8]);
    c.rows(&S.path, 0, 0, &[[5, 7], [6, 8], [7, 9]]);
    path(c, Z, 9, [3, 10]);
    c.each(&S.dirt, &[[6, 0, 0], [10, 0, 5], [8, 0, 6], [9, 0, 10]]);
    houses(c, v, East, 10, [4, 5]);
    houses(c, v, West, 8, [6, 6]);
}

pub fn terminator_05_of(c: &mut Canvas, v: Village) {
    let open = [
        3, 4, 4, 4, 15, 4, 13, 5, 3, 6, 4, 6, 2, 7, 5, 7, 6, 7, 4, 8, 5, 8, 4, 9, 5, 9, 5, 11,
    ];
    let streets = if v.zombie {
        v.pool("streets")
    } else {
        EMPTY.to_owned()
    };
    c.jigsaw_layer(1);
    c.scatter(&S.air, 1, open.as_chunks().0);
    c.runs(&S.path, 0, &[[0, 1, 7], [1, 1, 8], [0, 0, 9]]);
    c.fill(&S.dirt, [0, 2], 0, 8);
    c.socket([0, 1, 8], STREET, &streets, NOTHING);
    houses(c, v, East, 2, [8, 8]);
    decorations(c, v, NOTHING, &[[1, 2], [1, 12], [1, 14]]);
}
