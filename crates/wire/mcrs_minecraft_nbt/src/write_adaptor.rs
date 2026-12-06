use std::io::Write;
use std::marker::PhantomData;

use crate::Error;
use crate::encoding::{BigEndian, NbtEncoding};

#[derive(Debug)]
pub struct WriteAdaptor<W: Write, E: NbtEncoding = BigEndian> {
    writer: W,
    _encoding: PhantomData<E>,
}

impl<W: Write> WriteAdaptor<W, BigEndian> {
    pub fn new(w: W) -> Self {
        Self::with_encoding(w)
    }
}

impl<W: Write, E: NbtEncoding> WriteAdaptor<W, E> {
    pub fn with_encoding(w: W) -> Self {
        Self {
            writer: w,
            _encoding: PhantomData,
        }
    }

    pub fn into_inner(self) -> W {
        self.writer
    }

    #[inline]
    pub fn write_u8(&mut self, value: u8) -> Result<(), Error> {
        self.writer.write_all(&[value]).map_err(Error::Incomplete)
    }

    #[inline]
    pub fn write_i8(&mut self, value: i8) -> Result<(), Error> {
        self.writer
            .write_all(&[value as u8])
            .map_err(Error::Incomplete)
    }

    #[inline]
    pub fn write_u16(&mut self, value: u16) -> Result<(), Error> {
        E::write_u16(&mut self.writer, value)
    }

    #[inline]
    pub fn write_i16(&mut self, value: i16) -> Result<(), Error> {
        E::write_i16(&mut self.writer, value)
    }

    #[inline]
    pub fn write_i32(&mut self, value: i32) -> Result<(), Error> {
        E::write_i32(&mut self.writer, value)
    }

    #[inline]
    pub fn write_i64(&mut self, value: i64) -> Result<(), Error> {
        E::write_i64(&mut self.writer, value)
    }

    #[inline]
    pub fn write_f32(&mut self, value: f32) -> Result<(), Error> {
        E::write_f32(&mut self.writer, value + 0.0)
    }

    #[inline]
    pub fn write_f64(&mut self, value: f64) -> Result<(), Error> {
        E::write_f64(&mut self.writer, value + 0.0)
    }

    #[inline]
    pub fn write_slice(&mut self, value: &[u8]) -> Result<(), Error> {
        self.writer.write_all(value).map_err(Error::Incomplete)?;
        Ok(())
    }
}

impl<W: Write, E: NbtEncoding> Write for WriteAdaptor<W, E> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.writer.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.writer.flush()
    }
}
