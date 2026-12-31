use std::hint::black_box;

use criterion::measurement::WallTime;
use criterion::{BenchmarkGroup, Criterion, criterion_group, criterion_main};
use mcrs_minecraft_wire::{Decode, Encode, VarInt, VarLong};
use rand_xoshiro::Xoshiro256PlusPlus;
use rand_xoshiro::rand_core::{Rng, SeedableRng};

const VALUES: usize = 1024;

fn values<T>(seed: u64, mut pick: impl FnMut(&mut Xoshiro256PlusPlus) -> T) -> Vec<T> {
    let mut random = Xoshiro256PlusPlus::seed_from_u64(seed);
    (0..VALUES).map(|_| pick(&mut random)).collect()
}

fn of_length(random: &mut Xoshiro256PlusPlus, length: u32, bits: u32) -> u64 {
    let low = if length == 1 {
        0
    } else {
        1_u64 << (7 * (length - 1))
    };
    let high = 1_u64 << (7 * length).min(bits);
    low + random.next_u64() % (high - low)
}

fn cells<T>(group: &mut BenchmarkGroup<'_, WallTime>, name: &str, values: &[T])
where
    T: Encode + for<'a> Decode<'a>,
{
    let mut bytes = Vec::with_capacity(VALUES * 10);
    for value in values {
        if value.encode(&mut bytes).is_err() {
            return;
        }
    }
    let encoded = bytes.clone();
    group.bench_function(format!("encode_{name}"), |b| {
        b.iter(|| {
            bytes.clear();
            for value in black_box(values) {
                black_box(value.encode(&mut bytes).is_ok());
            }
            black_box(&bytes);
        });
    });
    group.bench_function(format!("decode_{name}"), |b| {
        b.iter(|| {
            let mut input = black_box(encoded.as_slice());
            while !input.is_empty() {
                let value = T::decode(&mut input);
                if black_box(value).is_err() {
                    break;
                }
            }
        });
    });
}

fn var_int(c: &mut Criterion) {
    let mut group = c.benchmark_group("var_int");
    for length in 1..=5 {
        let numbers = values(u64::from(length), |random| {
            VarInt(of_length(random, length, 31) as i32)
        });
        cells(&mut group, &length.to_string(), &numbers);
    }
    let negative = values(6, |random| VarInt((random.next_u64() as i32) | i32::MIN));
    cells(&mut group, "negative", &negative);
    let mix = values(7, |random| {
        let below = match random.next_u64() % 3 {
            0 => 30_000,
            1 => 200_000,
            _ => 64,
        };
        VarInt((random.next_u64() % below) as i32)
    });
    cells(&mut group, "mix", &mix);
    group.finish();
}

fn var_long(c: &mut Criterion) {
    let mut group = c.benchmark_group("var_long");
    for length in [1, 3, 5, 9] {
        let numbers = values(u64::from(length), |random| {
            VarLong(of_length(random, length, 63) as i64)
        });
        cells(&mut group, &length.to_string(), &numbers);
    }
    let negative = values(6, |random| VarLong((random.next_u64() as i64) | i64::MIN));
    cells(&mut group, "negative", &negative);
    let mix = values(7, |random| {
        let length = 1 + (random.next_u64() % 9) as u32;
        VarLong(of_length(random, length, 63) as i64)
    });
    cells(&mut group, "mix", &mix);
    group.finish();
}

criterion_group!(benches, var_int, var_long);
criterion_main!(benches);
