use std::io::Write;

use crate::Error;

#[derive(Debug)]
pub struct WriteAdaptor<W: Write> {
    writer: W,
}

impl<W: Write> WriteAdaptor<W> {
    pub fn new(w: W) -> Self {
        Self { writer: w }
    }

    pub fn into_inner(self) -> W {
        self.writer
    }

    #[inline]
    pub fn write_u8(&mut self, value: u8) -> Result<(), Error> {
        self.write_slice(&[value])
    }

    #[inline]
    pub fn write_i8(&mut self, value: i8) -> Result<(), Error> {
        self.write_slice(&[value as u8])
    }

    #[inline]
    pub fn write_u16(&mut self, value: u16) -> Result<(), Error> {
        self.write_slice(&value.to_be_bytes())
    }

    #[inline]
    pub fn write_i16(&mut self, value: i16) -> Result<(), Error> {
        self.write_slice(&value.to_be_bytes())
    }

    #[inline]
    pub fn write_i32(&mut self, value: i32) -> Result<(), Error> {
        self.write_slice(&value.to_be_bytes())
    }

    #[inline]
    pub fn write_i64(&mut self, value: i64) -> Result<(), Error> {
        self.write_slice(&value.to_be_bytes())
    }

    #[inline]
    pub fn write_f32(&mut self, value: f32) -> Result<(), Error> {
        self.write_slice(&(value + 0.0).to_be_bytes())
    }

    #[inline]
    pub fn write_f64(&mut self, value: f64) -> Result<(), Error> {
        self.write_slice(&(value + 0.0).to_be_bytes())
    }

    pub fn write_string(&mut self, string: &str) -> Result<(), Error> {
        let bytes = cesu8::to_java_cesu8(string);
        let len = u16::try_from(bytes.len()).map_err(|_| Error::LargeLength(bytes.len()))?;
        self.write_u16(len)?;
        self.write_slice(&bytes)
    }

    pub(crate) fn write_collection_length(&mut self, len: usize) -> Result<(), Error> {
        self.write_i32(i32::try_from(len).map_err(|_| Error::LargeLength(len))?)
    }

    #[inline]
    pub fn write_slice(&mut self, value: &[u8]) -> Result<(), Error> {
        self.writer.write_all(value).map_err(Error::Incomplete)
    }
}

impl<W: Write> Write for WriteAdaptor<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.writer.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.writer.flush()
    }
}
