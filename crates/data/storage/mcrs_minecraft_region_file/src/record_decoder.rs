use std::io::{self, BufRead, Read};

use flate2::bufread::GzDecoder;
use flate2::{Decompress, FlushDecompress, Status};
use lz4_java_wrc::Lz4BlockInput;

use crate::record_method::RecordMethod;

#[derive(Debug, Default)]
pub struct RecordDecoder {
    zlib: Option<Decompress>,
}

impl RecordDecoder {
    pub fn read<R: BufRead>(&mut self, method: RecordMethod, payload: R) -> RecordReader<'_, R> {
        RecordReader(match method {
            RecordMethod::Gzip => Stream::Gzip(Box::new(GzDecoder::new(payload))),
            RecordMethod::Zlib => {
                let zlib = self.zlib.get_or_insert_with(|| Decompress::new(true));
                zlib.reset(true);
                Stream::Zlib(zlib, payload)
            }
            RecordMethod::Uncompressed => Stream::Uncompressed(payload),
            RecordMethod::Lz4 => Stream::Lz4(Lz4BlockInput::new(payload)),
        })
    }
}

#[derive(Debug)]
pub struct RecordReader<'a, R: BufRead>(Stream<'a, R>);

#[derive(Debug)]
enum Stream<'a, R: BufRead> {
    Gzip(Box<GzDecoder<R>>),
    Zlib(&'a mut Decompress, R),
    Uncompressed(R),
    Lz4(Lz4BlockInput<R>),
}

impl<R: BufRead> Read for RecordReader<'_, R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        match &mut self.0 {
            Stream::Gzip(reader) => reader.read(out),
            Stream::Zlib(state, payload) => inflate(state, payload, out),
            Stream::Uncompressed(payload) => payload.read(out),
            Stream::Lz4(reader) => reader.read(out),
        }
    }
}

fn inflate(
    state: &mut Decompress,
    payload: &mut impl BufRead,
    out: &mut [u8],
) -> io::Result<usize> {
    if out.is_empty() {
        return Ok(0);
    }
    loop {
        let (taken, given) = (state.total_in(), state.total_out());
        let status = state.decompress(payload.fill_buf()?, out, FlushDecompress::None)?;
        let consumed = (state.total_in() - taken) as usize;
        let written = (state.total_out() - given) as usize;
        payload.consume(consumed);
        if written > 0 || status == Status::StreamEnd {
            return Ok(written);
        }
        if consumed == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
    }
}
