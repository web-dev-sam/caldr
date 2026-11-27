//! What sync runs over: frames of at most [`MAX_FRAME`] bytes, in order, each way. A byte stream
//! (TCP on the LAN, `tokio::io::duplex` in tests) carries them as a two-byte big-endian length and
//! then the frame. Reading and writing are separate halves, so a session reads while it writes: two
//! devices sending large messages at once never wait on each other's full buffers.

use std::io;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// The largest frame, a Noise message's limit.
pub const MAX_FRAME: usize = 65_535;

/// The reading half of a transport.
pub trait FrameRead: Send {
    /// The next frame; `None` once the other side has closed.
    fn read_frame(&mut self) -> impl Future<Output = io::Result<Option<Vec<u8>>>> + Send;
}

/// The writing half of a transport.
pub trait FrameWrite: Send {
    /// Sends one frame of at most [`MAX_FRAME`] bytes.
    fn write_frame(&mut self, frame: &[u8]) -> impl Future<Output = io::Result<()>> + Send;
}

/// Frames read from a byte stream.
pub struct StreamReader<R>(R);

/// Frames written to a byte stream.
pub struct StreamWriter<W>(W);

/// The two halves of a byte stream, as frames.
pub fn stream<R, W>(read: R, write: W) -> (StreamReader<R>, StreamWriter<W>)
where
    R: AsyncRead + Unpin + Send,
    W: AsyncWrite + Unpin + Send,
{
    (StreamReader(read), StreamWriter(write))
}

impl<R: AsyncRead + Unpin + Send> FrameRead for StreamReader<R> {
    async fn read_frame(&mut self) -> io::Result<Option<Vec<u8>>> {
        let mut length = [0; 2];
        // A stream that ends between frames was closed; one that ends inside a frame was cut.
        if self.0.read(&mut length[..1]).await? == 0 {
            return Ok(None);
        }
        self.0.read_exact(&mut length[1..]).await?;
        let mut frame = vec![0; usize::from(u16::from_be_bytes(length))];
        self.0.read_exact(&mut frame).await?;
        Ok(Some(frame))
    }
}

impl<W: AsyncWrite + Unpin + Send> FrameWrite for StreamWriter<W> {
    async fn write_frame(&mut self, frame: &[u8]) -> io::Result<()> {
        let length = u16::try_from(frame.len()).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("a frame of {} bytes is over {MAX_FRAME}", frame.len()),
            )
        })?;
        let mut bytes = Vec::with_capacity(frame.len() + 2);
        bytes.extend_from_slice(&length.to_be_bytes());
        bytes.extend_from_slice(frame);
        self.0.write_all(&bytes).await?;
        self.0.flush().await
    }
}
