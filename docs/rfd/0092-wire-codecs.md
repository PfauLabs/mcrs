# RFD 92: New wire codecs and a new derive

- Authors: andreypfau
- State: published
- Labels: codec, wire, api, crate

This RFD replaces the code of `mcrs_minecraft_wire`, `mcrs_minecraft_wire_macros` and `mcrs_voxel`
that still comes from another project. It gives the public API, the
behaviour, the expansion of the derive and the order of the work. Read it before you write one of
these steps, or before you change `Encode`, `Decode` or the error of the wire crate.

The maintainer accepted this design on 2026-12-31, with these decisions:

- The workspace has no code of a third party in 0.6.0. All eight steps come before that release.
- An error carries the innermost site and a static reason, and not the full path.
- A loss of more than 5 percent in a bench stops a step. RFD 91 uses the same threshold.
- The decoder refuses the excess bits of a VarInt and invalid UTF-8 in a string. The game accepts both.
  The section "Intentional deviations" of `compression.md` states the first rule, and that section of
  `login.md` states the second.
- A unit value has no codec inside a counted sequence.
- Steps 1 to 7 merge before step 3 of RFD 91.
- Section "The files" gives the layout of the two crates.

## Terms

- **Sink**: the value that takes the bytes that an encoder writes.
- **Input**: the byte slice that a decoder reads. A decoder moves the start of the slice forward.
- **Tag**: the VarInt that selects the variant of an enum on the wire.
- **Limit**: the largest size that a packet field permits.
- **Unit**: one UTF-16 code unit. The limit of a text counts units.
- **Site**: the static name of the field where a decoder or an encoder failed.
- **Old source**: a file that a step of this RFD replaces.

## Problem

The two wire crates and the voxel crate hold blocks that are equal to blocks of another project. A program
compared runs of four or more equal lines. The derive crate has the largest share, 242 of 401 lines.
In the wire crate, the blocks are in the VarInt codecs, the codecs of the primitives and `Bounded`.
In the voxel crate, they are the conversions between `BlockPos` and a tuple.

The design has defects too, and a copy with new names keeps them.

1. **The sink is `std::io::Write`, taken by value.** Each nested encoder adds one `&mut` to the type
   of the sink. The compiler makes one copy of the code for each level, and a recursive value never
   ends. `SlotDisplay` uses `&mut dyn Write` to escape. The trait also needs `std`, and each byte can
   give an I/O error that a memory buffer never gives.
2. **An error allocates.** An error is a box with a vector of texts. Each field that the error leaves
   pushes one more text. Bytes from a hostile client thus cause allocations. A decoder also formats
   messages, and some errors hold a `dyn Error`.
3. **The derive has four copies of each branch.** It handles named and unnamed fields apart, for a
   struct and for an enum. Two functions need an `expect` for their length.
4. **The derive ignores the discriminant of the source.** A variant `Login = 2` needs the same number
   again in an attribute.
5. **The depth of a nested value is in a thread-local cell.** One type uses it. It blocks `no_std`, and
   `CLAUDE.md` forbids interior mutability.

## What is known

All facts were read in the repository at commit `2a347c805c`. No code was run and nothing was
measured. The counts are from `grep` over `crates/` and `tools/`, so they are near values.

| Fact | Value |
|---|---|
| Manifests that name the wire crate | 68 |
| Types with a derive | 244 structs and 28 enums |
| Enums with a derive and with data in a variant | 4 |
| Types that use the attribute `packet(tag = ..)` | 1, `Intent`. Each tag is equal to its discriminant |
| Other enums with a derive and an explicit discriminant | 0 |
| Encoder signatures outside the wire crates | 115 |
| Calls of the form `encode(&mut w)` outside the wire crates | 210 |
| Calls of `bail!` and `ensure!` of the wire crate | about 30 |
| Production sinks | `Vec<u8>`, `BytesMut`, one fixed array; one check writes to `io::sink` |
| Users of the function `nested` | 1, `SlotDisplay` |
| Users that match an `ErrorKind` | mostly `UnexpectedEnd` against all other kinds |

These parts have no user, and the work deletes them:

- the codec of `BTreeMap`, and the codecs of the tuples of zero and one element;
- `Bounded::map_into`, and `VarLong::MAX_SIZE` as a public item;
- the attribute `packet`, after the derive reads the discriminant.

The tuples of two, three and four elements stay. The translation rules read them with `decode_whole`.
The compiler finds each user that `grep` did not find. When production code uses a part of the list,
the part stays, and the pull request says so.

These tests pin the behaviour today:

- the inline tests of `var_int.rs`, `var_long.rs` and `codec.rs`, which step 1 replaces;
- `codec/alloc_free.rs`, `codec/registry_ids.rs` and `codec/packet_tables.rs` of the clientbound crate;
- `frames_golden.rs` and `handshake_and_payloads.rs` of the protocol crate;
- the allocation tests of the translation crates.

## Decision

### The traits

```rust
pub trait Sink {
    fn put(&mut self, bytes: &[u8]);

    fn put_prefix<const N: usize>(&mut self, bytes: &[u8; N], len: usize) { /* default: put */ }
}

pub trait Encode {
    fn encode(&self, out: &mut impl Sink) -> Result<()>;

    fn encode_items(items: &[Self], out: &mut impl Sink) -> Result<()>
    where
        Self: Sized;
}

pub trait Decode<'a>: Sized {
    fn decode(input: &mut &'a [u8]) -> Result<Self>;

    fn decode_items(len: usize, input: &mut &'a [u8]) -> Result<Vec<Self>>;

    fn decode_array<const N: usize>(input: &mut &'a [u8]) -> Result<[Self; N]>;
}

pub fn decode_whole<'a, T: Decode<'a>>(body: &'a [u8]) -> Result<T>;
```

- **A sink cannot fail.** `Vec<u8>` implements `Sink`. `BytesMut` implements it behind the feature
  `bytes`. A check does not need a sink that drops its bytes: see "Effect on callers".
- **An encoder can fail**, because a text can exceed its limit and a position can exceed its bits.
- **`&mut S` does not implement `Sink`.** An encoder gives `out` to each field without a new `&mut`.
  Thus one sink type gives one copy of the code, and a recursive value compiles without `dyn`.
- **`encode_items` writes elements without a count.** The default writes each element. `u8`, `i8`
  and `bool` replace it, with one `put`.
- **`decode_items` and `decode_array` read elements without a count.** The default reads each element.
  `u8` replaces `decode_items` with one copy. Each number replaces `decode_array`: it checks the
  length one time and then converts the bytes. A number of more than one byte fills the array in a loop.
  A `map` over the chunks lets the compiler store `[i16; 3]` in two parts and load it with one read.
- **The input stays a borrowed slice.** The editor of RFD 62 compares slices to find the bytes of a
  field. The NBT crate splits the same slices.

`Sink` passes the trait rule of RFD 51: generic bounds name it, and two production types implement
it.

### The error

```rust
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Error {
    pub kind: ErrorKind,
    pub site: Option<&'static Site>,
}

#[derive(PartialEq, Eq, Debug)]
pub struct Site {
    pub owner: &'static str,
    pub field: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum ErrorKind {
    UnexpectedEnd,
    TrailingBytes(usize),
    VarIntTooLong,
    NegativeLength(i32),
    TooLong { len: usize, max: usize },
    InvalidUtf8,
    DuplicateKey,
    TooDeep { max: u32 },
    UnknownTag { ty: &'static str, tag: i32 },
    OutOfRange { what: &'static str, value: i32 },
    Invalid(&'static str),
}

impl Error {
    pub const fn invalid(reason: &'static str) -> Self;
    pub const fn at(self, site: &'static Site) -> Self;
}
impl From<ErrorKind> for Error;
impl core::error::Error for Error {}
```

- **An error is data.** It has no box, no `String` and no `dyn`. `Display` makes the text at the edge,
  for example ``` `Hello.name`: length 20 exceeds the maximum 16 ```.
- **The innermost site wins.** `at` keeps a site that the error already has. The name of the packet is
  not part of this error. The caller knows it: see "The packet name".
- **An index is not part of this error.** The decoder of the chunk sections returns its own error with
  the index of the section.
- **A typed error of a crate above the wire crate converts in that crate.** The crate implements `From`.
  A short input gives `UnexpectedEnd`. Another failure gives `Invalid` with a static reason. A caller
  that needs the full error calls the typed function of that crate, not the trait.
- **The error of a resource name converts in the wire crate.** `mcrs_minecraft_resource` is below the
  wire crate and cannot name `Error`. The file `resource_name` maps each of its errors to
  `Invalid("not a valid resource location")`.
- **An unknown id of a static registry is an unknown tag.** `UnknownTag` carries the path of the registry
  in `ty`, for example `data_component_type`, and the id in `tag`. A number outside 0 to 65535 is
  `OutOfRange`, because the codec of the number does not know the registry.
- **A validator that a codec calls returns a static reason.** Two validators are such: the ones of
  `Ingredient` and `RecipeDisplay`. Each gets an inherent check with the error type `&'static str`. The
  trait `Validate` keeps its `String`, because more than 20 types use it for JSON and format values into
  the message. The `Validate` impl of the two types calls the check and converts the reason.
- **The trait `Context` and the macros `bail!` and `ensure!` go.** An encoder returns
  `Err(Error::invalid(..))`. A message with a number uses `OutOfRange` or `TooLong`.

The operator loses two things: the full path through nested types, and a bad name as text. The packet
name, the site and the input stay available to the caller.

The error is larger than one pointer, about 32 bytes on a 64-bit target. Section "What would reopen
this" gives the measurement that decides whether this size is acceptable.

### The packet name

The protocol crate adds the name of the packet at one place, the body of the packet.

```rust
pub struct BodyError { pub packet: &'static str, pub error: wire::Error }
pub struct RecordTooLong { pub len: usize }

pub enum PacketError {
    Body(#[from] BodyError),
    Record(#[from] RecordTooLong),
    Frame(#[from] FrameError),
}

impl BodyError {
    pub fn of<P: Packet>(error: wire::Error) -> Self;
}
```

`PacketError` has no `From` impl for the wire error. Thus the compiler finds each place that loses the
name. `write_raw_record` and `write_headed_record` have bytes and no packet type, and they fail only on
the length. They return `RecordTooLong`. `write_record` returns `PacketError`.

These functions decode or dispatch a body:

```rust
// table, one module for each packet table
pub fn decode<'a>(id: i32, input: &mut &'a [u8]) -> Result<Decoded<Enum<'a>>, BodyError>;
pub fn visit<V: Visit>(
    id: i32, input: &mut &[u8], visitor: &mut V,
) -> Result<Decoded<V::Output>, BodyError>;

// the dispatcher of the packet events
type Check = fn(i32, &mut &[u8], &mut Triggers) -> Result<Decoded<Trigger>, BodyError>;

// the network crate
fn decode_named<'a, T: Decode<'a>>(body: &'a [u8], packet: &'static str) -> Result<T, BodyError>;
fn decode_body<'a, P: Packet + Decode<'a>>(body: &'a [u8]) -> Result<P, BodyError>;
```

- `Display` of `BodyError` prints the packet name, and then the wire error. The dispatcher already prints
  the name in its log line, so it prints the field `error` only.
- `JoinError`, `SendError` and `AppendError` hold a `PacketError` or a `BodyError` in place of the wire
  error. The listener encodes a text that is not a packet. Its `EncodeError` gets a variant with the wire
  error for that text.
- `Received::packet` keeps the wire error. Its caller names the packet type and logs its name.

### The derive

`Encode` and `Decode` stay the names of the derives. They have no attribute.

**The model.** The derive reads the input one time into one model. Both derives generate from it.

```rust
struct Shape { name: Ident, generics: Generics, body: Body }
enum Body { Struct(Vec<Slot>), Enum(Vec<Case>) }
struct Case { name: Ident, tag: i32, slots: Vec<Slot> }
struct Slot { member: Member, binding: Ident, ty: Type }
```

- **One branch covers each form of the fields.** Rust accepts braces for named, unnamed and unit
  forms, in a pattern and in an expression: `Self { name: f0 }`, `Self { 0: f0 }` and `Self {}`. The
  generator writes only this form.
- **A struct is one list of slots. An enum is a tag and one list for each case.** One function writes
  a list of slots for both.
- **The names of the generated variables use `Span::mixed_site`**, so they do not collide with the
  names of the user.

**The tag.** A tag follows the discriminant rule of Rust. The first variant is 0. A variant without a
discriminant is the previous tag plus one. An explicit discriminant is an integer literal, with or
without a minus sign. The compiler refuses two equal discriminants, so the derive does not check them.

**The bounds.** The derive adds the bound `FieldType: Encode` or `FieldType: Decode<'a>` for each
distinct field type that names a type parameter. It adds no bound for another field. A recursive
generic type does not fit this rule. Its author writes the impl by hand.

**The lifetime.** A type has zero or one lifetime. With one, `Decode` uses it. With zero, the derive
adds one to the impl.

**The compile errors.** Each error is at the span of the cause.

| Input | Error |
|---|---|
| a union | a union has no wire form |
| an enum without variants | an enum without variants has no wire form |
| `Decode` on a type with two or more lifetimes | the type can borrow with one lifetime only |
| a discriminant that is not an integer literal | the discriminant must be an integer literal |
| a tag outside `i32` | the tag does not fit in a VarInt |

**The support functions.** The hidden module `__private` of the wire crate has two functions. The
expansion has no logic for errors, so a change of the error does not change the derive.

```rust
pub fn read<'a, T: Decode<'a>>(input: &mut &'a [u8], site: &'static Site) -> Result<T>;
pub fn write<T: Encode>(value: &T, out: &mut impl Sink, site: &'static Site) -> Result<()>;
```

**The expansion of a struct.** The paths are short here. The real paths start with
`::mcrs_minecraft_wire`, and the real code has the prefix `__private` before each support name.

```rust
#[derive(Encode, Decode)]
pub struct Hello<'a> {
    pub id: VarInt,
    pub name: Bounded<&'a str, 16>,
}

impl<'a> Encode for Hello<'a> {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        let Self { id: f0, name: f1 } = self;
        write(f0, out, &Site { owner: "Hello", field: "id" })?;
        write(f1, out, &Site { owner: "Hello", field: "name" })?;
        Ok(())
    }
}

impl<'a> Decode<'a> for Hello<'a> {
    fn decode(input: &mut &'a [u8]) -> Result<Self> {
        Ok(Self {
            id: read(input, &Site { owner: "Hello", field: "id" })?,
            name: read(input, &Site { owner: "Hello", field: "name" })?,
        })
    }
}
```

**The expansion of an enum.**

```rust
#[derive(Encode, Decode)]
#[repr(i32)]
pub enum Step {
    Wait,
    Walk { to: BlockPos } = 4,
    Turn(f32),
}

impl Encode for Step {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        match self {
            Self::Wait {} => {
                VarInt(0).encode(out)?;
            }
            Self::Walk { to: f0 } => {
                VarInt(4).encode(out)?;
                write(f0, out, &Site { owner: "Step::Walk", field: "to" })?;
            }
            Self::Turn { 0: f0 } => {
                VarInt(5).encode(out)?;
                write(f0, out, &Site { owner: "Step::Turn", field: "0" })?;
            }
        }
        Ok(())
    }
}

impl<'a> Decode<'a> for Step {
    fn decode(input: &mut &'a [u8]) -> Result<Self> {
        let VarInt(tag) = read(input, &Site { owner: "Step", field: "tag" })?;
        Ok(match tag {
            0 => Self::Wait {},
            4 => Self::Walk { to: read(input, &Site { owner: "Step::Walk", field: "to" })? },
            5 => Self::Turn { 0: read(input, &Site { owner: "Step::Turn", field: "0" })? },
            tag => return Err(ErrorKind::UnknownTag { ty: "Step", tag }.into()),
        })
    }
}
```

**The form of step 3.** The derive is replaced before the sink exists. Until step 5, the header of an
encoder and the arguments have this form:

```rust
impl<'a> Encode for Hello<'a> {
    fn encode(&self, mut out: impl ::std::io::Write) -> Result<()> {
        let Self { id: f0, name: f1 } = self;
        write(f0, &mut out, &Site { owner: "Hello", field: "id" })?;
        write(f1, &mut out, &Site { owner: "Hello", field: "name" })?;
        Ok(())
    }
}

pub fn write<T: Encode>(value: &T, out: impl io::Write, site: &'static Site) -> Result<()>;
```

A tag is `VarInt(4).encode(&mut out)?`. The decoder has its final form in step 3. Step 5 changes the
header of the encoder and `&mut out` to `out`, and nothing else in the derive.

Rust asks for `#[repr(i32)]` on an enum that has data and an explicit discriminant. The derive adds no
rule about `repr`.

### VarInt and VarLong

```rust
pub struct VarInt(pub i32);
pub struct VarLong(pub i64);
pub struct VarBytes { /* private */ }

impl VarInt {
    pub const MAX_SIZE: usize = 5;
    pub const fn written_size(self) -> usize;
    pub const fn to_bytes(self) -> VarBytes;
}
impl VarLong {
    pub const fn written_size(self) -> usize;
}
impl VarBytes {
    pub fn word(&self) -> u64;
    pub fn as_slice(&self) -> &[u8];
}
```

One private kernel serves both types. It works on a `u64` and takes the bit width, 32 or 64. The value
converts through the unsigned type of the same width, so a negative number uses all groups.

**The length.** With `z` leading zeros of `value | 1` in the width `w`, the length is `(w + 6 - z) / 7`.
No case for zero is necessary.

**The encoder.** A value of one or two bytes has its own arm, which writes a constant-size array. This
arm is inline. A longer `VarInt` goes to a function that the compiler does not inline. The function puts
the value into one `u64`: shifts and masks move each 7-bit group into its own byte. The length selects
the continuation bits, with one mask. The sink then appends all 8 bytes and cuts the buffer to the
length, through `Sink::put_prefix`. A buffer with less than 8 free bytes takes the `put` of the exact
length, so the fixed write does not change when a buffer grows.

A `VarLong` of three to five bytes has one arm for each length, which writes a constant-size array. A
longer `VarLong` goes to a function that the compiler does not inline. The function puts the first 8
groups into one word. A value above 56 bits writes the full word and then one or two more bytes.

`encode` cannot fail. It calls a private function that returns nothing, and then returns `Ok(())`.

`to_bytes` has one arm for each length from one to three bytes, so that the length and the continuation
bits are constants there. `VarBytes::word` gives the bytes as one little-endian `u64`, with zeros behind
the number.

A packet head and a frame prefix each hold up to two numbers. `joined` in `frame.rs` shifts the second
word behind the first in one `u128`, and stores the result once. An array that takes one byte at a time
is slower: the copy of that array reads all bytes with one load, and the load waits for each store.

Four places write a VarInt outside an encoder. Each uses `to_bytes`.

- the frame prefix, in `frame.rs` of the protocol crate, whose copy of the encoder goes;
- `FrameBody::var_int` in `frame_output.rs` of the network crate;
- the id of a packet in `frame_jobs.rs` of the network crate;
- `put_record` in `records.rs` of the translation core crate.

**The decoder.** The case of one byte is inline, because most packet ids and counts have one byte. A
`VarLong` of two to four bytes has one inline arm for each length. All other cases are one loop over the
input, limited to the maximum length. The shift of byte `i` is `7 * i`. A `VarInt` has no arms for each
length, because the arms make its numbers of five bytes 30% slower.

**Measurements.** The host is x86-64. The builds use `-C llvm-args=-align-all-functions=6`, so that the
place of a function does not change a row. "First" is commit `018c534075`, with the loop encoder and the
untyped error. "Before" is commit `436e4f0116`, with the loop encoder and the typed error. "Chosen" is
the kernel of this section. "First" and "Chosen" come from one run, and "Before" from an earlier run.
The first table gives medians in nanoseconds for one packet.

| Row | First | Before | Chosen |
|---|---|---|---|
| `body/movement_encode` | 11.01 | 5.98 | 5.72 |
| `body/movement_decode` | 12.42 | 12.15 | 11.39 |
| `body/health_encode` | 5.60 | 4.75 | 2.48 |
| `body/health_decode` | 10.30 | 9.51 | 7.66 |
| `body/remove_entities_encode` | 261 | 205 | 146 |
| `body/remove_entities_decode` | 209 | 186 | 120 |
| `body/chunk_encode` | 2155 | 2027 | 2025 |
| `body/chunk_decode` | 3659 | 3200 | 2330 |
| `frame/movement_encode_off` | 75.0 | 65.3 | 61.1 |
| `frame/movement_encode_256` | 75.0 | 66.0 | 61.5 |
| `frame/movement_decode_off` | 31.1 | 30.9 | 30.3 |
| `frame/movement_decode_256` | 38.9 | 38.3 | 38.3 |
| `frame/head_new_1` | 6.08 | 10.8 | 2.43 |
| `frame/head_new_3` | 6.34 | 10.7 | 2.91 |
| `frame/chunk_encode_off` | 65815 | 65382 | 65889 |
| `frame/chunk_decode_off` | 66.4 | 64.8 | 65.4 |
| `frame/chunk_encode_256` | 370130 | 368630 | 355660 |
| `frame/chunk_decode_256` | 67700 | 67658 | 67788 |

The second table is the bench `var_int` of the wire crate, in nanoseconds for 1024 numbers. The number in
a row name is the encoded length.

| Row | First | Before | Chosen |
|---|---|---|---|
| `var_int/encode_1` | 3791 | 813 | 818 |
| `var_int/encode_2` | 3794 | 1088 | 1088 |
| `var_int/encode_3` | 4061 | 5692 | 3529 |
| `var_int/encode_4` | 3791 | 5795 | 3530 |
| `var_int/encode_5` | 3803 | 8663 | 3526 |
| `var_int/encode_mix` | 4370 | 2747 | 2248 |
| `var_int/encode_negative` | 3804 | 8712 | 3523 |
| `var_int/decode_1` | 812 | 812 | 812 |
| `var_int/decode_2` | 1353 | 1628 | 1087 |
| `var_int/decode_3` | 1629 | 1901 | 1450 |
| `var_int/decode_4` | 2170 | 2060 | 1899 |
| `var_int/decode_5` | 2710 | 2710 | 2440 |
| `var_int/decode_mix` | 1425 | 1548 | 1172 |
| `var_int/decode_negative` | 2714 | 2711 | 2440 |
| `var_long/encode_1` | 817 | 6497 | 819 |
| `var_long/encode_3` | 1906 | 6766 | 1629 |
| `var_long/encode_5` | 3118 | 6504 | 2443 |
| `var_long/encode_9` | 5414 | 7337 | 4760 |
| `var_long/encode_mix` | 3246 | 6559 | 2969 |
| `var_long/encode_negative` | 6091 | 7597 | 4892 |
| `var_long/decode_1` | 812 | 812 | 812 |
| `var_long/decode_3` | 1562 | 1725 | 1358 |
| `var_long/decode_5` | 2622 | 2469 | 2441 |
| `var_long/decode_9` | 4740 | 4065 | 3797 |
| `var_long/decode_mix` | 2646 | 2654 | 2349 |
| `var_long/decode_negative` | 5286 | 4337 | 4338 |

No row of the two tables is more than 1 percent slower than "First".

The median of `frame/chunk_decode_off` has a spread of 10%. Its best time is 2% faster than "First".

| Input | Result |
|---|---|
| a byte without the bit `0x80`, inside the maximum | the value; the input moves behind that byte |
| the input ends before such a byte | `UnexpectedEnd` |
| the last permitted byte has the bit `0x80` | `VarIntTooLong` |
| the last permitted byte has an excess bit, above the width | `VarIntTooLong` |
| a longer form than necessary, such as `80 00` | the value; this form is valid |

After an error the input does not move. This is new. Today the input stops inside the number.

The game drops the excess bits. mcrs refuses them, as it does today. A correct peer never sends such a
number, and one value then has fewer forms.

### The primitives

- **Numbers.** `u8` to `u128`, `i8` to `i128`, `f32` and `f64` are big-endian. One macro gives both
  impls of a number.
- **`bool`.** The encoder writes 0 or 1. The decoder reads each other number as `true`.
- **`Option<T>`.** A `bool`, then the value if the `bool` is `true`.
- **`&T`, `Box<T>`, `Cow<T>`.** The value itself. A decoded `Cow` is owned.
- **Tuples of two to four elements.** Each element in order.
- **`[T; N]`.** The elements without a count. The decoder needs no `Default` and no `Copy`. It writes
  each element one time into an `ArrayVec`, which drops the decoded elements after an error. `&'a [u8; N]`
  borrows from the input.
- **`Vec<T>`, `Box<[T]>`, `[T]`.** A VarInt count, then the elements. `&'a [u8]` and `&'a [i8]` borrow.
- **`str`, `String`, `Box<str>`.** A VarInt byte count, then UTF-8. The limit is 32767 units.

Two checks run before the decoder reads the content of a sequence or a text:

1. A negative count gives `NegativeLength`. A count above the limit gives `TooLong`.
2. A count that is larger than the number of bytes that remain gives `UnexpectedEnd`. Each element has
   at least one byte, so such a sequence cannot be complete.

The decoder reserves memory for at most the count, and for at most 1 MiB.

One pair of functions holds the count, and the crate exports it:

```rust
pub fn decode_count(input: &mut &[u8], max: usize) -> Result<usize>;
pub fn encode_count(len: usize, max: usize, out: &mut impl Sink) -> Result<()>;
```

`decode_count` makes both checks. `SlotDisplay`, `PropertyMap` and `ModList` read a limited sequence with
their own code today. They use the pair, and their own checks go. The sequences and the texts of the wire
crate use it too. A text gives three bytes for each permitted unit as `max`.

**No loop without input.** The unit type `()` has no codec, so `Vec<()>` does not compile. A struct
without fields keeps its derive, because 13 packets, such as `StatusRequest`, are such structs. The
type system does not keep such a struct out of a `Vec`. The second check covers that case: a count
without input fails before the loop, and the loop never runs more times than there are bytes.

**Text.** Invalid UTF-8 gives `InvalidUtf8`. The game replaces the invalid bytes. mcrs refuses them,
as it does today, so a decoder borrows the text from the input and writes the same bytes again. A
text with more than three bytes for each permitted unit gives `TooLong` before the decoder checks
its UTF-8. `login.md`, section 0.2, gives the same limit.

The crate has no `unsafe` after this change.

### The layouts of the other values

This table has the facts that the implementer of step 5 needs from the old source.

| Value | Bytes |
|---|---|
| `BlockPos` | one big-endian 64-bit number: x in 26 bits, z in 26 bits, y in 12 bits |
| `SectionPos` | one big-endian 64-bit number: x in 22 bits, z in 22 bits, y in 20 bits |
| `ColumnPos` | x as `i32`, then z as `i32` |
| `BlockStateNumber`, `Id`, `WireId`, the registry id | a VarInt from 0 to 65535 |
| `ResourceLocation`, `ResourceLocationBuf` | a text `namespace:path`, with the default limit |
| `ResourceKey`, `ResourceKeyBuf` | the location of the key |
| `Uuid` | one big-endian `u128` |
| `Vec2`, `Vec3`, `Vec4` | each `f32`, in the order x, y, z, w |
| `IVec3` | x, y, z as `i32` |
| `DVec3` | x, y, z as `f64` |

- **A packed position.** The first axis in the table has the highest bits, and y has the lowest bits.
  Each part is in two's complement, and the decoder extends its sign.
- **A coordinate outside its bits.** The encoder refuses a coordinate below `-2^(n-1)` or not below
  `2^(n-1)`, where `n` is the number of bits. The error is `OutOfRange` with the axis and the value.
- **A resource name.** The encoder always writes the namespace. The decoder reads a text without a
  namespace, or with an empty one, in the namespace `minecraft`. `ResourceLocation` borrows the text.
- **A registry number.** The decoder refuses a number outside the range with
  `OutOfRange { what: "registry id", .. }`.

### The new behaviour

The bytes of each valid value stay the same. Three results change for input that is not valid:

1. After an error of a VarInt, the input does not move.
2. A count that is larger than the number of bytes that remain gives `UnexpectedEnd` before the first
   element, for each sequence.
3. A text or a borrowed byte slice above its limit gives `TooLong` when the input is also short. Today
   the decoder looks for the bytes first and gives `UnexpectedEnd`. For a text, this applies to a byte
   count above three bytes for each permitted unit.

### `Bounded`

```rust
pub struct Bounded<T, const MAX: usize>(pub T);

pub trait EncodeWithin {
    fn encode_within(&self, max: usize, out: &mut impl Sink) -> Result<()>;
}
pub trait DecodeWithin<'a>: Sized {
    fn decode_within(max: usize, input: &mut &'a [u8]) -> Result<Self>;
}

impl<T: EncodeWithin, const MAX: usize> Encode for Bounded<T, MAX>;
impl<'a, T: DecodeWithin<'a>, const MAX: usize> Decode<'a> for Bounded<T, MAX>;
```

`Bounded` keeps no logic for a type. A type says what its limit counts, one time:

| Type | The limit counts |
|---|---|
| `str`, `String`, `Box<str>`, `&str` | units |
| `[T]`, `Vec<T>`, `Box<[T]>`, `&[u8]` | elements |
| `RawBytes` | bytes, without a count on the wire |

The impl of a type without `Bounded` calls the same function with the default limit. Thus the limited
form and the plain form cannot differ. The two traits pass the trait rule: the impls of `Bounded` name
them, and several production types implement them.

A field of type `Cow<RawBytes>` becomes `RawBytes`. `RawBytes` is a borrowed slice, so the `Cow` never
borrowed anything.

`Deref`, `From<T>`, `Display`, the serde derives and the two conversions of the feature `resource`
stay, because callers use them.

### The nested value

`nested` and its thread-local cell go. `SlotDisplay` gets one private function that takes the depth
that remains, and its `Decode` calls that function. `MAX_NESTING` stays in the wire crate, because the
translation rules use it too.

### The tuple conversions of `BlockPos`

The four conversions between `BlockPos` and `(i32, i32, i32)` or `[i32; 3]` go, and nothing replaces
them. The search found one production caller, in the Anvil crate, and one test. It cannot find a
caller that infers the type, so the compiler gives the full list. A caller uses
`BlockPos::new`, the fields, or `to_array` of `IVec3` through the dereference. The conversions from
`IVec3` and from `DVec3` stay.

### Features and `no_std`

The wire crate and the voxel crate are `#![no_std]` with `alloc`. The derive crate is a procedural
macro and needs `std`, but its expansion names only `::core` and the wire crate.

| Feature of the wire crate | Adds |
|---|---|
| `bytes` (new) | `Sink` for `BytesMut` |
| `glam`, `uuid`, `serde`, `voxel`, `resource` | as today |
| `std` (new) | `glam/std`, also for the voxel crate |

The voxel crate has the feature `std` too. It enables `glam/std`, which gives the hardware
instructions for functions such as `floor`. Without it, `glam` computes them in software. The server
and the client enable it. A crate for a target without `std` does not.

The wire crate has two private dependencies for the codecs of slices and arrays. `bytemuck` gives the
bytes of a `bool` or `i8` slice. `arrayvec` holds an array until it is complete. Both build without
`std`. Thus the wire crate needs no `unsafe` of its own.

The dependencies change with them, in step 7:

- `glam` has no default features in the workspace already. The wire crate takes it with `nostd-libm` in
  place of `std`, as the voxel crate does.
- `uuid` and `bytes` get `default-features = false` in the workspace. Each member that needs `std` adds
  the feature in its own manifest.

A build of the workspace joins the features of all members and hides a missing `std`. The check of step 7
builds the wire crate alone, one time for each feature and one time without a feature:

```sh
cargo check -p mcrs_minecraft_wire --target wasm32v1-none --no-default-features --features <feature> \
    --config 'resolver.feature-unification="selected"'
```

The `--config` flag is necessary, because `.cargo/config.toml` otherwise joins the features of the whole
workspace.

The toolchain file lists this target already.

### The style of a text

`mcrs_minecraft_text` has no trait for the conversion to a text or for its style. `From` makes a
text from a string, and `Style` holds the style. The crate does not export `IntoText`.

`Style` gets these methods. Each one takes `self`, sets one field and returns `Self`.

| Method | Field | Value |
|---|---|---|
| `new()` | all | `None`, the same as `Default` |
| `color(impl Into<Color>)` | `color` | the colour |
| `bold()`, `italic()`, `underlined()` | the field of the same name | `true` |
| `insertion(impl Into<Cow<'static, str>>)` | `insertion` | the string |
| `click(ClickEvent<I>)` | `click_event` | the event |
| `hover(HoverEvent<I>)` | `hover_event` | the event |

`Text` gets two methods. Each one takes `self` and returns `Self`.

- `styled(Style<I>)` merges the argument into the style of the text. A field that the argument sets
  replaces the field of the text. A field that the argument does not set stays.
- `child(impl Into<Text<I>>)` adds the argument after the last child.

The fields of `Style` are public. A caller writes a field directly when no method exists for it, such
as `italic: Some(false)`. A caller that sets a colour only when the text has none uses
`style.color.get_or_insert`.

The JSON and the NBT of each text stay the same.

### The files

`src/` of the wire crate has 15 files. Each file uses only files above it in this table, so the modules
have no cycle.

| File | Holds | Uses |
|---|---|---|
| `error` | `Error`, `ErrorKind`, `Site`, `Result` | none |
| `sink` | `Sink` | none |
| `codec` | `Encode`, `Decode`, `decode_whole`, the two support functions of the derive | `error`, `sink` |
| `var_int` | the kernel, `VarInt`, `VarLong`, `VarBytes`, `encode_registry_id`, `decode_registry_id` | `codec` |
| `input` | the read of fixed bytes, `decode_count`, `encode_count`, the limit check, the default limit of a text, `MAX_NESTING` | `var_int` |
| `number` | the numbers, `bool`, `Uuid` | `input` |
| `single` | `Option`, `&T`, `Box`, `Cow` | `number` |
| `resource_name` | the resource locations and keys, `Id`, `WireId` | `input`, `var_int` |
| `from_wire` | `FromWire`, `WireNames`, `BlockStates`, `wire_as_named!` | `resource_name` |
| `bounded` | `Bounded`, `EncodeWithin`, `DecodeWithin` | `from_wire` |
| `sequence` | `Vec`, slices, arrays, tuples, `RawBytes` | `bounded`, `input` |
| `string` | the texts, the functions that count units, `Hex` | `bounded`, `input` |
| `vector` | the types of `glam` | `number` |
| `position` | the voxel positions, `BlockStateNumber` | `number`, `var_int` |
| `lib` | the modules and the exports | all |

Each file can also use `error`, `sink` and `codec`.

The code of four old files has no origin in another project: `hex.rs`, `utf16.rs`, `from_wire.rs` and
`wire_id.rs`. The comparison finds no line in them, and their history starts in this repository. Their
code moves unchanged: `hex` and `utf16` into `string`, `from_wire` into the file of the same name, and
`wire_id` into `resource_name`. Only the header of an encoder and the
error change, in steps 5 and 6. The implementer can open these four files.

Three placements keep the table without a cycle:

- **The VarInt kernel does not use `input`.** `input` reads a count with `VarInt`, so `var_int` reads its
  bytes itself.
- **The default limit of a text is in `input`, not in `string`.** A resource name needs it. With the
  limit in `string`, the four files `string`, `bounded`, `from_wire` and `resource_name` make a cycle.
- **The registry id codec is in `var_int`, not in `resource_name`.** It is a VarInt from 0 to 65535. It
  has callers without the feature `resource`, and `position` uses it too.

`src/` of the derive crate has `lib`, `shape` (the model), `encode` and `decode`. The last two use only
`shape`.

## Effect on callers

- **A type with a derive** does not change, except `Intent`, which loses its attribute.
- **An encoder that a person wrote** changes its signature, and `encode(&mut w)` becomes `encode(out)`.
  `w.write_all(bytes)?` becomes `out.put(bytes)`. The compiler reports each place.
- **A decoder that a person wrote** does not change, except its error.
- **A call with a `&mut Vec<u8>`** does not change.
- **A crate with a typed error** (item stacks, chunk containers, texts, map items, container clicks)
  gives a `From` impl. Its tests compare the typed error through the typed function.
- **The writers of the chunk containers** in `wire_container.rs` take a `Sink`, and so does
  `encode_section` of the clientbound crate. Such a write cannot fail, so `ContainerError::Write` goes.
- **The check of a stack hash** in the inventory prediction encodes into `io::sink` and looks only at the
  result. The encoder of `HashedStack` fails only for too many entries or for a repeated component.
  `HashedStack` gets the method `check(&self) -> Result<(), WireError>` with these two conditions. The
  encoder and the prediction both call it, and no sink is necessary.
- **The command engine and the engine bridge** put an error of another kind into the wire error today.
  Each gets its own error enum.

## The contact with the NBT crates

RFD 91 designs the new code of `mcrs_minecraft_nbt` and `mcrs_minecraft_nbt_serde`. Steps 1 to 7 of
this RFD merge before step 3 of RFD 91. Steps 1 and 2 of RFD 91 do not depend on this RFD. Thus the NBT
types of RFD 91 meet only the final traits and the final error. There are five points of contact.

1. **The input.** Both RFDs read `&mut &'a [u8]`.
2. **The sink.** Step 5 gives the old `Encode` impls of the NBT crate one private adapter from `Sink` to
   `std::io::Write`. Step 8 of RFD 91 deletes it.
3. **The error.** Step 6 gives the old NBT error a `From` impl for the wire error. RFD 91 gives the final
   map.
4. **The end tag.** The refusal of an end tag on the wire is an `Invalid` with a static reason.
5. **The serde crate.** Step 5 gives `encode_wire` a sink, and step 6 gives `read_wire` the new error.
   RFD 91 deletes both functions later.

## Migration

Each step is one pull request, except step 6 with two and step 8 with one for each crate. The workspace
is green after each step, and each step deletes the old path. A step that replaces a file replaces the
whole file, not only the lines that the comparison found.

1. **Tests and benches of the behaviour.** Add `tests/it/` tables for the wire crate: the VarInt table
   above, the lengths, the limits, the primitives, the layouts and the derive shapes. Delete all inline
   tests of `var_int.rs`, `var_long.rs` and `codec.rs`. One helper of the tests takes an error and gives
   its kind. No other test code looks into an error, so step 6 changes only the helper. A case that this
   RFD makes new waits for its step. Add the bench rows that section "The benches" names.
2. **The deletions.** Delete the tuple and array conversions of `BlockPos` of the
   voxel crate. Give `SlotDisplay` its own depth, and delete `nested`.
3. **The derive.** Replace the derive crate, in the form that section "The derive" gives for this step.
   Add `Site` and the two support functions to the wire crate, on the present traits and the present
   error. They stay in `error.rs` until step 5. Delete the attribute.
4. **VarInt and VarLong.** Replace the two files with the shared kernel, and move the registry id
   codec into it. Use `to_bytes` in the four places that section "VarInt and VarLong" names.
5. **The sink, the primitives and `Bounded`.** Add `Sink`, and change each encoder of the workspace and
   the writers of the chunk containers. Replace `codec.rs`, `bounded.rs` and `raw.rs` in the same step,
   because the sink changes most of their functions. Add `decode_count` and `encode_count`, and use them
   in the three callers. Add `HashedStack::check`. The crate gets the layout of section "The files".
   Delete the error kind for I/O and `ContainerError::Write`.
6. **The error.** This step has two pull requests.
   - **6a, the packet name.** Add `BodyError` and `RecordTooLong`, and give `PacketError` its final form
     on the present wire error. Remove each `From` impl that loses the packet name.
   - **6b, the wire error.** Replace the error with the typed value. Add the `From` impls and the two
     checks with a static reason. Delete `Context`, `bail!`, `ensure!` and the kind that holds a
     `dyn Error`.
7. **`no_std`.** Set `no_std` on the wire crate, remove `std` from its features, and change the
   dependencies of the workspace. Add the check for the target without `std`.
8. **The rest of the workspace.** Replace the derived code of the crates that section "The derived
   code" names, one pull request for each crate.

All steps come before 0.6.0. The order has these rules:

- The two deviations are in the specification before step 1 merges, because its tests assert them.
- The files of `mcrs_minecraft_text` without an encoder do not wait. Step 8 can replace them at any time.
- The other crates of step 8 come after step 6, so that their encoders and their errors change one time.
- Proposed: step 8 ends before step 8 of RFD 91, because that step renames items in the same files.

Step 5 is the largest. It touches each crate with an encoder that a person wrote, but most of its
lines are one mechanical edit.

**Tests that change.**

- One inline test of `codec.rs` calls a private function that limits the memory of a sequence. It cannot
  move to `tests/it/`. A test in its place decodes a `Vec<u64>` with a count of `2^30` and ten bytes. It
  asserts `UnexpectedEnd`, and `largest_request` of `mcrs_test_alloc` shows that no large reservation
  occurs. The other two tests of the file move.
- In 6b, `ingredient_rejects_what_vanilla_refuses_to_construct` in `recipe_packets.rs` stops the
  comparison of two decoder texts. It asserts that the kind is `Invalid("Ingredients can't be empty")` and
  `Invalid("Ingredient can't contain air")`. Its two assertions on the JSON validator stay.
- In 6b, `a_kind_is_a_var_int_on_the_wire` asserts
  `UnknownTag { ty: "data_component_type", tag: 123 }`. The tests of `registry_ids.rs` compare the kind
  with the path of the registry.

### The benches

The bench `frame` of the clientbound crate has decode rows, but they read only the frame and not the
body. The bench `route` measures the translation. Step 1 adds an encode row and a decode row for the body
of each of these values:

- a small packet with a derive, `ClientboundMoveEntityPosRot`;
- a `Vec` of small elements;
- the chunk packet, `ClientboundLevelChunkWithLight`.

These rows and the two benches run before and after each of the steps 3, 4, 5 and 6. A loss of more than
5 percent in a decode or an encode row stops the step.

## The rewrite process

Two roles apply, as in `docs/clean-room.md`.

- **The implementer** works from this RFD and from the tests of step 1. The implementer does not open
  the old source of the file that the step replaces, and does not open the other project. This includes the
  history of the file in git.
- **The coordinator** deletes the old file before the implementer starts, and gives the list of the
  public names that callers use. The compiler finds the rest.
- **The author of the tests in step 1** can read the old source. That author does not implement steps
  3, 4 or 5.
- **Step 3 edits only `error.rs` and `lib.rs` of the wire crate, and step 4 does not open `codec.rs`
  or `bounded.rs`.** Thus their implementers can also do step 5. Step 8 follows the same process for
  each file.
- When the text and the tests do not answer a question, the implementer stops. The coordinator adds the
  answer to this RFD.
- The code that calls the wire crate is open to the implementer in each step.

After each step, the coordinator runs the comparison again on the crate. A match that stays needs a
reason: a shape that the language or serde requires, such as the header of a method. The comparison
finds equal lines only. It does not find a copy with other names, so it is a check and not the proof.
The process is the proof.

## The derived code

The last derived code of `mcrs_voxel` goes in step 2, and that of the two wire crates in step 5.
The comparison still finds derived code in these crates, and step 8 replaces it:

- `mcrs_minecraft_text`: the colour type, and parts of the text type and its content types;
- `mcrs_minecraft_protocol`: the packet trait, the client information and parts of the frame buffers;
- `mcrs_minecraft_protocol_field`: the byte angle and the types of the player fields;
- `mcrs_minecraft_protocol_clientbound`: the player list codec and parts of the chunk packet;
- `mcrs_minecraft_network`: a part of the read loop and the type of a received packet.

Two kinds of match are accepted and stay:

- a header that serde or the language requires, such as a method of `Serializer` or an ordering impl;
- a list of game data, such as particle names, game modes, or the fields of a packet in wire order.

## Options that were rejected

**The sink**

- **Keep `impl io::Write`.** It needs `std`, gives an error that cannot occur, and forces `dyn` for a
  recursive type.
- **`&mut Vec<u8>` only.** It needs no trait. But the edge writes records into `BytesMut`, and each
  record would need one more copy.
- **`BufMut` of the crate `bytes`.** It exists, but it panics when a fixed buffer is full, it needs an
  `unsafe` impl, and it puts a dependency into the public API.

**The input**

- **A reader type that holds the slice, the position and the depth.** It would give each error an
  offset. But one type needs the depth, and about 100 decoders, the translation editor and the NBT crate
  would change. A caller that needs an offset compares the lengths of the slices.

**The error**

- **Keep the box and the list of texts.** It gives the full path. It also allocates for input from a
  client, and a test cannot compare it.
- **A fixed array of sites.** It gives the path without an allocation. But each result carries the
  array, and the inner site with the packet name finds the field already.
- **An associated error type on the trait.** Each packet would need an enum of the errors of its
  fields, and generic containers would need bounds between these enums.
- **No site at all.** It gives the smallest error. But the field name is the fact that a person needs
  first, and it costs one pointer.

**The derive**

- **An attribute for a limit, such as `max = 16`.** `Bounded` also limits an element inside a `Vec`, and
  a decoder that a person wrote uses it without the derive.
- **An attribute for a tag.** It repeats the discriminant.
- **An attribute for other tag types.** No type with a derive needs it.
- **A bound for each type parameter, in place of each field type.** It refuses a type such as
  `Advancement<M>`, where the fields use associated types of the parameter.
- **Macros by example in place of a derive crate.** They would copy the declaration of 272 types into a
  macro call.

**VarInt**

- **Spread the bits with shifts over a whole word.** It has no loop, but a reader cannot check it, and
  it needs `unsafe` or a second bounds check.
- **A lookup table for the length.** The formula has one division by a constant.
- **Drop the excess bits, as the game does.** A malformed number then gives a value that no peer meant.
- **Refuse a longer form than necessary.** The present codec accepts it, and a peer can send it.

**Order**

- **One pull request for all.** Nobody can review it, and a failure would block the release.
- **Rename and reorder the present code.** It removes the matches and keeps the origin and the defects.

## What would reopen this

- A loss above the threshold of section "The benches". For step 6, the first answer
  is a smaller error, with the site and the kind behind one static reference.
- An allocation test that fails after a step.
- A sink that can fail and that production code needs, such as a socket without a buffer.
- A packet element of zero bytes inside a counted sequence of the game. The second check refuses it.
- An error report from an operator that the site and the packet name did not explain.
- A real client that sends excess bits or invalid UTF-8.

## Objections

The author found these objections.

- **The names `Encode`, `Decode`, `VarInt` and `Bounded` stay, and so does the form of `Decode`.** This
  stands. The names are common words of this field, and the slice input is the form that `std` uses. The
  code behind them is new.
- **An implementer that is a language model can know the other project from its training.** This stands. The
  design differs in its structure, and the comparison after each step finds a literal copy.
- **`From` impls lose the detail of a nested error.** This stands for a log line. The typed function
  gives the detail to a program.
- **A public trait for limits is more API than a list of impls.** It is. It also lets a user of the
  crate put a type of its own into `Bounded`, which is impossible today.

A second reader checked the design against the code and found these gaps. The maintainer accepted each
one, and the text above has the answer.

1. **The implementer cannot see the layouts of the positions and the names.** Section "The layouts of the
   other values" gives them. Section "The files" names the four files that move.
2. **The packet name has no home after the error loses its texts.** Section "The packet name" gives
   the types and the signatures. It is pull request 6a.
3. **No bench decodes the body of a packet.** Step 1 adds the rows. They are also the gate for step 3,
   because that step replaces the generated decoder.
4. **The resource crate cannot implement `From` for the wire error.** The wire crate maps that error.
5. **Three callers copy the check of a count.** They use `decode_count` and `encode_count`.
6. **The derive comes before the sink, but only its last form was in the text.** Section "The derive" has
   the form of step 3 too.
7. **The dependencies ask for `std` in the workspace.** Section "Features and `no_std`" gives the change
   and a check of the crate alone.
8. **Two copies of the VarInt write were not named.** Section "VarInt and VarLong" names all four places.
9. **The writers of the chunk containers use the old sink.** Step 5 changes them and deletes their error.
10. **An array decoder can ask for `Default` or `Copy`.** `ArrayVec` needs neither.
11. **Some codec errors come from a `String`.** Two validators get a static reason, and an unknown
    registry id becomes `UnknownTag`. The trait `Validate` does not change, because JSON needs its text.
12. **The lists of the deleted tests differed.** Both name the same three files, and one helper reads the
    kind of an error.
13. **A deviation needs a rule and not a claim.** The two specifications state the rules.
14. **The order of two errors changes and the text did not say so.** Section "The new behaviour" lists it.
15. **`ByteCount` is a type for one caller.** It is gone. `HashedStack::check` replaces that use.
16. **The second pass was missing.** This list is its result.
