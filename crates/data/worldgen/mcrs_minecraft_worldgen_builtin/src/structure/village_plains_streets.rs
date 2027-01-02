use super::*;

fn path_fan(c: &mut Canvas) {
    for z in 0..3 {
        c.solid(&S.path, [2 - z, 0, z], [3, 0, z]);
    }
}

pub(super) fn bend_west(c: &mut Canvas, v: Village, east: i32, run: [i32; 2]) {
    path(c, Z, east - 1, run);
    for step in 0..3 {
        c.solid(&S.path, [0, 0, 7 + step], [east - step, 0, 7 + step]);
    }
    houses(c, v, East, east, [6, 6]);
}

pub(super) fn corner_01_of(c: &mut Canvas, v: Village) {
    street(c, v, &[[7, 0], [0, 8]]);
    bend_west(c, v, 8, [0, 7]);
    decorations(c, v, GRASS, &[[10, 3], [3, 4], [13, 9], [8, 12], [3, 13]]);
}

pub(super) fn corner_02_of(c: &mut Canvas, v: Village) {
    street(c, v, &[[1, 0], [15, 14]]);
    c.place(&S.air, 9, 1, 13);
    path(c, Z, 1, [0, 12]);
    c.solid(&S.path, [1, 0, 13], [15, 0, 14]);
    c.solid(&S.path, [3, 0, 15], [15, 0, 15]);
    c.place(&S.path, 9, 0, 12);
    houses(c, v, North, 12, [9, 9]);
}

pub(super) fn corner_03_of(c: &mut Canvas, v: Village) {
    street(c, v, &[[3, 1], [1, 3]]);
    path_fan(c);
    c.solid(&S.path, [0, 0, 3], [2, 0, 3]);
}

pub(super) fn crossroad_01_of(c: &mut Canvas, v: Village) {
    street(c, v, &[[8, 0], [15, 8], [8, 15]]);
    c.each(&S.air, &[[6, 1, 6], [8, 1, 12]]);
    path(c, Z, 8, [0, 15]);
    path(c, X, 8, [7, 15]);
    houses(c, v, West, 7, [3, 7]);
    houses(c, v, West, 7, [11, 12]);
    houses(c, v, East, 9, [3, 4]);
    decorations(c, v, DIRT, &[[13, 12]]);
}

pub(super) fn crossroad_02_of(c: &mut Canvas, v: Village) {
    street(c, v, &[[8, 0], [0, 8], [15, 8], [8, 15]]);
    path(c, Z, 8, [0, 15]);
    path(c, X, 8, [0, 15]);
    decorations(c, v, GRASS, &[[5, 1], [14, 2], [3, 5], [11, 5], [13, 12]]);
}

pub(super) fn crossroad_03_of(c: &mut Canvas, v: Village) {
    street(c, v, &[[4, 0], [0, 8], [15, 8], [11, 15]]);
    path(c, Z, 4, [0, 6]);
    path(c, X, 8, [0, 15]);
    path(c, Z, 11, [10, 15]);
    houses(c, v, North, 7, [11, 11]);
    decorations(c, v, GRASS, &[[8, 11], [3, 13]]);
}

pub(super) fn crossroad_04_of(c: &mut Canvas, v: Village) {
    street(c, v, &[[2, 0], [0, 2], [2, 4]]);
    path(c, Z, 2, [0, 4]);
    c.solid(&S.path, [0, 0, 1], [0, 0, 3]);
}

pub(super) fn crossroad_05_of(c: &mut Canvas, v: Village) {
    street(c, v, &[[2, 0], [0, 2], [4, 2], [2, 4]]);
    path(c, Z, 2, [0, 4]);
    path(c, X, 2, [0, 4]);
}

pub(super) fn crossroad_06_of(c: &mut Canvas, v: Village) {
    crossroad_05_of(c, v);
    decorations(c, v, GRASS, &[[2, 2]]);
    c.place(&S.air, 2, 1, 2);
}

pub(super) fn straight_01_of(c: &mut Canvas, v: Village) {
    street(c, v, &[[7, 0], [7, 15]]);
    path(c, Z, 7, [0, 15]);
    decorations(c, v, GRASS, &[[12, 4], [11, 6], [4, 7], [2, 13], [11, 13]]);
}

pub(super) fn straight_with_houses(c: &mut Canvas, v: Village, length: i32, sockets: [i32; 2]) {
    street(c, v, &[[1, 0], [1, length - 1]]);
    path(c, Z, 1, [0, length - 1]);
    houses(c, v, East, 2, sockets);
}

pub(super) fn straight_06_of(c: &mut Canvas, v: Village) {
    street(c, v, &[[8, 0], [9, 17]]);
    c.boxes(&S.air, &[([0, 1, 0], [7, 1, 0]), ([9, 1, 0], [20, 1, 0])]);
    c.scatter(
        &S.air,
        1,
        &[
            [6, 8],
            [7, 8],
            [7, 9],
            [7, 10],
            [7, 14],
            [7, 15],
            [7, 16],
            [8, 3],
            [8, 4],
        ],
    );
    c.scatter(
        &S.air,
        1,
        &[
            [8, 6],
            [8, 17],
            [9, 8],
            [9, 9],
            [9, 10],
            [9, 14],
            [9, 15],
            [11, 14],
        ],
    );
    path(c, Z, 8, [0, 5]);
    path(c, Z, 9, [6, 17]);
    houses(c, v, West, 7, [3, 4]);
    houses(c, v, East, 9, [2, 4]);
    for range in [[8, 9], [14, 15]] {
        houses(c, v, West, 8, range);
    }
    houses(c, v, East, 10, [8, 10]);
    houses(c, v, East, 10, [14, 15]);
    decorations(c, v, DIRT, &[[8, 3]]);
    decorations(c, v, GRASS, &[[9, 9], [9, 15]]);
}

pub(super) fn turn_01_of(c: &mut Canvas, v: Village) {
    street(c, v, &[[5, 0], [8, 7]]);
    for z in 0..3 {
        path(c, Z, 5 + z, [z, z]);
    }
    path(c, Z, 8, [3, 7]);
    houses(c, v, East, 9, [4, 4]);
    houses(c, v, West, 7, [6, 6]);
}

pub(super) fn terminator_01(c: &mut Canvas) {
    c.jigsaw_layer(1);
    c.solid(&S.path, [1, 0, 0], [1, 0, 2]);
    c.place(&S.path, 0, 0, 1);
    c.dead_end([1, 1, 1]);
}

pub(super) fn terminator_02(c: &mut Canvas) {
    c.jigsaw_layer(1);
    c.place(&S.path, 0, 0, 0);
    c.dead_end([0, 1, 0]);
}

pub(super) fn terminator_03(c: &mut Canvas) {
    c.jigsaw_layer(1);
    c.boxes(&S.path, &[([0, 0, 0], [0, 0, 1]), ([2, 0, 0], [2, 0, 2])]);
    c.solid(&S.path, [1, 0, 1], [1, 0, 2]);
    c.dead_end([2, 1, 1]);
}

pub(super) fn terminator_04(c: &mut Canvas) {
    c.jigsaw_layer(1);
    path_fan(c);
    c.solid(&S.path, [0, 0, 3], [1, 0, 3]);
    c.dead_end([3, 1, 1]);
}
